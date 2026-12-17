//! F16 fiscal years and monthly periods (F16-FR-040, F16-FR-041).
//!
//! A period moves Open → Closed. Closing runs a checklist: the journal must
//! balance (IC-5), no draft sales invoice or GRN may be dated in the period
//! (blocking), and bank lines not yet cleared are a warning the user must
//! acknowledge. The Owner can re-open a closed period with a reason. Year-end
//! close (F16-FR-042) is not part of this slice.

use crate::app::{App, Diff, idempotent};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ledger::{ensure_fiscal_year, fiscal_start_month};
use crate::ports::{FiscalYearRow, PeriodRow, Tx};
use serde_json::json;
use sl_contract::common::Warning;
use sl_contract::dto::{
    Empty, FiscalYear, GlPeriod, PeriodCloseRequest, PeriodCloseResponse, PeriodReopenRequest,
    PeriodsListResponse, PeriodsSetupRequest,
};
use sl_contract::permissions::{GL_ACCOUNTS_MANAGE, GL_PERIOD_CLOSE, GL_PERIOD_REOPEN, GL_VIEW};
use std::collections::BTreeMap;

const REASON_MIN: usize = 3;

fn period_dto(p: &PeriodRow) -> GlPeriod {
    GlPeriod {
        id: p.id,
        fiscal_year_id: p.fiscal_year_id,
        period_no: p.period_no,
        start_date: p.start_date.clone(),
        end_date: p.end_date.clone(),
        status: p.status.clone(),
        closed_at: p.closed_at.clone(),
        reopened_at: p.reopened_at.clone(),
        reopen_reason: p.reopen_reason.clone(),
    }
}

pub(crate) fn fiscal_year_dto(tx: &dyn Tx, fy: &FiscalYearRow) -> AppResult<FiscalYear> {
    let periods = tx.gl().periods_of(fy.id)?.iter().map(period_dto).collect();
    Ok(FiscalYear {
        id: fy.id,
        name: fy.name.clone(),
        start_date: fy.start_date.clone(),
        end_date: fy.end_date.clone(),
        status: fy.status.clone(),
        periods,
    })
}

/// Warnings for a close: one per bank account with uncleared lines in the period.
fn close_warnings(tx: &dyn Tx, period: &PeriodRow) -> AppResult<Vec<Warning>> {
    bank_warnings_between(tx, &period.start_date, &period.end_date)
}

/// One `BANK_NOT_RECONCILED` warning per bank account with uncleared lines dated in
/// `[from, to]` (F16-FR-041, also used by the year-end close).
pub(crate) fn bank_warnings_between(tx: &dyn Tx, from: &str, to: &str) -> AppResult<Vec<Warning>> {
    let rows = tx.gl().uncleared_bank_lines_between(from, to)?;
    Ok(rows
        .into_iter()
        .map(|(account_id, code, count)| Warning {
            code: "BANK_NOT_RECONCILED".to_string(),
            key: format!("BANK_NOT_RECONCILED:{code}"),
            message: format!("{count} bank line(s) in {code} are not cleared yet"),
            details: BTreeMap::from([
                ("account_id".to_string(), json!(account_id)),
                ("count".to_string(), json!(count)),
            ]),
        })
        .collect())
}

/// Refuse the close while any warning is not acknowledged by its key.
pub(crate) fn require_acknowledged(warnings: &[Warning], acknowledged: &[String]) -> AppResult<()> {
    let unack: Vec<&Warning> = warnings
        .iter()
        .filter(|w| !acknowledged.iter().any(|a| a == &w.key))
        .collect();
    if unack.is_empty() {
        Ok(())
    } else {
        Err(AppError::new(
            sl_contract::ErrorCode::Validation,
            "Please acknowledge the warnings",
        )
        .with_details(json!({ "warnings": unack })))
    }
}

impl App {
    pub fn periods_list(&self, ctx: &Ctx, _req: Empty) -> AppResult<PeriodsListResponse> {
        self.authorize(ctx, Some(GL_VIEW))?;
        self.read(|tx| {
            let mut fiscal_years = Vec::new();
            for fy in tx.gl().fiscal_years()? {
                fiscal_years.push(fiscal_year_dto(tx, &fy)?);
            }
            Ok(PeriodsListResponse { fiscal_years })
        })
    }

    /// Creates the fiscal year that starts in `start_year` with its periods.
    /// Creating an existing year returns it unchanged.
    pub fn periods_setup(&self, ctx: &Ctx, req: PeriodsSetupRequest) -> AppResult<FiscalYear> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        if !(2000..=2100).contains(&req.start_year) {
            return Err(AppError::invalid(
                "start_year",
                "OUT_OF_RANGE",
                "The fiscal year must start between 2000 and 2100",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "periods_setup",
                actor.user_id,
                &at,
                || {
                    let month = fiscal_start_month(tx)?;
                    let (fy, created) =
                        ensure_fiscal_year(tx, req.start_year, month, &at, actor.user_id)?;
                    if created {
                        let mut rec = self.audit_record(
                            ctx,
                            actor.user_id,
                            "fiscal_year.created",
                            "fiscal_year",
                        );
                        rec.entity_id = Some(fy.id);
                        rec.entity_code = Some(fy.name.clone());
                        rec.diff_json = {
                            let mut d = Diff::default();
                            d.set("start_date", &fy.start_date);
                            d.set("end_date", &fy.end_date);
                            d.to_json()
                        };
                        tx.audit().insert(&rec)?;
                    }
                    fiscal_year_dto(tx, &fy)
                },
            )
        })
    }

    /// Close a period after its checklist passes (F16-FR-041).
    pub fn periods_close(
        &self,
        ctx: &Ctx,
        req: PeriodCloseRequest,
    ) -> AppResult<PeriodCloseResponse> {
        let actor = self.authorize(ctx, Some(GL_PERIOD_CLOSE))?;
        let at = self.now_iso();
        self.write(|tx| {
            // Automatic journal reversals due by now post first, so they are in the checks
            // below (F16-FR-023).
            let today = self.clock.now().colombo_date();
            self.settle_due_reversals(ctx, actor.user_id, tx, today, &at)?;
            let period = tx
                .gl()
                .period(req.period_id)?
                .ok_or_else(|| AppError::not_found("Period not found"))?;
            if period.status != "OPEN" {
                return Err(AppError::conflict(format!(
                    "Period {} is already closed",
                    period.period_no
                )));
            }

            // Blocking checks.
            if tx.gl().unbalanced_entries()? > 0 {
                return Err(AppError::conflict(
                    "Some journal entries do not balance; the period cannot close",
                )
                .with_details(json!({ "reason": "UNBALANCED_ENTRIES" })));
            }
            let drafts = tx
                .gl()
                .draft_documents_between(&period.start_date, &period.end_date)?;
            if drafts > 0 {
                return Err(AppError::conflict(format!(
                    "{drafts} draft document(s) are dated in this period; post or delete them first"
                ))
                .with_details(json!({ "reason": "DRAFT_DOCUMENTS", "count": drafts })));
            }

            // Warnings the user must acknowledge (bank not reconciled).
            let warnings = close_warnings(tx, &period)?;
            require_acknowledged(&warnings, &req.acknowledged_warnings)?;

            tx.gl().close_period(period.id, &at, actor.user_id)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "period.closed", "period");
            rec.entity_id = Some(period.id);
            rec.entity_code = Some(format!("{}", period.period_no));
            rec.diff_json = {
                let mut d = Diff::default();
                d.field("status", &period.status, &"CLOSED".to_string());
                d.to_json()
            };
            rec.summary = Some(format!(
                "Period {} ({} – {}) closed",
                period.period_no, period.start_date, period.end_date
            ));
            tx.audit().insert(&rec)?;
            let closed = tx
                .gl()
                .period(period.id)?
                .ok_or_else(|| AppError::internal("period vanished"))?;
            Ok(PeriodCloseResponse {
                period: period_dto(&closed),
                warnings,
            })
        })
    }

    /// Re-open a closed period with a reason (Owner only, F16-FR-041).
    pub fn periods_reopen(&self, ctx: &Ctx, req: PeriodReopenRequest) -> AppResult<GlPeriod> {
        let actor = self.authorize(ctx, Some(GL_PERIOD_REOPEN))?;
        let reason = req.reason.trim().to_string();
        if reason.chars().count() < REASON_MIN {
            return Err(AppError::invalid(
                "reason",
                "REQUIRED",
                "Give a reason of at least 3 characters",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            let period = tx
                .gl()
                .period(req.period_id)?
                .ok_or_else(|| AppError::not_found("Period not found"))?;
            if period.status != "CLOSED" {
                return Err(AppError::conflict(format!(
                    "Period {} is not closed",
                    period.period_no
                )));
            }
            // A locked year is final (F16-FR-042, migration 0034).
            let locked = tx
                .gl()
                .fiscal_years()?
                .iter()
                .any(|fy| fy.id == period.fiscal_year_id && fy.status == "LOCKED");
            if locked {
                return Err(AppError::conflict(format!(
                    "Period {} belongs to a locked fiscal year and cannot be re-opened",
                    period.period_no
                ))
                .with_details(json!({ "reason": "YEAR_LOCKED" })));
            }
            tx.gl()
                .reopen_period(period.id, &reason, &at, actor.user_id)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "period.reopened", "period");
            rec.entity_id = Some(period.id);
            rec.entity_code = Some(format!("{}", period.period_no));
            rec.summary = Some(reason.clone());
            rec.diff_json = {
                let mut d = Diff::default();
                d.field("status", &period.status, &"OPEN".to_string());
                d.set("reason", &reason);
                d.to_json()
            };
            tx.audit().insert(&rec)?;
            let reopened = tx
                .gl()
                .period(period.id)?
                .ok_or_else(|| AppError::internal("period vanished"))?;
            Ok(period_dto(&reopened))
        })
    }
}
