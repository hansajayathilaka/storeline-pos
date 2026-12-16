//! F16-FR-032 bank reconciliation: start a draft at a statement date and balance, tick the
//! uncleared lines, enter a bank charge or interest, finish (saving the report) or cancel.
//!
//! Finishing marks the ticked lines cleared on the statement date and clears the F11 cheques
//! they carry (a deposit's cheques, or the cheque of a supplier or commission payment). A
//! non-zero difference finishes only with a documented reason (F16-BR-007). Each write runs
//! in one transaction with its audit row (CLAUDE.md rules 2 and 9).
//!
//! Permission: `gl.bank.reconcile` for every write (Owner, Manager, Accountant); reads need
//! `gl.view` or `gl.bank.reconcile`. A charge or interest voucher is posted with the
//! reconciliation's permission and the back-dating rule of `documents.backdate`.

use std::collections::HashMap;

use serde_json::json;
use sl_contract::ErrorCode;
use sl_contract::dto::FieldError;
use sl_contract::dto::{
    BankRecAdjustmentRequest, BankRecFinishRequest, BankRecIdRequest, BankRecLine,
    BankRecListRequest, BankRecListResponse, BankRecStartRequest, BankRecToggleRequest,
    BankReconciliation, BankReconciliationDetail, GlVoucherLineInput, GlVoucherPostRequest,
};
use sl_contract::permissions::GL_BANK_RECONCILE;
use sl_domain::bank_rec::{self as rules, AdjustmentKind, BankRecError};
use sl_domain::date::DateYmd;

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_books::{BOOK_VIEW, balance_to};
use crate::gl_entries::document_date;
use crate::ledger::parse_date;
use crate::ports::{BankLineRow, NewRec, RecFinish, RecRow, Tx};

const DRAFT: &str = "DRAFT";
const FINISHED: &str = "FINISHED";

fn overflow() -> AppError {
    AppError::internal("amount overflow in a reconciliation")
}

/// A field error that keeps the `errors` list of [`AppError::invalid`] and adds `extra`
/// keys beside it, so the screen still maps the field.
fn field_error(field: &str, code: &str, message: String, extra: serde_json::Value) -> AppError {
    let errors = vec![FieldError {
        field: field.to_string(),
        line_no: None,
        code: code.to_string(),
        message: message.clone(),
    }];
    let mut details = json!({ "errors": errors });
    if let (Some(d), Some(x)) = (details.as_object_mut(), extra.as_object()) {
        for (k, v) in x {
            d.insert(k.clone(), v.clone());
        }
    }
    AppError::new(ErrorCode::Validation, message).with_details(details)
}

fn rec_error(e: BankRecError) -> AppError {
    let message = e.to_string();
    match e {
        BankRecError::DifferenceNeedsReason => field_error(
            "difference_reason",
            "DIFFERENCE_NOT_ZERO",
            message,
            json!({}),
        ),
        BankRecError::InvalidReason => {
            field_error("difference_reason", "INVALID_REASON", message, json!({}))
        }
        BankRecError::Overflow => overflow(),
        BankRecError::StatementOrder(last) => field_error(
            "statement_date",
            "STATEMENT_ORDER",
            message,
            json!({ "last_finished": last }),
        ),
        BankRecError::InvalidAmount => field_error("amount", "AMOUNT", message, json!({})),
        BankRecError::InvalidKind => field_error("kind", "INVALID_KIND", message, json!({})),
    }
}

fn load(tx: &dyn Tx, id: i64) -> AppResult<RecRow> {
    tx.gl()
        .rec(id)?
        .ok_or_else(|| AppError::not_found("Reconciliation not found"))
}

/// The reconciliation, which must still be a draft.
fn load_draft(tx: &dyn Tx, id: i64) -> AppResult<RecRow> {
    let rec = load(tx, id)?;
    if rec.status != DRAFT {
        return Err(AppError::new(
            ErrorCode::Conflict,
            "This reconciliation is already finished or cancelled",
        )
        .with_details(json!({ "reason": "NOT_DRAFT", "status": rec.status })));
    }
    Ok(rec)
}

/// The lines a reconciliation lists, each with its tick. A draft lists the uncleared lines of
/// its account up to the statement date; a finished or cancelled one lists its saved items.
fn rec_lines(tx: &dyn Tx, rec: &RecRow) -> AppResult<Vec<(BankLineRow, bool)>> {
    let items = tx.gl().rec_items(rec.id)?;
    if rec.status == DRAFT {
        let ticks: HashMap<i64, bool> = items
            .into_iter()
            .map(|i| (i.line.line_id, i.cleared))
            .collect();
        let lines = tx
            .gl()
            .uncleared_account_lines(rec.gl_account_id, &rec.statement_date)?;
        Ok(lines
            .into_iter()
            .map(|l| {
                let ticked = ticks.get(&l.line_id).copied().unwrap_or(false);
                (l, ticked)
            })
            .collect())
    } else {
        Ok(items.into_iter().map(|i| (i.line, i.cleared)).collect())
    }
}

/// Σ debit and Σ credit of the unticked lines: the outstanding deposits and payments.
fn outstanding(lines: &[(BankLineRow, bool)]) -> AppResult<(i64, i64)> {
    let mut deposits = 0i64;
    let mut payments = 0i64;
    for (line, ticked) in lines {
        if !ticked {
            deposits = deposits.checked_add(line.debit).ok_or_else(overflow)?;
            payments = payments.checked_add(line.credit).ok_or_else(overflow)?;
        }
    }
    Ok((deposits, payments))
}

fn header(rec: &RecRow, values: (i64, i64, i64, Option<String>, i64)) -> BankReconciliation {
    let (book, expected, difference, reason, cleared_count) = values;
    BankReconciliation {
        id: rec.id,
        bank_account_id: rec.bank_account_id,
        bank_account_name: rec.bank_account_name.clone(),
        gl_account_code: rec.gl_account_code.clone(),
        statement_date: rec.statement_date.clone(),
        statement_balance: rec.statement_balance,
        book_balance: book,
        expected_balance: expected,
        difference,
        difference_reason: reason,
        status: rec.status.clone(),
        cleared_count,
        finished_at: rec.finished_at.clone(),
        cancelled_at: rec.cancelled_at.clone(),
        created_at: rec.created_at.clone(),
    }
}

fn line_dto(line: &BankLineRow, ticked: bool) -> BankRecLine {
    BankRecLine {
        line_id: line.line_id,
        entry_id: line.entry_id,
        entry_number: line.entry_number.clone(),
        business_date: line.business_date.clone(),
        narration: line.narration.clone(),
        description: line.description.clone(),
        source_type: line.source_type.clone(),
        source_id: line.source_id,
        debit: line.debit,
        credit: line.credit,
        cleared: ticked,
        cleared_date: line.cleared_date.clone(),
    }
}

/// The full view of a reconciliation. A draft shows live figures (its book balance at the
/// statement date, the expected balance and the difference); a finished or cancelled one
/// shows its saved values.
fn detail_of(tx: &dyn Tx, rec: &RecRow) -> AppResult<BankReconciliationDetail> {
    let lines = rec_lines(tx, rec)?;
    let (deposits, payments) = outstanding(&lines)?;
    let ticked = i64::try_from(lines.iter().filter(|(_, t)| *t).count()).map_err(|_| overflow())?;
    let values = if rec.status == DRAFT {
        let book = balance_to(tx, rec.gl_account_id, &rec.statement_date)?;
        let expected = rules::expected_balance(book, deposits, payments).map_err(rec_error)?;
        let difference = rules::difference(rec.statement_balance, expected).map_err(rec_error)?;
        (book, expected, difference, None, ticked)
    } else {
        (
            rec.book_balance,
            rec.expected_balance,
            rec.difference,
            rec.difference_reason.clone(),
            rec.cleared_count,
        )
    };
    Ok(BankReconciliationDetail {
        reconciliation: header(rec, values),
        lines: lines.iter().map(|(l, t)| line_dto(l, *t)).collect(),
        outstanding_deposits: deposits,
        outstanding_payments: payments,
    })
}

fn statement_text(date: DateYmd) -> String {
    date.format()
}

impl App {
    fn audit_rec(
        &self,
        ctx: &Ctx,
        tx: &dyn Tx,
        actor: &Actor,
        action: &str,
        rec_id: i64,
        summary: String,
    ) -> AppResult<()> {
        let mut rec = self.audit_record(ctx, actor.user_id, action, "bank_reconciliation");
        rec.entity_id = Some(rec_id);
        rec.summary = Some(summary);
        tx.audit().insert(&rec)?;
        Ok(())
    }

    /// F16-FR-032 the reconciliations, newest statement first. A draft shows the balances
    /// saved when it started; open it for the live figures.
    pub fn bank_rec_list(
        &self,
        ctx: &Ctx,
        req: BankRecListRequest,
    ) -> AppResult<BankRecListResponse> {
        self.authorize_any(ctx, BOOK_VIEW)?;
        let status = match req.status.as_deref().map(|s| s.trim().to_uppercase()) {
            None => None,
            Some(s) if s.is_empty() => None,
            Some(s) if [DRAFT, FINISHED, "CANCELLED"].contains(&s.as_str()) => Some(s),
            Some(_) => {
                return Err(AppError::invalid(
                    "status",
                    "INVALID_STATUS",
                    "Status must be DRAFT, FINISHED or CANCELLED",
                ));
            }
        };
        self.read(|tx| {
            let rows = tx.gl().recs(req.bank_account_id, status.as_deref())?;
            let reconciliations = rows
                .iter()
                .map(|r| {
                    header(
                        r,
                        (
                            r.book_balance,
                            r.expected_balance,
                            r.difference,
                            r.difference_reason.clone(),
                            r.cleared_count,
                        ),
                    )
                })
                .collect();
            Ok(BankRecListResponse { reconciliations })
        })
    }

    /// F16-FR-032 start a draft for a bank account at a statement date and balance. One draft
    /// per account; the statement date is not in the future and is after the last finished
    /// statement (F16-BR-008).
    pub fn bank_rec_start(
        &self,
        ctx: &Ctx,
        req: BankRecStartRequest,
    ) -> AppResult<BankReconciliationDetail> {
        let actor = self.authorize(ctx, Some(GL_BANK_RECONCILE))?;
        let statement = parse_date("statement_date", &req.statement_date)?;
        if statement > self.clock.now().colombo_date() {
            return Err(AppError::invalid(
                "statement_date",
                "FUTURE_DATE",
                "The statement date cannot be in the future",
            ));
        }
        let at = self.now_iso();
        let date = statement_text(statement);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "bank_rec_start",
                actor.user_id,
                &at,
                || {
                    let bank = tx.gl().bank_account(req.bank_account_id)?.ok_or_else(|| {
                        AppError::invalid(
                            "bank_account_id",
                            "NOT_FOUND",
                            "Choose a bank account from the list",
                        )
                    })?;
                    if !bank.is_active {
                        return Err(AppError::invalid(
                            "bank_account_id",
                            "INACTIVE",
                            "This bank account is inactive",
                        ));
                    }
                    if let Some(open) = tx.gl().recs(Some(bank.id), Some(DRAFT))?.first() {
                        return Err(AppError::new(
                            ErrorCode::Conflict,
                            "This bank account already has a draft reconciliation",
                        )
                        .with_details(json!({
                            "reason": "RECONCILIATION_IN_PROGRESS",
                            "reconciliation_id": open.id,
                        })));
                    }
                    let last = tx.gl().rec_last_finished_date(bank.id)?;
                    rules::check_statement_order(&date, last.as_deref()).map_err(rec_error)?;
                    let book = balance_to(tx, bank.gl_account_id, &date)?;
                    let id = tx.gl().rec_insert(&NewRec {
                        bank_account_id: bank.id,
                        statement_date: &date,
                        statement_balance: req.statement_balance,
                        book_balance: book,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    self.audit_rec(
                        ctx,
                        tx,
                        &actor,
                        "bank_reconciliation.started",
                        id,
                        format!("Started {} statement {date}", bank.name),
                    )?;
                    detail_of(tx, &load(tx, id)?)
                },
            )
        })
    }

    /// F16-FR-032 one reconciliation with its lines and outstanding totals.
    pub fn bank_rec_get(
        &self,
        ctx: &Ctx,
        req: BankRecIdRequest,
    ) -> AppResult<BankReconciliationDetail> {
        self.authorize_any(ctx, BOOK_VIEW)?;
        self.read(|tx| detail_of(tx, &load(tx, req.reconciliation_id)?))
    }

    /// F16-FR-032 tick or untick a line of a draft. The line must be an uncleared line of the
    /// draft's bank account, dated on or before the statement date.
    pub fn bank_rec_toggle(
        &self,
        ctx: &Ctx,
        req: BankRecToggleRequest,
    ) -> AppResult<BankReconciliationDetail> {
        self.authorize(ctx, Some(GL_BANK_RECONCILE))?;
        self.write(|tx| {
            let rec = load_draft(tx, req.reconciliation_id)?;
            let line = tx
                .gl()
                .journal_line(req.journal_line_id)?
                .ok_or_else(|| AppError::not_found("Journal line not found"))?;
            if line.account_id != rec.gl_account_id {
                return Err(AppError::invalid(
                    "journal_line_id",
                    "NOT_THIS_ACCOUNT",
                    "The line is not on this bank account",
                ));
            }
            if line.cleared_date.is_some() {
                return Err(AppError::invalid(
                    "journal_line_id",
                    "ALREADY_CLEARED",
                    "The line was cleared by an earlier reconciliation",
                ));
            }
            if line.business_date > rec.statement_date {
                return Err(AppError::invalid(
                    "journal_line_id",
                    "AFTER_STATEMENT",
                    "The line is dated after the statement date",
                ));
            }
            tx.gl().rec_item_set(rec.id, line.line_id, req.cleared)?;
            detail_of(tx, &rec)
        })
    }

    /// F16-FR-032 a bank charge (`CHARGE`, Dr 6500) or interest credit (`INTEREST`, Cr 4900)
    /// posted as a voucher on the reconciliation's bank account. The line is ticked at once.
    pub fn bank_rec_add_adjustment(
        &self,
        ctx: &Ctx,
        req: BankRecAdjustmentRequest,
    ) -> AppResult<BankReconciliationDetail> {
        let actor = self.authorize(ctx, Some(GL_BANK_RECONCILE))?;
        let kind = AdjustmentKind::parse(&req.kind).map_err(rec_error)?;
        let amount = rules::check_adjustment_amount(req.amount).map_err(rec_error)?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        let description = req
            .description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(str::to_string);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "bank_rec_add_adjustment",
                actor.user_id,
                &at,
                || {
                    let rec = load_draft(tx, req.reconciliation_id)?;
                    let date_text = statement_text(date);
                    if date_text > rec.statement_date {
                        return Err(AppError::invalid(
                            "business_date",
                            "AFTER_STATEMENT",
                            "A bank charge or interest is dated on or before the statement date",
                        ));
                    }
                    let bank = tx
                        .gl()
                        .bank_account(rec.bank_account_id)?
                        .ok_or_else(|| AppError::not_found("Bank account not found"))?;
                    let account =
                        tx.gl()
                            .account_by_code(kind.account_code())?
                            .ok_or_else(|| {
                                AppError::invalid(
                                    "kind",
                                    "ACCOUNT_MISSING",
                                    format!("The chart has no account {}", kind.account_code()),
                                )
                            })?;
                    let (voucher_kind, label) = match kind {
                        AdjustmentKind::Charge => ("PAYMENT", "Bank charges"),
                        AdjustmentKind::Interest => ("RECEIPT", "Bank interest"),
                    };
                    let voucher = self.voucher_post_in(
                        ctx,
                        tx,
                        &actor,
                        &GlVoucherPostRequest {
                            client_request_id: req.client_request_id.clone(),
                            kind: voucher_kind.to_string(),
                            business_date: Some(date_text.clone()),
                            method: Some("BANK_TRANSFER".to_string()),
                            cash_account_id: None,
                            bank_account_id: Some(bank.id),
                            to_cash_account_id: None,
                            to_bank_account_id: None,
                            payee: (kind == AdjustmentKind::Charge).then(|| bank.name.clone()),
                            narration: Some(
                                description.clone().unwrap_or_else(|| label.to_string()),
                            ),
                            lines: vec![GlVoucherLineInput {
                                account_id: account.id,
                                description: None,
                                amount,
                            }],
                            amount: None,
                        },
                        date,
                        &at,
                    )?;
                    let entry_id = tx
                        .gl()
                        .voucher(voucher.id)?
                        .and_then(|v| v.journal_entry_id)
                        .ok_or_else(|| AppError::internal("the voucher has no journal entry"))?;
                    let line_id = tx
                        .gl()
                        .entry_line_for_account(entry_id, rec.gl_account_id)?
                        .ok_or_else(|| AppError::internal("the voucher has no bank line"))?;
                    tx.gl().rec_item_set(rec.id, line_id, true)?;
                    self.audit_rec(
                        ctx,
                        tx,
                        &actor,
                        "bank_reconciliation.adjusted",
                        rec.id,
                        format!("{label} {} on {date_text}", voucher.number),
                    )?;
                    detail_of(tx, &rec)
                },
            )
        })
    }

    /// F16-FR-032 finish a draft: the ticked lines are cleared on the statement date, their
    /// F11 cheques are cleared, and the report is saved. A non-zero difference needs a reason
    /// (F16-BR-007).
    pub fn bank_rec_finish(
        &self,
        ctx: &Ctx,
        req: BankRecFinishRequest,
    ) -> AppResult<BankReconciliationDetail> {
        let actor = self.authorize(ctx, Some(GL_BANK_RECONCILE))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "bank_rec_finish",
                actor.user_id,
                &at,
                || {
                    let rec = load_draft(tx, req.reconciliation_id)?;
                    let lines = rec_lines(tx, &rec)?;
                    let (deposits, payments) = outstanding(&lines)?;
                    let book = balance_to(tx, rec.gl_account_id, &rec.statement_date)?;
                    let expected =
                        rules::expected_balance(book, deposits, payments).map_err(rec_error)?;
                    let difference =
                        rules::difference(rec.statement_balance, expected).map_err(rec_error)?;
                    let reason = rules::check_finish(difference, req.difference_reason.as_deref())
                        .map_err(|e| match e {
                            BankRecError::DifferenceNeedsReason => field_error(
                                "difference_reason",
                                "DIFFERENCE_NOT_ZERO",
                                "The statement does not agree. Give a reason to finish anyway"
                                    .to_string(),
                                json!({ "difference": difference }),
                            ),
                            other => rec_error(other),
                        })?;

                    // Every listed line keeps its draft item, so the saved report is the whole list.
                    let mut cleared = Vec::new();
                    for (line, ticked) in &lines {
                        tx.gl().rec_item_set(rec.id, line.line_id, *ticked)?;
                        if *ticked {
                            cleared.push(line);
                        }
                    }
                    let cleared_date = rec.statement_date.clone();
                    for line in &cleared {
                        tx.gl()
                            .line_mark_cleared(line.line_id, rec.id, &cleared_date)?;
                        if let Some(source_id) = line.source_id {
                            for (cheque_id, status) in
                                tx.gl().source_cheques(&line.source_type, source_id)?
                            {
                                if status == "DEPOSITED" || status == "ISSUED" {
                                    crate::cheques::clear_cheque_by_reconciliation(
                                        tx,
                                        actor.user_id,
                                        cheque_id,
                                        &cleared_date,
                                        rec.id,
                                        &at,
                                    )?;
                                }
                            }
                        }
                    }
                    let cleared_count = i64::try_from(cleared.len()).map_err(|_| overflow())?;
                    tx.gl().rec_set_finished(&RecFinish {
                        id: rec.id,
                        book_balance: book,
                        expected_balance: expected,
                        difference,
                        difference_reason: reason.as_deref(),
                        cleared_count,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    self.audit_rec(
                        ctx,
                        tx,
                        &actor,
                        "bank_reconciliation.finished",
                        rec.id,
                        format!(
                            "Finished statement {}: {cleared_count} lines cleared, difference {difference}",
                            rec.statement_date
                        ),
                    )?;
                    detail_of(tx, &load(tx, rec.id)?)
                },
            )
        })
    }

    /// F16-FR-032 discard a draft. Its lines stay uncleared, so a new draft lists them again.
    pub fn bank_rec_cancel(
        &self,
        ctx: &Ctx,
        req: BankRecIdRequest,
    ) -> AppResult<BankReconciliationDetail> {
        let actor = self.authorize(ctx, Some(GL_BANK_RECONCILE))?;
        let at = self.now_iso();
        self.write(|tx| {
            let rec = load_draft(tx, req.reconciliation_id)?;
            tx.gl().rec_set_cancelled(rec.id, &at, actor.user_id)?;
            self.audit_rec(
                ctx,
                tx,
                &actor,
                "bank_reconciliation.cancelled",
                rec.id,
                format!("Cancelled statement {}", rec.statement_date),
            )?;
            detail_of(tx, &load(tx, rec.id)?)
        })
    }

    /// F16-FR-032 the saved report of a finished reconciliation: its statement, cleared lines
    /// and the outstanding lines at finish. A draft has no saved report yet.
    pub fn bank_rec_report(
        &self,
        ctx: &Ctx,
        req: BankRecIdRequest,
    ) -> AppResult<BankReconciliationDetail> {
        self.authorize_any(ctx, BOOK_VIEW)?;
        self.read(|tx| {
            let rec = load(tx, req.reconciliation_id)?;
            if rec.status != FINISHED {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    "Only a finished reconciliation has a saved report",
                )
                .with_details(json!({ "reason": "NOT_FINISHED", "status": rec.status })));
            }
            detail_of(tx, &rec)
        })
    }
}
