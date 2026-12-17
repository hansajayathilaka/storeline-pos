//! F16 manual vouchers (F16-FR-020..022) and the general journal (F16-FR-023).
//!
//! A voucher is a header, its lines, and one balanced journal entry (source
//! `VOUCHER`), all in one transaction (CLAUDE.md rule 2). The voucher and the
//! entry carry separate numbers: `PV-`, `RV-` or `DEP-` on the voucher and `JE-`
//! on the entry. A manual journal (`JV-`) is an entry with source `JOURNAL`.
//!
//! Manual lines refuse control accounts (F16-BR-002), inactive accounts and
//! accounts without manual posting. Reversals create a new entry and mark the
//! original REVERSED (F16-BR-003); no row is changed in place.

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::ledger::{
    LineAccount, PostEntry, PostLine, auto_narration, gl_error, parse_date, period_for_date,
    post_entry, require_open, reverse_entry,
};
use crate::number_series::allocate_number;
use crate::ports::{EntryRow, NewIssuedCheque, NewVoucher, Tx, VoucherRow};
use serde_json::json;
use sl_contract::ErrorCode;
use sl_contract::dto::{Empty, JournalReversalsRunResponse, ScheduledReversal};
use sl_contract::dto::{
    GlJournalPostRequest, GlJournalReverseRequest, GlVoucher, GlVoucherGetRequest, GlVoucherLine,
    GlVoucherPostRequest, GlVoucherReverseRequest, GlVouchersListRequest, GlVouchersListResponse,
    JournalEntry, JournalLine,
};
use sl_contract::permissions::{DOCUMENTS_BACKDATE, GL_JOURNAL, GL_VIEW, GL_VOUCHER};
use sl_domain::date::{DateYmd, check_not_future};
use sl_domain::gl::{self, Amounts, PaymentMethod, PostingFlags};
use sl_domain::money::Money;

const REASON_MIN: usize = 3;
const PARTY_TYPES: &[&str] = &["CUSTOMER", "SUPPLIER", "MECHANIC"];

/// A problem with one line of a manual journal, reported with its line number.
#[derive(Debug, Clone, serde::Serialize)]
struct LineIssue {
    line_no: usize,
    message: String,
}

/// The cash or bank side of a voucher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Cash(i64),
    Bank(i64),
}

impl Side {
    fn label(self) -> &'static str {
        match self {
            Self::Cash(_) => "cash",
            Self::Bank(_) => "bank",
        }
    }
}

/// `cash` xor `bank`; `Ok(None)` when neither is given.
pub(crate) fn side_of(
    cash: Option<i64>,
    bank: Option<i64>,
    field: &str,
) -> AppResult<Option<Side>> {
    match (cash, bank) {
        (Some(_), Some(_)) => Err(AppError::invalid(
            field,
            "ONE_ACCOUNT",
            "Choose a cash account or a bank account, not both",
        )),
        (Some(id), None) => Ok(Some(Side::Cash(id))),
        (None, Some(id)) => Ok(Some(Side::Bank(id))),
        (None, None) => Ok(None),
    }
}

pub(crate) fn required_side(cash: Option<i64>, bank: Option<i64>, field: &str) -> AppResult<Side> {
    side_of(cash, bank, field)?
        .ok_or_else(|| AppError::invalid(field, "REQUIRED", "Choose a cash or bank account"))
}

fn checked_total(amounts: impl IntoIterator<Item = i64>) -> AppResult<i64> {
    amounts.into_iter().try_fold(0i64, |acc, a| {
        acc.checked_add(a)
            .ok_or_else(|| gl_error(gl::GlError::Overflow))
    })
}

fn journal_line_dto(l: &crate::ports::LineRow) -> JournalLine {
    JournalLine {
        line_no: l.line_no,
        account_id: l.account_id,
        account_code: l.account_code.clone(),
        account_name: l.account_name.clone(),
        debit: l.debit,
        credit: l.credit,
        description: l.description.clone(),
        party_type: l.party_type.clone(),
        party_id: l.party_id,
        cleared_date: l.cleared_date.clone(),
    }
}

/// Whether a party line names an existing customer, supplier or mechanic.
fn party_exists(tx: &dyn Tx, kind: &str, id: i64) -> AppResult<bool> {
    Ok(match kind {
        "CUSTOMER" => tx.customers().get(id)?.is_some(),
        "SUPPLIER" => tx.suppliers().get(id)?.is_some(),
        "MECHANIC" => tx.mechanics().get(id)?.is_some(),
        _ => false,
    })
}

/// A journal entry with its lines (`total` is Σ debit).
pub(crate) fn journal_dto(tx: &dyn Tx, e: &EntryRow) -> AppResult<JournalEntry> {
    let lines = tx.gl().entry_lines(e.id)?;
    let total: i64 = lines.iter().map(|l| l.debit).sum();
    Ok(JournalEntry {
        id: e.id,
        number: e.number.clone(),
        business_date: e.business_date.clone(),
        period_id: e.period_id,
        source_type: e.source_type.clone(),
        source_id: e.source_id,
        narration: e.narration.clone(),
        status: e.status.clone(),
        reversal_of_id: e.reversal_of_id,
        created_at: e.created_at.clone(),
        total,
        lines: lines.iter().map(journal_line_dto).collect(),
        scheduled_reversal: tx
            .gl()
            .scheduled_reversal_of(e.id)?
            .map(|s| ScheduledReversal {
                reversal_date: s.reversal_date,
                status: s.status,
                reversal_entry_id: s.reversal_entry_id,
            }),
    })
}

pub(crate) fn voucher_dto(tx: &dyn Tx, v: &VoucherRow) -> AppResult<GlVoucher> {
    let lines = tx
        .gl()
        .voucher_lines(v.id)?
        .into_iter()
        .map(|l| GlVoucherLine {
            line_no: l.line_no,
            account_id: l.account_id,
            account_code: l.account_code,
            account_name: l.account_name,
            description: l.description,
            amount: l.amount,
        })
        .collect();
    let journal_entry_number = match v.journal_entry_id {
        Some(id) => tx.gl().entry(id)?.map(|e| e.number),
        None => None,
    };
    Ok(GlVoucher {
        id: v.id,
        number: v.number.clone(),
        kind: v.kind.clone(),
        method: v.method.clone(),
        business_date: v.business_date.clone(),
        cash_account_id: v.cash_account_id,
        bank_account_id: v.bank_account_id,
        to_cash_account_id: v.to_cash_account_id,
        to_bank_account_id: v.to_bank_account_id,
        cheque_no: v.cheque_no.clone(),
        payee: v.payee.clone(),
        narration: v.narration.clone(),
        total: v.total,
        status: v.status.clone(),
        journal_entry_id: v.journal_entry_id,
        journal_entry_number,
        lines,
    })
}

/// The GL account of a cash or bank account, which must be active.
pub(crate) fn side_account(tx: &dyn Tx, side: Side) -> AppResult<i64> {
    match side {
        Side::Cash(id) => {
            let c = tx.gl().cash_account(id)?.ok_or_else(|| {
                AppError::invalid("cash_account_id", "NOT_FOUND", "Cash account not found")
            })?;
            if !c.is_active {
                return Err(AppError::conflict("The cash account is inactive"));
            }
            Ok(c.gl_account_id)
        }
        Side::Bank(id) => {
            let b = tx.gl().bank_account(id)?.ok_or_else(|| {
                AppError::invalid("bank_account_id", "NOT_FOUND", "Bank account not found")
            })?;
            if !b.is_active {
                return Err(AppError::conflict("The bank account is inactive"));
            }
            Ok(b.gl_account_id)
        }
    }
}

fn today(app: &App) -> DateYmd {
    app.clock.now().colombo_date()
}

pub(crate) fn resolve_date(app: &App, field: &str, value: Option<&str>) -> AppResult<DateYmd> {
    let today = today(app);
    let date = match value {
        Some(v) => parse_date(field, v)?,
        None => today,
    };
    check_not_future(date, today)
        .map_err(|e| AppError::invalid(field, "FUTURE_DATE", e.to_string()))?;
    Ok(date)
}

/// A business date for a document written by `actor` (data-conventions §dates):
/// defaults to today, is never in the future, and a date before today needs
/// `documents.backdate`. Used when a draft is saved and again when it is posted,
/// so a draft cannot carry a date its poster may not use.
/// The cheque a payment voucher writes, planned before anything is written.
struct ChequePlan {
    no: String,
    bank_fk: i64,
    bank_account_id: i64,
    branch: String,
}

/// Reversing a cheque voucher cancels its F11 cheque. A cheque that is already cleared,
/// deposited or cancelled cannot be reversed here (it is handled in the cheque register).
fn cancel_voucher_cheque(
    tx: &dyn Tx,
    voucher: &VoucherRow,
    date: &DateYmd,
    reason: &str,
    at: &str,
    by: i64,
) -> AppResult<()> {
    let Some((cheque_id, status)) = tx
        .cheques()
        .cheque_for_source("VOUCHER_PAYMENT", voucher.id)?
    else {
        return Ok(());
    };
    if status != "ISSUED" {
        return Err(AppError::conflict(format!(
            "The cheque of voucher {} is already {}; it cannot be reversed here",
            voucher.number,
            status.to_lowercase()
        ))
        .with_details(json!({ "reason": "CHEQUE_NOT_ISSUED" })));
    }
    let date_text = date.format();
    tx.cheques()
        .set_cheque_state(&crate::ports::ChequeStateUpdate {
            id: cheque_id,
            status: "CANCELLED",
            deposit_id: None,
            bank_account_id: None,
            cleared_date: None,
            return_reason: None,
            charges: None,
            at,
            by,
        })?;
    tx.cheques()
        .insert_cheque_event(&crate::ports::NewChequeEvent {
            cheque_id,
            event: "CANCELLED",
            business_date: &date_text,
            at,
            by,
            deposit_id: None,
            journal_entry_id: None,
            ar_entry_id: None,
            return_reason: None,
            charges: 0,
            recovered: None,
            reason: Some(reason),
        })?;
    Ok(())
}

pub(crate) fn document_date(
    app: &App,
    actor: &Actor,
    field: &str,
    value: Option<&str>,
) -> AppResult<DateYmd> {
    let date = match value {
        Some(v) => parse_date(field, v)?,
        None => today(app),
    };
    check_document_date(app, actor, field, date)
}

/// The checks of [`document_date`] for a date already parsed (a stored draft date
/// at posting time).
pub(crate) fn check_document_date(
    app: &App,
    actor: &Actor,
    field: &str,
    date: DateYmd,
) -> AppResult<DateYmd> {
    let today = today(app);
    check_not_future(date, today)
        .map_err(|e| AppError::invalid(field, "FUTURE_DATE", e.to_string()))?;
    if date < today && !actor.allows(DOCUMENTS_BACKDATE) {
        return Err(AppError::new(
            ErrorCode::Forbidden,
            "Back-dating needs the documents.backdate permission",
        )
        .with_details(json!({ "reason": "BACKDATE", "field": field })));
    }
    Ok(date)
}

impl App {
    /// Post a payment voucher (PV), a receipt voucher (RV) or a transfer
    /// (DEP) in one transaction (F16-FR-020..022).
    pub fn gl_voucher_post(&self, ctx: &Ctx, req: GlVoucherPostRequest) -> AppResult<GlVoucher> {
        let actor = self.authorize(ctx, Some(GL_VOUCHER))?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "gl_voucher_post",
                actor.user_id,
                &at,
                || self.voucher_post_in(ctx, tx, &actor, &req, date, &at),
            )
        })
    }

    pub(crate) fn voucher_post_in(
        &self,
        ctx: &Ctx,
        tx: &dyn Tx,
        actor: &Actor,
        req: &GlVoucherPostRequest,
        date: DateYmd,
        at: &str,
    ) -> AppResult<GlVoucher> {
        let kind = req.kind.trim().to_uppercase();
        // Refuse a closed period before anything is written (F16-AC-002).
        let period = period_for_date(tx, date, at, actor.user_id)?;
        require_open(&period)?;
        let narration_in = req
            .narration
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty());

        let voucher = match kind.as_str() {
            "PAYMENT" | "RECEIPT" => {
                self.money_voucher(tx, actor, req, &kind, date, at, narration_in)?
            }
            "TRANSFER" => self.transfer_voucher(tx, actor, req, date, at, narration_in)?,
            _ => {
                return Err(AppError::invalid(
                    "kind",
                    "INVALID_KIND",
                    "Kind must be PAYMENT, RECEIPT or TRANSFER",
                ));
            }
        };
        let mut rec = self.audit_record(ctx, actor.user_id, "gl_voucher.posted", "gl_voucher");
        rec.entity_id = Some(voucher.id);
        rec.entity_code = Some(voucher.number.clone());
        rec.summary = Some(format!(
            "{} {} {}",
            voucher.kind, voucher.number, voucher.total
        ));
        tx.audit().insert(&rec)?;
        let saved = tx
            .gl()
            .voucher(voucher.id)?
            .ok_or_else(|| AppError::internal("new voucher vanished"))?;
        voucher_dto(tx, &saved)
    }

    /// A payment (PV) or receipt (RV) against a cash or bank account.
    #[allow(clippy::too_many_arguments)]
    fn money_voucher(
        &self,
        tx: &dyn Tx,
        actor: &Actor,
        req: &GlVoucherPostRequest,
        kind: &str,
        date: DateYmd,
        at: &str,
        narration_in: Option<&str>,
    ) -> AppResult<VoucherRow> {
        let is_payment = kind == "PAYMENT";
        let method_text = req.method.as_deref().ok_or_else(|| {
            AppError::invalid("method", "REQUIRED", "Choose cash, cheque or bank transfer")
        })?;
        let method = PaymentMethod::parse(method_text.trim()).ok_or_else(|| {
            AppError::invalid(
                "method",
                "INVALID_METHOD",
                "Method must be CASH, CHEQUE or BANK_TRANSFER",
            )
        })?;
        let side = required_side(req.cash_account_id, req.bank_account_id, "cash_account_id")?;
        match (method, side) {
            (PaymentMethod::Cash, Side::Cash(_)) => {}
            (PaymentMethod::Cheque | PaymentMethod::BankTransfer, Side::Bank(_)) => {}
            (PaymentMethod::Cash, Side::Bank(_)) => {
                return Err(AppError::invalid(
                    "method",
                    "METHOD_MISMATCH",
                    "A cash method needs a cash account",
                ));
            }
            _ => {
                return Err(AppError::invalid(
                    "method",
                    "METHOD_MISMATCH",
                    "Cheque and bank transfer need a bank account",
                ));
            }
        }
        if method == PaymentMethod::Cheque && !is_payment {
            return Err(AppError::invalid(
                "method",
                "CHEQUE_NOT_RECEIVED",
                "Cheques received are recorded in F11, not on a receipt voucher",
            ));
        }
        let payee = req
            .payee
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if is_payment && payee.is_none() {
            return Err(AppError::invalid("payee", "REQUIRED", "Give the payee"));
        }
        if payee.is_some_and(|p| p.chars().count() > 80) {
            return Err(AppError::invalid(
                "payee",
                "TOO_LONG",
                "The payee is at most 80 characters",
            ));
        }
        if req.lines.is_empty() {
            return Err(AppError::invalid(
                "lines",
                "REQUIRED",
                "Add at least one line",
            ));
        }

        let side_gl = side_account(tx, side)?;
        let mut lines = Vec::with_capacity(req.lines.len());
        for (i, line) in req.lines.iter().enumerate() {
            if line.amount <= 0 {
                return Err(AppError::invalid(
                    "lines",
                    "AMOUNT",
                    format!("Line {} needs an amount above zero", i + 1),
                ));
            }
            let account = tx
                .gl()
                .account(line.account_id)?
                .ok_or_else(|| AppError::invalid("lines", "NOT_FOUND", "Account not found"))?;
            gl::manual_line_allowed(PostingFlags {
                is_control: account.is_control,
                allow_manual: account.allow_manual,
                is_active: account.is_active,
            })
            .map_err(gl_error)?;
            if account.id == side_gl {
                return Err(AppError::invalid(
                    "lines",
                    "SAME_ACCOUNT",
                    "A line cannot use the cash or bank account it pays from",
                ));
            }
            lines.push((account.id, line.amount, line.description.clone()));
        }
        let total = checked_total(lines.iter().map(|(_, a, _)| *a))?;

        // A cheque payment takes the bank's next cheque number and writes an F11 issued cheque
        // (source VOUCHER_PAYMENT) in this transaction (F16-FR-020). Every refusal comes before
        // the bank's next number moves.
        let cheque_plan = if method == PaymentMethod::Cheque {
            let Side::Bank(bank_row_id) = side else {
                return Err(AppError::internal("cheque without a bank account"));
            };
            let bank = tx
                .gl()
                .bank_account(bank_row_id)?
                .ok_or_else(|| AppError::internal("bank account vanished"))?;
            let next = bank.next_cheque_no.ok_or_else(|| {
                AppError::invalid(
                    "cheque_no",
                    "NO_CHEQUE_NUMBER",
                    "Set the next cheque number on this bank account first",
                )
            })?;
            let bank_fk = bank.bank_id.ok_or_else(|| {
                AppError::invalid("bank_account_id", "NO_BANK", "The bank account has no bank")
            })?;
            let branch = bank
                .branch
                .as_deref()
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(str::to_string)
                .ok_or_else(|| {
                    AppError::invalid(
                        "bank_account_id",
                        "NO_BRANCH",
                        "Set the branch of this bank account first (the cheque needs it)",
                    )
                })?;
            tx.gl().update_bank_account(
                bank.id,
                &crate::ports::BankAccountFields {
                    name: &bank.name,
                    bank_id: bank.bank_id,
                    branch: bank.branch.as_deref(),
                    account_no: &bank.account_no,
                    next_cheque_no: Some(next + 1),
                    is_active: bank.is_active,
                },
                at,
                actor.user_id,
            )?;
            Some(ChequePlan {
                no: next.to_string(),
                bank_fk,
                bank_account_id: bank.id,
                branch,
            })
        } else {
            None
        };
        let cheque_no = cheque_plan.as_ref().map(|p| p.no.clone());

        let series = if is_payment { "PV" } else { "RV" };
        let number = allocate_number(tx, series, date.to_time().year())?;
        let label = if is_payment { "Payment" } else { "Receipt" };
        let narration = narration_in
            .map(str::to_string)
            .unwrap_or_else(|| auto_narration(label, &number, payee));
        let (cash_id, bank_id) = match side {
            Side::Cash(id) => (Some(id), None),
            Side::Bank(id) => (None, Some(id)),
        };
        let voucher_id = tx.gl().insert_voucher(&NewVoucher {
            number: &number,
            kind,
            method: Some(method.as_str()),
            business_date: &date.format(),
            cash_account_id: cash_id,
            bank_account_id: bank_id,
            to_cash_account_id: None,
            to_bank_account_id: None,
            cheque_no: cheque_no.as_deref(),
            payee,
            narration: &narration,
            total,
            created_by: actor.user_id,
            created_at: at,
        })?;

        // Payment: Dr each line account, Cr the cash or bank account.
        // Receipt: Dr the cash or bank account, Cr each line account.
        let mut post_lines = Vec::with_capacity(lines.len() + 1);
        for (i, (account_id, amount, description)) in lines.iter().enumerate() {
            tx.gl().insert_voucher_line(
                voucher_id,
                i64::try_from(i + 1).map_err(|_| AppError::internal("too many lines"))?,
                *account_id,
                description.as_deref(),
                *amount,
            )?;
            let mut line = if is_payment {
                PostLine::debit(LineAccount::Id(*account_id), Money(*amount))
            } else {
                PostLine::credit(LineAccount::Id(*account_id), Money(*amount))
            };
            if let Some(d) = description {
                line = line.described(d.clone());
            }
            post_lines.push(line);
        }
        let side_line = if is_payment {
            PostLine::credit(LineAccount::Id(side_gl), Money(total))
        } else {
            PostLine::debit(LineAccount::Id(side_gl), Money(total))
        };
        post_lines.push(match payee {
            Some(p) => side_line.described(p),
            None => side_line,
        });

        let posted = post_entry(
            tx,
            &PostEntry {
                number_series: "JE",
                business_date: date,
                narration,
                source_type: "VOUCHER".to_string(),
                source_id: Some(voucher_id),
                reversal_of_id: None,
                lines: post_lines,
                user_id: actor.user_id,
                at: at.to_string(),
            },
        )?;
        tx.gl().link_voucher_entry(voucher_id, posted.entry_id)?;
        if let Some(plan) = cheque_plan {
            tx.cheques().insert_issued_cheque(&NewIssuedCheque {
                supplier_id: None,
                source_type: "VOUCHER_PAYMENT",
                payee: payee.unwrap_or_default(),
                bank_id: plan.bank_fk,
                bank_account_id: plan.bank_account_id,
                branch: &plan.branch,
                cheque_no: &plan.no,
                cheque_date: &date.format(),
                amount: total,
                source_id: Some(voucher_id),
                at,
                by: actor.user_id,
            })?;
        }
        tx.gl()
            .voucher(voucher_id)?
            .ok_or_else(|| AppError::internal("voucher vanished"))
    }

    /// A transfer between a cash account and a bank account, or between two
    /// bank accounts (`DEP-`).
    fn transfer_voucher(
        &self,
        tx: &dyn Tx,
        actor: &Actor,
        req: &GlVoucherPostRequest,
        date: DateYmd,
        at: &str,
        narration_in: Option<&str>,
    ) -> AppResult<VoucherRow> {
        if req.method.is_some() {
            return Err(AppError::invalid(
                "method",
                "NOT_APPLICABLE",
                "A transfer takes no payment method",
            ));
        }
        if !req.lines.is_empty() {
            return Err(AppError::invalid(
                "lines",
                "NOT_APPLICABLE",
                "A transfer takes an amount, not lines",
            ));
        }
        let amount = req
            .amount
            .filter(|a| *a > 0)
            .ok_or_else(|| AppError::invalid("amount", "AMOUNT", "Give an amount above zero"))?;
        let from = required_side(req.cash_account_id, req.bank_account_id, "cash_account_id")?;
        let to = required_side(
            req.to_cash_account_id,
            req.to_bank_account_id,
            "to_cash_account_id",
        )?;
        if from == to {
            return Err(AppError::invalid(
                "to_cash_account_id",
                "SAME_ACCOUNT",
                "A transfer needs two different accounts",
            ));
        }
        let from_gl = side_account(tx, from)?;
        let to_gl = side_account(tx, to)?;

        let number = allocate_number(tx, "DEP", date.to_time().year())?;
        let narration = narration_in.map(str::to_string).unwrap_or_else(|| {
            auto_narration(
                &format!("Transfer {} to {}", from.label(), to.label()),
                &number,
                None,
            )
        });
        let (cash_id, bank_id) = match from {
            Side::Cash(id) => (Some(id), None),
            Side::Bank(id) => (None, Some(id)),
        };
        let (to_cash, to_bank) = match to {
            Side::Cash(id) => (Some(id), None),
            Side::Bank(id) => (None, Some(id)),
        };
        let voucher_id = tx.gl().insert_voucher(&NewVoucher {
            number: &number,
            kind: "TRANSFER",
            method: None,
            business_date: &date.format(),
            cash_account_id: cash_id,
            bank_account_id: bank_id,
            to_cash_account_id: to_cash,
            to_bank_account_id: to_bank,
            cheque_no: None,
            payee: None,
            narration: &narration,
            total: amount,
            created_by: actor.user_id,
            created_at: at,
        })?;
        tx.gl()
            .insert_voucher_line(voucher_id, 1, to_gl, Some(&narration), amount)?;
        let posted = post_entry(
            tx,
            &PostEntry {
                number_series: "JE",
                business_date: date,
                narration,
                source_type: "VOUCHER".to_string(),
                source_id: Some(voucher_id),
                reversal_of_id: None,
                lines: vec![
                    PostLine::debit(LineAccount::Id(to_gl), Money(amount)),
                    PostLine::credit(LineAccount::Id(from_gl), Money(amount)),
                ],
                user_id: actor.user_id,
                at: at.to_string(),
            },
        )?;
        tx.gl().link_voucher_entry(voucher_id, posted.entry_id)?;
        tx.gl()
            .voucher(voucher_id)?
            .ok_or_else(|| AppError::internal("voucher vanished"))
    }

    /// One voucher with its lines (`gl_voucher_get`, F16-FR-020..022).
    pub fn gl_voucher_get(&self, ctx: &Ctx, req: GlVoucherGetRequest) -> AppResult<GlVoucher> {
        self.authorize(ctx, Some(GL_VIEW))?;
        self.read(|tx| {
            let voucher = tx
                .gl()
                .voucher(req.voucher_id)?
                .ok_or_else(|| AppError::not_found("Voucher not found"))?;
            voucher_dto(tx, &voucher)
        })
    }

    /// Vouchers, newest first, optionally of one kind and within a date range
    /// (`gl_vouchers_list`, F16-FR-020..022).
    pub fn gl_vouchers_list(
        &self,
        ctx: &Ctx,
        req: GlVouchersListRequest,
    ) -> AppResult<GlVouchersListResponse> {
        self.authorize(ctx, Some(GL_VIEW))?;
        let kind = match req.kind.as_deref().map(|k| k.trim().to_uppercase()) {
            None => None,
            Some(k) if k.is_empty() => None,
            Some(k) if matches!(k.as_str(), "PAYMENT" | "RECEIPT" | "TRANSFER") => Some(k),
            Some(_) => {
                return Err(AppError::invalid(
                    "kind",
                    "INVALID_KIND",
                    "Kind must be PAYMENT, RECEIPT or TRANSFER",
                ));
            }
        };
        let from = req
            .from_date
            .as_deref()
            .map(|d| parse_date("from_date", d))
            .transpose()?;
        let to = req
            .to_date
            .as_deref()
            .map(|d| parse_date("to_date", d))
            .transpose()?;
        let limit = req.limit.unwrap_or(50).clamp(1, 200);
        let offset = req.offset.unwrap_or(0).max(0);
        self.read(|tx| {
            let (rows, total_count) = tx.gl().vouchers_between(
                kind.as_deref(),
                from.map(|f| f.format()).as_deref(),
                to.map(|t| t.format()).as_deref(),
                limit,
                offset,
            )?;
            let mut vouchers = Vec::with_capacity(rows.len());
            for v in &rows {
                vouchers.push(voucher_dto(tx, v)?);
            }
            Ok(GlVouchersListResponse {
                vouchers,
                total_count,
            })
        })
    }

    /// Reverse a posted voucher: the entry is reversed and the voucher is marked
    /// REVERSED (F16-BR-003).
    pub fn gl_voucher_reverse(
        &self,
        ctx: &Ctx,
        req: GlVoucherReverseRequest,
    ) -> AppResult<GlVoucher> {
        let actor = self.authorize(ctx, Some(GL_VOUCHER))?;
        let reason = require_text("reason", &req.reason, "Reason")?;
        if reason.chars().count() < REASON_MIN {
            return Err(AppError::invalid(
                "reason",
                "REQUIRED",
                "Give a reason of at least 3 characters",
            ));
        }
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        self.write(|tx| {
            let voucher = tx
                .gl()
                .voucher(req.id)?
                .ok_or_else(|| AppError::not_found("Voucher not found"))?;
            if voucher.status != "POSTED" {
                return Err(AppError::conflict(format!(
                    "Voucher {} is already reversed",
                    voucher.number
                )));
            }
            let entry_id = voucher
                .journal_entry_id
                .ok_or_else(|| AppError::internal("posted voucher has no entry"))?;
            let entry = tx
                .gl()
                .entry(entry_id)?
                .ok_or_else(|| AppError::internal("voucher entry vanished"))?;
            let period = period_for_date(tx, date, &at, actor.user_id)?;
            require_open(&period)?;
            if voucher.method.as_deref() == Some("CHEQUE") {
                cancel_voucher_cheque(tx, &voucher, &date, &reason, &at, actor.user_id)?;
            }
            reverse_entry(tx, &entry, date, &reason, actor.user_id, &at)?;
            tx.gl().mark_voucher_reversed(voucher.id)?;
            let mut rec =
                self.audit_record(ctx, actor.user_id, "gl_voucher.reversed", "gl_voucher");
            rec.entity_id = Some(voucher.id);
            rec.entity_code = Some(voucher.number.clone());
            rec.summary = Some(reason.clone());
            tx.audit().insert(&rec)?;
            let saved = tx
                .gl()
                .voucher(voucher.id)?
                .ok_or_else(|| AppError::internal("voucher vanished"))?;
            voucher_dto(tx, &saved)
        })
    }

    /// Post a manual journal entry (`JV-`, F16-FR-023).
    pub fn gl_journal_post(&self, ctx: &Ctx, req: GlJournalPostRequest) -> AppResult<JournalEntry> {
        let actor = self.authorize(ctx, Some(GL_JOURNAL))?;
        let date = document_date(self, &actor, "business_date", Some(&req.business_date))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "gl_journal_post",
                actor.user_id,
                &at,
                || {
                    let narration = require_text("narration", &req.narration, "Narration")?;
                    let reversal = match req.reversal_date.as_deref() {
                        Some(text) => {
                            let on = parse_date("reversal_date", text)?;
                            if on.format() <= date.format() {
                                return Err(AppError::invalid(
                                    "reversal_date",
                                    "REVERSAL_DATE_NOT_AFTER",
                                    "The automatic reversal must be dated after the journal",
                                ));
                            }
                            Some(on)
                        }
                        None => None,
                    };
                    if req.lines.len() < 2 {
                        return Err(gl_error(gl::GlError::TooFewLines));
                    }
                    let mut lines = Vec::with_capacity(req.lines.len());
                    let mut field_errors: Vec<LineIssue> = Vec::new();
                    for (i, line) in req.lines.iter().enumerate() {
                        let account = tx.gl().account(line.account_id)?.ok_or_else(|| {
                            AppError::invalid("lines", "NOT_FOUND", "Account not found")
                        })?;
                        if let Err(e) = gl::manual_line_allowed(PostingFlags {
                            is_control: account.is_control,
                            allow_manual: account.allow_manual,
                            is_active: account.is_active,
                        }) {
                            field_errors.push(LineIssue {
                                line_no: i + 1,
                                message: e.to_string(),
                            });
                        }
                        let amounts = Amounts {
                            debit: Money(line.debit),
                            credit: Money(line.credit),
                        };
                        if gl::validate_line(amounts).is_err() {
                            field_errors.push(LineIssue {
                                line_no: i + 1,
                                message: gl::GlError::InvalidLine.to_string(),
                            });
                        }
                        let party = match (&line.party_type, line.party_id) {
                            (None, None) => None,
                            (Some(kind), Some(id)) if PARTY_TYPES.contains(&kind.as_str()) => {
                                if !party_exists(tx, kind, id)? {
                                    field_errors.push(LineIssue {
                                        line_no: i + 1,
                                        message: "The party was not found".to_string(),
                                    });
                                }
                                Some((kind.clone(), id))
                            }
                            _ => {
                                field_errors.push(LineIssue {
                                    line_no: i + 1,
                                    message: "A party needs a type (customer, supplier or mechanic) and an id".to_string(),
                                });
                                None
                            }
                        };
                        let mut post = PostLine {
                            account: LineAccount::Id(line.account_id),
                            debit: Money(line.debit),
                            credit: Money(line.credit),
                            description: line.description.clone(),
                            party,
                        };
                        if post.description.as_deref().is_some_and(|d| d.trim().is_empty()) {
                            post.description = None;
                        }
                        lines.push(post);
                    }
                    if !field_errors.is_empty() {
                        return Err(AppError::invalid(
                            "lines",
                            "LINE_INVALID",
                            field_errors
                                .first()
                                .map(|e| format!("Line {}: {}", e.line_no, e.message))
                                .unwrap_or_default(),
                        )
                        .with_details(json!({ "lines": field_errors })));
                    }
                    let posted = post_entry(
                        tx,
                        &PostEntry {
                            number_series: "JV",
                            business_date: date,
                            narration: narration.clone(),
                            source_type: "JOURNAL".to_string(),
                            source_id: None,
                            reversal_of_id: None,
                            lines,
                            user_id: actor.user_id,
                            at: at.clone(),
                        },
                    )?;
                    let mut rec = self.audit_record(ctx, actor.user_id, "gl_journal.posted", "journal_entry");
                    rec.entity_id = Some(posted.entry_id);
                    rec.entity_code = Some(posted.number.clone());
                    rec.summary = Some(narration.clone());
                    rec.diff_json = {
                        let mut d = Diff::default();
                        d.set("total", &posted.total.cents());
                        d.to_json()
                    };
                    tx.audit().insert(&rec)?;
                    if let Some(on) = reversal {
                        tx.gl().insert_scheduled_reversal(
                            posted.entry_id,
                            &on.format(),
                            &at,
                            actor.user_id,
                        )?;
                        let mut sched = self.audit_record(
                            ctx,
                            actor.user_id,
                            "gl_journal.reversal_scheduled",
                            "journal_entry",
                        );
                        sched.entity_id = Some(posted.entry_id);
                        sched.entity_code = Some(posted.number.clone());
                        sched.summary = Some(format!("Automatic reversal on {}", on.format()));
                        tx.audit().insert(&sched)?;
                    }
                    let entry = tx
                        .gl()
                        .entry(posted.entry_id)?
                        .ok_or_else(|| AppError::internal("new entry vanished"))?;
                    journal_dto(tx, &entry)
                },
            )
        })
    }

    /// Reverse a manual journal entry (`JE-` or `JV-` reversal). System entries
    /// are reversed by the document that posted them.
    pub fn gl_journal_reverse(
        &self,
        ctx: &Ctx,
        req: GlJournalReverseRequest,
    ) -> AppResult<JournalEntry> {
        let actor = self.authorize(ctx, Some(GL_JOURNAL))?;
        let reason = require_text("reason", &req.reason, "Reason")?;
        if reason.chars().count() < REASON_MIN {
            return Err(AppError::invalid(
                "reason",
                "REQUIRED",
                "Give a reason of at least 3 characters",
            ));
        }
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        self.write(|tx| {
            let entry = tx
                .gl()
                .entry(req.entry_id)?
                .ok_or_else(|| AppError::not_found("Journal entry not found"))?;
            if entry.source_type != "JOURNAL" {
                return Err(AppError::conflict(format!(
                    "Entry {} was posted by a document or voucher; reverse it there",
                    entry.number
                ))
                .with_details(json!({ "reason": "SYSTEM_ENTRY" })));
            }
            let period = period_for_date(tx, date, &at, actor.user_id)?;
            require_open(&period)?;
            let posted = reverse_entry(tx, &entry, date, &reason, actor.user_id, &at)?;
            if let Some(sched) = tx.gl().scheduled_reversal_of(entry.id)?
                && sched.status == "PENDING"
            {
                tx.gl()
                    .settle_scheduled_reversal(sched.id, "CANCELLED", None, &at)?;
            }
            let mut rec =
                self.audit_record(ctx, actor.user_id, "gl_journal.reversed", "journal_entry");
            rec.entity_id = Some(entry.id);
            rec.entity_code = Some(entry.number.clone());
            rec.summary = Some(format!("Reversed by {}: {reason}", posted.number));
            tx.audit().insert(&rec)?;
            let reversal = tx
                .gl()
                .entry(posted.entry_id)?
                .ok_or_else(|| AppError::internal("reversal vanished"))?;
            journal_dto(tx, &reversal)
        })
    }
}

impl App {
    /// `gl_journal_reversals_run` (F16-FR-023): settles every automatic reversal due on or
    /// before today. Idempotent: a settled reversal is never reversed again.
    pub fn gl_journal_reversals_run(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<JournalReversalsRunResponse> {
        let actor = self.authorize(ctx, Some(GL_JOURNAL))?;
        let at = self.now_iso();
        let as_of = today(self);
        self.write(|tx| self.settle_due_reversals(ctx, actor.user_id, tx, as_of, &at))
    }

    /// Settles the automatic reversals due on or before `as_of` (F16-FR-023), inside the
    /// caller's transaction. Each due entry is reversed on its own date through the same
    /// path as a manual reversal, with the scheduler as the reversing user. An entry that
    /// was already reversed by hand is cancelled instead. A date in a closed period stays
    /// PENDING and is counted as blocked, so a later run (after the period is re-opened)
    /// still reverses it. Called by `gl_journal_reversals_run` and before period close.
    pub(crate) fn settle_due_reversals(
        &self,
        ctx: &Ctx,
        actor_id: i64,
        tx: &dyn Tx,
        as_of: DateYmd,
        at: &str,
    ) -> AppResult<JournalReversalsRunResponse> {
        let mut run = JournalReversalsRunResponse::default();
        for row in tx.gl().due_scheduled_reversals(&as_of.format())? {
            let entry = tx
                .gl()
                .entry(row.entry_id)?
                .ok_or_else(|| AppError::internal("scheduled journal entry vanished"))?;
            if entry.status != "POSTED" {
                tx.gl()
                    .settle_scheduled_reversal(row.id, "CANCELLED", None, at)?;
                run.cancelled += 1;
                continue;
            }
            let on = parse_date("reversal_date", &row.reversal_date)?;
            let period = period_for_date(tx, on, at, row.scheduled_by)?;
            if require_open(&period).is_err() {
                run.blocked += 1;
                continue;
            }
            let reason = format!("Automatic reversal of {}", entry.number);
            let posted = reverse_entry(tx, &entry, on, &reason, row.scheduled_by, at)?;
            tx.gl()
                .settle_scheduled_reversal(row.id, "DONE", Some(posted.entry_id), at)?;
            let mut rec =
                self.audit_record(ctx, actor_id, "gl_journal.auto_reversed", "journal_entry");
            rec.entity_id = Some(entry.id);
            rec.entity_code = Some(entry.number.clone());
            rec.summary = Some(format!("Reversed by {} on {}", posted.number, on.format()));
            tx.audit().insert(&rec)?;
            run.reversed += 1;
        }
        Ok(run)
    }
}

impl App {
    /// F19 `gl_voucher_print`: a posted cash or bank voucher, printed from its GL rows.
    pub fn gl_voucher_print(
        &self,
        ctx: &Ctx,
        req: sl_contract::dto::GlVoucherIdRequest,
    ) -> AppResult<sl_contract::dto::DocumentTextResponse> {
        self.document_text_print(ctx, sl_contract::dto::DocType::GlVoucher, req.voucher_id)
    }

    /// F19 `gl_journal_print`: a journal entry with its debit and credit lines.
    pub fn gl_journal_print(
        &self,
        ctx: &Ctx,
        req: sl_contract::dto::GlJournalIdRequest,
    ) -> AppResult<sl_contract::dto::DocumentTextResponse> {
        self.document_text_print(ctx, sl_contract::dto::DocType::GlJournal, req.entry_id)
    }
}
