//! F16 year-end close (F16-FR-042, F16-AC-004).
//!
//! The Owner closes a fiscal year once every one of its periods is closed. The
//! closing entry (source `YEAR_CLOSE`) is dated on the last day of the year and posted
//! into its last period. It clears every income and expense balance of the year to
//! zero and posts the net to retained earnings (3200). Drawings (3100) move to capital
//! (3000) when `gl.year_close.drawings_to_capital` is on. The year is then LOCKED
//! (migration 0034): its periods never reopen and nothing posts into it. The next
//! fiscal year is created with its periods when it does not exist yet.
//!
//! Balance-sheet balances carry forward by themselves: the closing entry moves profit
//! into equity, so the sheet balances in every year. Preview and close share one
//! calculation, so the checklist the Owner sees is the one the close enforces.

use crate::app::{App, Diff, idempotent};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::gl_periods::{bank_warnings_between, fiscal_year_dto, require_acknowledged};
use crate::ledger::{
    LineAccount, PostEntry, PostLine, ensure_fiscal_year, fiscal_start_month, gl_error, parse_date,
    post_year_close_entry,
};
use crate::ports::{FiscalYearRow, Tx};
use serde_json::json;
use sl_contract::common::Warning;
use sl_contract::dto::{
    YearCloseCheck, YearClosePreview, YearClosePreviewRequest, YearCloseRequest, YearCloseResponse,
};
use sl_contract::permissions::GL_YEAR_CLOSE;
use sl_domain::gl::{self, ClosingAccount, YearClosePlan};
use sl_domain::money::Money;
use std::collections::HashMap;

/// Retained earnings: the net profit of each closed year is posted here.
pub const RETAINED_EARNINGS_CODE: &str = "3200";
/// Capital: drawings move here when the setting is on.
pub const CAPITAL_CODE: &str = "3000";
/// Drawings: the owner's withdrawals.
pub const DRAWINGS_CODE: &str = "3100";
/// Setting `gl.year_close.drawings_to_capital` (Owner only, F02).
const DRAWINGS_SETTING: &str = "gl.year_close.drawings_to_capital";

/// Everything the close needs, computed from the books. Used by preview and close.
struct Calculation {
    year: FiscalYearRow,
    checks: Vec<YearCloseCheck>,
    warnings: Vec<Warning>,
    /// Income and expense balances of the year (debit minus credit).
    pl: Vec<ClosingAccount>,
    /// Drawings balance to move (cumulative to the year end), when the setting is on.
    drawings: Option<ClosingAccount>,
    retained_earnings: Option<i64>,
    capital: Option<i64>,
}

impl Calculation {
    /// The closing lines. Missing accounts are reported by a failed check; the plan
    /// then uses 0 as a placeholder and is never written.
    fn plan(&self) -> AppResult<YearClosePlan> {
        gl::year_close_plan(
            &self.pl,
            self.retained_earnings.unwrap_or(0),
            self.drawings,
            self.capital.unwrap_or(0),
        )
        .map_err(gl_error)
    }

    fn can_close(&self) -> bool {
        self.checks.iter().all(|c| c.passed)
    }
}

/// Integer-only text for a cent amount (`-12345` → `-123.45`); no floating point.
fn cents_text(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

fn check(key: &str, passed: bool, message: impl Into<String>) -> YearCloseCheck {
    YearCloseCheck {
        key: key.to_string(),
        passed,
        message: message.into(),
    }
}

/// Whether drawings move to capital (setting `gl.year_close.drawings_to_capital`, default on).
fn drawings_to_capital(tx: &dyn Tx) -> AppResult<bool> {
    let overrides = tx.settings().overrides()?;
    let values = crate::settings::current_values(&overrides);
    Ok(values
        .get(DRAWINGS_SETTING)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true))
}

fn find_year(tx: &dyn Tx, fiscal_year_id: i64) -> AppResult<FiscalYearRow> {
    tx.gl()
        .fiscal_years()?
        .into_iter()
        .find(|fy| fy.id == fiscal_year_id)
        .ok_or_else(|| AppError::not_found("Fiscal year not found"))
}

/// Read the books for one year and the checklist (F16-FR-042). Nothing is written.
fn calculate(tx: &dyn Tx, year: FiscalYearRow) -> AppResult<Calculation> {
    let periods = tx.gl().periods_of(year.id)?;
    let open_periods = periods.iter().filter(|p| p.status != "CLOSED").count();
    let earlier_open = tx
        .gl()
        .fiscal_years()?
        .iter()
        .filter(|fy| fy.start_date < year.start_date && fy.status != "LOCKED")
        .count();
    let drafts = tx
        .gl()
        .draft_documents_between(&year.start_date, &year.end_date)?;
    let unbalanced = tx.gl().unbalanced_entries()?;

    let accounts = tx.gl().accounts(true, None)?;
    let by_code: HashMap<&str, &crate::ports::AccountRow> =
        accounts.iter().map(|a| (a.code.as_str(), a)).collect();
    let drawings_on = drawings_to_capital(tx)?;
    let re = by_code
        .get(RETAINED_EARNINGS_CODE)
        .filter(|a| a.account_type == "EQUITY");
    let capital = by_code
        .get(CAPITAL_CODE)
        .filter(|a| a.account_type == "EQUITY");
    let drawings_account = by_code
        .get(DRAWINGS_CODE)
        .filter(|a| a.account_type == "EQUITY");
    let accounts_missing =
        re.is_none() || (drawings_on && (capital.is_none() || drawings_account.is_none()));

    // Year movement of every income and expense account. Closings of earlier years are
    // dated before this year, and an earlier year is locked before this one closes.
    let sums = tx
        .gl()
        .account_sums_without_closing(Some(&year.start_date), Some(&year.end_date))?;
    let by_account: HashMap<i64, (i64, i64)> = sums
        .iter()
        .map(|s| (s.account_id, (s.debit, s.credit)))
        .collect();
    let mut pl = Vec::new();
    for a in accounts
        .iter()
        .filter(|a| a.account_type == "INCOME" || a.account_type == "EXPENSE")
    {
        let (d, c) = by_account.get(&a.id).copied().unwrap_or((0, 0));
        pl.push(ClosingAccount {
            account_id: a.id,
            net: gl::net(d, c).ok_or_else(|| AppError::internal("amount overflow"))?,
        });
    }

    // Drawings: the balance at the year end (cumulative; drawings are not closed yearly).
    let drawings = match (drawings_on, drawings_account) {
        (true, Some(acc)) => {
            let sums = tx.gl().account_sums(None, Some(&year.end_date))?;
            let net = sums
                .iter()
                .find(|s| s.account_id == acc.id)
                .map(|s| gl::net(s.debit, s.credit).unwrap_or(0))
                .unwrap_or(0);
            Some(ClosingAccount {
                account_id: acc.id,
                net,
            })
        }
        _ => None,
    };

    let closed_year = year.status != "OPEN";
    let checks = vec![
        check(
            "YEAR_LOCKED",
            !closed_year,
            if closed_year {
                format!("{} is locked", year.name)
            } else {
                format!("{} is open", year.name)
            },
        ),
        check(
            "PERIODS_OPEN",
            open_periods == 0,
            if open_periods == 0 {
                "Every period of the year is closed".to_string()
            } else {
                format!("{open_periods} period(s) of the year are still open")
            },
        ),
        check(
            "PRIOR_YEAR_OPEN",
            earlier_open == 0,
            if earlier_open == 0 {
                "Earlier fiscal years are locked".to_string()
            } else {
                format!("{earlier_open} earlier fiscal year(s) are not locked yet")
            },
        ),
        check(
            "UNBALANCED_ENTRIES",
            unbalanced == 0,
            if unbalanced == 0 {
                "Every journal entry balances".to_string()
            } else {
                format!("{unbalanced} journal entr(ies) do not balance")
            },
        ),
        check(
            "DRAFT_DOCUMENTS",
            drafts == 0,
            if drafts == 0 {
                "No draft document is dated in the year".to_string()
            } else {
                format!("{drafts} draft document(s) are dated in the year")
            },
        ),
        check(
            "ACCOUNT_MISSING",
            !accounts_missing,
            if accounts_missing {
                "Retained earnings (3200), capital (3000) or drawings (3100) is missing from the chart"
                    .to_string()
            } else {
                "Retained earnings, capital and drawings accounts are in the chart".to_string()
            },
        ),
    ];
    let warnings = bank_warnings_between(tx, &year.start_date, &year.end_date)?;

    Ok(Calculation {
        retained_earnings: re.map(|a| a.id),
        capital: capital.map(|a| a.id),
        checks,
        warnings,
        pl,
        drawings,
        year,
    })
}

/// Refuse the close with the first failing check as the reason (F16-FR-042).
fn refuse_if_blocked(calc: &Calculation) -> AppResult<()> {
    let failing: Vec<&YearCloseCheck> = calc.checks.iter().filter(|c| !c.passed).collect();
    match failing.first() {
        None => Ok(()),
        Some(first) => Err(AppError::conflict(first.message.clone())
            .with_details(json!({ "reason": first.key, "checks": failing }))),
    }
}

impl App {
    /// What the year-end close would do: the checklist, the warnings and the closing
    /// amounts. Owner only; writes nothing.
    pub fn year_close_preview(
        &self,
        ctx: &Ctx,
        req: YearClosePreviewRequest,
    ) -> AppResult<YearClosePreview> {
        self.authorize(ctx, Some(GL_YEAR_CLOSE))?;
        self.read(|tx| {
            let year = find_year(tx, req.fiscal_year_id)?;
            let calc = calculate(tx, year)?;
            let plan = calc.plan()?;
            let fiscal_year: sl_contract::dto::FiscalYear = fiscal_year_dto(tx, &calc.year)?;
            Ok(YearClosePreview {
                fiscal_year,
                can_close: calc.can_close(),
                net_profit: plan.net_profit,
                drawings_to_capital: plan.drawings_moved,
                closing_line_count: plan.lines.len() as i64,
                checks: calc.checks,
                warnings: calc.warnings,
            })
        })
    }

    /// Close a fiscal year: post the closing entry, create the next year if needed and
    /// lock the year (F16-FR-042, F16-AC-004). Owner only. Idempotent per
    /// `client_request_id`; one transaction.
    pub fn year_close(&self, ctx: &Ctx, req: YearCloseRequest) -> AppResult<YearCloseResponse> {
        let actor = self.authorize(ctx, Some(GL_YEAR_CLOSE))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "year_close",
                actor.user_id,
                &at,
                || {
                    let year = find_year(tx, req.fiscal_year_id)?;
                    let calc = calculate(tx, year)?;
                    refuse_if_blocked(&calc)?;
                    require_acknowledged(&calc.warnings, &req.acknowledged_warnings)?;

                    let plan = calc.plan()?;
                    let end = parse_date("end_date", &calc.year.end_date)?;
                    let closing_entry_number = if plan.lines.is_empty() {
                        None
                    } else {
                        let lines = plan
                            .lines
                            .iter()
                            .map(|(account_id, dc)| {
                                let amount = if *dc > 0 {
                                    Ok(Money(*dc))
                                } else {
                                    dc.checked_neg()
                                        .map(Money)
                                        .ok_or_else(|| AppError::internal("amount overflow"))
                                }?;
                                let line = if *dc > 0 {
                                    PostLine::debit(LineAccount::Id(*account_id), amount)
                                } else {
                                    PostLine::credit(LineAccount::Id(*account_id), amount)
                                };
                                Ok(line.described("Year-end close"))
                            })
                            .collect::<AppResult<Vec<PostLine>>>()?;
                        let posted = post_year_close_entry(
                            tx,
                            &PostEntry {
                                number_series: "JE",
                                business_date: end,
                                narration: format!("Year-end close {}", calc.year.name),
                                source_type: "YEAR_CLOSE".to_string(),
                                source_id: Some(calc.year.id),
                                reversal_of_id: None,
                                lines,
                                user_id: actor.user_id,
                                at: at.clone(),
                            },
                        )?;
                        Some(posted.number)
                    };

                    tx.gl().lock_fiscal_year(calc.year.id, &at, actor.user_id)?;

                    // The next year, created with its periods when it does not exist yet.
                    let month = fiscal_start_month(tx)?;
                    let next_day = end.add_days(1).ok_or_else(|| {
                        AppError::internal("the next fiscal year is out of range")
                    })?;
                    let next_start =
                        gl::fiscal_year_start_year(next_day, month).map_err(gl_error)?;
                    let (next, created) =
                        ensure_fiscal_year(tx, next_start, month, &at, actor.user_id)?;
                    if created {
                        let mut rec = self.audit_record(
                            ctx,
                            actor.user_id,
                            "fiscal_year.created",
                            "fiscal_year",
                        );
                        rec.entity_id = Some(next.id);
                        rec.entity_code = Some(next.name.clone());
                        rec.summary =
                            Some(format!("{} created with the year-end close", next.name));
                        tx.audit().insert(&rec)?;
                    }

                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "fiscal_year.locked", "fiscal_year");
                    rec.entity_id = Some(calc.year.id);
                    rec.entity_code = Some(calc.year.name.clone());
                    rec.summary = Some(match &closing_entry_number {
                        Some(n) => format!(
                            "{} closed with entry {n}: net {} (drawings moved {})",
                            calc.year.name,
                            cents_text(plan.net_profit),
                            cents_text(plan.drawings_moved)
                        ),
                        None => format!("{} closed: nothing to transfer", calc.year.name),
                    });
                    rec.diff_json = {
                        let mut d = Diff::default();
                        d.field("status", &calc.year.status, &"LOCKED".to_string());
                        d.set("net_profit", &plan.net_profit);
                        d.set("drawings_to_capital", &plan.drawings_moved);
                        d.to_json()
                    };
                    tx.audit().insert(&rec)?;

                    let locked = find_year(tx, calc.year.id)?;
                    Ok(YearCloseResponse {
                        fiscal_year: fiscal_year_dto(tx, &locked)?,
                        closing_entry_number,
                        net_profit: plan.net_profit,
                        drawings_to_capital: plan.drawings_moved,
                        warnings: calc.warnings,
                    })
                },
            )
        })
    }
}
