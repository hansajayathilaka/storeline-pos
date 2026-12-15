//! F10 receivables: receipts (F10-FR-020..026), applying credits (F10-FR-025), open items,
//! the customer ledger, statements, ageing and balances (F10-FR-010..012, FR-040..042).
//!
//! The ledger is `ar_entries` (+ debit, − credit) and `ar_allocations`. Balance = Σ
//! amounts = Σ open amounts (F10-BR-001), and the receivables control account must
//! agree (IC-3). Every receipt posts in one transaction: the receipt and its tenders,
//! the cheques, the ledger entry and allocations, the journal and the audit row.
//! Reversal does not delete anything: it posts the reversing journal, reverses the
//! allocations and posts a RECEIPT_VOID entry.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::document_date;
use crate::inventory;
use crate::ledger::{self, LineAccount, PostLine, auto_narration};
use crate::number_series::allocate_number;
use crate::ports::{
    ArEntryRow, ArOpenRow, NewArAllocation, NewArEntry, NewCheque, NewReceipt, NewReceiptTender,
    ReceiptRow, ReceiptTenderRow, Tx,
};
use crate::sales_return::apply_pair;
use sl_contract::ErrorCode;
use sl_contract::common::{FieldError, Warning};
use sl_contract::dto::{
    AgeingBasis, AgeingRow, ArAgeingRequest, ArAgeingResponse, ArApplyCreditsRequest,
    ArApplyCreditsResponse, ArBalanceRow, ArBalancesRequest, ArBalancesResponse,
    ArCreditAllocationInput, ArItem, ArItemStatus, ArLedgerLine, ArLedgerRequest, ArLedgerResponse,
    ArOpenItemsRequest, ArOpenItemsResponse, ArStatementRequest, ArStatementResponse,
    DocumentTextResponse, ReceiptAllocationDetail, ReceiptDetail, ReceiptIdRequest,
    ReceiptPostResponse, ReceiptRequest, ReceiptReverseRequest, ReceiptTenderDetail,
    ReceiptTenderKind, ReceiptValidateResponse,
};
use sl_contract::permissions::{
    RECEIVABLES_ADJUST, RECEIVABLES_RECEIPT, RECEIVABLES_RECEIPT_DISCOUNT,
    RECEIVABLES_RECEIPT_REVERSE,
};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use sl_domain::receivables::{self, OpenStatus};
use std::collections::{BTreeMap, BTreeSet};

/// Audit entity type of a receipt.
const RECEIPT_ENTITY: &str = "RECEIPT";

fn field(name: &str, code: &str, message: &str) -> FieldError {
    FieldError {
        field: name.to_string(),
        line_no: None,
        code: code.to_string(),
        message: message.to_string(),
    }
}

fn stored_date(name: &str, value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value).map_err(|_| AppError::invalid(name, "INVALID_DATE", "Use YYYY-MM-DD"))
}

fn tender_text(k: ReceiptTenderKind) -> &'static str {
    match k {
        ReceiptTenderKind::Cash => "CASH",
        ReceiptTenderKind::Cheque => "CHEQUE",
        ReceiptTenderKind::Card => "CARD",
    }
}

fn parse_tender(s: &str) -> AppResult<ReceiptTenderKind> {
    Ok(match s {
        "CASH" => ReceiptTenderKind::Cash,
        "CHEQUE" => ReceiptTenderKind::Cheque,
        "CARD" => ReceiptTenderKind::Card,
        other => {
            return Err(AppError::internal(format!(
                "unknown receipt tender {other}"
            )));
        }
    })
}

/// `ageing.buckets` (F02): ascending day limits, default 30, 60, 90, 120.
fn ageing_limits(tx: &dyn Tx) -> AppResult<Vec<i64>> {
    let overrides = tx.settings().overrides()?;
    let v = crate::settings::current_values(&overrides);
    let limits: Vec<i64> = v
        .get("ageing.buckets")
        .and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(serde_json::Value::as_i64).collect())
        .unwrap_or_else(|| vec![30, 60, 90, 120]);
    Ok(if limits.is_empty() {
        vec![30, 60, 90, 120]
    } else {
        limits
    })
}

/// One allocation of a receipt, resolved: the debit item and the cash and discount.
#[derive(Debug, Clone)]
struct Applied {
    entry: ArEntryRow,
    open_before: i64,
    cash: i64,
    discount: i64,
}

/// A receipt checked against F10: the split, the allocations and every error.
#[derive(Debug, Clone)]
struct Plan {
    tender_total: i64,
    cash: i64,
    cheque: i64,
    card: i64,
    applied: Vec<Applied>,
    allocated_total: i64,
    discount_total: i64,
    advance: i64,
    errors: Vec<FieldError>,
    warnings: Vec<Warning>,
}

/// Check a receipt (F10-FR-020..023, F10-BR-003). Used by validate and by posting.
fn plan_receipt(tx: &dyn Tx, actor: &Actor, req: &ReceiptRequest) -> AppResult<Plan> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let customer = tx.customers().get(req.customer_id)?;
    if let Some(c) = &customer
        && !c.is_active
    {
        errors.push(field(
            "customer_id",
            "CUSTOMER_INACTIVE",
            "This customer is inactive",
        ));
    }
    if customer.is_none() {
        errors.push(field("customer_id", "NOT_FOUND", "Customer not found"));
    }

    // Tenders (F10-FR-020, F11-FR-001).
    if req.tenders.is_empty() {
        errors.push(field("tenders", "REQUIRED", "Enter at least one payment"));
    }
    let (mut cash, mut cheque, mut card) = (0i64, 0i64, 0i64);
    for t in &req.tenders {
        if t.amount <= 0 {
            errors.push(field(
                "tenders",
                "NOT_POSITIVE",
                "A payment amount must be positive",
            ));
            continue;
        }
        match t.kind {
            ReceiptTenderKind::Cash => cash += t.amount,
            ReceiptTenderKind::Card => card += t.amount,
            ReceiptTenderKind::Cheque => {
                cheque += t.amount;
                match &t.cheque {
                    None => errors.push(field(
                        "tenders",
                        "CHEQUE_DETAILS",
                        "Give the bank, branch, number and date of the cheque",
                    )),
                    Some(ch) => {
                        let dup =
                            tx.sales()
                                .duplicate_cheques(ch.bank_id, ch.cheque_no.trim(), 0)?;
                        if dup > 0 {
                            let key =
                                format!("DUPLICATE_CHEQUE:{}:{}", ch.bank_id, ch.cheque_no.trim());
                            warnings.push(Warning {
                                code: "DUPLICATE_CHEQUE".to_string(),
                                key: key.clone(),
                                message: format!(
                                    "A cheque with number {} from this bank is already recorded",
                                    ch.cheque_no.trim()
                                ),
                                details: BTreeMap::new(),
                            });
                        }
                    }
                }
            }
        }
        if t.kind != ReceiptTenderKind::Cheque && t.cheque.is_some() {
            errors.push(field(
                "tenders",
                "CHEQUE_ON_NON_CHEQUE",
                "Only a cheque takes cheque details",
            ));
        }
    }
    let tender_total = cash
        .checked_add(cheque)
        .and_then(|s| s.checked_add(card))
        .ok_or_else(|| AppError::invalid("tenders", "OVERFLOW", "The payment is too large"))?;

    // Allocations (F10-FR-021, F10-BR-003). Auto-allocate applies the cash oldest first.
    let open_debits: Vec<ArOpenRow> = tx
        .receivables()
        .customer_entries(req.customer_id)?
        .into_iter()
        .filter(|o| o.entry.amount > 0 && o.open_amount > 0)
        .collect();
    let mut applied: Vec<Applied> = Vec::new();
    if req.auto_allocate {
        let pairs: Vec<(i64, i64)> = open_debits
            .iter()
            .map(|o| (o.entry.id, o.open_amount))
            .collect();
        let (took, _left) = receivables::auto_allocate(&pairs, tender_total);
        for (id, cash_part) in took {
            let row = open_debits
                .iter()
                .find(|o| o.entry.id == id)
                .ok_or_else(|| AppError::internal("auto-allocated item is missing"))?;
            applied.push(Applied {
                entry: row.entry.clone(),
                open_before: row.open_amount,
                cash: cash_part,
                discount: 0,
            });
        }
    } else {
        let mut seen = BTreeSet::new();
        for a in &req.allocations {
            if !seen.insert(a.debit_entry_id) {
                errors.push(field(
                    "allocations",
                    "DUPLICATE",
                    "An invoice is allocated twice",
                ));
                continue;
            }
            let Some(entry) = tx.receivables().entry(a.debit_entry_id)? else {
                errors.push(field(
                    "allocations",
                    "NOT_FOUND",
                    "The item to allocate is not found",
                ));
                continue;
            };
            if entry.customer_id != req.customer_id {
                errors.push(field(
                    "allocations",
                    "OTHER_CUSTOMER",
                    "An item of another customer cannot be allocated here",
                ));
                continue;
            }
            if entry.amount <= 0 {
                errors.push(field(
                    "allocations",
                    "NOT_A_DEBIT",
                    "Only a debit item can be allocated to",
                ));
                continue;
            }
            if a.amount < 0 || a.discount_amount < 0 {
                errors.push(field(
                    "allocations",
                    "NEGATIVE",
                    "An allocation cannot be negative",
                ));
                continue;
            }
            if a.amount + a.discount_amount <= 0 {
                continue;
            }
            if a.discount_amount > 0 && !actor.allows(RECEIVABLES_RECEIPT_DISCOUNT) {
                errors.push(field(
                    "allocations",
                    "DISCOUNT_NOT_ALLOWED",
                    "A settlement discount needs the receipt discount permission",
                ));
            }
            let open = entry.amount - tx.receivables().allocated_on(entry.id)?;
            if a.amount + a.discount_amount > open {
                errors.push(field(
                    "allocations",
                    "EXCEEDS_OPEN",
                    "The allocation is more than the open amount of the item",
                ));
                continue;
            }
            applied.push(Applied {
                entry: entry.clone(),
                open_before: open,
                cash: a.amount,
                discount: a.discount_amount,
            });
        }
    }
    let allocated_total: i64 = applied.iter().map(|a| a.cash).sum();
    let discount_total: i64 = applied.iter().map(|a| a.discount).sum();

    // The split (F10-FR-022): allocations plus advance equal the tender exactly.
    let advance = match receivables::advance_for(tender_total, &[allocated_total]) {
        Ok(adv) => adv,
        Err(_) => {
            errors.push(field(
                "allocations",
                "SPLIT_MISMATCH",
                "The allocations are more than the payment",
            ));
            0
        }
    };
    if let Some(given) = req.advance_amount
        && given != advance
    {
        errors.push(field(
            "advance_amount",
            "SPLIT_MISMATCH",
            "The allocations and the advance must equal the payment",
        ));
    }
    if tender_total > 0 && allocated_total + advance != tender_total {
        errors.push(field(
            "tenders",
            "SPLIT_MISMATCH",
            "The allocations and the advance must equal the payment",
        ));
    }
    Ok(Plan {
        tender_total,
        cash,
        cheque,
        card,
        applied,
        allocated_total,
        discount_total,
        advance,
        errors,
        warnings,
    })
}

fn plan_details(plan: &Plan) -> Vec<ReceiptAllocationDetail> {
    plan.applied
        .iter()
        .map(|a| ReceiptAllocationDetail {
            debit_entry_id: a.entry.id,
            doc_type: a.entry.doc_type.clone(),
            doc_no: a.entry.doc_no.clone(),
            business_date: a.entry.business_date.clone(),
            due_date: a.entry.due_date.clone(),
            original_amount: a.entry.amount,
            open_before: a.open_before,
            amount: a.cash,
            discount_amount: a.discount,
        })
        .collect()
}

/// The receipt as read back: tenders, allocations and the receipt's state.
fn receipt_detail(tx: &dyn Tx, row: &ReceiptRow) -> AppResult<ReceiptDetail> {
    let tenders: Vec<ReceiptTenderDetail> = tx
        .receivables()
        .receipt_tenders(row.id)?
        .into_iter()
        .map(|t: ReceiptTenderRow| -> AppResult<ReceiptTenderDetail> {
            Ok(ReceiptTenderDetail {
                kind: parse_tender(&t.kind)?,
                amount: t.amount,
                reference: t.reference,
                cheque_id: t.cheque_id,
                cheque_no: t.cheque_no,
                cheque_date: t.cheque_date,
                cheque_status: t.cheque_status,
            })
        })
        .collect::<AppResult<_>>()?;
    let mut allocations = Vec::new();
    for a in tx.receivables().receipt_allocations(row.id)? {
        let debit = tx
            .receivables()
            .entry(a.debit_entry_id)?
            .ok_or_else(|| AppError::internal("allocation without an item"))?;
        // Open before this allocation: the item less the earlier allocations on it.
        let earlier: i64 = tx
            .receivables()
            .allocations_of(debit.id)?
            .iter()
            .filter(|x| x.debit_entry_id == debit.id && x.id < a.id)
            .map(|x| x.amount)
            .sum();
        allocations.push(ReceiptAllocationDetail {
            debit_entry_id: debit.id,
            doc_type: debit.doc_type.clone(),
            doc_no: debit.doc_no.clone(),
            business_date: debit.business_date.clone(),
            due_date: debit.due_date.clone(),
            original_amount: debit.amount,
            open_before: debit.amount - earlier,
            amount: a.amount - a.discount_amount,
            discount_amount: a.discount_amount,
        });
    }
    Ok(ReceiptDetail {
        id: row.id,
        number: row.number.clone(),
        status: row.status.clone(),
        business_date: row.business_date.clone(),
        customer_id: row.customer_id,
        customer_name: row.customer_name.clone(),
        tender_total: row.tender_total,
        allocated_total: row.allocated_total,
        advance_amount: row.advance_amount,
        settlement_discount: row.settlement_discount,
        notes: row.notes.clone(),
        tenders,
        allocations,
        posted_at: row.posted_at.clone(),
        reversed_at: row.reversed_at.clone(),
        reversal_reason: row.reversal_reason.clone(),
        printed_count: row.printed_count,
    })
}

fn receipt_row(tx: &dyn Tx, id: i64) -> AppResult<ReceiptRow> {
    tx.receivables()
        .receipt(id)?
        .ok_or_else(|| AppError::not_found("Receipt not found"))
}

/// Open amount of an entry as at `as_of`: current when `as_of` is today or later,
/// otherwise the allocations dated on or before `as_of` are applied to it.
fn open_at(tx: &dyn Tx, e: &ArOpenRow, as_of: &str, today: &str) -> AppResult<i64> {
    if as_of >= today {
        return Ok(e.open_amount);
    }
    if e.entry.business_date.as_str() > as_of {
        return Ok(0);
    }
    let mut open = e.entry.amount;
    for a in tx
        .receivables()
        .allocations_of(e.entry.id)?
        .iter()
        .filter(|a| a.business_date.as_str() <= as_of)
    {
        if a.debit_entry_id == e.entry.id {
            open -= a.amount;
        } else {
            open += a.amount;
        }
    }
    Ok(open)
}

/// Ageing columns of one open amount: `[not due, buckets…, beyond]`, credits apart.
fn ageing_into(row: &mut AgeingRow, limits: &[i64], open: i64, due_or_doc: &str, as_of: DateYmd) {
    if open < 0 {
        row.credits += open;
    } else if open > 0 {
        let days = DateYmd::parse(due_or_doc)
            .map(|d| receivables::days_overdue(d, as_of))
            .unwrap_or(0);
        let bucket = receivables::ageing_bucket(days, limits);
        if row.columns.len() < limits.len() + 2 {
            row.columns.resize(limits.len() + 2, 0);
        }
        row.columns[bucket] += open;
    }
    row.total += open;
}

fn empty_row(customer_id: i64, code: &str, name: &str, limits: usize) -> AgeingRow {
    AgeingRow {
        customer_id,
        customer_code: code.to_string(),
        customer_name: name.to_string(),
        columns: vec![0; limits + 2],
        credits: 0,
        total: 0,
    }
}

impl App {
    /// F10-FR-021..023 `receipt_validate`: the split, the allocations and every error.
    pub fn receipt_validate(
        &self,
        ctx: &Ctx,
        req: ReceiptRequest,
    ) -> AppResult<ReceiptValidateResponse> {
        let actor = self.authorize(ctx, Some(RECEIVABLES_RECEIPT))?;
        self.read(|tx| {
            let plan = plan_receipt(tx, &actor, &req)?;
            let allocations = plan_details(&plan);
            Ok(ReceiptValidateResponse {
                tender_total: plan.tender_total,
                allocated_total: plan.allocated_total,
                settlement_discount: plan.discount_total,
                advance_amount: plan.advance,
                allocations,
                warnings: plan.warnings,
                errors: plan.errors,
            })
        })
    }

    /// F10-FR-020..026 `receipt_post`: one transaction for the receipt, its tenders and
    /// cheques, the ledger entry and allocations, the journal and the audit row.
    pub fn receipt_post(&self, ctx: &Ctx, req: ReceiptRequest) -> AppResult<ReceiptPostResponse> {
        let actor = self.authorize(ctx, Some(RECEIVABLES_RECEIPT))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "receipt_post",
                actor.user_id,
                &at,
                || post_receipt(self, tx, ctx, &actor, &req, &at),
            )
        })
    }

    pub fn receipt_get(&self, ctx: &Ctx, req: ReceiptIdRequest) -> AppResult<ReceiptDetail> {
        self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        self.read(|tx| receipt_detail(tx, &receipt_row(tx, req.receipt_id)?))
    }

    /// F10-FR-024 `receipt_print`: the receipt with its allocations, as text. Each print
    /// of a receipt counts a copy.
    pub fn receipt_print(
        &self,
        ctx: &Ctx,
        req: ReceiptIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        let actor = self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        let company = self
            .read(|tx| tx.company().get())?
            .map(|c| c.business_name)
            .unwrap_or_default();
        let at = self.now_iso();
        self.write(|tx| {
            let mut row = receipt_row(tx, req.receipt_id)?;
            row.printed_count += 1;
            tx.receivables().save_receipt(&row)?;
            let d = receipt_detail(tx, &row)?;
            tx.print_log().insert(&crate::ports::NewPrintLog {
                doc_type: "RECEIPT",
                doc_id: Some(row.id),
                template_id: None,
                template_version: None,
                printer_profile_id: None,
                user_id: actor.user_id,
                copy_no: row.printed_count,
                is_reprint: row.printed_count > 1,
                at: &at,
                status: "OK",
                error: None,
            })?;
            let mut content = format!("{company}\nRECEIPT {}   {}\n", d.number, d.business_date);
            if d.status == "REVERSED" {
                content.push_str("*** REVERSED ***\n");
            } else if row.printed_count > 1 {
                content.push_str(&format!("*** COPY {} ***\n", row.printed_count));
            }
            content.push_str(&format!("Received from: {}\n", d.customer_name));
            content.push_str("----------------------------------------\n");
            for t in &d.tenders {
                content.push_str(&format!(
                    "{:<20} {:>12}\n",
                    tender_label(t.kind),
                    cents(t.amount)
                ));
            }
            content.push_str(&format!(
                "{:>32} {:>10}\n",
                "Total received",
                cents(d.tender_total)
            ));
            content.push_str("Applied to:\n");
            for a in &d.allocations {
                content.push_str(&format!(
                    "  {:<12} {:<12} open {:>10} applied {:>10}\n",
                    a.doc_no,
                    a.business_date,
                    cents(a.open_before),
                    cents(a.amount + a.discount_amount)
                ));
            }
            if d.settlement_discount > 0 {
                content.push_str(&format!(
                    "{:>32} {:>10}\n",
                    "Settlement discount",
                    cents(d.settlement_discount)
                ));
            }
            if d.advance_amount > 0 {
                content.push_str(&format!(
                    "{:>32} {:>10}\n",
                    "Advance on account",
                    cents(d.advance_amount)
                ));
            }
            Ok(DocumentTextResponse {
                content,
                copy_no: row.printed_count,
            })
        })
    }

    /// F10-FR-026 `receipt_reverse`: refused once any cheque of the receipt is deposited
    /// (F10-AC-005). Reverses the journal, the allocations and the ledger entry.
    pub fn receipt_reverse(
        &self,
        ctx: &Ctx,
        req: ReceiptReverseRequest,
    ) -> AppResult<ReceiptDetail> {
        let actor = self.authorize(ctx, Some(RECEIVABLES_RECEIPT_REVERSE))?;
        let reason = req.reason.trim().to_string();
        if reason.chars().count() < 3 {
            return Err(AppError::invalid(
                "reason",
                "REQUIRED",
                "Give a reason of at least 3 characters",
            ));
        }
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            let mut row = receipt_row(tx, req.receipt_id)?;
            if row.status != "POSTED" {
                return Err(AppError::conflict("This receipt is already reversed"));
            }
            let tenders = tx.receivables().receipt_tenders(row.id)?;
            for t in &tenders {
                if let Some(status) = &t.cheque_status
                    && status != "RECEIVED"
                    && status != "PDC"
                {
                    return Err(AppError::new(
                        ErrorCode::Conflict,
                        "A cheque of this receipt has been deposited. Return the cheque instead",
                    )
                    .with_details(serde_json::json!({ "reason": "CHEQUE_DEPOSITED" })));
                }
            }
            let receipt_entry = tx
                .receivables()
                .entry_for_doc("RECEIPT", row.id)?
                .ok_or_else(|| AppError::internal("receipt has no ledger entry"))?;

            // The journal of the receipt, reversed (F16 reversal, one transaction).
            let original_journal = row
                .journal_entry_id
                .ok_or_else(|| AppError::internal("receipt has no journal"))?;
            let entry = tx
                .gl()
                .entry(original_journal)?
                .ok_or_else(|| AppError::internal("receipt journal not found"))?;
            let reversed = ledger::reverse_entry(tx, &entry, today, &reason, actor.user_id, &at)?;

            // Reverse every allocation on the receipt's credit item (the receipt's own and
            // any credit applied from it), so the invoices open again.
            let business_date = today.format();
            for a in tx.receivables().allocations_of(receipt_entry.id)? {
                if a.credit_entry_id != receipt_entry.id {
                    continue;
                }
                tx.receivables().insert_allocation(&NewArAllocation {
                    debit_entry_id: a.debit_entry_id,
                    credit_entry_id: a.credit_entry_id,
                    amount: -a.amount,
                    discount_amount: -a.discount_amount,
                    source_type: "RECEIPT_VOID",
                    source_id: row.id,
                    business_date: &business_date,
                    at: &at,
                    by: actor.user_id,
                })?;
            }
            // The receipt item is undone by a RECEIPT_VOID item, allocated against it.
            let undo_amount = -receipt_entry.amount;
            tx.receivables().insert_entry(&NewArEntry {
                customer_id: row.customer_id,
                business_date: &business_date,
                due_date: Some(&business_date),
                doc_type: "RECEIPT_VOID",
                doc_id: row.id,
                doc_no: &row.number,
                amount: undo_amount,
                at: &at,
                by: actor.user_id,
            })?;
            let undo = tx
                .receivables()
                .entry_for_doc("RECEIPT_VOID", row.id)?
                .ok_or_else(|| AppError::internal("undo entry missing"))?;
            let still_open =
                -(receipt_entry.amount + tx.receivables().allocated_on(receipt_entry.id)?);
            if still_open > 0 {
                tx.receivables().insert_allocation(&NewArAllocation {
                    debit_entry_id: undo.id,
                    credit_entry_id: receipt_entry.id,
                    amount: still_open,
                    discount_amount: 0,
                    source_type: "RECEIPT_VOID",
                    source_id: row.id,
                    business_date: &business_date,
                    at: &at,
                    by: actor.user_id,
                })?;
            }

            // A cheque not yet deposited is cancelled (F11 life cycle).
            for t in &tenders {
                if let Some(cid) = t.cheque_id {
                    tx.sales()
                        .set_cheque_status(cid, "CANCELLED", &at, actor.user_id)?;
                }
            }

            row.status = "REVERSED".to_string();
            row.reversal_journal_entry_id = Some(reversed.entry_id);
            row.reversal_reason = Some(reason.clone());
            row.reversed_at = Some(at.clone());
            row.reversed_by = Some(actor.user_id);
            tx.receivables().save_receipt(&row)?;

            let mut rec = self.audit_record(ctx, actor.user_id, "receipt.reversed", RECEIPT_ENTITY);
            rec.entity_id = Some(row.id);
            rec.entity_code = Some(row.number.clone());
            rec.summary = Some(format!("Reversed {}: {reason}", row.number));
            tx.audit().insert(&rec)?;
            receipt_detail(tx, &row)
        })
    }

    /// F10-FR-025 `ar_apply_credits`: allocate advances and credit items to open debits.
    /// Without allocations, every credit is applied to the oldest debits it can cover.
    pub fn ar_apply_credits(
        &self,
        ctx: &Ctx,
        req: ArApplyCreditsRequest,
    ) -> AppResult<ArApplyCreditsResponse> {
        let actor = self.authorize(ctx, Some(RECEIVABLES_RECEIPT))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date().format();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "ar_apply_credits",
                actor.user_id,
                &at,
                || {
                    tx.customers()
                        .get(req.customer_id)?
                        .ok_or_else(|| AppError::not_found("Customer not found"))?;
                    let mut made: Vec<ArCreditAllocationInput> = Vec::new();
                    let mut applied_total = 0i64;
                    if req.allocations.is_empty() {
                        let credits: Vec<ArOpenRow> = tx
                            .receivables()
                            .customer_entries(req.customer_id)?
                            .into_iter()
                            .filter(|o| o.entry.amount < 0 && o.open_amount < 0)
                            .collect();
                        let debits: Vec<ArOpenRow> = tx
                            .receivables()
                            .customer_entries(req.customer_id)?
                            .into_iter()
                            .filter(|o| o.entry.amount > 0 && o.open_amount > 0)
                            .collect();
                        for c in &credits {
                            for d in &debits {
                                let debit_open =
                                    d.entry.amount - tx.receivables().allocated_on(d.entry.id)?;
                                let credit_open = -(c.entry.amount
                                    + tx.receivables().allocated_on(c.entry.id)?);
                                if debit_open <= 0 || credit_open <= 0 {
                                    continue;
                                }
                                let applied = apply_pair(
                                    tx,
                                    &d.entry,
                                    &c.entry,
                                    today.clone(),
                                    &at,
                                    actor.user_id,
                                    "APPLY_CREDIT",
                                    c.entry.id,
                                )?;
                                made.push(ArCreditAllocationInput {
                                    debit_entry_id: d.entry.id,
                                    credit_entry_id: c.entry.id,
                                    amount: applied,
                                });
                                applied_total += applied;
                            }
                        }
                    } else {
                        for a in &req.allocations {
                            if a.amount <= 0 {
                                return Err(AppError::invalid(
                                    "amount",
                                    "NOT_POSITIVE",
                                    "An allocation must be positive",
                                ));
                            }
                            let debit = tx
                                .receivables()
                                .entry(a.debit_entry_id)?
                                .ok_or_else(|| AppError::not_found("Debit item not found"))?;
                            let credit = tx
                                .receivables()
                                .entry(a.credit_entry_id)?
                                .ok_or_else(|| AppError::not_found("Credit item not found"))?;
                            if debit.customer_id != req.customer_id
                                || credit.customer_id != req.customer_id
                            {
                                return Err(AppError::invalid(
                                    "allocations",
                                    "OTHER_CUSTOMER",
                                    "An allocation links items of one customer only",
                                ));
                            }
                            if debit.amount <= 0 || credit.amount >= 0 {
                                return Err(AppError::invalid(
                                    "allocations",
                                    "SIDES",
                                    "A debit item must be applied to a credit item",
                                ));
                            }
                            let debit_open =
                                debit.amount - tx.receivables().allocated_on(debit.id)?;
                            let credit_open =
                                -(credit.amount + tx.receivables().allocated_on(credit.id)?);
                            if a.amount > debit_open || a.amount > credit_open {
                                return Err(AppError::conflict(
                                    "An allocation is more than the open amount of an item",
                                )
                                .with_details(serde_json::json!({ "reason": "EXCEEDS_OPEN" })));
                            }
                            tx.receivables().insert_allocation(&NewArAllocation {
                                debit_entry_id: debit.id,
                                credit_entry_id: credit.id,
                                amount: a.amount,
                                discount_amount: 0,
                                source_type: "APPLY_CREDIT",
                                source_id: credit.id,
                                business_date: &today,
                                at: &at,
                                by: actor.user_id,
                            })?;
                            made.push(*a);
                            applied_total += a.amount;
                        }
                    }
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "ar.credits_applied", "customer");
                    rec.entity_id = Some(req.customer_id);
                    rec.summary = Some(format!("Applied {applied_total} cents of credits"));
                    tx.audit().insert(&rec)?;
                    Ok(ArApplyCreditsResponse {
                        applied_total,
                        allocations: made,
                    })
                },
            )
        })
    }

    /// F10-FR-010..012 open items of a customer, as at a date (default today).
    pub fn ar_open_items(
        &self,
        ctx: &Ctx,
        req: ArOpenItemsRequest,
    ) -> AppResult<ArOpenItemsResponse> {
        self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        let today = self.clock.now().colombo_date();
        let as_of = match req.as_of.as_deref() {
            Some(d) => stored_date("as_of", d)?.format(),
            None => today.format(),
        };
        self.read(|tx| {
            let entries = tx.receivables().customer_entries(req.customer_id)?;
            let mut items = Vec::new();
            let mut balance = 0i64;
            for e in &entries {
                if e.entry.business_date.as_str() > as_of.as_str() {
                    continue;
                }
                let open = open_at(tx, e, &as_of, &today.format())?;
                balance += e.entry.amount;
                if open == 0 {
                    continue;
                }
                items.push(item_of(&e.entry, open, &as_of)?);
            }
            Ok(ArOpenItemsResponse {
                customer_id: req.customer_id,
                as_of,
                items,
                balance,
            })
        })
    }

    /// F10-FR-012 the customer ledger: opening balance, one line per entry with the
    /// running balance, closing balance.
    pub fn ar_ledger(&self, ctx: &Ctx, req: ArLedgerRequest) -> AppResult<ArLedgerResponse> {
        self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        let (from, to) = range(self, req.from.as_deref(), req.to.as_deref())?;
        self.read(|tx| {
            let (opening, lines) = ledger_lines(tx, req.customer_id, &from, &to)?;
            let closing = lines.last().map_or(opening, |l| l.running_balance);
            Ok(ArLedgerResponse {
                customer_id: req.customer_id,
                opening_balance: opening,
                lines,
                closing_balance: closing,
            })
        })
    }

    /// F10-FR-040 a statement: opening, lines, closing (opening + debits − credits)
    /// and the ageing as at the end date.
    pub fn ar_statement(
        &self,
        ctx: &Ctx,
        req: ArStatementRequest,
    ) -> AppResult<ArStatementResponse> {
        self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        let from = stored_date("from", &req.from)?.format();
        let to = stored_date("to", &req.to)?.format();
        if from > to {
            return Err(AppError::invalid(
                "from",
                "RANGE",
                "The start date is after the end date",
            ));
        }
        let today = self.clock.now().colombo_date();
        self.read(|tx| {
            let customer = tx
                .customers()
                .get(req.customer_id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            let (opening, lines) = ledger_lines(tx, req.customer_id, &from, &to)?;
            let total_debits: i64 = lines.iter().map(|l| l.debit).sum();
            let total_credits: i64 = lines.iter().map(|l| l.credit).sum();
            let closing = opening + total_debits - total_credits;
            let limits = ageing_limits(tx)?;
            let mut ageing = empty_row(customer.id, &customer.code, &customer.name, limits.len());
            for e in tx.receivables().customer_entries(req.customer_id)? {
                if e.entry.business_date.as_str() > to.as_str() {
                    continue;
                }
                let open = open_at(tx, &e, &to, &today.format())?;
                let basis_date = e
                    .entry
                    .due_date
                    .clone()
                    .unwrap_or_else(|| e.entry.business_date.clone());
                let as_of = stored_date("to", &to)?;
                ageing_into(&mut ageing, &limits, open, &basis_date, as_of);
            }
            Ok(ArStatementResponse {
                customer_id: customer.id,
                customer_name: customer.name,
                from,
                to,
                opening_balance: opening,
                total_debits,
                total_credits,
                closing_balance: closing,
                lines,
                ageing,
            })
        })
    }

    /// F10-FR-041 ageing as at a date by due date (default) or document date. Column totals
    /// add up to the balances, which equal the receivables control account (F10-AC-004).
    pub fn ar_ageing(&self, ctx: &Ctx, req: ArAgeingRequest) -> AppResult<ArAgeingResponse> {
        self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        let today = self.clock.now().colombo_date();
        let as_of_text = match req.as_of.as_deref() {
            Some(d) => stored_date("as_of", d)?.format(),
            None => today.format(),
        };
        let as_of = stored_date("as_of", &as_of_text)?;
        let basis = req.basis.unwrap_or(AgeingBasis::Due);
        self.read(|tx| {
            let limits = ageing_limits(tx)?;
            let mut rows = Vec::new();
            let mut totals = empty_row(0, "", "Total", limits.len());
            for cid in tx.receivables().customers_with_entries()? {
                let Some(c) = tx.customers().get(cid)? else {
                    continue;
                };
                let mut row = empty_row(c.id, &c.code, &c.name, limits.len());
                for e in tx.receivables().customer_entries(cid)? {
                    if e.entry.business_date.as_str() > as_of_text.as_str() {
                        continue;
                    }
                    let open = open_at(tx, &e, &as_of_text, &today.format())?;
                    let date = match basis {
                        AgeingBasis::Due => e
                            .entry
                            .due_date
                            .clone()
                            .unwrap_or_else(|| e.entry.business_date.clone()),
                        AgeingBasis::Document => e.entry.business_date.clone(),
                    };
                    ageing_into(&mut row, &limits, open, &date, as_of);
                }
                if row.total == 0 && row.credits == 0 {
                    continue;
                }
                for (i, v) in row.columns.iter().enumerate() {
                    if totals.columns.len() <= i {
                        totals.columns.resize(i + 1, 0);
                    }
                    totals.columns[i] += v;
                }
                totals.credits += row.credits;
                totals.total += row.total;
                rows.push(row);
            }
            Ok(ArAgeingResponse {
                as_of: as_of_text,
                basis,
                bucket_limits: limits,
                rows,
                totals,
                control_balance: tx.receivables().control_balance()?,
            })
        })
    }

    /// F10-FR-042 balances per customer, with overdue amounts and the credit terms.
    pub fn ar_balances(&self, ctx: &Ctx, req: ArBalancesRequest) -> AppResult<ArBalancesResponse> {
        self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        let today = self.clock.now().colombo_date();
        let as_of_text = match req.as_of.as_deref() {
            Some(d) => stored_date("as_of", d)?.format(),
            None => today.format(),
        };
        let as_of = stored_date("as_of", &as_of_text)?;
        self.read(|tx| {
            let mut rows = Vec::new();
            let mut total = 0i64;
            for cid in tx.receivables().customers_with_entries()? {
                let Some(c) = tx.customers().get(cid)? else {
                    continue;
                };
                let mut balance = 0i64;
                let mut overdue = 0i64;
                for e in tx.receivables().customer_entries(cid)? {
                    if e.entry.business_date.as_str() > as_of_text.as_str() {
                        continue;
                    }
                    let open = open_at(tx, &e, &as_of_text, &today.format())?;
                    balance += e.entry.amount;
                    let past_due = e
                        .entry
                        .due_date
                        .as_deref()
                        .and_then(|d| DateYmd::parse(d).ok())
                        .is_some_and(|d| receivables::days_overdue(d, as_of) > 0);
                    if open > 0 && past_due {
                        overdue += open;
                    }
                }
                if balance == 0 {
                    continue;
                }
                total += balance;
                rows.push(ArBalanceRow {
                    customer_id: c.id,
                    customer_code: c.code,
                    customer_name: c.name,
                    balance,
                    overdue,
                    credit_limit: c.credit_limit,
                    on_hold: c.on_hold,
                });
            }
            Ok(ArBalancesResponse {
                as_of: as_of_text,
                rows,
                total,
                control_balance: tx.receivables().control_balance()?,
            })
        })
    }
}

fn item_of(e: &ArEntryRow, open: i64, as_of: &str) -> AppResult<ArItem> {
    let status = match receivables::status_of(e.amount, open) {
        OpenStatus::Open => ArItemStatus::Open,
        OpenStatus::PartlyPaid => ArItemStatus::PartlyPaid,
        OpenStatus::Settled => ArItemStatus::Settled,
    };
    let overdue_days = match (e.amount > 0, e.due_date.as_deref()) {
        (true, Some(d)) => {
            let due = stored_date("due_date", d)?;
            Some(receivables::days_overdue(due, stored_date("as_of", as_of)?))
        }
        _ => None,
    };
    Ok(ArItem {
        entry_id: e.id,
        doc_type: e.doc_type.clone(),
        doc_id: e.doc_id,
        doc_no: e.doc_no.clone(),
        business_date: e.business_date.clone(),
        due_date: e.due_date.clone(),
        original_amount: e.amount,
        open_amount: open,
        status,
        overdue_days,
    })
}

/// Opening balance before `from`, and the lines from `from` to `to` with the running
/// balance. Lines are ordered by date and then by ledger id.
fn ledger_lines(
    tx: &dyn Tx,
    customer_id: i64,
    from: &str,
    to: &str,
) -> AppResult<(i64, Vec<ArLedgerLine>)> {
    let mut entries = tx.receivables().customer_entries(customer_id)?;
    entries.sort_by(|a, b| {
        (a.entry.business_date.as_str(), a.entry.id)
            .cmp(&(b.entry.business_date.as_str(), b.entry.id))
    });
    let opening: i64 = entries
        .iter()
        .filter(|e| e.entry.business_date.as_str() < from)
        .map(|e| e.entry.amount)
        .sum();
    let mut running = opening;
    let mut lines = Vec::new();
    for e in entries {
        let d = e.entry.business_date.as_str();
        if d < from || d > to {
            continue;
        }
        running += e.entry.amount;
        lines.push(ArLedgerLine {
            entry_id: e.entry.id,
            business_date: e.entry.business_date.clone(),
            doc_type: e.entry.doc_type.clone(),
            doc_no: e.entry.doc_no.clone(),
            debit: e.entry.amount.max(0),
            credit: (-e.entry.amount).max(0),
            running_balance: running,
        });
    }
    Ok((opening, lines))
}

/// A date range (`from` default the first day of the calendar, `to` default today).
fn range(app: &App, from: Option<&str>, to: Option<&str>) -> AppResult<(String, String)> {
    let today = app.clock.now().colombo_date().format();
    let from = match from {
        Some(d) => stored_date("from", d)?.format(),
        None => "0001-01-01".to_string(),
    };
    let to = match to {
        Some(d) => stored_date("to", d)?.format(),
        None => today,
    };
    if from > to {
        return Err(AppError::invalid(
            "from",
            "RANGE",
            "The start date is after the end date",
        ));
    }
    Ok((from, to))
}

fn tender_label(k: ReceiptTenderKind) -> &'static str {
    match k {
        ReceiptTenderKind::Cash => "Cash",
        ReceiptTenderKind::Cheque => "Cheque",
        ReceiptTenderKind::Card => "Card / transfer",
    }
}

fn cents(c: i64) -> String {
    format!("{}.{:02}", c / 100, (c % 100).abs())
}

/// The posting itself, inside the write transaction. See [`App::receipt_post`].
fn post_receipt(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    req: &ReceiptRequest,
    at: &str,
) -> AppResult<ReceiptPostResponse> {
    let date = document_date(app, actor, "business_date", req.business_date.as_deref())?;
    let plan = plan_receipt(tx, actor, req)?;
    if !plan.errors.is_empty() {
        return Err(
            AppError::new(ErrorCode::Validation, "The receipt cannot be posted yet")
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
    let customer = tx
        .customers()
        .get(req.customer_id)?
        .ok_or_else(|| AppError::not_found("Customer not found"))?;
    let number = allocate_number(tx, "RC", date.to_time().year())?;
    let discount = plan.discount_total;
    let receipt_id = tx.receivables().insert_receipt(&NewReceipt {
        number: &number,
        business_date: &date.format(),
        customer_id: customer.id,
        customer_name: &customer.name,
        tender_total: plan.tender_total,
        allocated_total: plan.allocated_total,
        advance_amount: plan.advance,
        settlement_discount: discount,
        notes: req
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
        client_request_id: &req.client_request_id,
        at,
        by: actor.user_id,
    })?;

    // Tenders and their cheques (F11-FR-001: RECEIVED, or PDC when dated after the day).
    for t in &req.tenders {
        let cheque_id = match (&t.kind, &t.cheque) {
            (ReceiptTenderKind::Cheque, Some(ch)) => {
                let cdate = stored_date("cheque_date", &ch.cheque_date)?;
                let status = if cdate.is_after(date) {
                    "PDC"
                } else {
                    "RECEIVED"
                };
                Some(tx.sales().insert_cheque(&NewCheque {
                    status,
                    customer_id: Some(customer.id),
                    bank_id: ch.bank_id,
                    branch: ch.branch.trim(),
                    cheque_no: ch.cheque_no.trim(),
                    cheque_date: &cdate.format(),
                    amount: t.amount,
                    source_type: "RECEIPT",
                    source_id: Some(receipt_id),
                    at,
                    by: actor.user_id,
                })?)
            }
            _ => None,
        };
        tx.receivables().insert_receipt_tender(
            receipt_id,
            &NewReceiptTender {
                kind: tender_text(t.kind),
                amount: t.amount,
                reference: t
                    .reference
                    .as_deref()
                    .map(str::trim)
                    .filter(|r| !r.is_empty()),
                cheque_id,
            },
        )?;
    }

    // The receivables ledger: one credit item for the whole receipt (cash + discount),
    // allocated to the items it pays (F10 §6). Its open amount is the advance.
    let credit = tx.receivables().insert_entry(&NewArEntry {
        customer_id: customer.id,
        business_date: &date.format(),
        due_date: None,
        doc_type: "RECEIPT",
        doc_id: receipt_id,
        doc_no: &number,
        amount: -(plan.tender_total + discount),
        at,
        by: actor.user_id,
    })?;
    for a in &plan.applied {
        let total = a.cash + a.discount;
        if total <= 0 {
            continue;
        }
        tx.receivables().insert_allocation(&NewArAllocation {
            debit_entry_id: a.entry.id,
            credit_entry_id: credit,
            amount: total,
            discount_amount: a.discount,
            source_type: "RECEIPT",
            source_id: receipt_id,
            business_date: &date.format(),
            at,
            by: actor.user_id,
        })?;
    }

    // Journal (F10 §8): Dr the tenders and the settlement discount, Cr receivables.
    let mut lines = Vec::new();
    let mut tender = |key: &str, amount: i64| {
        if amount > 0 {
            lines.push(PostLine::debit(event(key), Money(amount)));
        }
    };
    tender("RECEIPT.CASH", plan.cash);
    tender("RECEIPT.CHEQUE", plan.cheque);
    tender("RECEIPT.CARD", plan.card);
    tender("DISCOUNT.ALLOWED", discount);
    let mut control = PostLine::credit(event("RECEIPT.AR"), Money(plan.tender_total + discount));
    control.party = Some(("CUSTOMER".to_string(), customer.id));
    lines.push(control);
    let narration = auto_narration("Receipt", &number, Some(customer.name.as_str()));
    let journal = inventory::post_journal(
        tx,
        date,
        narration,
        inventory::Source {
            source_type: "RECEIPT",
            source_id: Some(receipt_id),
            source_line_id: None,
        },
        lines,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a receipt must post a journal"))?;
    tx.receivables()
        .set_receipt_journal(receipt_id, journal.entry_id)?;

    let mut rec = app.audit_record(ctx, actor.user_id, "receipt.posted", RECEIPT_ENTITY);
    rec.entity_id = Some(receipt_id);
    rec.entity_code = Some(number.clone());
    rec.summary = Some(format!(
        "Posted {number}: {} cents, advance {} cents",
        plan.tender_total, plan.advance
    ));
    tx.audit().insert(&rec)?;

    let row = receipt_row(tx, receipt_id)?;
    Ok(ReceiptPostResponse {
        receipt: receipt_detail(tx, &row)?,
        journal_number: journal.number,
        warnings: plan.warnings,
    })
}

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
    }
}
