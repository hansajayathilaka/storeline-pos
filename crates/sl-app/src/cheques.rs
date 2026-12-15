//! F11 cheque lifecycle at service level: the cheque register and history, the PDC
//! register, bank deposits (draft, post, print), clearing, returns with or without
//! recovery from the customer, redeposit, close and cancellation of issued cheques
//! (F11-FR-001..009, F11-BR-001..003).
//!
//! Every change is one transaction (rule 2): the status, the history row, the journal, the
//! customer's debit or credit item and the audit row commit together or not at all.
//! Posted deposits and returns are never edited; a correction is a new step.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::document_date;
use crate::inventory::{self, Source};
use crate::ledger::{LineAccount, PostLine, auto_narration, parse_date};
use crate::number_series::allocate_number;
use crate::ports::{
    BankDepositPosting, BankDepositRow, ChequeEventRow, ChequeRecord, ChequeSearch,
    ChequeStateUpdate, NewArAllocation, NewArEntry, NewBankDeposit, NewChequeEvent, NewPrintLog,
    Tx,
};
use sl_contract::ErrorCode;
use sl_contract::common::Warning;
use sl_contract::dto::{
    BankDepositCreateRequest, BankDepositDetail, BankDepositIdRequest, BankDepositPostRequest,
    BankDepositRow as BankDepositDto, ChequeClearRequest, ChequeCloseRequest, ChequeDetail,
    ChequeEventDto, ChequeIdRequest, ChequeIssuedCancelRequest, ChequeRedepositRequest,
    ChequeRedepositResponse, ChequeReturnReason, ChequeReturnRequest, ChequeReturnResponse,
    ChequeRow, ChequesSearchRequest, ChequesSearchResponse, DocumentTextResponse,
    PdcRegisterFilter, PdcRegisterRequest, PdcRegisterResponse,
};
use sl_contract::permissions::{
    CHEQUES_DEPOSIT_EARLY, CHEQUES_MANAGE, PAYABLES_PAYMENT, RECEIVABLES_RECEIPT,
};
use sl_domain::cheques::{self as rules, ChequeStatus, ChequeStep, PdcFilter};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use std::collections::BTreeMap;

/// Audit entity type of a cheque, and of a bank deposit.
pub(crate) const CHEQUE_ENTITY: &str = "cheque";
const DEPOSIT_ENTITY: &str = "bank_deposit";
/// The approval action for a deposit of a cheque dated after the deposit day (F11-BR-001).
const EARLY_ACTION: &str = CHEQUES_DEPOSIT_EARLY;
/// Cheque reads: the cheque register is for the cashier, the accountant and the payer.
const CHEQUE_VIEW: &[&str] = &[CHEQUES_MANAGE, RECEIVABLES_RECEIPT, PAYABLES_PAYMENT];

fn invalid(field: &str, code: &str, message: impl Into<String>) -> AppError {
    AppError::invalid(field, code, message)
}

fn not_found_cheque() -> AppError {
    AppError::not_found("Cheque not found")
}

/// Text of a return reason, as stored (`cheques.return_reason`).
pub(crate) fn return_reason_text(r: ChequeReturnReason) -> &'static str {
    match r {
        ChequeReturnReason::InsufficientFunds => "INSUFFICIENT_FUNDS",
        ChequeReturnReason::Signature => "SIGNATURE",
        ChequeReturnReason::Stale => "STALE",
        ChequeReturnReason::Stopped => "STOPPED",
        ChequeReturnReason::Other => "OTHER",
    }
}

fn status_of(rec: &ChequeRecord) -> AppResult<ChequeStatus> {
    ChequeStatus::parse(&rec.status)
        .ok_or_else(|| AppError::internal(format!("unknown cheque status {}", rec.status)))
}

fn stored_date(value: &str) -> AppResult<DateYmd> {
    parse_date("date", value)
}

fn map_rule(e: sl_domain::cheques::ChequeError) -> AppError {
    AppError::conflict(e.to_string())
}

/// The cheque as the register shows it (days to due for held cheques).
fn row_of(rec: &ChequeRecord, today: DateYmd) -> AppResult<ChequeRow> {
    let days = stored_date(&rec.cheque_date)
        .map(|d| rules::days_until_due(d, today))
        .unwrap_or(0);
    Ok(ChequeRow {
        id: rec.id,
        direction: rec.direction.clone(),
        status: rec.status.clone(),
        customer_id: rec.customer_id,
        customer_name: rec.customer_name.clone(),
        supplier_id: rec.supplier_id,
        supplier_name: rec.supplier_name.clone(),
        payee: rec.payee.clone(),
        bank_id: rec.bank_id,
        bank_name: rec.bank_name.clone(),
        branch: rec.branch.clone(),
        cheque_no: rec.cheque_no.clone(),
        cheque_date: rec.cheque_date.clone(),
        amount: rec.amount,
        source_type: rec.source_type.clone(),
        source_id: rec.source_id,
        bank_account_id: rec.bank_account_id,
        deposit_id: rec.deposit_id,
        cleared_date: rec.cleared_date.clone(),
        return_reason: rec.return_reason.clone(),
        charges: rec.charges,
        notes: rec.notes.clone(),
        days_until_due: days,
        row_version: rec.row_version,
    })
}

fn event_dto(e: &ChequeEventRow) -> ChequeEventDto {
    ChequeEventDto {
        id: e.id,
        event: e.event.clone(),
        business_date: e.business_date.clone(),
        at: e.at.clone(),
        user_id: e.user_id,
        deposit_id: e.deposit_id,
        journal_entry_id: e.journal_entry_id,
        ar_entry_id: e.ar_entry_id,
        return_reason: e.return_reason.clone(),
        charges: e.charges,
        recovered: e.recovered,
        reason: e.reason.clone(),
    }
}

/// A cheque with its history and the other cheque it duplicates (F11-FR-002).
pub(crate) fn cheque_detail(tx: &dyn Tx, id: i64, today: DateYmd) -> AppResult<ChequeDetail> {
    let rec = tx
        .cheques()
        .cheque_record(id)?
        .ok_or_else(not_found_cheque)?;
    let events = tx.cheques().cheque_events(id)?;
    let duplicate_of =
        tx.cheques()
            .duplicate_cheque(rec.bank_id, &rec.cheque_no, rec.amount, rec.id)?;
    Ok(ChequeDetail {
        cheque: row_of(&rec, today)?,
        events: events.iter().map(event_dto).collect(),
        duplicate_of,
    })
}

fn load(tx: &dyn Tx, id: i64) -> AppResult<ChequeRecord> {
    tx.cheques().cheque_record(id)?.ok_or_else(not_found_cheque)
}

fn held_or_refuse(rec: &ChequeRecord) -> AppResult<ChequeStatus> {
    let s = status_of(rec)?;
    if s.is_held() {
        Ok(s)
    } else {
        Err(AppError::conflict(format!(
            "Cheque {} is {}, not held",
            rec.cheque_no,
            s.as_str()
        ))
        .with_details(serde_json::json!({ "reason": "NOT_HELD" })))
    }
}

fn warning(code: &str, key: &str, message: String, details: serde_json::Value) -> Warning {
    let mut map = BTreeMap::new();
    if let serde_json::Value::Object(obj) = details {
        for (k, v) in obj {
            map.insert(k, v);
        }
    }
    Warning {
        code: code.to_string(),
        key: key.to_string(),
        message,
        details: map,
    }
}

/// The deposit with its cheques. A draft lists the cheques dated after its day as early.
fn deposit_detail(
    tx: &dyn Tx,
    d: &BankDepositRow,
    today: DateYmd,
    warnings: Vec<Warning>,
) -> AppResult<BankDepositDetail> {
    let ids = tx.cheques().deposit_cheque_ids(d.id)?;
    let deposit_day = stored_date(&d.business_date)?;
    let mut cheques = Vec::new();
    let mut early = Vec::new();
    for id in ids {
        let rec = load(tx, id)?;
        if d.status == "DRAFT" && stored_date(&rec.cheque_date)?.is_after(deposit_day) {
            early.push(rec.id);
        }
        cheques.push(row_of(&rec, today)?);
    }
    let journal_number = match d.journal_entry_id {
        Some(j) => tx.gl().entry(j)?.map(|e| e.number),
        None => None,
    };
    Ok(BankDepositDetail {
        deposit: BankDepositDto {
            id: d.id,
            number: d.number.clone(),
            status: d.status.clone(),
            business_date: d.business_date.clone(),
            bank_account_id: d.bank_account_id,
            bank_account_name: d.bank_account_name.clone(),
            cash_account_id: d.cash_account_id,
            cheque_total: d.cheque_total,
            cash_total: d.cash_total,
            total: d.cheque_total + d.cash_total,
            notes: d.notes.clone(),
            printed_count: d.printed_count,
            posted_at: d.posted_at.clone(),
            journal_number,
        },
        cheques,
        early_cheque_ids: early,
        warnings,
    })
}

fn deposit_row(tx: &dyn Tx, id: i64) -> AppResult<BankDepositRow> {
    tx.cheques()
        .deposit(id)?
        .ok_or_else(|| AppError::not_found("Deposit not found"))
}

/// Post a deposit's journal and cheque moves (F11-FR-004). Used by the deposit post and by
/// the redeposit of a returned cheque, which posts its own deposit.
fn cash_for_account(tx: &dyn Tx, cash_account_id: i64) -> AppResult<i64> {
    tx.gl()
        .cash_account(cash_account_id)?
        .map(|c| c.gl_account_id)
        .ok_or_else(|| AppError::not_found("Cash account not found"))
}

impl App {
    /// F11 `cheques_search`: the cheque register, filtered (F11 §8).
    pub fn cheques_search(
        &self,
        ctx: &Ctx,
        req: ChequesSearchRequest,
    ) -> AppResult<ChequesSearchResponse> {
        self.authorize_any(ctx, CHEQUE_VIEW)?;
        let today = self.clock.now().colombo_date();
        let limit = req.limit.unwrap_or(200).clamp(1, 500);
        let q = ChequeSearch {
            direction: req.direction.map(|d| d.trim().to_uppercase()),
            status: req.status.map(|s| s.trim().to_uppercase()),
            customer_id: req.customer_id,
            supplier_id: req.supplier_id,
            bank_account_id: req.bank_account_id,
            deposit_id: None,
            cheque_no: req
                .cheque_no
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            limit,
        };
        self.read(|tx| {
            let rows = tx.cheques().search_cheques(&q)?;
            let cheques = rows
                .iter()
                .map(|r| row_of(r, today))
                .collect::<AppResult<Vec<_>>>()?;
            Ok(ChequesSearchResponse { cheques })
        })
    }

    /// F11 `cheque_get`: one cheque with its history.
    pub fn cheque_get(&self, ctx: &Ctx, req: ChequeIdRequest) -> AppResult<ChequeDetail> {
        self.authorize_any(ctx, CHEQUE_VIEW)?;
        let today = self.clock.now().colombo_date();
        self.read(|tx| cheque_detail(tx, req.cheque_id, today))
    }

    /// F11-FR-003 `pdc_register`: held cheques (PDC, and received ones not yet deposited)
    /// by due date, for one filter and optionally one customer.
    pub fn pdc_register(
        &self,
        ctx: &Ctx,
        req: PdcRegisterRequest,
    ) -> AppResult<PdcRegisterResponse> {
        self.authorize_any(ctx, CHEQUE_VIEW)?;
        let today = self.clock.now().colombo_date();
        let filter = match req.filter {
            PdcRegisterFilter::All => PdcFilter::All,
            PdcRegisterFilter::DueToday => PdcFilter::DueToday,
            PdcRegisterFilter::Overdue => PdcFilter::Overdue,
            PdcRegisterFilter::Next7Days => PdcFilter::Next7Days,
        };
        self.read(|tx| {
            let rows = tx.cheques().search_cheques(&ChequeSearch {
                direction: Some("IN".into()),
                customer_id: req.customer_id,
                limit: 500,
                ..ChequeSearch::default()
            })?;
            let mut cheques = Vec::new();
            let mut total = 0;
            for rec in rows {
                let s = status_of(&rec)?;
                if !s.is_held() || !filter.matches(stored_date(&rec.cheque_date)?, today) {
                    continue;
                }
                total += rec.amount;
                cheques.push(row_of(&rec, today)?);
            }
            Ok(PdcRegisterResponse { cheques, total })
        })
    }

    /// F11-FR-004 `bank_deposit_create`: a draft deposit of held cheques and optional cash.
    /// Nothing is posted; `bank_deposit_post` posts it.
    pub fn bank_deposit_create(
        &self,
        ctx: &Ctx,
        req: BankDepositCreateRequest,
    ) -> AppResult<BankDepositDetail> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "bank_deposit_create",
                actor.user_id,
                &at,
                || create_deposit(self, tx, &actor, &req, &at),
            )
        })
    }

    /// F11-FR-004 `bank_deposit_post`: posts a draft. Dr Bank, Cr Cheques in hand (and Cr
    /// the cash account for the cash part); the cheques become DEPOSITED. A cheque dated
    /// after the deposit day needs the early-deposit approval (F11-BR-001).
    pub fn bank_deposit_post(
        &self,
        ctx: &Ctx,
        req: BankDepositPostRequest,
    ) -> AppResult<BankDepositDetail> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            let d = deposit_row(tx, req.deposit_id)?;
            if d.status != "DRAFT" {
                return Err(AppError::conflict("This deposit is already posted"));
            }
            let date = stored_date(&d.business_date)?;
            let ids = tx.cheques().deposit_cheque_ids(d.id)?;
            let mut early = Vec::new();
            for id in &ids {
                let rec = load(tx, *id)?;
                let s = held_or_refuse(&rec)?;
                if rules::deposit_is_early(s, stored_date(&rec.cheque_date)?, date).map_err(map_rule)? {
                    early.push(rec.id);
                }
            }
            let mut approval_id = None;
            if !early.is_empty() {
                let token = req.approval_token.as_deref().ok_or_else(|| {
                    AppError::new(
                        ErrorCode::ApprovalRequired,
                        "A cheque is dated after the deposit day. A supervisor's approval is needed",
                    )
                    .with_details(serde_json::json!({ "reason": "EARLY_DEPOSIT", "cheque_ids": early }))
                })?;
                let grant = self.approval_consume(
                    tx,
                    token,
                    EARLY_ACTION,
                    actor.user_id,
                    Some((DEPOSIT_ENTITY, d.id)),
                )?;
                approval_id = Some(grant.approval_id);
            }
            let number = post_deposit_entries(tx, &actor, &d, &ids, date, approval_id, &at)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "bank_deposit.posted", DEPOSIT_ENTITY);
            rec.entity_id = Some(d.id);
            rec.entity_code = Some(number.clone());
            rec.summary = Some(format!("Posted {number}: {} cents", d.cheque_total + d.cash_total));
            tx.audit().insert(&rec)?;
            let posted = deposit_row(tx, d.id)?;
            let warnings = if early.is_empty() {
                Vec::new()
            } else {
                vec![warning(
                    "EARLY_DEPOSIT",
                    "early_deposit",
                    "Deposited before the cheque date with an approval".into(),
                    serde_json::json!({ "cheque_ids": early }),
                )]
            };
            deposit_detail(tx, &posted, today, warnings)
        })
    }

    /// F11-FR-004 `bank_deposit_print`: the deposit slip as text. Each print counts a copy.
    pub fn bank_deposit_print(
        &self,
        ctx: &Ctx,
        req: BankDepositIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let company = self
            .read(|tx| tx.company().get())?
            .map(|c| c.business_name)
            .unwrap_or_default();
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            let d = deposit_row(tx, req.deposit_id)?;
            let number = d
                .number
                .clone()
                .ok_or_else(|| AppError::conflict("Post the deposit before printing it"))?;
            let copy_no = d.printed_count + 1;
            tx.cheques().set_deposit_printed(d.id, copy_no)?;
            tx.print_log().insert(&NewPrintLog {
                doc_type: "BANK_DEPOSIT",
                doc_id: Some(d.id),
                template_id: None,
                template_version: None,
                printer_profile_id: None,
                user_id: actor.user_id,
                copy_no,
                is_reprint: copy_no > 1,
                at: &at,
                status: "OK",
                error: None,
            })?;
            let detail = deposit_detail(tx, &deposit_row(tx, d.id)?, today, Vec::new())?;
            let mut content = format!("{company}\nBANK DEPOSIT {number}   {}\n", d.business_date);
            content.push_str(&format!("Bank account: {}\n", d.bank_account_name));
            if copy_no > 1 {
                content.push_str(&format!("*** COPY {copy_no} ***\n"));
            }
            content.push_str("----------------------------------------\n");
            for c in &detail.cheques {
                content.push_str(&format!(
                    "{:<12} {:<10} {:>14}  {}\n",
                    c.cheque_no,
                    c.bank_name,
                    money(c.amount),
                    c.cheque_date
                ));
            }
            if d.cash_total > 0 {
                content.push_str(&format!("{:<38} {:>14}\n", "Cash", money(d.cash_total)));
            }
            content.push_str(&format!(
                "{:<38} {:>14}\n",
                "Total",
                money(d.cheque_total + d.cash_total)
            ));
            Ok(DocumentTextResponse { content, copy_no })
        })
    }

    /// F11-FR-005 `cheque_clear`: a deposited cheque cleared by the bank, or an issued
    /// cheque ticked as paid. No journal: the bank was moved when the cheque was deposited
    /// or paid.
    pub fn cheque_clear(&self, ctx: &Ctx, req: ChequeClearRequest) -> AppResult<ChequeDetail> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let today = self.clock.now().colombo_date();
        let date = document_date(self, &actor, "cleared_date", req.cleared_date.as_deref())?;
        let at = self.now_iso();
        self.write(|tx| {
            let rec = load(tx, req.cheque_id)?;
            let from = status_of(&rec)?;
            let to = rules::next_status(from, ChequeStep::Clear).map_err(map_rule)?;
            let date_text = date.format();
            tx.cheques().set_cheque_state(&ChequeStateUpdate {
                id: rec.id,
                status: to.as_str(),
                deposit_id: None,
                bank_account_id: None,
                cleared_date: Some(&date_text),
                return_reason: None,
                charges: None,
                at: &at,
                by: actor.user_id,
            })?;
            record_event(
                tx,
                &rec,
                "CLEARED",
                &date_text,
                &at,
                actor.user_id,
                EventDetail::default(),
            )?;
            audit(
                self,
                tx,
                ctx,
                &actor,
                "cheque.cleared",
                &rec,
                &format!("Cleared {}", rec.cheque_no),
            )?;
            cheque_detail(tx, rec.id, today)
        })
    }

    /// F11-FR-006 `cheque_return`: the bank returned a deposited cheque. Dr the customer's
    /// receivable (recovered: amount plus charges) or Dr bad debt and bank charges
    /// (not recovered); Cr Bank for the amount plus charges (F11-BR-002).
    pub fn cheque_return(
        &self,
        ctx: &Ctx,
        req: ChequeReturnRequest,
    ) -> AppResult<ChequeReturnResponse> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let note = req
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        self.write(|tx| {
            let rec = load(tx, req.cheque_id)?;
            if rec.direction != "IN" {
                return Err(AppError::conflict("Only a received cheque can be returned"));
            }
            let from = status_of(&rec)?;
            let to = rules::next_status(from, ChequeStep::Return).map_err(map_rule)?;
            let bank_account_id = rec.bank_account_id.ok_or_else(|| {
                AppError::conflict("The cheque has no bank account; deposit it first")
            })?;
            let bank = tx
                .gl()
                .bank_account(bank_account_id)?
                .ok_or_else(|| AppError::not_found("Bank account not found"))?;
            let plan = rules::return_plan(Money(rec.amount), Money(req.charges), req.recover)
                .map_err(|e| invalid("charges", "INVALID", e.to_string()))?;
            let customer = rec.customer_id;
            if plan.ar_debit.0 > 0 && customer.is_none() {
                return Err(invalid(
                    "cheque_id",
                    "NO_CUSTOMER",
                    "A recovered return needs a customer on the cheque",
                ));
            }

            let mut lines = Vec::new();
            if plan.ar_debit.0 > 0 {
                let mut line = PostLine::debit(event("CHEQUE.RETURN_AR"), plan.ar_debit);
                line.party = customer.map(|c| ("CUSTOMER".to_string(), c));
                lines.push(line);
            }
            if plan.bad_debt.0 > 0 {
                lines.push(PostLine::debit(event("BAD_DEBT"), plan.bad_debt));
            }
            if plan.bank_charges.0 > 0 {
                lines.push(PostLine::debit(event("BANK.CHARGES"), plan.bank_charges));
            }
            lines.push(PostLine::credit(
                LineAccount::Id(bank.gl_account_id),
                plan.bank_credit,
            ));
            let narration = auto_narration(
                "Cheque returned",
                &rec.cheque_no,
                rec.customer_name.as_deref(),
            );
            let date_text = date.format();
            let journal = inventory::post_journal(
                tx,
                date,
                narration,
                Source {
                    source_type: "CHEQUE",
                    source_id: Some(rec.id),
                    source_line_id: None,
                },
                lines,
                actor.user_id,
                &at,
            )?
            .ok_or_else(|| AppError::internal("a cheque return must post a journal"))?;

            let reason = return_reason_text(req.reason);
            let event_id = record_event(
                tx,
                &rec,
                "RETURNED",
                &date_text,
                &at,
                actor.user_id,
                EventDetail {
                    deposit_id: rec.deposit_id,
                    journal_entry_id: Some(journal.entry_id),
                    return_reason: Some(reason),
                    charges: req.charges,
                    recovered: Some(req.recover),
                    reason: note.as_deref(),
                },
            )?;
            // The customer's debit item: its document is the return event, so each return
            // of a cheque has its own item (the ledger is unique per document).
            let customer_debit = if plan.ar_debit.0 > 0 {
                let customer_id = customer.unwrap_or_default();
                Some(tx.receivables().insert_entry(&NewArEntry {
                    customer_id,
                    business_date: &date_text,
                    due_date: Some(&date_text),
                    doc_type: "CHEQUE_RETURN",
                    doc_id: event_id,
                    doc_no: &format!("CHQ {}", rec.cheque_no),
                    amount: plan.ar_debit.0,
                    at: &at,
                    by: actor.user_id,
                })?)
            } else {
                None
            };
            tx.cheques().set_cheque_state(&ChequeStateUpdate {
                id: rec.id,
                status: to.as_str(),
                deposit_id: None,
                bank_account_id: None,
                cleared_date: None,
                return_reason: Some(reason),
                charges: Some(req.charges),
                at: &at,
                by: actor.user_id,
            })?;
            audit(
                self,
                tx,
                ctx,
                &actor,
                "cheque.returned",
                &rec,
                &format!(
                    "Returned {} ({reason}), {} cents",
                    rec.cheque_no, rec.amount
                ),
            )?;
            Ok(ChequeReturnResponse {
                cheque: cheque_detail(tx, rec.id, today)?,
                customer_debit_entry_id: customer_debit,
                journal_number: journal.number,
            })
        })
    }

    /// F11-FR-007 `cheque_redeposit`: a returned cheque is presented again. The deposit
    /// posts Dr Bank and settles the customer's debit item (Cr receivables), or, when the
    /// return was not recovered, reverses the write-off (Cr bad debt).
    pub fn cheque_redeposit(
        &self,
        ctx: &Ctx,
        req: ChequeRedepositRequest,
    ) -> AppResult<ChequeRedepositResponse> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "cheque_redeposit",
                actor.user_id,
                &at,
                || {
                    let rec = load(tx, req.cheque_id)?;
                    let from = status_of(&rec)?;
                    rules::next_status(from, ChequeStep::Redeposit).map_err(map_rule)?;
                    let bank = tx
                        .gl()
                        .bank_account(req.bank_account_id)?
                        .filter(|b| b.is_active)
                        .ok_or_else(|| {
                            invalid(
                                "bank_account_id",
                                "INACTIVE",
                                "Choose an active bank account",
                            )
                        })?;
                    // The return that bounced the cheque: its debit item, when the customer was charged.
                    let last_return = tx
                        .cheques()
                        .cheque_events(rec.id)?
                        .into_iter()
                        .rev()
                        .find(|e| e.event == "RETURNED")
                        .ok_or_else(|| {
                            AppError::internal("a returned cheque has no return event")
                        })?;
                    let debit = tx
                        .receivables()
                        .entry_for_doc("CHEQUE_RETURN", last_return.id)?;
                    let number = allocate_number(tx, "DEP", date.to_time().year())?;
                    let date_text = date.format();
                    let deposit_id = tx.cheques().insert_deposit(&NewBankDeposit {
                        business_date: &date_text,
                        bank_account_id: bank.id,
                        cash_account_id: None,
                        cheque_total: rec.amount,
                        cash_total: 0,
                        notes: Some("Redeposit of a returned cheque"),
                        client_request_id: &req.client_request_id,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    tx.cheques().insert_deposit_cheque(deposit_id, rec.id)?;
                    let mut lines = vec![PostLine::debit(
                        LineAccount::Id(bank.gl_account_id),
                        Money(rec.amount),
                    )];
                    match &debit {
                        Some(_) => {
                            let mut line = PostLine::credit(event("RECEIPT.AR"), Money(rec.amount));
                            line.party = rec.customer_id.map(|c| ("CUSTOMER".to_string(), c));
                            lines.push(line);
                        }
                        None => lines.push(PostLine::credit(event("BAD_DEBT"), Money(rec.amount))),
                    }
                    let journal = inventory::post_journal(
                        tx,
                        date,
                        auto_narration("Cheque redeposited", &number, rec.customer_name.as_deref()),
                        Source {
                            source_type: "BANK_DEPOSIT",
                            source_id: Some(deposit_id),
                            source_line_id: None,
                        },
                        lines,
                        actor.user_id,
                        &at,
                    )?
                    .ok_or_else(|| AppError::internal("a redeposit must post a journal"))?;
                    tx.cheques().post_deposit(&BankDepositPosting {
                        id: deposit_id,
                        number: &number,
                        journal_entry_id: journal.entry_id,
                        approval_id: None,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    if let Some(d) = &debit {
                        let credit = tx.receivables().insert_entry(&NewArEntry {
                            customer_id: d.customer_id,
                            business_date: &date_text,
                            due_date: None,
                            doc_type: "CHEQUE_REDEPOSIT",
                            doc_id: deposit_id,
                            doc_no: &number,
                            amount: -rec.amount,
                            at: &at,
                            by: actor.user_id,
                        })?;
                        // The cheque pays the debit item as far as the item is still open.
                        let open = d.amount - tx.receivables().allocated_on(d.id)?;
                        let applied = open.min(rec.amount).max(0);
                        if applied > 0 {
                            tx.receivables().insert_allocation(&NewArAllocation {
                                debit_entry_id: d.id,
                                credit_entry_id: credit,
                                amount: applied,
                                discount_amount: 0,
                                source_type: "CHEQUE_REDEPOSIT",
                                source_id: deposit_id,
                                business_date: &date_text,
                                at: &at,
                                by: actor.user_id,
                            })?;
                        }
                    }
                    record_event(
                        tx,
                        &rec,
                        "REDEPOSITED",
                        &date_text,
                        &at,
                        actor.user_id,
                        EventDetail {
                            deposit_id: Some(deposit_id),
                            journal_entry_id: Some(journal.entry_id),
                            ..EventDetail::default()
                        },
                    )?;
                    tx.cheques().set_cheque_state(&ChequeStateUpdate {
                        id: rec.id,
                        status: ChequeStatus::Deposited.as_str(),
                        deposit_id: Some(deposit_id),
                        bank_account_id: Some(bank.id),
                        cleared_date: None,
                        return_reason: None,
                        charges: None,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    audit(
                        self,
                        tx,
                        ctx,
                        &actor,
                        "cheque.redeposited",
                        &rec,
                        &format!("Redeposited {}", rec.cheque_no),
                    )?;
                    let deposit = deposit_row(tx, deposit_id)?;
                    Ok(ChequeRedepositResponse {
                        deposit: deposit_detail(tx, &deposit, today, Vec::new())?,
                        cheque: cheque_detail(tx, rec.id, today)?,
                    })
                },
            )
        })
    }

    /// F11-FR-007 `cheque_close`: a returned cheque the customer settled another way. No
    /// journal; the customer's debit item is settled by a receipt (F10).
    pub fn cheque_close(&self, ctx: &Ctx, req: ChequeCloseRequest) -> AppResult<ChequeDetail> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let reason = req.reason.trim().to_string();
        if reason.chars().count() < 3 {
            return Err(invalid(
                "reason",
                "REQUIRED",
                "Give a reason of at least 3 characters",
            ));
        }
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let date_text = today.format();
        self.write(|tx| {
            let rec = load(tx, req.cheque_id)?;
            let from = status_of(&rec)?;
            let to = rules::next_status(from, ChequeStep::Close).map_err(map_rule)?;
            tx.cheques().set_cheque_state(&ChequeStateUpdate {
                id: rec.id,
                status: to.as_str(),
                deposit_id: None,
                bank_account_id: None,
                cleared_date: None,
                return_reason: None,
                charges: None,
                at: &at,
                by: actor.user_id,
            })?;
            record_event(
                tx,
                &rec,
                "CLOSED",
                &date_text,
                &at,
                actor.user_id,
                EventDetail {
                    reason: Some(&reason),
                    ..EventDetail::default()
                },
            )?;
            audit(
                self,
                tx,
                ctx,
                &actor,
                "cheque.closed",
                &rec,
                &format!("Closed {}: {reason}", rec.cheque_no),
            )?;
            cheque_detail(tx, rec.id, today)
        })
    }

    /// F11-FR-008 `cheque_issued_cancel`: an issued cheque that no posted payment uses is
    /// cancelled with a reason. A cheque of a supplier payment is cancelled by reversing
    /// the payment (F12-FR-023).
    pub fn cheque_issued_cancel(
        &self,
        ctx: &Ctx,
        req: ChequeIssuedCancelRequest,
    ) -> AppResult<ChequeDetail> {
        let actor = self.authorize(ctx, Some(CHEQUES_MANAGE))?;
        let reason = req.reason.trim().to_string();
        if reason.chars().count() < 3 {
            return Err(invalid(
                "reason",
                "REQUIRED",
                "Give a reason of at least 3 characters",
            ));
        }
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let date_text = today.format();
        self.write(|tx| {
            let rec = load(tx, req.cheque_id)?;
            if rec.direction != "OUT" {
                return Err(AppError::conflict(
                    "Only an issued cheque can be cancelled here",
                ));
            }
            if tx.payables().payment_of_cheque(rec.id)?.is_some() {
                return Err(AppError::conflict(
                    "This cheque belongs to a supplier payment. Reverse the payment instead",
                )
                .with_details(serde_json::json!({ "reason": "PAYMENT_CHEQUE" })));
            }
            let from = status_of(&rec)?;
            let to = rules::next_status(from, ChequeStep::Cancel).map_err(map_rule)?;
            tx.cheques().set_cheque_state(&ChequeStateUpdate {
                id: rec.id,
                status: to.as_str(),
                deposit_id: None,
                bank_account_id: None,
                cleared_date: None,
                return_reason: None,
                charges: None,
                at: &at,
                by: actor.user_id,
            })?;
            record_event(
                tx,
                &rec,
                "CANCELLED",
                &date_text,
                &at,
                actor.user_id,
                EventDetail {
                    reason: Some(&reason),
                    ..EventDetail::default()
                },
            )?;
            audit(
                self,
                tx,
                ctx,
                &actor,
                "cheque.cancelled",
                &rec,
                &format!("Cancelled {}: {reason}", rec.cheque_no),
            )?;
            cheque_detail(tx, rec.id, today)
        })
    }
}

/// Create the draft deposit and its cheque lines (F11-FR-004).
fn create_deposit(
    app: &App,
    tx: &dyn Tx,
    actor: &Actor,
    req: &BankDepositCreateRequest,
    at: &str,
) -> AppResult<BankDepositDetail> {
    let date = document_date(app, actor, "business_date", req.business_date.as_deref())?;
    let today = app.clock.now().colombo_date();
    let bank = tx
        .gl()
        .bank_account(req.bank_account_id)?
        .filter(|b| b.is_active)
        .ok_or_else(|| {
            invalid(
                "bank_account_id",
                "INACTIVE",
                "Choose an active bank account",
            )
        })?;
    if req.cash_total < 0 {
        return Err(invalid(
            "cash_total",
            "NEGATIVE",
            "The cash total cannot be negative",
        ));
    }
    let cash_account_id = match (req.cash_total, req.cash_account_id) {
        (0, _) => None,
        (_, None) => {
            return Err(invalid(
                "cash_account_id",
                "REQUIRED",
                "Choose the cash account the cash comes from",
            ));
        }
        (_, Some(id)) => {
            tx.gl()
                .cash_account(id)?
                .filter(|c| c.is_active)
                .ok_or_else(|| {
                    invalid(
                        "cash_account_id",
                        "INACTIVE",
                        "Choose an active cash account",
                    )
                })?;
            Some(id)
        }
    };
    if req.cheque_ids.is_empty() && req.cash_total == 0 {
        return Err(invalid(
            "cheque_ids",
            "REQUIRED",
            "Choose at least one cheque or some cash",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut cheque_total: i64 = 0;
    let mut early = Vec::new();
    for id in &req.cheque_ids {
        if !seen.insert(*id) {
            return Err(invalid(
                "cheque_ids",
                "DUPLICATE",
                "A cheque is listed twice",
            ));
        }
        let rec = load(tx, *id)?;
        if rec.direction != "IN" {
            return Err(invalid(
                "cheque_ids",
                "NOT_RECEIVED",
                "Only received cheques can be deposited",
            ));
        }
        let s = held_or_refuse(&rec)?;
        if rules::deposit_is_early(s, stored_date(&rec.cheque_date)?, date).map_err(map_rule)? {
            early.push(rec.id);
        }
        cheque_total = cheque_total
            .checked_add(rec.amount)
            .ok_or_else(|| AppError::internal("amount overflow"))?;
    }
    let date_text = date.format();
    let deposit_id = tx.cheques().insert_deposit(&NewBankDeposit {
        business_date: &date_text,
        bank_account_id: bank.id,
        cash_account_id,
        cheque_total,
        cash_total: req.cash_total,
        notes: req
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
        client_request_id: &req.client_request_id,
        at,
        by: actor.user_id,
    })?;
    for id in &req.cheque_ids {
        tx.cheques().insert_deposit_cheque(deposit_id, *id)?;
    }
    let warnings = if early.is_empty() {
        Vec::new()
    } else {
        vec![warning(
            "EARLY_DEPOSIT",
            "early_deposit",
            "Some cheques are dated after the deposit day: posting needs an approval".into(),
            serde_json::json!({ "cheque_ids": early }),
        )]
    };
    deposit_detail(tx, &deposit_row(tx, deposit_id)?, today, warnings)
}

/// Post the journal of a deposit and move its cheques to DEPOSITED. Returns the deposit
/// number. Every refusal happens before the first write of the posting (see `ledger`).
#[allow(clippy::too_many_arguments)]
fn post_deposit_entries(
    tx: &dyn Tx,
    actor: &Actor,
    d: &BankDepositRow,
    cheque_ids: &[i64],
    date: DateYmd,
    approval_id: Option<i64>,
    at: &str,
) -> AppResult<String> {
    let bank = tx
        .gl()
        .bank_account(d.bank_account_id)?
        .ok_or_else(|| AppError::not_found("Bank account not found"))?;
    let number = allocate_number(tx, "DEP", date.to_time().year())?;
    let mut lines = vec![PostLine::debit(
        LineAccount::Id(bank.gl_account_id),
        Money(d.cheque_total + d.cash_total),
    )];
    if d.cheque_total > 0 {
        lines.push(PostLine::credit(
            event("RECEIPT.CHEQUE"),
            Money(d.cheque_total),
        ));
    }
    if d.cash_total > 0 {
        let cash_gl = cash_for_account(tx, d.cash_account_id.unwrap_or_default())?;
        lines.push(PostLine::credit(
            LineAccount::Id(cash_gl),
            Money(d.cash_total),
        ));
    }
    let journal = inventory::post_journal(
        tx,
        date,
        auto_narration("Bank deposit", &number, Some(bank.name.as_str())),
        Source {
            source_type: "BANK_DEPOSIT",
            source_id: Some(d.id),
            source_line_id: None,
        },
        lines,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a deposit must post a journal"))?;
    tx.cheques().post_deposit(&BankDepositPosting {
        id: d.id,
        number: &number,
        journal_entry_id: journal.entry_id,
        approval_id,
        at,
        by: actor.user_id,
    })?;
    let date_text = date.format();
    for id in cheque_ids {
        let rec = load(tx, *id)?;
        let from = status_of(&rec)?;
        rules::next_status(from, ChequeStep::Deposit).map_err(map_rule)?;
        tx.cheques().set_cheque_state(&ChequeStateUpdate {
            id: rec.id,
            status: ChequeStatus::Deposited.as_str(),
            deposit_id: Some(d.id),
            bank_account_id: Some(d.bank_account_id),
            cleared_date: None,
            return_reason: None,
            charges: None,
            at,
            by: actor.user_id,
        })?;
        record_event(
            tx,
            &rec,
            "DEPOSITED",
            &date_text,
            at,
            actor.user_id,
            EventDetail {
                deposit_id: Some(d.id),
                journal_entry_id: Some(journal.entry_id),
                ..EventDetail::default()
            },
        )?;
    }
    Ok(number)
}

/// Optional fields of a history row (see `cheque_events`).
#[derive(Default)]
struct EventDetail<'a> {
    deposit_id: Option<i64>,
    journal_entry_id: Option<i64>,
    return_reason: Option<&'a str>,
    charges: i64,
    recovered: Option<bool>,
    reason: Option<&'a str>,
}

/// Append one row to the cheque history (F11 §7). Returns its id.
fn record_event(
    tx: &dyn Tx,
    rec: &ChequeRecord,
    event_name: &str,
    business_date: &str,
    at: &str,
    by: i64,
    d: EventDetail<'_>,
) -> AppResult<i64> {
    tx.cheques().insert_cheque_event(&NewChequeEvent {
        cheque_id: rec.id,
        event: event_name,
        business_date,
        at,
        by,
        deposit_id: d.deposit_id,
        journal_entry_id: d.journal_entry_id,
        ar_entry_id: None,
        return_reason: d.return_reason,
        charges: d.charges,
        recovered: d.recovered,
        reason: d.reason,
    })
}

/// One audit row for a cheque step, in the step's transaction (SEC-008).
fn audit(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    action: &str,
    rec: &ChequeRecord,
    summary: &str,
) -> AppResult<()> {
    let mut row = app.audit_record(ctx, actor.user_id, action, CHEQUE_ENTITY);
    row.entity_id = Some(rec.id);
    row.entity_code = Some(rec.cheque_no.clone());
    row.summary = Some(summary.to_string());
    tx.audit().insert(&row)?;
    Ok(())
}

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
    }
}

/// Money as text: `1,234.50` (cents in, no currency).
pub(crate) fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let whole = abs / 100;
    let frac = abs % 100;
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{sign}{grouped}.{frac:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_text_groups_thousands() {
        assert_eq!(money(0), "0.00");
        assert_eq!(money(123_456), "1,234.56");
        assert_eq!(money(-5), "-0.05");
    }
}
