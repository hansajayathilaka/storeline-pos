//! F13 purchase returns (F13-FR-020/021): a `PR-` document from a posted GRN (lines
//! pre-filled with the quantity still returnable) or free-form (supplier and items).
//! Posting issues the stock through the FIFO engine, preferring the GRN's own layers
//! (F05-FR-014), reduces the supplier payable or refunds cash, and posts the journal.
//! One transaction, like every posting (CLAUDE.md rule 2).

use crate::app::{App, idempotent};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::gl_entries::document_date;
use crate::inventory::{self, Issue, NegativeGate, Source};
use crate::ledger::{self, LineAccount, PostEntry, PostLine};
use crate::number_series::allocate_number;
use crate::ports::{
    DocumentTaxLineRow, NewApEntry, NewPurchaseReturn, NewPurchaseReturnLine, PurchaseReturnRow, Tx,
};
use crate::tax;
use sl_contract::ErrorCode;
use sl_contract::common::Warning;
use sl_contract::dto::{
    DocumentTextResponse, PurchaseReturnDetail, PurchaseReturnFromGrnRequest,
    PurchaseReturnIdRequest, PurchaseReturnLineDetail, PurchaseReturnLineInput,
    PurchaseReturnNewDraftRequest, PurchaseReturnPostRequest, PurchaseReturnPostResponse,
    PurchaseReturnSaveDraftRequest, PurchaseReturnStatus, RefundType,
};
use sl_contract::permissions::{
    ITEMS_VIEW_COST, STOCK_ADJUST_APPROVE, STOCK_RECEIVE, STOCK_RECEIVE_POST, STOCK_VIEW,
};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use sl_domain::purchasing as pur;
use sl_domain::qty::Qty;
use sl_domain::stock::{MovementKind, NegativePolicy};
use sl_domain::tax::PriceBasis;
use std::collections::{BTreeMap, BTreeSet};

fn not_found() -> AppError {
    AppError::not_found("Purchase return not found")
}

fn refund_text(r: RefundType) -> &'static str {
    match r {
        RefundType::Payable => "PAYABLE",
        RefundType::Cash => "CASH",
    }
}

fn parse_refund(s: &str) -> AppResult<RefundType> {
    match s {
        "PAYABLE" => Ok(RefundType::Payable),
        "CASH" => Ok(RefundType::Cash),
        other => Err(AppError::internal(format!("unknown refund type {other}"))),
    }
}

fn parse_return_status(s: &str) -> AppResult<PurchaseReturnStatus> {
    match s {
        "DRAFT" => Ok(PurchaseReturnStatus::Draft),
        "POSTED" => Ok(PurchaseReturnStatus::Posted),
        other => Err(AppError::internal(format!("unknown return status {other}"))),
    }
}

/// A draft return that can still change (posted returns are final).
fn draft(tx: &dyn Tx, id: i64) -> AppResult<PurchaseReturnRow> {
    let row = tx.purchasing().purchase_return(id)?.ok_or_else(not_found)?;
    if row.status != "DRAFT" {
        return Err(
            AppError::conflict("This purchase return is posted and cannot change")
                .with_details(serde_json::json!({ "reason": "POSTED" })),
        );
    }
    Ok(row)
}

/// The GRN line's quantity that is still returnable: received less posted returns
/// (F13-AC-005).
fn returnable(tx: &dyn Tx, grn_line_id: i64) -> AppResult<(i64, i64)> {
    let line = tx
        .purchasing()
        .grn_line(grn_line_id)?
        .ok_or_else(|| AppError::not_found("GRN line not found"))?;
    let returned = tx.purchasing().returned_qty(grn_line_id)?;
    Ok((line.qty, pur::returnable_qty(line.qty, returned)))
}

/// Check the lines of a return against its GRN and the stock they return (F13-FR-020).
/// Returns each line's unit cost (GRN cost when linked, last cost otherwise).
fn line_costs(
    tx: &dyn Tx,
    original_grn: Option<i64>,
    lines: &[PurchaseReturnLineInput],
) -> AppResult<Vec<(i64, i64, i64)>> {
    if lines.is_empty() {
        return Err(AppError::invalid(
            "lines",
            "REQUIRED",
            "Enter at least one line",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(lines.len());
    for l in lines {
        if l.qty <= 0 {
            return Err(AppError::invalid(
                "qty",
                "NOT_POSITIVE",
                "Quantity must be positive",
            ));
        }
        let item = tx
            .items()
            .get(l.item_id)?
            .ok_or_else(|| AppError::not_found("Item not found"))?;
        if !item.is_stock {
            return Err(AppError::invalid(
                "item_id",
                "NOT_STOCK",
                "Only stock items can be returned",
            ));
        }
        match l.grn_line_id {
            Some(gl_id) => {
                let gl = tx
                    .purchasing()
                    .grn_line(gl_id)?
                    .ok_or_else(|| AppError::not_found("GRN line not found"))?;
                if Some(gl.grn_id) != original_grn {
                    return Err(AppError::invalid(
                        "grn_line_id",
                        "NOT_THIS_GRN",
                        "The line belongs to a different GRN",
                    ));
                }
                if gl.item_id != l.item_id {
                    return Err(AppError::invalid(
                        "item_id",
                        "MISMATCH",
                        "The item differs from the GRN line",
                    ));
                }
                if !seen.insert(gl_id) {
                    return Err(AppError::invalid(
                        "lines",
                        "DUPLICATE_LINE",
                        "A GRN line can appear only once",
                    ));
                }
                let (_, left) = returnable(tx, gl_id)?;
                if l.qty > left {
                    return Err(AppError::invalid(
                        "qty",
                        "EXCEEDS_RECEIVED",
                        "Quantity is more than the GRN line still has to return",
                    )
                    .with_details(serde_json::json!({ "returnable_qty": left })));
                }
                out.push((
                    gl.unit_cost,
                    Money(gl.unit_cost).mul_qty(Qty(l.qty)).cents(),
                    gl_id,
                ));
            }
            None => {
                if original_grn.is_some() {
                    return Err(AppError::invalid(
                        "grn_line_id",
                        "REQUIRED",
                        "A return against a GRN names its GRN lines",
                    ));
                }
                out.push((
                    item.last_cost,
                    Money(item.last_cost).mul_qty(Qty(l.qty)).cents(),
                    0,
                ));
            }
        }
    }
    Ok(out)
}

pub(crate) fn detail(tx: &dyn Tx, id: i64, show: bool) -> AppResult<PurchaseReturnDetail> {
    let row = tx.purchasing().purchase_return(id)?.ok_or_else(not_found)?;
    let lines = tx.purchasing().return_lines(id)?;
    let mut out_lines = Vec::with_capacity(lines.len());
    for l in &lines {
        let returnable_qty = match l.grn_line_id {
            Some(gl) => Some(returnable(tx, gl)?.1),
            None => None,
        };
        out_lines.push(PurchaseReturnLineDetail {
            id: l.id,
            line_no: l.line_no,
            grn_line_id: l.grn_line_id,
            item_id: l.item_id,
            item_code: l.item_code.clone(),
            item_description: l.item_description.clone(),
            unit: l.unit.clone(),
            qty: l.qty,
            returnable_qty,
            unit_cost: show.then_some(l.unit_cost),
            value: show.then_some(l.value),
            stock_movement_id: l.stock_movement_id,
        });
    }
    let original_grn_number = match row.original_grn_id {
        Some(g) => tx.purchasing().grn(g)?.and_then(|g| g.number),
        None => None,
    };
    Ok(PurchaseReturnDetail {
        id: row.id,
        number: row.number.clone(),
        status: parse_return_status(&row.status)?,
        business_date: row.business_date.clone(),
        supplier_id: row.supplier_id,
        supplier_name: row.supplier_name.clone(),
        original_grn_id: row.original_grn_id,
        original_grn_number,
        reason: row.reason.clone(),
        refund_type: parse_refund(&row.refund_type)?,
        notes: row.notes.clone(),
        total: show.then_some(row.total),
        lines: out_lines,
        posted_at: row.posted_at.clone(),
        printed_count: row.printed_count,
    })
}

/// Rewrite the draft's lines with their current costs and totals.
fn store_lines(
    tx: &dyn Tx,
    row: &mut PurchaseReturnRow,
    lines: &[PurchaseReturnLineInput],
    costs: &[(i64, i64, i64)],
) -> AppResult<()> {
    let rows: Vec<NewPurchaseReturnLine> = lines
        .iter()
        .zip(costs)
        .enumerate()
        .map(|(i, (l, (unit, value, gl)))| NewPurchaseReturnLine {
            line_no: i64::try_from(i + 1).unwrap_or(i64::MAX),
            grn_line_id: (*gl != 0).then_some(*gl),
            item_id: l.item_id,
            qty: l.qty,
            unit_cost: *unit,
            value: *value,
        })
        .collect();
    tx.purchasing().replace_return_lines(row.id, &rows)?;
    row.total = costs.iter().map(|(_, v, _)| *v).sum();
    Ok(())
}

fn negative_warning_for(tx: &dyn Tx, item_id: i64, qty: i64) -> AppResult<Option<Warning>> {
    let on_hand = tx.stock().balance(item_id)?.qty;
    Ok(sl_domain::stock::shortfall(on_hand, qty).map(|short| {
        inventory::negative_warning(
            item_id,
            on_hand,
            short,
            format!("{}:{item_id}", inventory::NEGATIVE_STOCK),
        )
    }))
}

impl App {
    /// F13-FR-020: a draft return against a posted GRN, its lines pre-filled with what
    /// is still returnable.
    pub fn purchase_return_from_grn(
        &self,
        ctx: &Ctx,
        req: PurchaseReturnFromGrnRequest,
    ) -> AppResult<PurchaseReturnDetail> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE))?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "purchase_return_from_grn",
                actor.user_id,
                &at,
                || {
                    let grn = tx
                        .purchasing()
                        .grn(req.grn_id)?
                        .ok_or_else(|| AppError::not_found("GRN not found"))?;
                    if grn.status == "DRAFT" || grn.status == "REVERSED" {
                        return Err(AppError::conflict("Only a posted GRN can be returned"));
                    }
                    let id = tx.purchasing().insert_purchase_return(&NewPurchaseReturn {
                        business_date: &date.format(),
                        supplier_id: grn.supplier_id,
                        supplier_name: &grn.supplier_name,
                        original_grn_id: Some(grn.id),
                        refund_type: if grn.payment_type == "CASH" {
                            "CASH"
                        } else {
                            "PAYABLE"
                        },
                        client_request_id: Some(req.client_request_id.as_str()),
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let mut lines: Vec<PurchaseReturnLineInput> = Vec::new();
                    for gl in tx.purchasing().grn_lines(grn.id)? {
                        let left =
                            pur::returnable_qty(gl.qty, tx.purchasing().returned_qty(gl.id)?);
                        if left > 0 {
                            lines.push(PurchaseReturnLineInput {
                                grn_line_id: Some(gl.id),
                                item_id: gl.item_id,
                                qty: left,
                            });
                        }
                    }
                    let mut row = tx.purchasing().purchase_return(id)?.ok_or_else(not_found)?;
                    if !lines.is_empty() {
                        let costs = line_costs(tx, Some(grn.id), &lines)?;
                        store_lines(tx, &mut row, &lines, &costs)?;
                        tx.purchasing().save_purchase_return(&row)?;
                    }
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "purchase_return.created",
                        "purchase_return",
                    );
                    rec.entity_id = Some(id);
                    tx.audit().insert(&rec)?;
                    detail(tx, id, show)
                },
            )
        })
    }

    /// F13-FR-020: a free-form draft return (supplier and items).
    pub fn purchase_return_new_draft(
        &self,
        ctx: &Ctx,
        req: PurchaseReturnNewDraftRequest,
    ) -> AppResult<PurchaseReturnDetail> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE))?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "purchase_return_new_draft",
                actor.user_id,
                &at,
                || {
                    let supplier = tx
                        .suppliers()
                        .get(req.supplier_id)?
                        .ok_or_else(|| AppError::not_found("Supplier not found"))?;
                    let id = tx.purchasing().insert_purchase_return(&NewPurchaseReturn {
                        business_date: &date.format(),
                        supplier_id: supplier.id,
                        supplier_name: &supplier.name,
                        original_grn_id: None,
                        refund_type: "PAYABLE",
                        client_request_id: Some(req.client_request_id.as_str()),
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "purchase_return.created",
                        "purchase_return",
                    );
                    rec.entity_id = Some(id);
                    tx.audit().insert(&rec)?;
                    detail(tx, id, show)
                },
            )
        })
    }

    /// Replace the reason, refund type, notes and lines of a draft return.
    pub fn purchase_return_save_draft(
        &self,
        ctx: &Ctx,
        req: PurchaseReturnSaveDraftRequest,
    ) -> AppResult<PurchaseReturnDetail> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let mut row = draft(tx, req.return_id)?;
            if let Some(d) = req.business_date.as_deref() {
                let date = DateYmd::parse(d).map_err(|_| {
                    AppError::invalid("business_date", "DATE", "Enter a valid date")
                })?;
                row.business_date =
                    crate::gl_entries::check_document_date(self, &actor, "business_date", date)?
                        .format();
            }
            let reason = req.reason.trim().to_string();
            if reason.chars().count() > 200 {
                return Err(AppError::invalid(
                    "reason",
                    "LENGTH",
                    "The reason is at most 200 characters",
                ));
            }
            let costs = line_costs(tx, row.original_grn_id, &req.lines)?;
            row.reason = reason;
            row.refund_type = refund_text(req.refund_type).to_string();
            row.notes = req
                .notes
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty());
            row.updated_at = self.now_iso();
            row.updated_by = actor.user_id;
            store_lines(tx, &mut row, &req.lines, &costs)?;
            let id = row.id;
            tx.purchasing().save_purchase_return(&row)?;
            detail(tx, id, show)
        })
    }

    pub fn purchase_return_get(
        &self,
        ctx: &Ctx,
        req: PurchaseReturnIdRequest,
    ) -> AppResult<PurchaseReturnDetail> {
        let actor = self.authorize_any(ctx, &[STOCK_RECEIVE, STOCK_VIEW])?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| detail(tx, req.return_id, show))
    }

    /// F13-FR-021: post a draft return in one transaction.
    pub fn purchase_return_post(
        &self,
        ctx: &Ctx,
        req: PurchaseReturnPostRequest,
    ) -> AppResult<PurchaseReturnPostResponse> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE_POST))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "purchase_return_post",
                actor.user_id,
                &at,
                || {
                    let mut row = draft(tx, req.return_id)?;
                    if row.reason.trim().is_empty() {
                        return Err(AppError::invalid(
                            "reason",
                            "REQUIRED",
                            "Give a reason for the return",
                        ));
                    }
                    let stored = tx.purchasing().return_lines(row.id)?;
                    let inputs: Vec<PurchaseReturnLineInput> = stored
                        .iter()
                        .map(|l| PurchaseReturnLineInput {
                            grn_line_id: l.grn_line_id,
                            item_id: l.item_id,
                            qty: l.qty,
                        })
                        .collect();
                    // Re-check against the GRN and the current costs at posting time.
                    if let Some(g) = row.original_grn_id {
                        let grn = tx.purchasing().grn(g)?.ok_or_else(not_found)?;
                        if grn.status != "POSTED" {
                            return Err(AppError::conflict("The GRN of this return is not posted"));
                        }
                    }
                    let costs = line_costs(tx, row.original_grn_id, &inputs)?;
                    store_lines(tx, &mut row, &inputs, &costs)?;

                    // The draft's date is checked again at posting (F13-FR-020): the
                    // poster must be allowed to back-date it, and it may not be future.
                    let stored_date = DateYmd::parse(&row.business_date)
                        .map_err(|e| AppError::internal(format!("stored return date: {e}")))?;
                    let date = crate::gl_entries::check_document_date(
                        self,
                        &actor,
                        "business_date",
                        stored_date,
                    )?;

                    // Stock: a shortfall is negative stock (F05-FR-003). Under WARN the user
                    // acknowledges each item; under BLOCK a supervisor's approval token for
                    // stock.adjust.approve is needed, otherwise the call returns
                    // APPROVAL_REQUIRED. Under ALLOW nothing is asked.
                    let policy = inventory::negative_policy(tx)?;
                    let mut warnings = Vec::new();
                    for l in &inputs {
                        if let Some(w) = negative_warning_for(tx, l.item_id, l.qty)? {
                            warnings.push(w);
                        }
                    }
                    let approved = match (policy, req.approval_token.as_deref()) {
                        (NegativePolicy::Block, _) if warnings.is_empty() => false,
                        (NegativePolicy::Block, Some(token)) => {
                            self.approval_consume(
                                tx,
                                token,
                                STOCK_ADJUST_APPROVE,
                                actor.user_id,
                                Some(("purchase_return", row.id)),
                            )?;
                            true
                        }
                        (NegativePolicy::Block, None) => {
                            return Err(AppError::new(
                                ErrorCode::ApprovalRequired,
                                "This return would leave stock negative. A supervisor approval is required",
                            )
                            .with_details(serde_json::json!({ "reason": "NEGATIVE_STOCK" })));
                        }
                        _ => false,
                    };
                    let mut acknowledged: Vec<Warning> = Vec::new();
                    if policy == NegativePolicy::Warn {
                        let unacked: Vec<&Warning> = warnings
                            .iter()
                            .filter(|w| !req.acknowledged_warnings.iter().any(|a| a == &w.key))
                            .collect();
                        if !unacked.is_empty() {
                            return Err(AppError::new(
                                sl_contract::ErrorCode::Validation,
                                "Please acknowledge the warnings",
                            )
                            .with_details(serde_json::json!({ "warnings": unacked })));
                        }
                        acknowledged = warnings
                            .into_iter()
                            .filter(|w| req.acknowledged_warnings.iter().any(|a| a == &w.key))
                            .collect();
                    }
                    let gate = NegativeGate {
                        acknowledged: &req.acknowledged_warnings,
                        approved,
                    };

                    let number = allocate_number(tx, "PR", date.to_time().year())?;
                    let mut inventory_out = 0i64;
                    let mut movements = 0i64;
                    for (line, input) in stored.iter().zip(&inputs) {
                        let source = Source {
                            source_type: "PURCHASE_RETURN",
                            source_id: Some(row.id),
                            source_line_id: Some(line.id),
                        };
                        let issue = Issue {
                            item_id: input.item_id,
                            kind: MovementKind::PurchaseReturn,
                            qty: input.qty,
                            business_date: date,
                            source,
                            party_name: Some(row.supplier_name.as_str()),
                            unit_price: None,
                            user_id: actor.user_id,
                            at: &at,
                            gate,
                        };
                        // Linked returns take the GRN's own layers first (F05-FR-014).
                        let posted = match input.grn_line_id {
                            Some(gl) => {
                                let grn_movement = tx
                                    .purchasing()
                                    .grn_line(gl)?
                                    .and_then(|g| g.stock_movement_id)
                                    .ok_or_else(|| {
                                        AppError::internal("GRN line has no stock movement")
                                    })?;
                                inventory::issue_layers_first(tx, &issue, grn_movement)?
                            }
                            None => inventory::issue(tx, &issue)?,
                        }
                        .ok_or_else(|| AppError::internal("return item is not a stock item"))?;
                        tx.purchasing()
                            .set_return_line_movement(line.id, posted.movement_id)?;
                        inventory_out -= posted.total_cost;
                        movements += 1;
                    }

                    // F17-BR-003: each returned line takes its share of its GRN line's tax, by quantity
                    // (cumulative). Recoverable tax is claimed back; non-recoverable tax left with the
                    // stock at cost. The return is priced on the GRN's basis.
                    let grn_tax: BTreeMap<i64, DocumentTaxLineRow> = match row.original_grn_id {
                        Some(g) => tx
                            .tax()
                            .document_lines("GRN", g)?
                            .into_iter()
                            .filter_map(|d| d.doc_line_id.map(|l| (l, d)))
                            .collect(),
                        None => BTreeMap::new(),
                    };
                    let mut tax_ret_total = Money::ZERO;
                    let mut recoverable_total = 0i64;
                    let mut input_by_code: BTreeMap<i64, (Option<i64>, i64)> = BTreeMap::new();
                    let mut basis: Option<PriceBasis> = None;
                    for line in &stored {
                        let Some(grn_line_id) = line.grn_line_id else { continue };
                        let Some(orig) = grn_tax.get(&grn_line_id) else { continue };
                        let grn_qty = tx.purchasing().grn_line(grn_line_id)?.map_or(0, |g| g.qty);
                        let prev = tx.purchasing().returned_qty(grn_line_id)?;
                        let tax_part = sl_domain::tax::return_tax(Money(orig.tax), grn_qty, prev, line.qty)
                            .map_err(|e| AppError::internal(format!("return tax: {e}")))?;
                        let taxable_part =
                            sl_domain::tax::return_tax(Money(orig.taxable), grn_qty, prev, line.qty)
                                .map_err(|e| AppError::internal(format!("return tax: {e}")))?;
                        basis = basis.or_else(|| PriceBasis::parse(&orig.price_basis));
                        tx.purchasing()
                            .set_return_line_tax(line.id, Some(orig.tax_code_id), tax_part.cents())?;
                        tax::record_return_line(
                            tx,
                            tax::DocRef { doc_type: "PURCHASE_RETURN", doc_id: row.id },
                            line.id,
                            orig,
                            tax::Stamp { business_date: &date.format(), at: &at },
                            taxable_part,
                            tax_part,
                        )?;
                        tax_ret_total = tax_ret_total
                            .checked_add(tax_part)
                            .ok_or_else(|| AppError::internal("tax overflow"))?;
                        if orig.recoverable && tax_part.cents() != 0 {
                            recoverable_total += tax_part.cents();
                            let account = tx.tax().code(orig.tax_code_id)?.and_then(|c| c.input_account_id);
                            let e = input_by_code.entry(orig.tax_code_id).or_insert((account, 0));
                            e.1 += tax_part.cents();
                        }
                    }
                    let basis = basis.unwrap_or(PriceBasis::Inclusive);

                    // Journal: the payable (or cash) falls by what was billed for the goods returned
                    // (plus their tax, under exclusive prices); the inventory leaves at its layers'
                    // cost; recoverable input tax is credited back; the difference is purchase price variance.
                    let value = row.total;
                    let settle_value = match basis {
                        PriceBasis::Inclusive => value,
                        PriceBasis::Exclusive => value + tax_ret_total.cents(),
                    };
                    let variance = pur::return_variance(
                        Money(settle_value - recoverable_total),
                        Money(inventory_out),
                    )
                    .ok_or_else(|| AppError::internal("return variance overflow"))?
                    .cents();
                    if value <= 0 {
                        return Err(AppError::invalid(
                            "lines",
                            "ZERO_VALUE",
                            "A return must have a value",
                        ));
                    }
                    let settle_key = if row.refund_type == "CASH" {
                        "GRN.CASH"
                    } else {
                        "GRN.PAYABLE"
                    };
                    // A payable refund names the supplier it reduces (F16 party lines).
                    let settle = PostLine::debit(
                        LineAccount::Event {
                            key: settle_key.into(),
                            qualifier: None,
                        },
                        Money(settle_value),
                    );
                    let settle = if settle_key == "GRN.PAYABLE" {
                        crate::purchasing::with_party(settle, row.supplier_id)
                    } else {
                        settle
                    };
                    let mut lines = vec![
                        settle,
                        PostLine::credit(
                            LineAccount::Event {
                                key: "STOCK.INVENTORY".into(),
                                qualifier: None,
                            },
                            Money(inventory_out),
                        ),
                    ];
                    for (account, amount) in input_by_code.into_values() {
                        if amount != 0 {
                            let account = match account {
                                Some(id) => LineAccount::Id(id),
                                None => LineAccount::Event {
                                    key: "TAX.INPUT".into(),
                                    qualifier: None,
                                },
                            };
                            lines.push(PostLine::credit(account, Money(amount)));
                        }
                    }
                    if variance > 0 {
                        lines.push(PostLine::credit(
                            LineAccount::Event {
                                key: "GRN.PPV".into(),
                                qualifier: None,
                            },
                            Money(variance),
                        ));
                    } else if variance < 0 {
                        lines.push(PostLine::debit(
                            LineAccount::Event {
                                key: "GRN.PPV".into(),
                                qualifier: None,
                            },
                            Money(-variance),
                        ));
                    }
                    let journal = ledger::post_entry(
                        tx,
                        &PostEntry {
                            number_series: "JE",
                            business_date: date,
                            narration: format!("Purchase return {number}: {}", row.supplier_name),
                            source_type: "PURCHASE_RETURN".to_string(),
                            source_id: Some(row.id),
                            reversal_of_id: None,
                            lines,
                            user_id: actor.user_id,
                            at: at.clone(),
                        },
                    )?;
                    if row.refund_type == "PAYABLE" && value > 0 {
                        tx.purchasing().insert_ap_entry(&NewApEntry {
                            supplier_id: row.supplier_id,
                            business_date: &row.business_date,
                            due_date: None,
                            doc_type: "PURCHASE_RETURN",
                            doc_id: row.id,
                            doc_no: &number,
                            supplier_invoice_no: None,
                            amount: -settle_value,
                            at: &at,
                            by: actor.user_id,
                        })?;
                    }

                    row.status = "POSTED".to_string();
                    row.number = Some(number.clone());
                    row.journal_entry_id = Some(journal.entry_id);
                    row.posted_at = Some(at.clone());
                    row.posted_by = Some(actor.user_id);
                    row.updated_at = at.clone();
                    row.updated_by = actor.user_id;
                    let id = row.id;
                    tx.purchasing().save_purchase_return(&row)?;

                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "purchase_return.posted",
                        "purchase_return",
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(number);
                    tx.audit().insert(&rec)?;

                    Ok(PurchaseReturnPostResponse {
                        purchase_return: detail(tx, id, show)?,
                        journal_number: journal.number,
                        movements,
                        warnings: acknowledged,
                    })
                },
            )
        })
    }

    /// The return as plain text ("PURCHASE RETURN"); a posted return counts a copy.
    pub fn purchase_return_print(
        &self,
        ctx: &Ctx,
        req: PurchaseReturnIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        self.document_text_print(
            ctx,
            sl_contract::dto::DocType::PurchaseReturn,
            req.return_id,
        )
    }
}
