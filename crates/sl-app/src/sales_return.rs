//! F07 sales returns (F07 §7, §8): a `SR-` document taken back from an invoice (lines
//! prefilled with what is sold and still returnable) or entered without one.
//!
//! Posting runs in one write transaction (CLAUDE.md rule 2): the number, the stock
//! (restock at the original FIFO cost, or restock then write-off when damaged), the
//! receivable for a credit to account, the journal, the audit row and the posted
//! header all commit together or not at all.
//!
//! Value and cost of a line are exact over partial returns: the part of the invoice
//! line's net amount (F07-BR-003, invoice discount included) and of its FIFO cost
//! that belongs to the quantity returned, from [`sl_domain::returns::cumulative_part`].
//! Restocked cost uses the original cost (F07-BR-002, F07-AC-002); an unlinked return
//! uses the item's last cost.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::check_document_date;
use crate::inventory::{self, Issue, NegativeGate, Source};
use crate::ledger::{LineAccount, PostLine, auto_narration};
use crate::number_series::allocate_number;
use crate::ports::{
    ArEntryRow, DocumentTaxLineRow, NewArAllocation, NewArEntry, NewSalesReturn,
    NewSalesReturnLine, SalesInvoiceRow, SalesLineRow, SalesReturnRow, Tx,
};
use crate::tax;
use sl_contract::ErrorCode;
use sl_contract::common::{FieldError, Warning};
use sl_contract::dto::{
    DocumentTextResponse, ReturnCondition, ReturnReasonCode, ReturnRefundMethod,
    SalesReturnApplyExchangeRequest, SalesReturnDetail, SalesReturnFromInvoiceRequest,
    SalesReturnIdRequest, SalesReturnLineDetail, SalesReturnLineInput, SalesReturnNewDraftRequest,
    SalesReturnPostRequest, SalesReturnPostResponse, SalesReturnSaveDraftRequest,
    SalesReturnSearchRequest, SalesReturnSearchResponse, SalesReturnStatus, SalesReturnSummary,
    SalesReturnValidateResponse,
};
use sl_contract::permissions::{
    ITEMS_VIEW_COST, REPORTS_SALES, SALES_DRAFT_VIEW_ALL, SALES_REPRINT, SALES_RETURN_CREATE,
    SALES_RETURN_WITHOUT_INVOICE,
};
use sl_domain::date::DateYmd;
use sl_domain::line_math::InvoiceRounding;
use sl_domain::money::Money;
use sl_domain::qty::Qty;
use sl_domain::returns::{self, cumulative_part};
use sl_domain::sales::{self, LineAmounts};
use sl_domain::stock::MovementKind;
use sl_domain::tax::PriceBasis;
use std::collections::BTreeMap;

/// Approval-bound and audit entity type of a return.
const RETURN_ENTITY: &str = "SALES_RETURN";
/// Error codes a supervisor's approval (`sales.return.without_invoice`) clears at posting.
const APPROVABLE: &[&str] = &["RETURN_WITHOUT_INVOICE", "RETURN_TOO_LATE"];

fn not_found() -> AppError {
    AppError::not_found("Sales return not found")
}

fn field(field: &str, line_no: Option<i64>, code: &str, message: &str) -> FieldError {
    FieldError {
        field: field.to_string(),
        line_no: line_no.map(|n| n as i32),
        code: code.to_string(),
        message: message.to_string(),
    }
}

pub(crate) fn reason_text(r: ReturnReasonCode) -> &'static str {
    match r {
        ReturnReasonCode::WrongPart => "WRONG_PART",
        ReturnReasonCode::Defective => "DEFECTIVE",
        ReturnReasonCode::NotNeeded => "NOT_NEEDED",
        ReturnReasonCode::Warranty => "WARRANTY",
        ReturnReasonCode::Other => "OTHER",
    }
}

fn parse_reason(s: &str) -> AppResult<ReturnReasonCode> {
    Ok(match s {
        "WRONG_PART" => ReturnReasonCode::WrongPart,
        "DEFECTIVE" => ReturnReasonCode::Defective,
        "NOT_NEEDED" => ReturnReasonCode::NotNeeded,
        "WARRANTY" => ReturnReasonCode::Warranty,
        "OTHER" => ReturnReasonCode::Other,
        other => return Err(AppError::internal(format!("unknown return reason {other}"))),
    })
}

fn condition_text(c: ReturnCondition) -> &'static str {
    match c {
        ReturnCondition::Restock => "RESTOCK",
        ReturnCondition::Damaged => "DAMAGED",
    }
}

fn parse_condition(s: &str) -> AppResult<ReturnCondition> {
    Ok(match s {
        "RESTOCK" => ReturnCondition::Restock,
        "DAMAGED" => ReturnCondition::Damaged,
        other => return Err(AppError::internal(format!("unknown condition {other}"))),
    })
}

fn refund_text(m: ReturnRefundMethod) -> &'static str {
    match m {
        ReturnRefundMethod::Cash => "CASH",
        ReturnRefundMethod::Account => "ACCOUNT",
        ReturnRefundMethod::Exchange => "EXCHANGE",
    }
}

fn parse_refund(s: &str) -> AppResult<ReturnRefundMethod> {
    Ok(match s {
        "CASH" => ReturnRefundMethod::Cash,
        "ACCOUNT" => ReturnRefundMethod::Account,
        "EXCHANGE" => ReturnRefundMethod::Exchange,
        other => return Err(AppError::internal(format!("unknown refund method {other}"))),
    })
}

fn status_of(s: &str) -> AppResult<SalesReturnStatus> {
    match s {
        "DRAFT" => Ok(SalesReturnStatus::Draft),
        "POSTED" => Ok(SalesReturnStatus::Posted),
        other => Err(AppError::internal(format!("unknown return status {other}"))),
    }
}

fn stored_date(field: &str, value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value).map_err(|_| AppError::invalid(field, "INVALID_DATE", "Use YYYY-MM-DD"))
}

/// `returns.max_days` (F07-FR-009): 0 means no limit.
fn max_days(tx: &dyn Tx) -> AppResult<i64> {
    let overrides = tx.settings().overrides()?;
    let v = crate::settings::current_values(&overrides);
    Ok(v.get("returns.max_days")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0))
}

/// A line of the invoice with what it still allows (F07-FR-001).
#[derive(Debug, Clone)]
struct InvoiceLineState {
    line: SalesLineRow,
    /// Net amount of the line after its share of the invoice discount (F07-BR-003).
    share: i64,
}

/// The invoice of a return, its lines and each line's invoice-discount share.
fn invoice_state(tx: &dyn Tx, inv: &SalesInvoiceRow) -> AppResult<Vec<InvoiceLineState>> {
    let lines = tx.sales().lines(inv.id)?;
    let amounts: Vec<LineAmounts> = lines
        .iter()
        .map(|l| LineAmounts {
            gross: Money(l.amount),
            amount: Money(l.amount),
        })
        .collect();
    let totals =
        sales::invoice_totals(&amounts, Money(inv.invoice_discount), InvoiceRounding::None)
            .map_err(|e| AppError::internal(format!("invoice totals: {e}")))?;
    Ok(lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| InvoiceLineState {
            share: totals.line_net.get(i).map_or(line.amount, |m| m.cents()),
            line,
        })
        .collect())
}

/// One line as it will be stored: the value and cost that posting will use.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PlanLine {
    original_line_id: Option<i64>,
    item_id: i64,
    description: String,
    is_stock: bool,
    qty: i64,
    unit_price: i64,
    net_unit_price: i64,
    amount: i64,
    condition: ReturnCondition,
    unit_cost: i64,
    cost_amount: i64,
}

/// Result of checking a return: the lines with their values and every error.
struct Check {
    lines: Vec<PlanLine>,
    net_total: i64,
    cost_total: i64,
    errors: Vec<FieldError>,
}

/// Check a return against F07 (F07-AC-001, F07-BR-001..004, F07-FR-003..009). Used by
/// `sales_return_validate` and again at posting. Zero-quantity lines are dropped.
fn check_return(
    tx: &dyn Tx,
    actor: &Actor,
    row: &SalesReturnRow,
    inputs: &[SalesReturnLineInput],
    reason_code: Option<&str>,
    reason_note: Option<&str>,
) -> AppResult<Check> {
    let mut errors = Vec::new();
    let invoice = match row.original_invoice_id {
        Some(id) => Some(
            tx.sales()
                .invoice(id)?
                .ok_or_else(|| AppError::not_found("Invoice not found"))?,
        ),
        None => None,
    };
    let state = match &invoice {
        Some(inv) => invoice_state(tx, inv)?,
        None => Vec::new(),
    };
    let mut running: BTreeMap<i64, i64> = BTreeMap::new();
    let mut lines = Vec::new();
    let kept: Vec<&SalesReturnLineInput> = inputs.iter().filter(|l| l.qty != 0).collect();
    if kept.is_empty() {
        errors.push(field(
            "lines",
            None,
            "NO_LINES",
            "Enter the quantity returned on at least one line",
        ));
    }
    for input in &kept {
        let line_no = Some(lines.len() as i64 + 1);
        if input.qty < 0 {
            errors.push(field(
                "qty",
                line_no,
                "NEGATIVE",
                "Quantity cannot be negative",
            ));
            continue;
        }
        match input.original_line_id {
            Some(orig_id) => {
                if invoice.is_none() {
                    errors.push(field(
                        "original_line_id",
                        line_no,
                        "NO_INVOICE",
                        "This return has no invoice to take the line from",
                    ));
                    continue;
                }
                let Some(st) = state.iter().find(|s| s.line.id == orig_id) else {
                    errors.push(field(
                        "original_line_id",
                        line_no,
                        "NOT_ON_INVOICE",
                        "The line is not on the invoice of this return",
                    ));
                    continue;
                };
                let sold = st.line.qty;
                let posted = tx.returns().returned_qty(orig_id, row.id)?;
                let earlier = running.get(&orig_id).copied().unwrap_or(0);
                let prior = posted + earlier;
                if returns::check_return_qty(input.qty, sold, prior).is_err() {
                    let left = returns::returnable_qty(sold, prior);
                    errors.push(field(
                        "qty",
                        line_no,
                        "EXCEEDS_SOLD",
                        &format!(
                            "Quantity is more than the line still has to return ({left} left)"
                        ),
                    ));
                    continue;
                }
                *running.entry(orig_id).or_insert(0) += input.qty;
                if input.item_id.is_some_and(|i| i != st.line.item_id) {
                    errors.push(field(
                        "item_id",
                        line_no,
                        "MISMATCH",
                        "The item differs from the invoice line",
                    ));
                }
                let amount = cumulative_part(st.share, sold, prior, input.qty)
                    .map_err(|e| AppError::internal(format!("return value: {e}")))?;
                let cost_amount = if st.line.is_stock {
                    cumulative_part(st.line.cost_amount.unwrap_or(0), sold, prior, input.qty)
                        .map_err(|e| AppError::internal(format!("return cost: {e}")))?
                } else {
                    0
                };
                lines.push(PlanLine {
                    original_line_id: Some(orig_id),
                    item_id: st.line.item_id,
                    description: st.line.description.clone(),
                    is_stock: st.line.is_stock,
                    qty: input.qty,
                    unit_price: st.line.unit_price,
                    net_unit_price: st.line.net_unit_price,
                    amount,
                    condition: if st.line.is_stock {
                        input.condition
                    } else {
                        ReturnCondition::Restock
                    },
                    unit_cost: unit_of(cost_amount, input.qty),
                    cost_amount,
                });
            }
            None => {
                if invoice.is_some() {
                    errors.push(field(
                        "original_line_id",
                        line_no,
                        "LINE_REQUIRED",
                        "A return from an invoice names its invoice lines",
                    ));
                    continue;
                }
                let Some(item_id) = input.item_id else {
                    errors.push(field(
                        "item_id",
                        line_no,
                        "REQUIRED",
                        "Choose the item returned",
                    ));
                    continue;
                };
                let Some(item) = tx.items().get(item_id)? else {
                    errors.push(field("item_id", line_no, "NOT_FOUND", "Item not found"));
                    continue;
                };
                if !item.is_active {
                    errors.push(field(
                        "item_id",
                        line_no,
                        "INACTIVE",
                        "This item is inactive",
                    ));
                    continue;
                }
                let unit_price = input.unit_price.unwrap_or(item.selling_price);
                if unit_price < 0 {
                    errors.push(field(
                        "unit_price",
                        line_no,
                        "NEGATIVE",
                        "The price cannot be negative",
                    ));
                    continue;
                }
                let amount = Money(unit_price).mul_qty(Qty(input.qty)).cents();
                let (unit_cost, cost_amount) = if item.is_stock {
                    (
                        item.last_cost,
                        Money(item.last_cost).mul_qty(Qty(input.qty)).cents(),
                    )
                } else {
                    (0, 0)
                };
                lines.push(PlanLine {
                    original_line_id: None,
                    item_id,
                    description: item.description.clone(),
                    is_stock: item.is_stock,
                    qty: input.qty,
                    unit_price,
                    net_unit_price: unit_price,
                    amount,
                    condition: if item.is_stock {
                        input.condition
                    } else {
                        ReturnCondition::Restock
                    },
                    unit_cost,
                    cost_amount,
                });
            }
        }
    }

    // Header rules.
    if row.reason_code.is_none() && reason_code.is_none() {
        errors.push(field(
            "reason_code",
            None,
            "REQUIRED",
            "Give the reason for the return",
        ));
    }
    if reason_code == Some("OTHER") && reason_note.is_none_or(|n| n.trim().is_empty()) {
        errors.push(field(
            "reason_note",
            None,
            "REQUIRED",
            "Say what the other reason is",
        ));
    }
    let needs_account = row.refund_method != "CASH";
    if needs_account && row.customer_id.is_none() {
        errors.push(field(
            "customer_id",
            None,
            "CUSTOMER_REQUIRED",
            "A credit to account or an exchange needs an account customer",
        ));
    }
    match &invoice {
        None => {
            if !actor.allows(SALES_RETURN_WITHOUT_INVOICE) {
                errors.push(field(
                    "original_invoice_id",
                    None,
                    "RETURN_WITHOUT_INVOICE",
                    "A return without an invoice needs a supervisor's approval",
                ));
            }
        }
        Some(inv) => {
            let sold_on = stored_date("business_date", &inv.business_date)?;
            let returned_on = stored_date("business_date", &row.business_date)?;
            if returned_on < sold_on {
                errors.push(field(
                    "business_date",
                    None,
                    "BEFORE_INVOICE",
                    "The return is dated before the invoice",
                ));
            }
            let limit = max_days(tx)?;
            if limit > 0 {
                let days =
                    returned_on.to_time().to_julian_day() - sold_on.to_time().to_julian_day();
                if i64::from(days) > limit {
                    errors.push(field(
                        "business_date",
                        None,
                        "RETURN_TOO_LATE",
                        "The invoice is older than the return limit. A supervisor must approve it",
                    ));
                }
            }
        }
    }
    let net_total = lines
        .iter()
        .try_fold(0i64, |acc, l| acc.checked_add(l.amount))
        .unwrap_or(i64::MAX);
    let cost_total = lines
        .iter()
        .try_fold(0i64, |acc, l| acc.checked_add(l.cost_amount))
        .unwrap_or(i64::MAX);
    if lines.is_empty() {
        // NO_LINES above covers the empty draft; a draft whose lines all failed has errors already.
    } else if net_total <= 0 {
        errors.push(field(
            "lines",
            None,
            "ZERO_VALUE",
            "A return must have a value",
        ));
    }
    Ok(Check {
        lines,
        net_total,
        cost_total,
        errors,
    })
}

/// Cents per unit of a line cost over `qty` thousandths, rounded half up.
fn unit_of(cost: i64, qty: i64) -> i64 {
    if qty <= 0 {
        return 0;
    }
    let n = i128::from(cost) * 1000;
    i64::try_from((n + i128::from(qty) / 2) / i128::from(qty)).unwrap_or(0)
}

/// A draft that can still change (posted returns are final).
fn draft(tx: &dyn Tx, id: i64) -> AppResult<SalesReturnRow> {
    let row = tx.returns().sales_return(id)?.ok_or_else(not_found)?;
    if row.status != "DRAFT" {
        return Err(
            AppError::conflict("This return is posted and cannot change")
                .with_details(serde_json::json!({ "reason": "POSTED" })),
        );
    }
    Ok(row)
}

/// A cashier edits their own drafts; a manager with `sales.draft.view_all` any.
fn ensure_owner(actor: &Actor, row: &SalesReturnRow) -> AppResult<()> {
    if row.created_by == actor.user_id || actor.allows(SALES_DRAFT_VIEW_ALL) {
        Ok(())
    } else {
        Err(AppError::forbidden("This return belongs to another user"))
    }
}

pub(crate) fn detail(tx: &dyn Tx, id: i64, show_cost: bool) -> AppResult<SalesReturnDetail> {
    let row = tx.returns().sales_return(id)?.ok_or_else(not_found)?;
    let lines = tx.returns().return_lines(id)?;
    let mut out = Vec::with_capacity(lines.len());
    for l in &lines {
        let (sold, before, left) = match l.original_line_id {
            Some(orig) => match tx.sales().line(orig)? {
                Some(sl) => {
                    let before = tx.returns().returned_qty(orig, id)?;
                    (
                        Some(sl.qty),
                        Some(before),
                        Some(returns::returnable_qty(sl.qty, before)),
                    )
                }
                None => (None, None, None),
            },
            None => (None, None, None),
        };
        out.push(SalesReturnLineDetail {
            line_no: l.line_no,
            original_line_id: l.original_line_id,
            item_id: l.item_id,
            item_code: Some(l.item_code.clone()),
            description: l.description.clone(),
            is_stock: l.is_stock,
            sold_qty: sold,
            returned_before: before,
            returnable_qty: left,
            qty: l.qty,
            unit_price: l.unit_price,
            net_unit_price: l.net_unit_price,
            amount: l.amount,
            condition: parse_condition(&l.condition)?,
            unit_cost: show_cost.then_some(l.unit_cost),
            cost_amount: show_cost.then_some(l.cost_amount),
            stock_movement_id: l.stock_movement_id,
            write_off_movement_id: l.write_off_movement_id,
        });
    }
    let original_invoice_number = match row.original_invoice_id {
        Some(inv) => tx.returns().invoice_number(inv)?,
        None => None,
    };
    let (exchange_invoice_id, exchange_invoice_number) = match row.exchange_invoice_id {
        Some(inv) => (Some(inv), tx.returns().invoice_number(inv)?),
        None => (None, None),
    };
    Ok(SalesReturnDetail {
        id: row.id,
        number: row.number.clone(),
        status: status_of(&row.status)?,
        business_date: row.business_date.clone(),
        original_invoice_id: row.original_invoice_id,
        original_invoice_number,
        customer_id: row.customer_id,
        customer_name: row.customer_name.clone(),
        reason_code: row.reason_code.as_deref().map(parse_reason).transpose()?,
        reason_note: row.reason_note.clone(),
        refund_method: parse_refund(&row.refund_method)?,
        net_total: row.net_total,
        cost_total: show_cost.then_some(row.cost_total),
        exchange_invoice_id,
        exchange_invoice_number,
        lines: out,
        posted_at: row.posted_at.clone(),
        printed_count: row.printed_count,
    })
}

/// Replace the lines of a draft with the checked lines (zero lines are dropped).
fn store_lines(tx: &dyn Tx, return_id: i64, lines: &[PlanLine]) -> AppResult<()> {
    let rows: Vec<NewSalesReturnLine> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| NewSalesReturnLine {
            line_no: i as i64 + 1,
            original_line_id: l.original_line_id,
            item_id: l.item_id,
            description: l.description.clone(),
            is_stock: l.is_stock,
            qty: l.qty,
            unit_price: l.unit_price,
            net_unit_price: l.net_unit_price,
            amount: l.amount,
            condition: condition_text(l.condition).to_string(),
            unit_cost: l.unit_cost,
            cost_amount: l.cost_amount,
        })
        .collect();
    tx.returns().replace_return_lines(return_id, &rows)
}

impl App {
    /// F07-FR-001: a draft return from a posted invoice. Every invoice line is
    /// prefilled with its sold quantity and price; the quantity returned starts at 0.
    pub fn sales_return_from_invoice(
        &self,
        ctx: &Ctx,
        req: SalesReturnFromInvoiceRequest,
    ) -> AppResult<SalesReturnDetail> {
        let actor = self.authorize(ctx, Some(SALES_RETURN_CREATE))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date().format();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "sales_return_from_invoice",
                actor.user_id,
                &at,
                || {
                    let inv = tx
                        .sales()
                        .invoice(req.invoice_id)?
                        .ok_or_else(|| AppError::not_found("Invoice not found"))?;
                    if inv.status != "POSTED" {
                        return Err(AppError::conflict("Only a posted invoice can be returned"));
                    }
                    let refund = if inv.on_account > 0 {
                        "ACCOUNT"
                    } else {
                        "CASH"
                    };
                    let id = tx.returns().insert_return(&NewSalesReturn {
                        business_date: &today,
                        original_invoice_id: Some(inv.id),
                        customer_id: inv.customer_id,
                        customer_name: inv.customer_name.as_deref(),
                        refund_method: refund,
                        client_request_id: &req.client_request_id,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let prefill: Vec<NewSalesReturnLine> = invoice_state(tx, &inv)?
                        .iter()
                        .enumerate()
                        .map(|(i, st)| NewSalesReturnLine {
                            line_no: i as i64 + 1,
                            original_line_id: Some(st.line.id),
                            item_id: st.line.item_id,
                            description: st.line.description.clone(),
                            is_stock: st.line.is_stock,
                            qty: 0,
                            unit_price: st.line.unit_price,
                            net_unit_price: st.line.net_unit_price,
                            amount: 0,
                            condition: "RESTOCK".to_string(),
                            unit_cost: 0,
                            cost_amount: 0,
                        })
                        .collect();
                    tx.returns().replace_return_lines(id, &prefill)?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "sales_return.created",
                        "sales_return",
                    );
                    rec.entity_id = Some(id);
                    rec.summary = Some(format!("Return started from invoice {}", inv.id));
                    tx.audit().insert(&rec)?;
                    detail(tx, id, show)
                },
            )
        })
    }

    /// F07-FR-003: a draft return without an invoice. The item, quantity and price are
    /// entered on the draft; a supervisor's approval is needed at posting unless the
    /// user holds `sales.return.without_invoice`.
    pub fn sales_return_new_draft(
        &self,
        ctx: &Ctx,
        req: SalesReturnNewDraftRequest,
    ) -> AppResult<SalesReturnDetail> {
        let actor = self.authorize(ctx, Some(SALES_RETURN_CREATE))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date().format();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "sales_return_new_draft",
                actor.user_id,
                &at,
                || {
                    let customer = match req.customer_id {
                        Some(cid) => Some(
                            tx.customers()
                                .get(cid)?
                                .ok_or_else(|| AppError::not_found("Customer not found"))?,
                        ),
                        None => None,
                    };
                    let id = tx.returns().insert_return(&NewSalesReturn {
                        business_date: &today,
                        original_invoice_id: None,
                        customer_id: customer.as_ref().map(|c| c.id),
                        customer_name: customer.as_ref().map(|c| c.name.as_str()),
                        refund_method: "CASH",
                        client_request_id: &req.client_request_id,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "sales_return.created",
                        "sales_return",
                    );
                    rec.entity_id = Some(id);
                    tx.audit().insert(&rec)?;
                    detail(tx, id, show)
                },
            )
        })
    }

    /// Replaces the reason, refund method, date and lines of a draft return.
    pub fn sales_return_save_draft(
        &self,
        ctx: &Ctx,
        req: SalesReturnSaveDraftRequest,
    ) -> AppResult<SalesReturnDetail> {
        let actor = self.authorize(ctx, Some(SALES_RETURN_CREATE))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let mut row = draft(tx, req.return_id)?;
            ensure_owner(&actor, &row)?;
            if let Some(d) = req.business_date.as_deref() {
                let date = DateYmd::parse(d).map_err(|_| {
                    AppError::invalid("business_date", "DATE", "Enter a valid date")
                })?;
                row.business_date =
                    check_document_date(self, &actor, "business_date", date)?.format();
            }
            if let Some(cid) = req.customer_id {
                if row.original_invoice_id.is_some() {
                    return Err(AppError::invalid(
                        "customer_id",
                        "FROM_INVOICE",
                        "A return from an invoice keeps the invoice's customer",
                    ));
                }
                let c = tx
                    .customers()
                    .get(cid)?
                    .ok_or_else(|| AppError::not_found("Customer not found"))?;
                row.customer_id = Some(c.id);
                row.customer_name = Some(c.name);
            }
            let note = req
                .reason_note
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty());
            if note.is_some_and(|n| n.chars().count() > 200) {
                return Err(AppError::invalid(
                    "reason_note",
                    "LENGTH",
                    "The note is at most 200 characters",
                ));
            }
            row.reason_code = req.reason_code.map(|r| reason_text(r).to_string());
            row.reason_note = note.map(str::to_string);
            row.refund_method = refund_text(req.refund_method).to_string();
            row.updated_at = Some(self.now_iso());
            row.updated_by = Some(actor.user_id);
            // Lines are checked for structure now (quantities, caps, lines of the invoice);
            // the value rules are reported by validate.
            let check = check_return(
                tx,
                &actor,
                &row,
                &req.lines,
                row.reason_code.as_deref(),
                row.reason_note.as_deref(),
            )?;
            let structural = check.errors.iter().any(|e| {
                matches!(
                    e.code.as_str(),
                    "EXCEEDS_SOLD" | "NOT_ON_INVOICE" | "LINE_REQUIRED" | "NEGATIVE" | "NO_INVOICE"
                )
            });
            if structural {
                return Err(AppError::invalid(
                    "lines",
                    "INVALID",
                    check
                        .errors
                        .iter()
                        .map(|e| e.message.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                ));
            }
            store_lines(tx, row.id, &check.lines)?;
            tx.returns().save_sales_return(&row)?;
            detail(tx, row.id, show)
        })
    }

    /// Checks a draft: the totals and every error (F07 §8 `sales_return_validate`).
    pub fn sales_return_validate(
        &self,
        ctx: &Ctx,
        req: SalesReturnIdRequest,
    ) -> AppResult<SalesReturnValidateResponse> {
        let actor = self.authorize(ctx, Some(SALES_RETURN_CREATE))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| {
            let row = tx
                .returns()
                .sales_return(req.return_id)?
                .ok_or_else(not_found)?;
            ensure_owner(&actor, &row)?;
            let inputs = stored_inputs(tx, &row)?;
            let check = check_return(
                tx,
                &actor,
                &row,
                &inputs,
                row.reason_code.as_deref(),
                row.reason_note.as_deref(),
            )?;
            Ok(SalesReturnValidateResponse {
                net_total: check.net_total,
                cost_total: show.then_some(check.cost_total),
                warnings: Vec::<Warning>::new(),
                errors: check.errors,
            })
        })
    }

    /// F07-FR-002..005 `sales_return_post`: re-check, number (SR-), restock or write off
    /// the stock, the receivable or the cash refund, the journal and the audit row.
    pub fn sales_return_post(
        &self,
        ctx: &Ctx,
        req: SalesReturnPostRequest,
    ) -> AppResult<SalesReturnPostResponse> {
        let actor = self.authorize(ctx, Some(SALES_RETURN_CREATE))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "sales_return_post",
                actor.user_id,
                &at,
                || post_return(self, tx, ctx, &actor, &req, &at, show),
            )
        })
    }

    /// Reads one return (F07-FR-008). Cost fields need `items.view_cost`.
    pub fn sales_return_get(
        &self,
        ctx: &Ctx,
        req: SalesReturnIdRequest,
    ) -> AppResult<SalesReturnDetail> {
        let actor =
            self.authorize_any(ctx, &[SALES_RETURN_CREATE, SALES_REPRINT, REPORTS_SALES])?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| detail(tx, req.return_id, show))
    }

    /// Search by number, invoice, customer, date and status (F07 §7).
    pub fn sales_return_search(
        &self,
        ctx: &Ctx,
        req: SalesReturnSearchRequest,
    ) -> AppResult<SalesReturnSearchResponse> {
        self.authorize_any(ctx, &[SALES_RETURN_CREATE, SALES_REPRINT, REPORTS_SALES])?;
        let q = crate::ports::SalesReturnSearch {
            number: req
                .number
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            invoice_id: req.invoice_id,
            customer_id: req.customer_id,
            from: req.from,
            to: req.to,
            status: req.status.map(|s| match s {
                SalesReturnStatus::Draft => "DRAFT".to_string(),
                SalesReturnStatus::Posted => "POSTED".to_string(),
            }),
            limit: req.limit.unwrap_or(100).clamp(1, 500),
        };
        self.read(|tx| {
            let mut rows = Vec::new();
            for r in tx.returns().search_sales_returns(&q)? {
                rows.push(SalesReturnSummary {
                    id: r.id,
                    number: r.number.clone(),
                    status: status_of(&r.status)?,
                    business_date: r.business_date.clone(),
                    original_invoice_id: r.original_invoice_id,
                    original_invoice_number: match r.original_invoice_id {
                        Some(i) => tx.returns().invoice_number(i)?,
                        None => None,
                    },
                    customer_name: r.customer_name.clone(),
                    refund_method: parse_refund(&r.refund_method)?,
                    net_total: r.net_total,
                });
            }
            Ok(SalesReturnSearchResponse { rows })
        })
    }

    /// Print text "SALES RETURN / CREDIT NOTE" with the original invoice (F07-FR-008).
    /// Each print of a posted return counts a copy.
    pub fn sales_return_print(
        &self,
        ctx: &Ctx,
        req: SalesReturnIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        self.document_text_print(ctx, sl_contract::dto::DocType::SalesReturn, req.return_id)
    }

    /// F07-FR-005 EXCHANGE: applies the return's credit to the balance on account of a new
    /// invoice of the same customer. The link is set once.
    pub fn sales_return_apply_exchange(
        &self,
        ctx: &Ctx,
        req: SalesReturnApplyExchangeRequest,
    ) -> AppResult<SalesReturnDetail> {
        let actor = self.authorize(ctx, Some(SALES_RETURN_CREATE))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let mut row = tx
                .returns()
                .sales_return(req.return_id)?
                .ok_or_else(not_found)?;
            if row.status != "POSTED" || row.refund_method != "EXCHANGE" {
                return Err(AppError::conflict(
                    "Only a posted exchange return can be applied",
                ));
            }
            if row.exchange_invoice_id.is_some() {
                return Err(AppError::conflict(
                    "This return is already applied to an exchange invoice",
                ));
            }
            let inv = tx
                .sales()
                .invoice(req.invoice_id)?
                .ok_or_else(|| AppError::not_found("Invoice not found"))?;
            if inv.status != "POSTED" || inv.customer_id != row.customer_id {
                return Err(AppError::invalid(
                    "invoice_id",
                    "CUSTOMER",
                    "The exchange invoice must be a posted invoice of the same customer",
                ));
            }
            let credit = tx
                .receivables()
                .entry_for_doc("SALE_RETURN", row.id)?
                .ok_or_else(|| AppError::internal("exchange return has no credit item"))?;
            let debit = tx
                .receivables()
                .entry_for_doc("SALE", inv.id)?
                .ok_or_else(|| {
                    AppError::conflict("The exchange invoice has no balance on account")
                })?;
            let applied = apply_pair(
                tx,
                &debit,
                &credit,
                today.format(),
                &at,
                actor.user_id,
                "EXCHANGE",
                row.id,
            )?;
            row.exchange_invoice_id = Some(inv.id);
            row.updated_at = Some(at.clone());
            row.updated_by = Some(actor.user_id);
            tx.returns().save_sales_return(&row)?;
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "sales_return.exchange_applied",
                "sales_return",
            );
            rec.entity_id = Some(row.id);
            rec.entity_code = row.number.clone();
            rec.summary = Some(format!(
                "Exchange credit {applied} applied to invoice {}",
                inv.id
            ));
            tx.audit().insert(&rec)?;
            detail(tx, row.id, show)
        })
    }
}

/// Apply `min(open debit, open credit)` between a debit and a credit item, or refuse
/// when nothing is open on either side. Returns the amount applied.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_pair(
    tx: &dyn Tx,
    debit: &ArEntryRow,
    credit: &ArEntryRow,
    business_date: String,
    at: &str,
    by: i64,
    source_type: &str,
    source_id: i64,
) -> AppResult<i64> {
    let debit_open = tx.receivables().allocated_on(debit.id)?;
    let credit_open = tx.receivables().allocated_on(credit.id)?;
    let open_debit = debit.amount - debit_open;
    let open_credit = -(credit.amount + credit_open);
    let amount = open_debit.min(open_credit);
    if amount <= 0 {
        return Err(AppError::conflict("There is nothing open to apply"));
    }
    tx.receivables().insert_allocation(&NewArAllocation {
        debit_entry_id: debit.id,
        credit_entry_id: credit.id,
        amount,
        discount_amount: 0,
        source_type,
        source_id,
        business_date: &business_date,
        at,
        by,
    })?;
    Ok(amount)
}

/// The stored lines of a draft as inputs, to check them again.
fn stored_inputs(tx: &dyn Tx, row: &SalesReturnRow) -> AppResult<Vec<SalesReturnLineInput>> {
    Ok(tx
        .returns()
        .return_lines(row.id)?
        .into_iter()
        .map(|l| SalesReturnLineInput {
            original_line_id: l.original_line_id,
            item_id: Some(l.item_id),
            qty: l.qty,
            // The stored price is what the line was saved with (an unlinked line's price is
            // not on the item, so posting must not fall back to the selling price).
            unit_price: Some(l.unit_price),
            condition: parse_condition(&l.condition).unwrap_or(ReturnCondition::Restock),
        })
        .collect())
}

/// The posting itself, inside the write transaction. See [`App::sales_return_post`].
fn post_return(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    req: &SalesReturnPostRequest,
    at: &str,
    show: bool,
) -> AppResult<SalesReturnPostResponse> {
    let mut row = draft(tx, req.return_id)?;
    ensure_owner(actor, &row)?;
    let stored = stored_inputs(tx, &row)?;
    let mut check = check_return(
        tx,
        actor,
        &row,
        &stored,
        row.reason_code.as_deref(),
        row.reason_note.as_deref(),
    )?;

    // The draft's date is checked again at posting (F07-FR-001): a back-date needs
    // `documents.backdate`, and no date may be in the future.
    let stored_on = stored_date("business_date", &row.business_date)?;
    let date = check_document_date(app, actor, "business_date", stored_on)?;

    // Approval (F07-AC-004, F07-FR-009): one supervisor token clears the approvable errors.
    let mut approval_id = None;
    let needs_approval = check
        .errors
        .iter()
        .any(|e| APPROVABLE.contains(&e.code.as_str()));
    if needs_approval && let Some(token) = req.approval_token.as_deref() {
        let grant = app.approval_consume(
            tx,
            token,
            SALES_RETURN_WITHOUT_INVOICE,
            actor.user_id,
            Some((RETURN_ENTITY, row.id)),
        )?;
        approval_id = Some(grant.approval_id);
        check
            .errors
            .retain(|e| !APPROVABLE.contains(&e.code.as_str()));
        let mut rec = app.audit_record(ctx, actor.user_id, "sales_return.approved", "sales_return");
        rec.approver_id = Some(grant.approver_id);
        rec.entity_id = Some(row.id);
        rec.summary = Some(format!(
            "approval {} used for return {}",
            grant.approval_id, row.id
        ));
        tx.audit().insert(&rec)?;
    }
    if !check.errors.is_empty() {
        let approvable = check
            .errors
            .iter()
            .all(|e| APPROVABLE.contains(&e.code.as_str()));
        let details = serde_json::json!({ "errors": check.errors });
        return Err(if approvable {
            AppError::new(
                ErrorCode::ApprovalRequired,
                "A supervisor approval is required to post this return",
            )
            .with_details(details)
        } else {
            AppError::new(ErrorCode::Validation, "The return cannot be posted yet")
                .with_details(details)
        });
    }

    // Lines of the posted return: zero lines are dropped; each line gets its stock.
    store_lines(tx, row.id, &check.lines)?;
    let ids: BTreeMap<i64, i64> = tx
        .returns()
        .return_lines(row.id)?
        .into_iter()
        .map(|l| (l.line_no, l.id))
        .collect();

    // F17-BR-003: each returned line takes its share of the sold line's tax (proportional to
    // the quantity, cumulative so that partial returns never over- or under-reverse). The
    // return is priced on its sale's basis.
    let (sold_qty, original_tax): (BTreeMap<i64, i64>, BTreeMap<i64, DocumentTaxLineRow>) =
        match row.original_invoice_id {
            Some(inv_id) => (
                tx.sales()
                    .lines(inv_id)?
                    .into_iter()
                    .map(|l| (l.id, l.qty))
                    .collect(),
                tx.tax()
                    .document_lines("SALE", inv_id)?
                    .into_iter()
                    .filter_map(|d| d.doc_line_id.map(|l| (l, d)))
                    .collect(),
            ),
            None => (BTreeMap::new(), BTreeMap::new()),
        };
    let mut taxed: Vec<(i64, DocumentTaxLineRow, Money, Money)> = Vec::new();
    let mut basis: Option<PriceBasis> = None;
    for (i, line) in check.lines.iter().enumerate() {
        let (Some(orig_id), Some(orig)) = (
            line.original_line_id,
            line.original_line_id.and_then(|l| original_tax.get(&l)),
        ) else {
            continue;
        };
        let line_id = *ids
            .get(&(i as i64 + 1))
            .ok_or_else(|| AppError::internal("return line missing after store"))?;
        let orig_qty = sold_qty.get(&orig_id).copied().unwrap_or(0);
        let prev = tx.returns().returned_qty(orig_id, row.id)?;
        let tax_part = sl_domain::tax::return_tax(Money(orig.tax), orig_qty, prev, line.qty)
            .map_err(|e| AppError::internal(format!("return tax: {e}")))?;
        let taxable_part =
            sl_domain::tax::return_tax(Money(orig.taxable), orig_qty, prev, line.qty)
                .map_err(|e| AppError::internal(format!("return tax: {e}")))?;
        basis = basis.or_else(|| PriceBasis::parse(&orig.price_basis));
        taxed.push((line_id, orig.clone(), taxable_part, tax_part));
    }
    let mut tax_by_code: BTreeMap<i64, (Option<i64>, i64)> = BTreeMap::new();
    let mut tax_total = Money::ZERO;
    for (line_id, orig, taxable_part, tax_part) in &taxed {
        tx.returns()
            .set_return_line_tax(*line_id, Some(orig.tax_code_id), tax_part.cents())?;
        tax::record_return_line(
            tx,
            tax::DocRef {
                doc_type: "SALE_RETURN",
                doc_id: row.id,
            },
            *line_id,
            orig,
            tax::Stamp {
                business_date: &date.format(),
                at,
            },
            *taxable_part,
            *tax_part,
        )?;
        let account = tx
            .tax()
            .code(orig.tax_code_id)?
            .and_then(|c| c.output_account_id);
        let e = tax_by_code.entry(orig.tax_code_id).or_insert((account, 0));
        e.1 += tax_part.cents();
        tax_total = tax_total
            .checked_add(*tax_part)
            .ok_or_else(|| AppError::internal("tax overflow"))?;
    }
    let basis = basis.unwrap_or(PriceBasis::Inclusive);

    let number = allocate_number(tx, "SR", date.to_time().year())?;
    let mut restock_total = 0i64;
    let mut write_off_total = 0i64;
    for (i, line) in check.lines.iter().enumerate() {
        let line_id = *ids
            .get(&(i as i64 + 1))
            .ok_or_else(|| AppError::internal("return line missing after store"))?;
        if !line.is_stock {
            continue;
        }
        let source = Source {
            source_type: "SALE_RETURN",
            source_id: Some(row.id),
            source_line_id: Some(line_id),
        };
        let received = inventory::receive_landed(
            tx,
            line.item_id,
            MovementKind::SaleReturn,
            line.qty,
            Money(line.cost_amount),
            date,
            source,
            actor.user_id,
            at,
        )?
        .ok_or_else(|| AppError::internal("return item is not a stock item"))?;
        restock_total += received.total_cost;
        let mut write_off_movement = None;
        if line.condition == ReturnCondition::Damaged {
            // Written off at once: the layer just restocked goes out as an adjustment.
            let written = inventory::issue_layers_first(
                tx,
                &Issue {
                    item_id: line.item_id,
                    kind: MovementKind::AdjustOut,
                    qty: line.qty,
                    business_date: date,
                    source: Source {
                        source_type: "SALE_RETURN_WRITE_OFF",
                        source_id: Some(row.id),
                        source_line_id: Some(line_id),
                    },
                    party_name: None,
                    unit_price: None,
                    user_id: actor.user_id,
                    at,
                    gate: NegativeGate::default(),
                },
                received.movement_id,
            )?
            .ok_or_else(|| AppError::internal("return item is not a stock item"))?;
            write_off_total += written.total_cost;
            write_off_movement = Some(written.movement_id);
        }
        tx.returns().set_return_line_postings(
            line_id,
            Some(received.movement_id),
            write_off_movement,
        )?;
    }

    // F17 §8: `value` is the returned net. Inclusive prices carry the tax inside it; exclusive
    // prices add the tax on top, so the customer is refunded that too.
    let value = check.net_total;
    let (revenue, refund) = match basis {
        PriceBasis::Inclusive => (value - tax_total.cents(), value),
        PriceBasis::Exclusive => (value, value + tax_total.cents()),
    };
    let narration = auto_narration(
        "Sales return",
        &number,
        row.customer_name.as_deref().or(Some("Walk-in")),
    );
    let mut lines_gl = vec![PostLine::debit(event("SALE.RETURN"), Money(revenue))];
    for (account, amount) in tax_by_code.into_values() {
        if amount != 0 {
            let account = match account {
                Some(id) => LineAccount::Id(id),
                None => event("TAX.OUTPUT"),
            };
            lines_gl.push(PostLine::debit(account, Money(amount)));
        }
    }
    let refund_on_account = row.refund_method != "CASH";
    if refund_on_account {
        let cid = row
            .customer_id
            .ok_or_else(|| AppError::internal("account refund without a customer"))?;
        let mut line = PostLine::credit(event("SALE_RETURN.AR"), Money(refund));
        line.party = Some(("CUSTOMER".to_string(), cid));
        lines_gl.push(line);
    } else {
        lines_gl.push(PostLine::credit(event("SALE.TENDER.CASH"), Money(refund)));
    }
    lines_gl.extend(inventory::movement_lines(
        MovementKind::SaleReturn,
        restock_total,
    ));
    lines_gl.extend(inventory::movement_lines(
        MovementKind::AdjustOut,
        write_off_total,
    ));
    let journal = inventory::post_journal(
        tx,
        date,
        narration,
        Source {
            source_type: "SALE_RETURN",
            source_id: Some(row.id),
            source_line_id: None,
        },
        lines_gl,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a return with a value must post a journal"))?;

    if refund_on_account {
        let cid = row.customer_id.unwrap_or_default();
        tx.receivables().insert_entry(&NewArEntry {
            customer_id: cid,
            business_date: &date.format(),
            due_date: None,
            doc_type: "SALE_RETURN",
            doc_id: row.id,
            doc_no: &number,
            amount: -refund,
            at,
            by: actor.user_id,
        })?;
    }

    row.status = "POSTED".to_string();
    row.number = Some(number.clone());
    row.business_date = date.format();
    row.refund_amount = refund;
    row.net_total = refund;
    row.cost_total = check.cost_total;
    row.journal_entry_id = Some(journal.entry_id);
    row.approval_id = approval_id;
    row.posted_at = Some(at.to_string());
    row.posted_by = Some(actor.user_id);
    row.updated_at = Some(at.to_string());
    row.updated_by = Some(actor.user_id);
    tx.returns().save_sales_return(&row)?;

    // F07-FR-007 / F15-AC-002: the commission of the original invoice is reversed in proportion.
    if let Some(invoice_id) = row.original_invoice_id {
        crate::commission::reverse_on_return(
            app, tx, ctx, actor, at, row.id, &number, date, invoice_id, revenue,
        )?;
    }

    let mut rec = app.audit_record(ctx, actor.user_id, "sales_return.posted", "sales_return");
    rec.entity_id = Some(row.id);
    rec.entity_code = Some(number.clone());
    rec.summary = Some(format!("Posted {number}: refund {refund} cents"));
    tx.audit().insert(&rec)?;

    Ok(SalesReturnPostResponse {
        sales_return: detail(tx, row.id, show)?,
        journal_number: journal.number,
        warnings: Vec::new(),
    })
}

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
    }
}
