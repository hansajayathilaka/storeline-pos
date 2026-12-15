//! F05 stock adjustments (F05-FR-030/031): a draft of signed quantities for
//! damage, loss, found stock and similar. Storekeepers draft; a Manager or Owner
//! posts. Posting writes one movement and journal per line, one transaction.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::inventory::{
    self, Issue, NEGATIVE_STOCK, NegativeGate, Receipt, Source, movement_lines, post_journal,
};
use crate::ledger;
use crate::number_series::allocate_number;
use crate::ports::{AdjustmentLineRow, AdjustmentRow, NewAdjustment, NewAdjustmentLine, Tx};
use sl_contract::common::Warning;
use sl_contract::dto::{
    AdjustmentLine, AdjustmentReason, AdjustmentStatus, StockAdjustment,
    StockAdjustmentCreateRequest, StockAdjustmentIdRequest, StockAdjustmentLineInput,
    StockAdjustmentPostRequest, StockAdjustmentPostResponse, StockAdjustmentUpdateRequest,
};
use sl_contract::permissions::{ITEMS_VIEW_COST, STOCK_ADJUST, STOCK_ADJUST_APPROVE, STOCK_VIEW};
use sl_domain::date::DateYmd;
use sl_domain::stock::{self, MovementKind, NegativePolicy};
use std::collections::BTreeSet;

fn reason_code(reason: AdjustmentReason) -> &'static str {
    match reason {
        AdjustmentReason::Damaged => "DAMAGED",
        AdjustmentReason::Lost => "LOST",
        AdjustmentReason::Found => "FOUND",
        AdjustmentReason::WarrantyReplacement => "WARRANTY_REPLACEMENT",
        AdjustmentReason::OwnUse => "OWN_USE",
        AdjustmentReason::Other => "OTHER",
    }
}

fn parse_reason(s: &str) -> AppResult<AdjustmentReason> {
    match s {
        "DAMAGED" => Ok(AdjustmentReason::Damaged),
        "LOST" => Ok(AdjustmentReason::Lost),
        "FOUND" => Ok(AdjustmentReason::Found),
        "WARRANTY_REPLACEMENT" => Ok(AdjustmentReason::WarrantyReplacement),
        "OWN_USE" => Ok(AdjustmentReason::OwnUse),
        "OTHER" => Ok(AdjustmentReason::Other),
        other => Err(AppError::internal(format!(
            "unknown adjustment reason {other}"
        ))),
    }
}

fn parse_status(s: &str) -> AppResult<AdjustmentStatus> {
    match s {
        "DRAFT" => Ok(AdjustmentStatus::Draft),
        "POSTED" => Ok(AdjustmentStatus::Posted),
        other => Err(AppError::internal(format!(
            "unknown adjustment status {other}"
        ))),
    }
}

fn not_found() -> AppError {
    AppError::not_found("Stock adjustment not found")
}

/// Check the lines of a draft: non-zero signed quantities, stock items only, each
/// item once, and a cost for every gain that has no cost to fall back on.
fn check_lines(tx: &dyn Tx, lines: &[StockAdjustmentLineInput]) -> AppResult<()> {
    if lines.is_empty() {
        return Err(AppError::invalid(
            "lines",
            "REQUIRED",
            "Enter at least one line",
        ));
    }
    let mut seen = BTreeSet::new();
    for line in lines {
        if line.qty == 0 {
            return Err(AppError::invalid(
                "qty",
                "ZERO",
                "A quantity cannot be zero",
            ));
        }
        if !seen.insert(line.item_id) {
            return Err(AppError::invalid(
                "lines",
                "DUPLICATE_ITEM",
                "An item can appear only once in an adjustment",
            ));
        }
        let item = tx
            .items()
            .get(line.item_id)?
            .ok_or_else(|| AppError::not_found("Item not found"))?;
        if !item.is_stock {
            return Err(AppError::invalid(
                "item_id",
                "NOT_STOCK",
                "Only stock items can be adjusted",
            ));
        }
        if let Some(cost) = line.unit_cost {
            stock::check_unit_cost(cost).map_err(inventory::stock_error)?;
        }
        if line.qty > 0 && line.unit_cost.unwrap_or(item.last_cost) <= 0 {
            return Err(AppError::invalid(
                "unit_cost",
                "REQUIRED",
                format!("Enter a unit cost for {} to add stock", item.code),
            ));
        }
    }
    Ok(())
}

fn line_rows(lines: &[StockAdjustmentLineInput]) -> Vec<NewAdjustmentLine<'_>> {
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| NewAdjustmentLine {
            line_no: i64::try_from(i + 1).unwrap_or(i64::MAX),
            item_id: l.item_id,
            qty: l.qty,
            unit_cost: l.unit_cost,
            note: l.note.as_deref(),
        })
        .collect()
}

fn to_line(row: &AdjustmentLineRow, show_cost: bool) -> AdjustmentLine {
    AdjustmentLine {
        id: row.id,
        line_no: row.line_no,
        item_id: row.item_id,
        item_code: row.item_code.clone(),
        item_description: row.item_description.clone(),
        unit: row.unit.clone(),
        qty: row.qty,
        unit_cost: if show_cost { row.unit_cost } else { None },
        last_cost: show_cost.then_some(row.last_cost),
        note: row.note.clone(),
        stock_movement_id: row.stock_movement_id,
    }
}

fn adjustment_detail(tx: &dyn Tx, id: i64, show_cost: bool) -> AppResult<StockAdjustment> {
    let row = tx.stock_docs().adjustment(id)?.ok_or_else(not_found)?;
    let mut lines = tx.stock_docs().adjustment_lines(id)?;
    lines.sort_by_key(|l| l.line_no);
    Ok(StockAdjustment {
        id: row.id,
        number: row.number.clone(),
        reason: parse_reason(&row.reason)?,
        status: parse_status(&row.status)?,
        business_date: row.business_date.clone(),
        note: row.note.clone(),
        lines: lines.iter().map(|l| to_line(l, show_cost)).collect(),
        posted_at: row.posted_at.clone(),
        row_version: row.row_version,
    })
}

/// A draft that can still change. Posted adjustments are never edited (rule 3).
fn draft(tx: &dyn Tx, id: i64) -> AppResult<AdjustmentRow> {
    let row = tx.stock_docs().adjustment(id)?.ok_or_else(not_found)?;
    if row.status != "DRAFT" {
        return Err(AppError::conflict(
            "This adjustment is posted and cannot change",
        ));
    }
    Ok(row)
}

/// Every negative-stock warning the posting would raise, one per item, before
/// anything is written (F05-FR-003).
fn negative_warnings(tx: &dyn Tx, lines: &[AdjustmentLineRow]) -> AppResult<Vec<Warning>> {
    let mut out = Vec::new();
    for line in lines.iter().filter(|l| l.qty < 0) {
        let on_hand = tx.stock().balance(line.item_id)?.qty;
        if let Some(short) = stock::shortfall(on_hand, -line.qty) {
            out.push(inventory::negative_warning(
                line.item_id,
                on_hand,
                short,
                format!("{NEGATIVE_STOCK}:{}", line.item_id),
            ));
        }
    }
    Ok(out)
}

impl App {
    /// F05-FR-030: start a draft. The number is allocated when it is posted.
    pub fn stock_adjustment_create(
        &self,
        ctx: &Ctx,
        req: StockAdjustmentCreateRequest,
    ) -> AppResult<StockAdjustment> {
        let actor = self.authorize(ctx, Some(STOCK_ADJUST))?;
        let date = crate::gl_entries::document_date(
            self,
            &actor,
            "business_date",
            req.business_date.as_deref(),
        )?;
        let note = req
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "stock_adjustment_create",
                actor.user_id,
                &at,
                || {
                    check_lines(tx, &req.lines)?;
                    let id = tx.stock_docs().insert_adjustment(&NewAdjustment {
                        reason: reason_code(req.reason),
                        business_date: &date.format(),
                        note: note.as_deref(),
                        at: &at,
                        by: actor.user_id,
                    })?;
                    tx.stock_docs()
                        .replace_adjustment_lines(id, &line_rows(&req.lines))?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "stock_adjustment.created",
                        "stock_adjustment",
                    );
                    rec.entity_id = Some(id);
                    tx.audit().insert(&rec)?;
                    adjustment_detail(tx, id, show)
                },
            )
        })
    }

    /// Replace the reason, note and lines of a draft.
    pub fn stock_adjustment_update(
        &self,
        ctx: &Ctx,
        req: StockAdjustmentUpdateRequest,
    ) -> AppResult<StockAdjustment> {
        let actor = self.authorize(ctx, Some(STOCK_ADJUST))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let mut row = draft(tx, req.adjustment_id)?;
            if req.row_version.is_some_and(|v| v != row.row_version) {
                return Err(AppError::stale("stock adjustment"));
            }
            check_lines(tx, &req.lines)?;
            row.reason = reason_code(req.reason).to_string();
            row.note = req
                .note
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string);
            row.updated_at = at.clone();
            row.updated_by = actor.user_id;
            row.row_version += 1;
            let id = row.id;
            tx.stock_docs().save_adjustment(&row)?;
            tx.stock_docs()
                .replace_adjustment_lines(id, &line_rows(&req.lines))?;
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "stock_adjustment.updated",
                "stock_adjustment",
            );
            rec.entity_id = Some(id);
            tx.audit().insert(&rec)?;
            adjustment_detail(tx, id, show)
        })
    }

    pub fn stock_adjustment_get(
        &self,
        ctx: &Ctx,
        req: StockAdjustmentIdRequest,
    ) -> AppResult<StockAdjustment> {
        let actor = self.authorize_any(ctx, &[STOCK_ADJUST, STOCK_VIEW])?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| adjustment_detail(tx, req.adjustment_id, show))
    }

    /// F05-FR-031: post a draft. A Manager or Owner posts. Under `BLOCK`, a
    /// negative result needs an approval token for this adjustment; under `WARN`
    /// the user acknowledges each negative item.
    pub fn stock_adjustment_post(
        &self,
        ctx: &Ctx,
        req: StockAdjustmentPostRequest,
    ) -> AppResult<StockAdjustmentPostResponse> {
        let actor: Actor = self.authorize(ctx, Some(STOCK_ADJUST_APPROVE))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "stock_adjustment_post",
                actor.user_id,
                &at,
                || {
                    let mut row = draft(tx, req.adjustment_id)?;
                    let mut lines = tx.stock_docs().adjustment_lines(row.id)?;
                    lines.sort_by_key(|l| l.line_no);
                    if lines.is_empty() {
                        return Err(AppError::invalid(
                            "lines",
                            "REQUIRED",
                            "Enter at least one line",
                        ));
                    }
                    let stored = DateYmd::parse(&row.business_date)
                        .map_err(|e| AppError::internal(format!("stored adjustment date: {e}")))?;
                    // The draft's date is checked again at posting (F05-FR-031).
                    let date = crate::gl_entries::check_document_date(
                        self,
                        &actor,
                        "business_date",
                        stored,
                    )?;

                    // The period is checked before any movement is written. A zero-value
                    // line posts no journal, so `post_journal` would not refuse a closed period.
                    let period = ledger::period_for_date(tx, date, &at, actor.user_id)?;
                    ledger::require_open(&period)?;

                    // A supervisor approval is consumed only when a token is sent.
                    let approved = match req.approval_token.as_deref() {
                        Some(token) => {
                            self.approval_consume(
                                tx,
                                token,
                                STOCK_ADJUST_APPROVE,
                                actor.user_id,
                                Some(("stock_adjustment", row.id)),
                            )?;
                            true
                        }
                        None => false,
                    };

                    let warnings = negative_warnings(tx, &lines)?;
                    if inventory::negative_policy(tx)? == NegativePolicy::Warn {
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
                    }
                    let acknowledged: Vec<Warning> = warnings
                        .into_iter()
                        .filter(|w| req.acknowledged_warnings.iter().any(|a| a == &w.key))
                        .collect();

                    let number = allocate_number(tx, "ADJ", date.to_time().year())?;
                    let gate = NegativeGate {
                        acknowledged: &req.acknowledged_warnings,
                        approved,
                    };
                    let mut gain = 0i64;
                    let mut loss = 0i64;
                    let mut movements = 0i64;
                    for line in &lines {
                        if !line.is_stock {
                            return Err(AppError::invalid(
                                "item_id",
                                "NOT_STOCK",
                                "Only stock items can be adjusted",
                            ));
                        }
                        let source = Source {
                            source_type: "STOCK_ADJUSTMENT",
                            source_id: Some(row.id),
                            source_line_id: Some(line.id),
                        };
                        let narration = format!("Stock adjustment {number}: {}", line.item_code);
                        let (kind, total, movement_id) = if line.qty > 0 {
                            let kind = MovementKind::AdjustIn;
                            let cost = line.unit_cost.unwrap_or(line.last_cost);
                            let posted = inventory::receive(
                                tx,
                                &Receipt {
                                    item_id: line.item_id,
                                    kind,
                                    qty: line.qty,
                                    unit_cost: cost,
                                    business_date: date,
                                    source,
                                    party_name: None,
                                    unit_price: None,
                                    user_id: actor.user_id,
                                    at: &at,
                                },
                            )?
                            .ok_or_else(|| AppError::internal("stock item not stock"))?;
                            (kind, posted.total_cost, posted.movement_id)
                        } else {
                            let kind = MovementKind::AdjustOut;
                            let posted = inventory::issue(
                                tx,
                                &Issue {
                                    item_id: line.item_id,
                                    kind,
                                    qty: -line.qty,
                                    business_date: date,
                                    source,
                                    party_name: None,
                                    unit_price: None,
                                    user_id: actor.user_id,
                                    at: &at,
                                    gate,
                                },
                            )?
                            .ok_or_else(|| AppError::internal("stock item not stock"))?;
                            (kind, posted.total_cost, posted.movement_id)
                        };
                        post_journal(
                            tx,
                            date,
                            narration,
                            source,
                            movement_lines(kind, total),
                            actor.user_id,
                            &at,
                        )?;
                        if kind == MovementKind::AdjustIn {
                            gain += total;
                        } else {
                            loss -= total;
                        }
                        tx.stock_docs()
                            .set_adjustment_line_movement(line.id, movement_id)?;
                        movements += 1;
                    }

                    row.status = "POSTED".to_string();
                    row.number = Some(number.clone());
                    row.posted_at = Some(at.clone());
                    row.posted_by = Some(actor.user_id);
                    row.row_version += 1;
                    let id = row.id;
                    tx.stock_docs().save_adjustment(&row)?;

                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "stock_adjustment.posted",
                        "stock_adjustment",
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(number);
                    tx.audit().insert(&rec)?;

                    Ok(StockAdjustmentPostResponse {
                        adjustment: adjustment_detail(tx, id, show)?,
                        movements,
                        gain_value: show.then_some(gain),
                        loss_value: show.then_some(loss),
                        warnings: acknowledged,
                    })
                },
            )
        })
    }
}
