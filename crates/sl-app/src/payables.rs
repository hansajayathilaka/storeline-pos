//! F12 supplier payables at service level: the payables ledger (open items, ledger,
//! ageing, balances, payment proposal), supplier payments (validate, post, reverse,
//! print), supplier bills and supplier credit and debit notes (F12-FR-010..031).
//!
//! The ledger is `ap_entries` (owed items positive, settling items negative) and
//! `ap_allocations` (one owed item linked to one settling item of one supplier). Balance =
//! Σ amounts = Σ open amounts (F12-BR-001), and the payables control account must agree
//! (IC-4). Every posting is one transaction: the document, its ledger items and links, the
//! journal, the cheque for a cheque payment, the number series and the audit row.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::document_date;
use crate::inventory::{self, Source};
use crate::ledger::{self, LineAccount, PostLine, auto_narration, parse_date};
use crate::number_series::allocate_number;
use crate::ports::{
    BankAccountFields, NewApAllocation, NewApEntry, NewIssuedCheque, NewPrintLog, NewSupplierBill,
    NewSupplierLine, NewSupplierNote, NewSupplierPayment, SupplierBillRow, SupplierNoteRow,
    SupplierPaymentRow, Tx,
};
use sl_contract::ErrorCode;
use sl_contract::common::{FieldError, Warning};
use sl_contract::dto::{
    ApAgeingRequest, ApAgeingResponse, ApAgeingRow, ApBalanceRow, ApBalancesRequest,
    ApBalancesResponse, ApItem, ApLedgerLine, ApLedgerRequest, ApLedgerResponse,
    ApOpenItemsRequest, ApOpenItemsResponse, ApPaymentProposalRequest, ApPaymentProposalResponse,
    ApProposalLine, DocumentTextResponse, PaymentAllocationDetail, SupplierBillDetail,
    SupplierBillLineDetail, SupplierBillPostRequest, SupplierBillPostResponse, SupplierNoteDetail,
    SupplierNoteKind, SupplierNoteLineDetail, SupplierNotePostRequest, SupplierNotePostResponse,
    SupplierPaymentDetail, SupplierPaymentIdRequest, SupplierPaymentMethod,
    SupplierPaymentPostResponse, SupplierPaymentRequest, SupplierPaymentReverseRequest,
    SupplierPaymentValidateResponse,
};
use sl_contract::permissions::{PAYABLES_ADJUST, PAYABLES_PAYMENT};
use sl_domain::cheques::{ChequeStatus, ChequeStep};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use sl_domain::payables::{self as rules, AgeBucket, OpenOwed};
use std::collections::{BTreeMap, BTreeSet};

const PAY_VIEW: &[&str] = &[PAYABLES_PAYMENT, PAYABLES_ADJUST];
const PAYMENT_ENTITY: &str = "supplier_payment";
const BILL_ENTITY: &str = "supplier_bill";
const NOTE_ENTITY: &str = "supplier_note";
/// Warning keys a payment or bill can be acknowledged with (F12-FR-021, F12-FR-012).
const OVERPAYMENT: &str = "overpayment";
const DUPLICATE_CHEQUE: &str = "duplicate_cheque";
const DUPLICATE_INVOICE: &str = "duplicate_supplier_invoice";

fn invalid(field: &str, code: &str, message: impl Into<String>) -> AppError {
    AppError::invalid(field, code, message)
}

fn stored_date(value: &str) -> AppResult<DateYmd> {
    parse_date("date", value)
}

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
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

fn supplier_name(tx: &dyn Tx, supplier_id: i64) -> AppResult<String> {
    tx.suppliers()
        .get(supplier_id)?
        .map(|s| s.name)
        .ok_or_else(|| AppError::not_found("Supplier not found"))
}

/// Terms in days of a supplier (F12-BR-002).
fn terms_of(tx: &dyn Tx, supplier_id: i64) -> AppResult<i64> {
    tx.suppliers()
        .get(supplier_id)?
        .map(|s| s.terms_days)
        .ok_or_else(|| AppError::not_found("Supplier not found"))
}

/// The due date of an owed item posted on `business_date` for `supplier_id`. Used by the
/// purchasing service (GRN, extra costs) as well as bills (F12-BR-002).
pub(crate) fn due_for(tx: &dyn Tx, supplier_id: i64, business_date: &str) -> AppResult<String> {
    let terms = terms_of(tx, supplier_id)?;
    Ok(rules::due_date(stored_date(business_date)?, terms)
        .map_err(|e| AppError::internal(e.to_string()))?
        .format())
}

/// Open amount of an item: amount − net settled (see `ports::ApEntryRow::allocated`).
fn open_of(item: &crate::ports::ApEntryRow) -> i64 {
    item.amount - item.allocated
}

fn item_status(amount: i64, open: i64) -> &'static str {
    if open == amount {
        "OPEN"
    } else if open == 0 {
        "SETTLED"
    } else {
        "PART_PAID"
    }
}

fn audit_row(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    target: (&str, i64, &str),
    action: &str,
    summary: String,
) -> AppResult<()> {
    let (entity, id, code) = target;
    let mut row = app.audit_record(ctx, actor.user_id, action, entity);
    row.entity_id = Some(id);
    row.entity_code = Some(code.to_string());
    row.summary = Some(summary);
    tx.audit().insert(&row)?;
    Ok(())
}

fn payment_row(tx: &dyn Tx, id: i64) -> AppResult<SupplierPaymentRow> {
    tx.payables()
        .payment(id)?
        .ok_or_else(|| AppError::not_found("Supplier payment not found"))
}

fn journal_number(tx: &dyn Tx, journal: Option<i64>) -> AppResult<Option<String>> {
    match journal {
        Some(j) => Ok(tx.gl().entry(j)?.map(|e| e.number)),
        None => Ok(None),
    }
}

/// A payment's allocations with the document each one settles.
fn payment_allocations(tx: &dyn Tx, payment_id: i64) -> AppResult<Vec<PaymentAllocationDetail>> {
    let mut out = Vec::new();
    for a in tx
        .payables()
        .ap_allocations_by_source("SUPPLIER_PAYMENT", payment_id)?
    {
        let item = tx
            .payables()
            .ap_item(a.owed_entry_id)?
            .ok_or_else(|| AppError::internal("allocation without an item"))?;
        out.push(PaymentAllocationDetail {
            entry_id: item.id,
            doc_type: item.doc_type.clone(),
            doc_no: item.doc_no.clone(),
            business_date: item.business_date.clone(),
            due_date: item.due_date.clone(),
            open_amount: open_of(&item),
            amount: a.amount,
        });
    }
    Ok(out)
}

fn payment_detail(tx: &dyn Tx, p: &SupplierPaymentRow) -> AppResult<SupplierPaymentDetail> {
    let cheque_no = match p.cheque_id {
        Some(c) => tx.cheques().cheque_record(c)?.map(|r| r.cheque_no),
        None => None,
    };
    Ok(SupplierPaymentDetail {
        id: p.id,
        number: p.number.clone(),
        status: p.status.clone(),
        business_date: p.business_date.clone(),
        supplier_id: p.supplier_id,
        supplier_name: p.supplier_name.clone(),
        method: p.method.clone(),
        cash_account_id: p.cash_account_id,
        bank_account_id: p.bank_account_id,
        cheque_id: p.cheque_id,
        cheque_no,
        amount: p.amount,
        allocated_total: p.allocated_total,
        advance_amount: p.advance_amount,
        allocations: payment_allocations(tx, p.id)?,
        notes: p.notes.clone(),
        journal_number: journal_number(tx, p.journal_entry_id)?,
        reversal_reason: p.reversal_reason.clone(),
        printed_count: p.printed_count,
    })
}

/// The checked payment: its allocations, its warnings and its errors (F12-FR-020/021).
struct PaymentPlan {
    errors: Vec<FieldError>,
    warnings: Vec<Warning>,
    allocations: Vec<(i64, i64)>,
    details: Vec<PaymentAllocationDetail>,
    allocated: i64,
    advance: i64,
    /// Bank account and cheque number, for a cheque payment.
    cheque_no: Option<String>,
    cheque_date: Option<DateYmd>,
    date: DateYmd,
}

fn field(name: &str, code: &str, message: &str) -> FieldError {
    FieldError {
        field: name.to_string(),
        line_no: None,
        code: code.to_string(),
        message: message.to_string(),
    }
}

/// Check a payment without writing it (`supplier_payment_validate`, and the first step of
/// the post).
fn check_payment(
    app: &App,
    tx: &dyn Tx,
    actor: &Actor,
    req: &SupplierPaymentRequest,
) -> AppResult<PaymentPlan> {
    let date = document_date(app, actor, "business_date", req.business_date.as_deref())?;
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let supplier = tx
        .suppliers()
        .get(req.supplier_id)?
        .ok_or_else(|| AppError::not_found("Supplier not found"))?;
    if !supplier.is_active {
        errors.push(field(
            "supplier_id",
            "INACTIVE",
            "This supplier is inactive",
        ));
    }
    if req.amount <= 0 {
        errors.push(field(
            "amount",
            "NOT_POSITIVE",
            "The amount must be positive",
        ));
    }

    // The money side: a cash account, or a bank account (and a cheque).
    let mut cheque_no = None;
    let mut cheque_date = None;
    match req.method {
        SupplierPaymentMethod::Cash => match req.cash_account_id {
            Some(id) => match tx.gl().cash_account(id)? {
                Some(c) if c.is_active => {}
                _ => errors.push(field(
                    "cash_account_id",
                    "INACTIVE",
                    "Choose an active cash account",
                )),
            },
            None => errors.push(field(
                "cash_account_id",
                "REQUIRED",
                "Choose the cash account",
            )),
        },
        SupplierPaymentMethod::BankTransfer | SupplierPaymentMethod::Cheque => {
            match req
                .bank_account_id
                .map(|id| tx.gl().bank_account(id))
                .transpose()?
                .flatten()
            {
                Some(bank) if bank.is_active => {
                    if req.method == SupplierPaymentMethod::Cheque {
                        check_cheque(
                            tx,
                            req,
                            &bank,
                            &mut errors,
                            &mut warnings,
                            date,
                            &mut cheque_no,
                            &mut cheque_date,
                        )?;
                    }
                }
                Some(_) => errors.push(field(
                    "bank_account_id",
                    "INACTIVE",
                    "Choose an active bank account",
                )),
                None => errors.push(field(
                    "bank_account_id",
                    "REQUIRED",
                    "Choose the bank account",
                )),
            }
        }
    }

    // The allocations: oldest first when asked, otherwise the lines given.
    let open_items: Vec<_> = tx
        .payables()
        .supplier_items(req.supplier_id)?
        .into_iter()
        .filter(|i| i.amount > 0 && open_of(i) > 0)
        .collect();
    let mut allocations = Vec::new();
    if req.auto_allocate && req.amount > 0 {
        let owed: Vec<OpenOwed> = open_items
            .iter()
            .map(|i| OpenOwed {
                entry_id: i.id,
                business_date: i.business_date.clone(),
                open: open_of(i),
            })
            .collect();
        let plan = rules::plan_oldest_first(req.amount, &owed)
            .map_err(|e| invalid("amount", "INVALID", e.to_string()))?;
        allocations = plan
            .allocations
            .iter()
            .map(|a| (a.entry_id, a.amount))
            .collect();
    } else {
        let mut seen = BTreeSet::new();
        for a in &req.allocations {
            if !seen.insert(a.entry_id) {
                errors.push(field(
                    "allocations",
                    "DUPLICATE",
                    "An item is allocated twice",
                ));
                continue;
            }
            if a.amount <= 0 {
                errors.push(field(
                    "allocations",
                    "NOT_POSITIVE",
                    "An allocation must be positive",
                ));
                continue;
            }
            match tx.payables().ap_item(a.entry_id)? {
                Some(item) if item.supplier_id != req.supplier_id => {
                    errors.push(field(
                        "allocations",
                        "CROSS_SUPPLIER",
                        "An item of another supplier cannot be paid here",
                    ));
                }
                Some(item) if item.amount <= 0 => {
                    errors.push(field(
                        "allocations",
                        "NOT_OWED",
                        "Only a supplier invoice can be paid",
                    ));
                }
                Some(item) if a.amount > open_of(&item) => {
                    errors.push(field(
                        "allocations",
                        "EXCEEDS_OPEN",
                        "An allocation cannot exceed the open amount",
                    ));
                }
                Some(_) => allocations.push((a.entry_id, a.amount)),
                None => errors.push(field("allocations", "NOT_FOUND", "An item was not found")),
            }
        }
    }
    let allocated: i64 = allocations.iter().map(|(_, a)| *a).sum();
    if allocated > req.amount {
        errors.push(field(
            "allocations",
            "EXCEEDS_AMOUNT",
            "The allocations are more than the amount paid",
        ));
    }
    let advance = req.amount - allocated;

    // Paying more than the supplier is owed becomes an advance: needs acknowledging (F12-FR-021).
    let balance = tx.payables().supplier_balance(req.supplier_id)?;
    if req.amount > balance && req.amount > 0 {
        warnings.push(warning(
            "OVERPAYMENT",
            OVERPAYMENT,
            format!("The payment is more than the supplier is owed ({balance} cents); the rest is an advance"),
            serde_json::json!({ "balance": balance, "advance": advance }),
        ));
    }

    let mut details = Vec::new();
    for (entry_id, amount) in &allocations {
        if let Some(item) = tx.payables().ap_item(*entry_id)? {
            details.push(PaymentAllocationDetail {
                entry_id: item.id,
                doc_type: item.doc_type.clone(),
                doc_no: item.doc_no.clone(),
                business_date: item.business_date.clone(),
                due_date: item.due_date.clone(),
                open_amount: open_of(&item),
                amount: *amount,
            });
        }
    }
    Ok(PaymentPlan {
        errors,
        warnings,
        allocations,
        details,
        allocated,
        advance,
        cheque_no,
        cheque_date,
        date,
    })
}

/// Checks the cheque of a cheque payment: the bank has a cheque number, a branch and a bank,
/// and the number is not a duplicate (F11-FR-002, F11-FR-008).
#[allow(clippy::too_many_arguments)]
fn check_cheque(
    tx: &dyn Tx,
    req: &SupplierPaymentRequest,
    bank: &crate::ports::BankAccountRow,
    errors: &mut Vec<FieldError>,
    warnings: &mut Vec<Warning>,
    date: DateYmd,
    cheque_no: &mut Option<String>,
    cheque_date: &mut Option<DateYmd>,
) -> AppResult<()> {
    let _ = date;
    let Some(cheque) = req.cheque.as_ref() else {
        errors.push(field(
            "cheque",
            "REQUIRED",
            "A cheque payment needs the cheque details",
        ));
        return Ok(());
    };
    if bank.bank_id.is_none() {
        errors.push(field(
            "bank_account_id",
            "NO_BANK",
            "The bank account has no bank: set it on the bank account",
        ));
    }
    let number = match cheque
        .cheque_no
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        Some(n) => n.to_string(),
        None => match bank.next_cheque_no {
            Some(n) => n.to_string(),
            None => {
                errors.push(field(
                    "cheque",
                    "NO_NUMBER",
                    "The bank account has no next cheque number",
                ));
                String::new()
            }
        },
    };
    if !number.is_empty() {
        if number.len() > 20 {
            errors.push(field(
                "cheque",
                "NUMBER_LENGTH",
                "A cheque number has at most 20 characters",
            ));
        }
        let amount = req.amount;
        if let Some(bank_id) = bank.bank_id
            && tx
                .cheques()
                .duplicate_cheque(bank_id, &number, amount, 0)?
                .is_some()
        {
            warnings.push(warning(
                "DUPLICATE_CHEQUE",
                DUPLICATE_CHEQUE,
                format!("A cheque with number {number} and this amount is already recorded"),
                serde_json::json!({ "cheque_no": number }),
            ));
        }
        *cheque_no = Some(number);
    }
    match parse_date("cheque_date", &cheque.cheque_date) {
        Ok(d) => *cheque_date = Some(d),
        Err(e) => errors.push(FieldError {
            field: "cheque_date".into(),
            line_no: None,
            code: "INVALID_DATE".into(),
            message: e.to_string(),
        }),
    }
    let branch = cheque
        .branch
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .or(bank
            .branch
            .as_deref()
            .map(str::trim)
            .filter(|b| !b.is_empty()));
    if branch.is_none() {
        errors.push(field("cheque", "NO_BRANCH", "Give the cheque's branch"));
    }
    Ok(())
}

impl App {
    /// F12-FR-010 `ap_open_items`: the owed and settling items with an open amount, as of a
    /// day (default today), for one supplier or all of them.
    pub fn ap_open_items(
        &self,
        ctx: &Ctx,
        req: ApOpenItemsRequest,
    ) -> AppResult<ApOpenItemsResponse> {
        self.authorize_any(ctx, PAY_VIEW)?;
        let as_of = match req.as_of.as_deref() {
            Some(v) => parse_date("as_of", v)?,
            None => self.clock.now().colombo_date(),
        };
        self.read(|tx| {
            let items = match req.supplier_id {
                Some(s) => tx
                    .payables()
                    .supplier_items(s)?
                    .into_iter()
                    .filter(|i| open_of(i) != 0)
                    .collect(),
                None => tx.payables().all_open_items()?,
            };
            let mut out = Vec::new();
            let mut total = 0;
            for i in items {
                if stored_date(&i.business_date)?.is_after(as_of) {
                    continue;
                }
                let open = open_of(&i);
                total += open;
                out.push(ApItem {
                    entry_id: i.id,
                    supplier_id: i.supplier_id,
                    supplier_name: supplier_name(tx, i.supplier_id)?,
                    business_date: i.business_date.clone(),
                    due_date: i.due_date.clone(),
                    doc_type: i.doc_type.clone(),
                    doc_no: i.doc_no.clone(),
                    supplier_invoice_no: i.supplier_invoice_no.clone(),
                    amount: i.amount,
                    open_amount: open,
                    status: item_status(i.amount, open).to_string(),
                });
            }
            Ok(ApOpenItemsResponse { items: out, total })
        })
    }

    /// F12 `ap_ledger`: a supplier's items oldest first, with the running balance.
    pub fn ap_ledger(&self, ctx: &Ctx, req: ApLedgerRequest) -> AppResult<ApLedgerResponse> {
        self.authorize_any(ctx, PAY_VIEW)?;
        self.read(|tx| {
            let name = supplier_name(tx, req.supplier_id)?;
            let mut running = 0;
            let mut lines = Vec::new();
            for i in tx.payables().supplier_items(req.supplier_id)? {
                running += i.amount;
                lines.push(ApLedgerLine {
                    business_date: i.business_date.clone(),
                    doc_type: i.doc_type.clone(),
                    doc_no: i.doc_no.clone(),
                    amount: i.amount,
                    balance: running,
                });
            }
            Ok(ApLedgerResponse {
                supplier_id: req.supplier_id,
                supplier_name: name,
                lines,
                balance: tx.payables().supplier_balance(req.supplier_id)?,
            })
        })
    }

    /// F12 `ap_ageing`: owed items by days past due. Settling items and advances are in
    /// the "not due" bucket, so each supplier's buckets add up to its balance.
    pub fn ap_ageing(&self, ctx: &Ctx, req: ApAgeingRequest) -> AppResult<ApAgeingResponse> {
        self.authorize_any(ctx, PAY_VIEW)?;
        let as_of = match req.as_of.as_deref() {
            Some(v) => parse_date("as_of", v)?,
            None => self.clock.now().colombo_date(),
        };
        self.read(|tx| {
            let mut rows = Vec::new();
            let mut totals = vec![0i64; 5];
            for s in tx.payables().suppliers_with_items()? {
                let mut buckets = vec![0i64; 5];
                for i in tx.payables().supplier_items(s)? {
                    if stored_date(&i.business_date)?.is_after(as_of) {
                        continue;
                    }
                    let open = open_of(&i);
                    if open == 0 {
                        continue;
                    }
                    let bucket = match (i.amount > 0, i.due_date.as_deref()) {
                        (true, Some(due)) => rules::age_bucket(stored_date(due)?, as_of),
                        _ => AgeBucket::NotDue,
                    };
                    buckets[bucket.index()] += open;
                }
                let total: i64 = buckets.iter().sum();
                if total == 0 {
                    continue;
                }
                for (t, b) in totals.iter_mut().zip(&buckets) {
                    *t += b;
                }
                rows.push(ApAgeingRow {
                    supplier_id: s,
                    supplier_name: supplier_name(tx, s)?,
                    buckets,
                    total,
                });
            }
            Ok(ApAgeingResponse {
                as_of: as_of.format(),
                rows,
                total: totals.iter().sum(),
                totals,
            })
        })
    }

    /// F12 `ap_balances`: each supplier's balance (positive = owed), and the total that
    /// equals the payables control account (IC-4).
    pub fn ap_balances(&self, ctx: &Ctx, req: ApBalancesRequest) -> AppResult<ApBalancesResponse> {
        self.authorize_any(ctx, PAY_VIEW)?;
        self.read(|tx| {
            let mut rows = Vec::new();
            let mut total = 0;
            for s in tx.payables().suppliers_with_items()? {
                let balance = tx.payables().supplier_balance(s)?;
                if balance == 0 && !req.include_zero {
                    continue;
                }
                total += balance;
                rows.push(ApBalanceRow {
                    supplier_id: s,
                    supplier_name: supplier_name(tx, s)?,
                    balance,
                });
            }
            Ok(ApBalancesResponse { rows, total })
        })
    }

    /// F12-FR-024 `ap_payment_proposal`: owed items due on or before a day, oldest due
    /// first, each suggested for its whole open amount.
    pub fn ap_payment_proposal(
        &self,
        ctx: &Ctx,
        req: ApPaymentProposalRequest,
    ) -> AppResult<ApPaymentProposalResponse> {
        self.authorize_any(ctx, PAY_VIEW)?;
        let by = parse_date("due_by", &req.due_by)?;
        self.read(|tx| {
            let items = match req.supplier_id {
                Some(s) => tx.payables().supplier_items(s)?,
                None => tx.payables().all_open_items()?,
            };
            let mut due_items: Vec<_> = items
                .into_iter()
                .filter(|i| i.amount > 0 && open_of(i) > 0)
                .filter_map(|i| {
                    let due = i
                        .due_date
                        .clone()
                        .unwrap_or_else(|| i.business_date.clone());
                    stored_date(&due)
                        .ok()
                        .filter(|d| !d.is_after(by))
                        .map(|d| (d, i))
                })
                .collect();
            due_items.sort_by(|a, b| a.0.format().cmp(&b.0.format()).then(a.1.id.cmp(&b.1.id)));
            let mut lines = Vec::new();
            let mut total = 0;
            for (due, i) in due_items {
                let open = open_of(&i);
                total += open;
                lines.push(ApProposalLine {
                    entry_id: i.id,
                    supplier_id: i.supplier_id,
                    supplier_name: supplier_name(tx, i.supplier_id)?,
                    doc_no: i.doc_no.clone(),
                    due_date: due.format(),
                    open_amount: open,
                    suggested_amount: open,
                });
            }
            Ok(ApPaymentProposalResponse { lines, total })
        })
    }

    /// F12-FR-020 `supplier_payment_validate`: the checks of a payment, without posting.
    pub fn supplier_payment_validate(
        &self,
        ctx: &Ctx,
        req: SupplierPaymentRequest,
    ) -> AppResult<SupplierPaymentValidateResponse> {
        let actor = self.authorize(ctx, Some(PAYABLES_PAYMENT))?;
        self.read(|tx| {
            let plan = check_payment(self, tx, &actor, &req)?;
            Ok(SupplierPaymentValidateResponse {
                errors: plan.errors,
                warnings: plan.warnings,
                allocations: plan.details,
                allocated_total: plan.allocated,
                advance_amount: plan.advance,
            })
        })
    }

    /// F12-FR-020 `supplier_payment_post`: posts a payment `SP-`. Dr Accounts payable, Cr
    /// cash or bank. A cheque payment issues a cheque (F11-FR-008). The payment's item
    /// settles the allocated invoices, and the rest is an advance.
    pub fn supplier_payment_post(
        &self,
        ctx: &Ctx,
        req: SupplierPaymentRequest,
    ) -> AppResult<SupplierPaymentPostResponse> {
        let actor = self.authorize(ctx, Some(PAYABLES_PAYMENT))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "supplier_payment_post",
                actor.user_id,
                &at,
                || post_payment(self, tx, ctx, &actor, &req, &at),
            )
        })
    }

    /// F12-FR-023 `supplier_payment_reverse`: unallocates a payment, cancels its cheque if
    /// it is not cleared, and reverses its journal. Refused once the cheque is cleared.
    pub fn supplier_payment_reverse(
        &self,
        ctx: &Ctx,
        req: SupplierPaymentReverseRequest,
    ) -> AppResult<SupplierPaymentDetail> {
        let actor = self.authorize(ctx, Some(PAYABLES_ADJUST))?;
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
        self.write(|tx| {
            let mut p = payment_row(tx, req.payment_id)?;
            if p.status != "POSTED" {
                return Err(AppError::conflict("This payment is already reversed"));
            }
            // An issued cheque that is already cleared cannot be taken back (F12-FR-023).
            if let Some(cheque_id) = p.cheque_id {
                let cheque = tx
                    .cheques()
                    .cheque_record(cheque_id)?
                    .ok_or_else(|| AppError::internal("payment cheque not found"))?;
                match cheque.status.as_str() {
                    "ISSUED" => {}
                    "CLEARED" => {
                        return Err(AppError::conflict(
                            "The cheque of this payment has cleared. The payment cannot be reversed",
                        )
                        .with_details(serde_json::json!({ "reason": "CHEQUE_CLEARED" })));
                    }
                    other => {
                        return Err(AppError::conflict(format!("The cheque of this payment is {other}"))
                            .with_details(serde_json::json!({ "reason": "CHEQUE_STATE" })));
                    }
                }
                let from = ChequeStatus::parse(&cheque.status)
                    .ok_or_else(|| AppError::internal("unknown cheque status"))?;
                let to = sl_domain::cheques::next_status(from, ChequeStep::Cancel)
                    .map_err(|e| AppError::conflict(e.to_string()))?;
                tx.cheques().set_cheque_state(&crate::ports::ChequeStateUpdate {
                    id: cheque_id,
                    status: to.as_str(),
                    deposit_id: None,
                    bank_account_id: None,
                    cleared_date: None,
                    return_reason: None,
                    charges: None,
                    at: &at,
                    by: actor.user_id,
                })?;
                tx.cheques().insert_cheque_event(&crate::ports::NewChequeEvent {
                    cheque_id,
                    event: "CANCELLED",
                    business_date: &today.format(),
                    at: &at,
                    by: actor.user_id,
                    deposit_id: None,
                    journal_entry_id: None,
                    ar_entry_id: None,
                    return_reason: None,
                    charges: 0,
                    recovered: None,
                    reason: Some(reason.as_str()),
                })?;
            }

            // The journal of the payment, reversed (F16).
            let original = p
                .journal_entry_id
                .ok_or_else(|| AppError::internal("payment has no journal"))?;
            let entry = tx
                .gl()
                .entry(original)?
                .ok_or_else(|| AppError::internal("payment journal not found"))?;
            let reversed = ledger::reverse_entry(tx, &entry, today, &reason, actor.user_id, &at)?;

            // The payables side: a void item (owed again) settled against the payment's item,
            // and each allocation undone. The ledger stays append-only (rule 3).
            let entry_id = p
                .ledger_entry_id
                .ok_or_else(|| AppError::internal("payment has no ledger item"))?;
            let void = tx.payables().insert_ap_item(&NewApEntry {
                supplier_id: p.supplier_id,
                business_date: &today.format(),
                due_date: Some(&today.format()),
                doc_type: "SUPPLIER_PAYMENT_VOID",
                doc_id: p.id,
                doc_no: &p.number,
                supplier_invoice_no: None,
                amount: p.amount,
                at: &at,
                by: actor.user_id,
            })?;
            for a in tx
                .payables()
                .ap_allocations_by_source("SUPPLIER_PAYMENT", p.id)?
            {
                tx.payables().insert_ap_allocation(&NewApAllocation {
                    owed_entry_id: a.owed_entry_id,
                    settle_entry_id: a.settle_entry_id,
                    amount: -a.amount,
                    source_type: "SUPPLIER_PAYMENT_VOID",
                    source_id: p.id,
                    business_date: &today.format(),
                    at: &at,
                    by: actor.user_id,
                })?;
            }
            tx.payables().insert_ap_allocation(&NewApAllocation {
                owed_entry_id: void,
                settle_entry_id: entry_id,
                amount: p.amount,
                source_type: "SUPPLIER_PAYMENT_VOID",
                source_id: p.id,
                business_date: &today.format(),
                at: &at,
                by: actor.user_id,
            })?;

            p.status = "REVERSED".to_string();
            p.reversal_entry_id = Some(void);
            p.reversal_journal_entry_id = Some(reversed.entry_id);
            p.reversal_reason = Some(reason.clone());
            p.reversed_at = Some(at.clone());
            p.reversed_by = Some(actor.user_id);
            tx.payables().save_payment(&p)?;
            audit_row(self, tx, ctx, &actor, (PAYMENT_ENTITY, p.id, &p.number), "supplier_payment.reversed", format!("Reversed {}: {reason}", p.number))?;
            payment_detail(tx, &payment_row(tx, p.id)?)
        })
    }

    /// F12-FR-022 `supplier_payment_print`: the payment voucher with its allocations and
    /// signature lines, as text. Each print counts a copy.
    pub fn supplier_payment_print(
        &self,
        ctx: &Ctx,
        req: SupplierPaymentIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        let actor = self.authorize_any(ctx, PAY_VIEW)?;
        let company = self
            .read(|tx| tx.company().get())?
            .map(|c| c.business_name)
            .unwrap_or_default();
        let at = self.now_iso();
        self.write(|tx| {
            let mut p = payment_row(tx, req.payment_id)?;
            p.printed_count += 1;
            tx.payables().save_payment(&p)?;
            tx.print_log().insert(&NewPrintLog {
                doc_type: "SUPPLIER_PAYMENT",
                doc_id: Some(p.id),
                template_id: None,
                template_version: None,
                printer_profile_id: None,
                user_id: actor.user_id,
                copy_no: p.printed_count,
                is_reprint: p.printed_count > 1,
                at: &at,
                status: "OK",
                error: None,
            })?;
            let d = payment_detail(tx, &p)?;
            let mut content = format!(
                "{company}\nPAYMENT VOUCHER {}   {}\n",
                d.number, d.business_date
            );
            if d.status == "REVERSED" {
                content.push_str("*** REVERSED ***\n");
            } else if p.printed_count > 1 {
                content.push_str(&format!("*** COPY {} ***\n", p.printed_count));
            }
            content.push_str(&format!("Paid to: {}\n", d.supplier_name));
            content.push_str(&format!("Method: {}\n", d.method));
            if let Some(no) = &d.cheque_no {
                content.push_str(&format!("Cheque no: {no}\n"));
            }
            content.push_str("----------------------------------------\n");
            for a in &d.allocations {
                content.push_str(&format!(
                    "{:<14} {:<12} {:>14}\n",
                    a.doc_no,
                    a.business_date,
                    crate::cheques::money(a.amount)
                ));
            }
            content.push_str(&format!(
                "{:<28} {:>14}\n",
                "Advance",
                crate::cheques::money(d.advance_amount)
            ));
            content.push_str(&format!(
                "{:<28} {:>14}\n",
                "Total paid",
                crate::cheques::money(d.amount)
            ));
            content.push_str("\n\nPrepared by ______________   Approved by ______________\n");
            content.push_str("Received by ______________\n");
            Ok(DocumentTextResponse {
                content,
                copy_no: p.printed_count,
            })
        })
    }

    /// F12-FR-012 `supplier_bill_post`: a non-stock supplier bill (transport, services) posted
    /// to expense accounts against payables. Dr the lines' accounts, Cr Accounts payable.
    pub fn supplier_bill_post(
        &self,
        ctx: &Ctx,
        req: SupplierBillPostRequest,
    ) -> AppResult<SupplierBillPostResponse> {
        let actor = self.authorize(ctx, Some(PAYABLES_ADJUST))?;
        let at = self.now_iso();
        let client_request_id = req.client_request_id.clone();
        self.write(|tx| {
            idempotent(
                tx,
                &client_request_id,
                "supplier_bill_post",
                actor.user_id,
                &at,
                || post_bill(self, tx, ctx, &actor, &req, &at),
            )
        })
    }

    /// F12-FR-030/031 `supplier_note_post`: a supplier credit note (reduces what is owed,
    /// allocated to the invoices its lines name) or debit note (increases it).
    pub fn supplier_note_post(
        &self,
        ctx: &Ctx,
        req: SupplierNotePostRequest,
    ) -> AppResult<SupplierNotePostResponse> {
        let actor = self.authorize(ctx, Some(PAYABLES_ADJUST))?;
        let at = self.now_iso();
        let client_request_id = req.client_request_id.clone();
        self.write(|tx| {
            idempotent(
                tx,
                &client_request_id,
                "supplier_note_post",
                actor.user_id,
                &at,
                || post_note(self, tx, ctx, &actor, &req, &at),
            )
        })
    }
}

fn method_text(m: SupplierPaymentMethod) -> &'static str {
    match m {
        SupplierPaymentMethod::Cash => "CASH",
        SupplierPaymentMethod::Cheque => "CHEQUE",
        SupplierPaymentMethod::BankTransfer => "BANK_TRANSFER",
    }
}

/// Post a payment (the body of `supplier_payment_post`, inside its transaction).
fn post_payment(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    req: &SupplierPaymentRequest,
    at: &str,
) -> AppResult<SupplierPaymentPostResponse> {
    let plan = check_payment(app, tx, actor, req)?;
    if !plan.errors.is_empty() {
        return Err(
            AppError::new(ErrorCode::Validation, "The payment cannot be posted yet")
                .with_details(serde_json::json!({ "errors": plan.errors })),
        );
    }
    let unacked: Vec<Warning> = plan
        .warnings
        .iter()
        .filter(|w| !req.acknowledged_warnings.contains(&w.key))
        .cloned()
        .collect();
    if !unacked.is_empty() {
        return Err(
            AppError::new(ErrorCode::Validation, "Please acknowledge the warnings")
                .with_details(serde_json::json!({ "warnings": unacked })),
        );
    }
    let supplier = tx
        .suppliers()
        .get(req.supplier_id)?
        .ok_or_else(|| AppError::not_found("Supplier not found"))?;
    let date = plan.date;
    let date_text = date.format();
    let number = allocate_number(tx, "SP", date.to_time().year())?;

    // The money out: a cash account, or a bank account (and an issued cheque).
    let (cash_account_id, bank_account_id, cash_gl, cheque_id) = match req.method {
        SupplierPaymentMethod::Cash => {
            let id = req.cash_account_id.unwrap_or_default();
            let gl = tx
                .gl()
                .cash_account(id)?
                .ok_or_else(|| AppError::not_found("Cash account not found"))?
                .gl_account_id;
            (Some(id), None, gl, None)
        }
        SupplierPaymentMethod::BankTransfer | SupplierPaymentMethod::Cheque => {
            let id = req.bank_account_id.unwrap_or_default();
            let bank = tx
                .gl()
                .bank_account(id)?
                .ok_or_else(|| AppError::not_found("Bank account not found"))?;
            let cheque_id = if req.method == SupplierPaymentMethod::Cheque {
                let cheque = req
                    .cheque
                    .as_ref()
                    .ok_or_else(|| invalid("cheque", "REQUIRED", "Give the cheque details"))?;
                let no = plan
                    .cheque_no
                    .clone()
                    .ok_or_else(|| invalid("cheque", "NO_NUMBER", "The cheque has no number"))?;
                let cdate = plan
                    .cheque_date
                    .ok_or_else(|| invalid("cheque_date", "REQUIRED", "Give the cheque date"))?;
                let branch = cheque
                    .branch
                    .as_deref()
                    .map(str::trim)
                    .filter(|b| !b.is_empty())
                    .map(str::to_string)
                    .or_else(|| bank.branch.clone())
                    .unwrap_or_default();
                let bank_id = bank.bank_id.ok_or_else(|| {
                    invalid("bank_account_id", "NO_BANK", "The bank account has no bank")
                })?;
                let cheque_date_text = cdate.format();
                let issued = tx.cheques().insert_issued_cheque(&NewIssuedCheque {
                    supplier_id: supplier.id,
                    payee: &supplier.name,
                    bank_id,
                    bank_account_id: bank.id,
                    branch: &branch,
                    cheque_no: &no,
                    cheque_date: &cheque_date_text,
                    amount: req.amount,
                    source_id: None,
                    at,
                    by: actor.user_id,
                })?;
                // The next number advances when the cheque took the bank's next number.
                if req
                    .cheque
                    .as_ref()
                    .and_then(|c| c.cheque_no.as_deref())
                    .is_none_or(|n| n.trim().is_empty())
                    && let Some(next) = bank.next_cheque_no
                {
                    tx.gl().update_bank_account(
                        bank.id,
                        &BankAccountFields {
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
                }
                Some(issued)
            } else {
                None
            };
            (None, Some(id), bank.gl_account_id, cheque_id)
        }
    };

    let payment_id = tx.payables().insert_payment(&NewSupplierPayment {
        number: &number,
        business_date: &date_text,
        supplier_id: supplier.id,
        supplier_name: &supplier.name,
        method: method_text(req.method),
        cash_account_id,
        bank_account_id,
        cheque_id,
        amount: req.amount,
        allocated_total: plan.allocated,
        advance_amount: plan.advance,
        notes: req
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
        client_request_id: &req.client_request_id,
        at,
        by: actor.user_id,
    })?;

    // The payables item: a settling item for the whole amount (F12-FR-020).
    let item = tx.payables().insert_ap_item(&NewApEntry {
        supplier_id: supplier.id,
        business_date: &date_text,
        due_date: None,
        doc_type: "SUPPLIER_PAYMENT",
        doc_id: payment_id,
        doc_no: &number,
        supplier_invoice_no: None,
        amount: -req.amount,
        at,
        by: actor.user_id,
    })?;
    for (owed, amount) in &plan.allocations {
        tx.payables().insert_ap_allocation(&NewApAllocation {
            owed_entry_id: *owed,
            settle_entry_id: item,
            amount: *amount,
            source_type: "SUPPLIER_PAYMENT",
            source_id: payment_id,
            business_date: &date_text,
            at,
            by: actor.user_id,
        })?;
    }

    // Dr Accounts payable (party: the supplier), Cr cash or bank (F12 §8).
    let mut debit = PostLine::debit(event("PAYMENT.SUPPLIER"), Money(req.amount));
    debit.party = Some(("SUPPLIER".to_string(), supplier.id));
    let lines = vec![
        debit,
        PostLine::credit(LineAccount::Id(cash_gl), Money(req.amount)),
    ];
    let journal = inventory::post_journal(
        tx,
        date,
        auto_narration("Supplier payment", &number, Some(supplier.name.as_str())),
        Source {
            source_type: "SUPPLIER_PAYMENT",
            source_id: Some(payment_id),
            source_line_id: None,
        },
        lines,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a payment must post a journal"))?;

    let mut row = payment_row(tx, payment_id)?;
    row.ledger_entry_id = Some(item);
    row.journal_entry_id = Some(journal.entry_id);
    tx.payables().save_payment(&row)?;
    audit_row(
        app,
        tx,
        ctx,
        actor,
        (PAYMENT_ENTITY, payment_id, &number),
        "supplier_payment.posted",
        format!("Posted {number}: {} cents", req.amount),
    )?;
    let detail = payment_detail(tx, &payment_row(tx, payment_id)?)?;
    Ok(SupplierPaymentPostResponse {
        payment: detail,
        warnings: plan.warnings,
    })
}

/// Post a supplier bill (the body of `supplier_bill_post`).
fn post_bill(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    req: &SupplierBillPostRequest,
    at: &str,
) -> AppResult<SupplierBillPostResponse> {
    let date = document_date(app, actor, "business_date", req.business_date.as_deref())?;
    let invoice = req.supplier_invoice_no.trim().to_string();
    if invoice.is_empty() {
        return Err(invalid(
            "supplier_invoice_no",
            "REQUIRED",
            "Give the supplier's invoice number",
        ));
    }
    let supplier = tx
        .suppliers()
        .get(req.supplier_id)?
        .ok_or_else(|| AppError::not_found("Supplier not found"))?;
    if !supplier.is_active {
        return Err(invalid(
            "supplier_id",
            "INACTIVE",
            "This supplier is inactive",
        ));
    }
    let mut warnings = Vec::new();
    if let Some(number) = tx.payables().bill_for_invoice(supplier.id, &invoice)? {
        warnings.push(warning(
            "DUPLICATE_SUPPLIER_INVOICE",
            DUPLICATE_INVOICE,
            format!("Supplier invoice {invoice} is already recorded as {number}"),
            serde_json::json!({ "bill": number }),
        ));
    }
    if let Some(number) = tx
        .purchasing()
        .duplicate_invoice(supplier.id, &invoice, 0)?
    {
        warnings.push(warning(
            "DUPLICATE_SUPPLIER_INVOICE",
            DUPLICATE_INVOICE,
            format!("Supplier invoice {invoice} is already recorded on GRN {number}"),
            serde_json::json!({ "grn": number }),
        ));
    }
    let unacked: Vec<Warning> = warnings
        .iter()
        .filter(|w| !req.acknowledged_warnings.contains(&w.key))
        .cloned()
        .collect();
    if !unacked.is_empty() {
        return Err(
            AppError::new(ErrorCode::Validation, "Please acknowledge the warnings")
                .with_details(serde_json::json!({ "warnings": unacked })),
        );
    }
    if req.lines.is_empty() {
        return Err(invalid(
            "lines",
            "REQUIRED",
            "A bill needs at least one line",
        ));
    }
    let amounts: Vec<i64> = req.lines.iter().map(|l| l.amount).collect();
    let total =
        rules::lines_total(&amounts).map_err(|e| invalid("lines", "INVALID", e.to_string()))?;
    let due = match req.due_date.as_deref() {
        Some(v) => parse_date("due_date", v)?,
        None => rules::due_date(date, supplier.terms_days)
            .map_err(|e| invalid("due_date", "INVALID", e.to_string()))?,
    };
    let mut resolved = Vec::new();
    for (i, l) in req.lines.iter().enumerate() {
        if l.description.trim().is_empty() {
            return Err(invalid(
                "lines",
                "REQUIRED",
                "Every line needs a description",
            ));
        }
        let acct = tx
            .gl()
            .account(l.gl_account_id)?
            .filter(|a| a.is_active && !a.is_control)
            .ok_or_else(|| {
                invalid(
                    "lines",
                    "ACCOUNT",
                    "Each line needs an active, non-control expense account",
                )
            })?;
        resolved.push((
            i as i64 + 1,
            l.description.trim().to_string(),
            acct.id,
            acct.code.clone(),
            l.amount,
        ));
    }

    let number = allocate_number(tx, "SB", date.to_time().year())?;
    let date_text = date.format();
    let due_text = due.format();
    let bill_id = tx.payables().insert_bill(&NewSupplierBill {
        number: &number,
        business_date: &date_text,
        due_date: &due_text,
        supplier_id: supplier.id,
        supplier_name: &supplier.name,
        supplier_invoice_no: &invoice,
        total,
        notes: req
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
        client_request_id: &req.client_request_id,
        at,
        by: actor.user_id,
    })?;
    for (no, desc, gl, _, amount) in &resolved {
        tx.payables().insert_bill_line(
            bill_id,
            &NewSupplierLine {
                line_no: *no,
                owed_entry_id: None,
                description: desc,
                gl_account_id: *gl,
                amount: *amount,
            },
        )?;
    }
    let item = tx.payables().insert_ap_item(&NewApEntry {
        supplier_id: supplier.id,
        business_date: &date_text,
        due_date: Some(&due_text),
        doc_type: "SUPPLIER_BILL",
        doc_id: bill_id,
        doc_no: &number,
        supplier_invoice_no: Some(&invoice),
        amount: total,
        at,
        by: actor.user_id,
    })?;

    let mut lines: Vec<PostLine> = resolved
        .iter()
        .map(|(_, desc, gl, _, amount)| {
            PostLine::debit(LineAccount::Id(*gl), Money(*amount)).described(desc.clone())
        })
        .collect();
    let mut credit = PostLine::credit(event("SUPPLIER.PAYABLE"), Money(total));
    credit.party = Some(("SUPPLIER".to_string(), supplier.id));
    lines.push(credit);
    let journal = inventory::post_journal(
        tx,
        date,
        auto_narration("Supplier bill", &number, Some(supplier.name.as_str())),
        Source {
            source_type: "SUPPLIER_BILL",
            source_id: Some(bill_id),
            source_line_id: None,
        },
        lines,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a bill must post a journal"))?;

    let mut header = tx
        .payables()
        .bill(bill_id)?
        .ok_or_else(|| AppError::internal("bill not found"))?;
    header.ap_entry_id = Some(item);
    header.journal_entry_id = Some(journal.entry_id);
    tx.payables().save_bill(&header)?;
    audit_row(
        app,
        tx,
        ctx,
        actor,
        (BILL_ENTITY, bill_id, &number),
        "supplier_bill.posted",
        format!("Posted {number}: {total} cents"),
    )?;

    let bill = tx
        .payables()
        .bill(bill_id)?
        .ok_or_else(|| AppError::internal("bill not found"))?;
    Ok(SupplierBillPostResponse {
        bill: bill_detail(tx, &bill)?,
        warnings,
    })
}

fn bill_detail(tx: &dyn Tx, b: &SupplierBillRow) -> AppResult<SupplierBillDetail> {
    let lines = tx
        .payables()
        .bill_lines(b.id)?
        .into_iter()
        .map(|l| SupplierBillLineDetail {
            line_no: l.line_no,
            description: l.description,
            gl_account_id: l.gl_account_id,
            gl_account_code: l.gl_account_code,
            amount: l.amount,
        })
        .collect();
    Ok(SupplierBillDetail {
        id: b.id,
        number: b.number.clone(),
        business_date: b.business_date.clone(),
        due_date: b.due_date.clone(),
        supplier_id: b.supplier_id,
        supplier_name: b.supplier_name.clone(),
        supplier_invoice_no: b.supplier_invoice_no.clone(),
        total: b.total,
        lines,
        notes: b.notes.clone(),
        journal_number: journal_number(tx, b.journal_entry_id)?,
    })
}

/// Post a supplier note (the body of `supplier_note_post`).
fn post_note(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    req: &SupplierNotePostRequest,
    at: &str,
) -> AppResult<SupplierNotePostResponse> {
    let date = document_date(app, actor, "business_date", req.business_date.as_deref())?;
    let reason = req.reason.trim().to_string();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(invalid(
            "reason",
            "REQUIRED",
            "Give a reason of up to 200 characters",
        ));
    }
    let supplier = tx
        .suppliers()
        .get(req.supplier_id)?
        .ok_or_else(|| AppError::not_found("Supplier not found"))?;
    if req.lines.is_empty() {
        return Err(invalid(
            "lines",
            "REQUIRED",
            "A note needs at least one line",
        ));
    }
    let kind_text = match req.kind {
        SupplierNoteKind::Credit => "CREDIT",
        SupplierNoteKind::Debit => "DEBIT",
    };
    // A credit note defaults its account to Discount received (F12-FR-030).
    let discount_account = tx.gl().posting_account("DISCOUNT.RECEIVED", None)?;

    struct Resolved {
        line_no: i64,
        owed: Option<i64>,
        description: String,
        gl: i64,
        amount: i64,
    }
    let mut resolved: Vec<Resolved> = Vec::new();
    let mut claimed: BTreeMap<i64, i64> = BTreeMap::new();
    for (i, l) in req.lines.iter().enumerate() {
        let description = l.description.trim().to_string();
        if description.is_empty() {
            return Err(invalid(
                "lines",
                "REQUIRED",
                "Every line needs a description",
            ));
        }
        let gl_id = match (l.gl_account_id, kind_text) {
            (Some(id), _) => id,
            (None, "CREDIT") => discount_account.ok_or_else(|| {
                invalid(
                    "lines",
                    "NO_ACCOUNT",
                    "Choose the account for the note line: no Discount received account is mapped",
                )
            })?,
            (None, _) => {
                return Err(invalid(
                    "lines",
                    "REQUIRED",
                    "A debit note line needs a GL account",
                ));
            }
        };
        let acct = tx
            .gl()
            .account(gl_id)?
            .filter(|a| a.is_active && !a.is_control)
            .ok_or_else(|| {
                invalid(
                    "lines",
                    "ACCOUNT",
                    "Each line needs an active, non-control account",
                )
            })?;
        let (owed, amount) = match (kind_text, l.owed_entry_id) {
            ("CREDIT", Some(entry)) => {
                let item = tx
                    .payables()
                    .ap_item(entry)?
                    .filter(|i| i.supplier_id == supplier.id && i.amount > 0)
                    .ok_or_else(|| {
                        invalid(
                            "lines",
                            "NOT_OWED",
                            "A credit note line applies to an invoice of this supplier",
                        )
                    })?;
                let open = open_of(&item);
                let amount = match (l.amount, l.percent_bp) {
                    (Some(a), None) => a,
                    (None, Some(bp)) => rules::percent_of(open, bp),
                    _ => {
                        return Err(invalid(
                            "lines",
                            "AMOUNT",
                            "Give an amount or a percentage, not both",
                        ));
                    }
                };
                let total_claimed = claimed.get(&entry).copied().unwrap_or(0) + amount;
                if amount <= 0 || total_claimed > open {
                    return Err(invalid(
                        "lines",
                        "EXCEEDS_OPEN",
                        "A credit note cannot exceed the invoice's open amount",
                    ));
                }
                claimed.insert(entry, total_claimed);
                (Some(entry), amount)
            }
            ("CREDIT", None) => match (l.amount, l.percent_bp) {
                (Some(a), None) => (None, a),
                _ => {
                    return Err(invalid(
                        "lines",
                        "AMOUNT",
                        "A credit note line without an invoice takes an amount",
                    ));
                }
            },
            (_, Some(_)) => {
                return Err(invalid(
                    "lines",
                    "AMOUNT",
                    "A percentage applies to a credit note line on an invoice",
                ));
            }
            (_, None) if l.owed_entry_id.is_some() => {
                return Err(invalid(
                    "lines",
                    "NOT_CREDIT",
                    "Only a credit note applies to an invoice",
                ));
            }
            (_, None) => match l.amount {
                Some(a) => (None, a),
                None => return Err(invalid("lines", "AMOUNT", "Give the amount of the line")),
            },
        };
        if amount <= 0 {
            return Err(invalid(
                "lines",
                "NOT_POSITIVE",
                "A line amount must be positive",
            ));
        }
        resolved.push(Resolved {
            line_no: i as i64 + 1,
            owed,
            description,
            gl: acct.id,
            amount,
        });
    }
    let amounts: Vec<i64> = resolved.iter().map(|r| r.amount).collect();
    let total =
        rules::lines_total(&amounts).map_err(|e| invalid("lines", "INVALID", e.to_string()))?;

    let series = if kind_text == "CREDIT" { "SCN" } else { "SDN" };
    let number = allocate_number(tx, series, date.to_time().year())?;
    let date_text = date.format();
    let note_id = tx.payables().insert_note(&NewSupplierNote {
        number: &number,
        kind: kind_text,
        business_date: &date_text,
        supplier_id: supplier.id,
        supplier_name: &supplier.name,
        reason: &reason,
        total,
        client_request_id: &req.client_request_id,
        at,
        by: actor.user_id,
    })?;
    for r in &resolved {
        tx.payables().insert_note_line(
            note_id,
            &NewSupplierLine {
                line_no: r.line_no,
                owed_entry_id: r.owed,
                description: &r.description,
                gl_account_id: r.gl,
                amount: r.amount,
            },
        )?;
    }

    // A credit note settles its invoices; a debit note is a new owed item.
    let is_credit = kind_text == "CREDIT";
    let due = if is_credit {
        None
    } else {
        Some(
            rules::due_date(date, supplier.terms_days)
                .map_err(|e| invalid("business_date", "INVALID", e.to_string()))?
                .format(),
        )
    };
    let item = tx.payables().insert_ap_item(&NewApEntry {
        supplier_id: supplier.id,
        business_date: &date_text,
        due_date: due.as_deref(),
        doc_type: if is_credit {
            "SUPPLIER_CREDIT_NOTE"
        } else {
            "SUPPLIER_DEBIT_NOTE"
        },
        doc_id: note_id,
        doc_no: &number,
        supplier_invoice_no: None,
        amount: if is_credit { -total } else { total },
        at,
        by: actor.user_id,
    })?;
    if is_credit {
        for r in &resolved {
            if let Some(owed) = r.owed {
                tx.payables().insert_ap_allocation(&NewApAllocation {
                    owed_entry_id: owed,
                    settle_entry_id: item,
                    amount: r.amount,
                    source_type: "SUPPLIER_NOTE",
                    source_id: note_id,
                    business_date: &date_text,
                    at,
                    by: actor.user_id,
                })?;
            }
        }
    }

    // Credit: Dr Accounts payable, Cr the line accounts. Debit: Dr the line accounts, Cr payable.
    let mut lines = Vec::new();
    if is_credit {
        let mut d = PostLine::debit(event("PAYMENT.SUPPLIER"), Money(total));
        d.party = Some(("SUPPLIER".to_string(), supplier.id));
        lines.push(d);
        for r in &resolved {
            lines.push(
                PostLine::credit(LineAccount::Id(r.gl), Money(r.amount))
                    .described(r.description.clone()),
            );
        }
    } else {
        for r in &resolved {
            lines.push(
                PostLine::debit(LineAccount::Id(r.gl), Money(r.amount))
                    .described(r.description.clone()),
            );
        }
        let mut c = PostLine::credit(event("SUPPLIER.PAYABLE"), Money(total));
        c.party = Some(("SUPPLIER".to_string(), supplier.id));
        lines.push(c);
    }
    let journal = inventory::post_journal(
        tx,
        date,
        auto_narration(
            if is_credit {
                "Supplier credit note"
            } else {
                "Supplier debit note"
            },
            &number,
            Some(supplier.name.as_str()),
        ),
        Source {
            source_type: "SUPPLIER_NOTE",
            source_id: Some(note_id),
            source_line_id: None,
        },
        lines,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a note must post a journal"))?;

    let mut header = tx
        .payables()
        .note(note_id)?
        .ok_or_else(|| AppError::internal("note not found"))?;
    header.ap_entry_id = Some(item);
    header.journal_entry_id = Some(journal.entry_id);
    tx.payables().save_note(&header)?;
    audit_row(
        app,
        tx,
        ctx,
        actor,
        (NOTE_ENTITY, note_id, &number),
        "supplier_note.posted",
        format!("Posted {number}: {total} cents"),
    )?;

    let note = tx
        .payables()
        .note(note_id)?
        .ok_or_else(|| AppError::internal("note not found"))?;
    Ok(SupplierNotePostResponse {
        note: note_detail(tx, &note)?,
        warnings: Vec::new(),
    })
}

fn note_detail(tx: &dyn Tx, n: &SupplierNoteRow) -> AppResult<SupplierNoteDetail> {
    let mut lines = Vec::new();
    for l in tx.payables().note_lines(n.id)? {
        let invoice_no = match l.owed_entry_id {
            Some(e) => tx.payables().ap_item(e)?.map(|i| i.doc_no),
            None => None,
        };
        lines.push(SupplierNoteLineDetail {
            line_no: l.line_no,
            owed_entry_id: l.owed_entry_id,
            invoice_no,
            description: l.description,
            gl_account_id: l.gl_account_id,
            gl_account_code: l.gl_account_code,
            amount: l.amount,
        });
    }
    Ok(SupplierNoteDetail {
        id: n.id,
        number: n.number.clone(),
        kind: n.kind.clone(),
        business_date: n.business_date.clone(),
        supplier_id: n.supplier_id,
        supplier_name: n.supplier_name.clone(),
        reason: n.reason.clone(),
        total: n.total,
        lines,
        journal_number: journal_number(tx, n.journal_entry_id)?,
    })
}
