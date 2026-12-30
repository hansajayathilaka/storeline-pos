//! F05 inventory posting engine (backend plan §4.2; CLAUDE.md rules 2–4).
//!
//! [`receive`], [`issue`] and [`reverse`] run inside the caller's write
//! transaction and never open one. Each call writes its movement, FIFO layers,
//! consumptions, unfunded settlements and balance, and posts the unfunded
//! settlement journal (F05-FR-012) through the GL posting engine. The journal of
//! the movement itself belongs to the document that caused it; the caller posts
//! it with [`movement_lines`] and the amounts in [`StockPosted`].
//!
//! Values: each balance keeps the exact value in cents × 10⁴ (`value_e4`). A
//! movement's cents are the change of the rounded balance, so the cents of the
//! movements always add up to the balance (IC-9).

use crate::error::{AppError, AppResult};
use crate::ledger::{self, LineAccount, PostEntry, PostLine, Posted as JournalPosted};
use crate::ports::{
    BalanceRow, ItemRow, LayerRow, MovementRow, NewConsumption, NewLayer, NewMovement,
    NewSettlement, Tx, UnfundedRow,
};
use serde_json::json;
use sl_contract::ErrorCode;
use sl_contract::common::Warning;
use sl_domain::date::DateYmd;
use sl_domain::fifo::{self, Layer};
use sl_domain::money::Money;
use sl_domain::qty::Qty;
use sl_domain::stock::{self, MovementKind, NegativePolicy};
use std::collections::BTreeMap;

/// Warning key prefix for negative stock: `negative_stock:<item_id>`.
pub const NEGATIVE_STOCK: &str = "NEGATIVE_STOCK";

/// Who or what caused a movement (`stock_movements.source_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source<'a> {
    pub source_type: &'a str,
    pub source_id: Option<i64>,
    pub source_line_id: Option<i64>,
}

/// One inbound quantity at one cost. Its layer is dated `layer_date`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub qty: i64,
    pub unit_cost: i64,
    pub layer_date: DateYmd,
}

/// The negative-stock decision of the caller (F05-FR-003).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NegativeGate<'a> {
    /// Warning keys the user has acknowledged.
    pub acknowledged: &'a [String],
    /// A supervisor approved the issue (needed under `BLOCK`).
    pub approved: bool,
}

/// A movement as written, with the amounts the caller posts to the GL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockPosted {
    pub movement_id: i64,
    pub kind: MovementKind,
    /// Signed quantity in thousandths.
    pub qty: i64,
    /// Signed cents: the change of the inventory value by this movement.
    pub total_cost: i64,
    /// Signed cents: the change of the inventory value by unfunded settlements
    /// booked on this movement (posted by the engine, F05-FR-012).
    pub settlement_cost: i64,
    /// Cents per unit (positive).
    pub unit_cost: i64,
    /// Issue only: quantity that could not be funded from layers.
    pub unfunded_qty: i64,
    /// Inbound only: quantity that settled earlier unfunded issues.
    pub settled_qty: i64,
}

/// Parameters of a receipt, in one piece.
#[derive(Debug, Clone, Copy)]
pub struct Receipt<'a> {
    pub item_id: i64,
    pub kind: MovementKind,
    pub qty: i64,
    pub unit_cost: i64,
    pub business_date: DateYmd,
    pub source: Source<'a>,
    pub party_name: Option<&'a str>,
    pub unit_price: Option<i64>,
    pub user_id: i64,
    pub at: &'a str,
}

/// Parameters of an issue.
#[derive(Debug, Clone, Copy)]
pub struct Issue<'a> {
    pub item_id: i64,
    pub kind: MovementKind,
    /// Positive thousandths; the engine applies the sign.
    pub qty: i64,
    pub business_date: DateYmd,
    pub source: Source<'a>,
    pub party_name: Option<&'a str>,
    pub unit_price: Option<i64>,
    pub user_id: i64,
    pub at: &'a str,
    pub gate: NegativeGate<'a>,
}

fn internal_i64(x: i128, what: &str) -> AppResult<i64> {
    i64::try_from(x).map_err(|_| AppError::internal(format!("{what} out of range")))
}

fn parse_stored_date(value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value).map_err(|e| AppError::internal(format!("stored date: {e}")))
}

/// `stock.negative_policy` (F05-FR-003); defaults to `WARN`.
pub fn negative_policy(tx: &dyn Tx) -> AppResult<NegativePolicy> {
    let overrides = tx.settings().overrides()?;
    let values = crate::settings::current_values(&overrides);
    let text = values
        .get("stock.negative_policy")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("WARN");
    NegativePolicy::parse(text).map_err(|e| AppError::internal(e.to_string()))
}

fn item_of(tx: &dyn Tx, item_id: i64) -> AppResult<ItemRow> {
    tx.items()
        .get(item_id)?
        .ok_or_else(|| AppError::not_found("Item not found"))
}

fn later(current: Option<&str>, date: DateYmd) -> String {
    let d = date.format();
    match current {
        Some(c) if c >= d.as_str() => c.to_string(),
        _ => d,
    }
}

/// Journal lines that move `inventory_change` cents between the inventory key and
/// the counter key: a positive change debits inventory, a negative one credits it.
#[must_use]
pub fn pair_lines(inventory_key: &str, counter_key: &str, inventory_change: i64) -> Vec<PostLine> {
    if inventory_change == 0 {
        return Vec::new();
    }
    let amount = Money(inventory_change.abs());
    let inv = LineAccount::Event {
        key: inventory_key.to_string(),
        qualifier: None,
    };
    let other = LineAccount::Event {
        key: counter_key.to_string(),
        qualifier: None,
    };
    if inventory_change > 0 {
        vec![
            PostLine::debit(inv, amount),
            PostLine::credit(other, amount),
        ]
    } else {
        vec![
            PostLine::debit(other, amount),
            PostLine::credit(inv, amount),
        ]
    }
}

/// The GL lines of one movement's value (F05 §9). `total` is the movement's
/// `total_cost`: a sale (negative) debits cost of sales and credits inventory,
/// a count gain debits inventory and credits stock gain, and so on.
#[must_use]
pub fn movement_lines(kind: MovementKind, total: i64) -> Vec<PostLine> {
    let (inventory, counter) = match kind {
        MovementKind::Sale | MovementKind::SaleReturn => ("SALE.INVENTORY", "SALE.COST"),
        MovementKind::Grn | MovementKind::PurchaseReturn => ("STOCK.INVENTORY", "GRN.PAYABLE"),
        MovementKind::Opening => ("STOCK.INVENTORY", "STOCK.OPENING"),
        MovementKind::CountGain | MovementKind::AdjustIn => {
            ("STOCK.INVENTORY", "STOCK.ADJUST.GAIN")
        }
        MovementKind::CountLoss | MovementKind::AdjustOut => {
            ("STOCK.INVENTORY", "STOCK.ADJUST.LOSS")
        }
        MovementKind::Reversal => ("STOCK.INVENTORY", "STOCK.COST"),
    };
    pair_lines(inventory, counter, total)
}

/// Post a journal of already-computed lines (zero lines are dropped). Returns
/// `None` when nothing is left to post.
pub fn post_journal(
    tx: &dyn Tx,
    business_date: DateYmd,
    narration: String,
    source: Source<'_>,
    lines: Vec<PostLine>,
    user_id: i64,
    at: &str,
) -> AppResult<Option<JournalPosted>> {
    let lines: Vec<PostLine> = lines
        .into_iter()
        .filter(|l| l.debit != Money::ZERO || l.credit != Money::ZERO)
        .collect();
    if lines.is_empty() {
        return Ok(None);
    }
    ledger::post_entry(
        tx,
        &PostEntry {
            number_series: "JE",
            business_date,
            narration,
            source_type: source.source_type.to_string(),
            source_id: source.source_id,
            reversal_of_id: None,
            lines,
            user_id,
            at: at.to_string(),
        },
    )
    .map(Some)
}

/// Receive stock (F05-FR-010): settle the oldest unfunded issues first, then open
/// a layer for the whole quantity at `unit_cost`. Returns `None` for a non-stock
/// item (F05-BR-002).
pub fn receive(tx: &dyn Tx, r: &Receipt<'_>) -> AppResult<Option<StockPosted>> {
    let item = item_of(tx, r.item_id)?;
    if !item.is_stock {
        return Ok(None);
    }
    let piece = Piece {
        qty: r.qty,
        unit_cost: r.unit_cost,
        layer_date: r.business_date,
    };
    inbound(
        tx,
        &item,
        r.kind,
        &[piece],
        r.business_date,
        r.source,
        r.party_name,
        r.unit_price,
        r.user_id,
        r.at,
        None,
    )
    .map(Some)
}

/// Issue stock (F05-FR-011): consume layers oldest first, then cost any shortfall
/// at the item's last cost as unfunded. Returns `None` for a non-stock item.
pub fn issue(tx: &dyn Tx, i: &Issue<'_>) -> AppResult<Option<StockPosted>> {
    let item = item_of(tx, i.item_id)?;
    if !item.is_stock {
        return Ok(None);
    }
    outbound(
        tx,
        &item,
        i.kind,
        i.qty,
        i.business_date,
        i.source,
        i.party_name,
        i.unit_price,
        i.user_id,
        i.at,
        None,
        None,
        None,
        i.gate,
    )
    .map(Some)
}

/// Issue stock that prefers the layers of one earlier receipt (F05-FR-014, used by a
/// purchase return against a GRN): those layers are consumed first, then FIFO.
pub fn issue_layers_first(
    tx: &dyn Tx,
    i: &Issue<'_>,
    preferred_movement_id: i64,
) -> AppResult<Option<StockPosted>> {
    let item = item_of(tx, i.item_id)?;
    if !item.is_stock {
        return Ok(None);
    }
    outbound(
        tx,
        &item,
        i.kind,
        i.qty,
        i.business_date,
        i.source,
        i.party_name,
        i.unit_price,
        i.user_id,
        i.at,
        None,
        None,
        Some(preferred_movement_id),
        i.gate,
    )
    .map(Some)
}

/// Receive stock at an exact landed value (F13-FR-006/010): `landed` cents over
/// `qty` thousandths, split into at most two layers so the value is exact
/// (`sl_domain::purchasing::landed_pieces`). The movement's `total_cost` is `landed`
/// when no unfunded issue is settled. Returns `None` for a non-stock item.
#[allow(clippy::too_many_arguments)]
pub fn receive_landed(
    tx: &dyn Tx,
    item_id: i64,
    kind: MovementKind,
    qty: i64,
    landed: Money,
    business_date: DateYmd,
    source: Source<'_>,
    user_id: i64,
    at: &str,
) -> AppResult<Option<StockPosted>> {
    let item = item_of(tx, item_id)?;
    if !item.is_stock {
        return Ok(None);
    }
    let pieces: Vec<Piece> = sl_domain::purchasing::landed_pieces(landed, sl_domain::qty::Qty(qty))
        .map_err(|e| AppError::internal(format!("landed cost: {e:?}")))?
        .into_iter()
        .map(|p| Piece {
            qty: p.qty,
            unit_cost: p.unit_cost,
            layer_date: business_date,
        })
        .collect();
    inbound(
        tx,
        &item,
        kind,
        &pieces,
        business_date,
        source,
        None,
        None,
        user_id,
        at,
        None,
    )
    .map(Some)
}

/// Void a movement (F05-FR-005): write a REVERSAL that mirrors it. The original
/// is never changed. An issue is restocked into the layers it consumed, at their
/// original cost and date. A receipt is taken back from its own layer. A movement
/// with unfunded quantity (issue) or settled unfunded issues (receipt) cannot be
/// reversed yet (see the spec's deferred list).
pub fn reverse(
    tx: &dyn Tx,
    movement_id: i64,
    business_date: DateYmd,
    user_id: i64,
    at: &str,
    gate: NegativeGate<'_>,
) -> AppResult<StockPosted> {
    let mv: MovementRow = tx
        .stock()
        .movement(movement_id)?
        .ok_or_else(|| AppError::not_found("Stock movement not found"))?;
    if mv.reversal_of_id.is_some() || mv.kind == MovementKind::Reversal.as_str() {
        return Err(AppError::conflict("A reversal cannot be reversed"));
    }
    if tx.stock().has_reversal(movement_id)? {
        return Err(AppError::conflict("This movement is already reversed"));
    }
    let item = item_of(tx, mv.item_id)?;
    let source = Source {
        source_type: &mv.source_type,
        source_id: mv.source_id,
        source_line_id: mv.source_line_id,
    };
    let consumptions = tx.stock().consumptions_of(movement_id)?;
    if consumptions.iter().any(|c| c.is_unfunded) {
        return Err(AppError::conflict(
            "This issue left stock unfunded; reversing it is not supported yet",
        )
        .with_details(json!({ "reason": "UNFUNDED_REVERSAL" })));
    }
    if mv.qty > 0 {
        // A receipt: take the quantity back from its own layer; any shortfall is
        // unfunded at the last cost (F05-FR-003).
        if consumptions.iter().any(|c| !c.is_unfunded) {
            return Err(AppError::conflict(
                "This receipt settled unfunded issues; reversing it is not supported yet",
            )
            .with_details(json!({ "reason": "SETTLED_REVERSAL" })));
        }
        outbound(
            tx,
            &item,
            MovementKind::Reversal,
            mv.qty,
            business_date,
            source,
            mv.party_name.as_deref(),
            mv.unit_price,
            user_id,
            at,
            Some(movement_id),
            Some(movement_id),
            None,
            gate,
        )
    } else {
        // An issue: restock each consumed layer at its own cost and date.
        let mut pieces = Vec::with_capacity(consumptions.len());
        for c in &consumptions {
            let layer_id = c
                .layer_id
                .ok_or_else(|| AppError::internal("a funded consumption names no layer"))?;
            let layer = tx
                .stock()
                .layer(layer_id)?
                .ok_or_else(|| AppError::internal("consumed layer is missing"))?;
            pieces.push(Piece {
                qty: c.qty,
                unit_cost: c.unit_cost,
                layer_date: parse_stored_date(&layer.business_date)?,
            });
        }
        inbound(
            tx,
            &item,
            MovementKind::Reversal,
            &pieces,
            business_date,
            source,
            mv.party_name.as_deref(),
            mv.unit_price,
            user_id,
            at,
            Some(movement_id),
        )
    }
}

/// Inbound core, shared by receipts and restocking. Settles outstanding unfunded
/// issues oldest first, one layer per piece, and posts the settlement journal.
#[allow(clippy::too_many_arguments)]
fn inbound(
    tx: &dyn Tx,
    item: &ItemRow,
    kind: MovementKind,
    pieces: &[Piece],
    business_date: DateYmd,
    source: Source<'_>,
    party_name: Option<&str>,
    unit_price: Option<i64>,
    user_id: i64,
    at: &str,
    reversal_of_id: Option<i64>,
) -> AppResult<StockPosted> {
    let mut qty: i64 = 0;
    let mut inbound_e4: i128 = 0;
    for p in pieces {
        stock::check_positive_qty(p.qty).map_err(stock_error)?;
        stock::check_unit_cost(p.unit_cost).map_err(stock_error)?;
        qty = qty
            .checked_add(p.qty)
            .ok_or_else(|| AppError::internal("quantity overflow"))?;
        inbound_e4 += stock::e4_of(p.qty, p.unit_cost);
    }
    stock::check_movement_qty(kind, qty).map_err(stock_error)?;

    let before = tx.stock().balance(item.id)?;
    let before_e4 = i128::from(before.value_e4);
    let mid_e4 = before_e4 + inbound_e4;

    // Settle outstanding unfunded issues, oldest first, piece by piece.
    let outstanding: Vec<UnfundedRow> = tx.stock().unfunded_outstanding(item.id)?;
    let mut avail: Vec<i64> = outstanding.iter().map(UnfundedRow::outstanding).collect();
    let mut plan: Vec<(usize, usize, i64)> = Vec::new(); // (piece, unfunded index, qty)
    let mut settle_e4: i128 = 0;
    let mut settled_total: i64 = 0;
    let mut settled_from_piece = vec![0i64; pieces.len()];
    let mut u = 0usize;
    for (pi, p) in pieces.iter().enumerate() {
        let mut left = p.qty;
        while left > 0 && u < outstanding.len() {
            if avail[u] == 0 {
                u += 1;
                continue;
            }
            let take = left.min(avail[u]);
            avail[u] -= take;
            left -= take;
            settled_from_piece[pi] += take;
            settled_total += take;
            // The owed quantity leaves at its provisional cost and is replaced by
            // the actual cost of this piece: the value changes by the difference.
            settle_e4 +=
                stock::e4_of(take, outstanding[u].unit_cost) - stock::e4_of(take, p.unit_cost);
            plan.push((pi, u, take));
        }
    }
    let after_e4 = mid_e4 + settle_e4;

    let total_cost = stock::cents_of_e4(mid_e4) - stock::cents_of_e4(before_e4);
    let settlement_cost = stock::cents_of_e4(after_e4) - stock::cents_of_e4(mid_e4);
    let unit_cost = if pieces.len() == 1 {
        pieces[0].unit_cost
    } else {
        stock::unit_cost_of(stock::cents_of_e4(inbound_e4), qty)
    };

    let kind_str = kind.as_str();
    let movement_id = tx.stock().insert_movement(&NewMovement {
        item_id: item.id,
        business_date: &business_date.format(),
        kind: kind_str,
        qty,
        unit_cost,
        total_cost,
        settlement_cost,
        unit_price,
        source_type: source.source_type,
        source_id: source.source_id,
        source_line_id: source.source_line_id,
        party_name,
        user_id,
        reversal_of_id,
        created_at: at,
    })?;

    // One layer per piece; the settled part is consumed from the piece's layer.
    let mut piece_layers = Vec::with_capacity(pieces.len());
    for (pi, p) in pieces.iter().enumerate() {
        let layer_id = tx.stock().insert_layer(&NewLayer {
            item_id: item.id,
            business_date: &p.layer_date.format(),
            source_movement_id: movement_id,
            unit_cost: p.unit_cost,
            qty_in: p.qty,
        })?;
        piece_layers.push(layer_id);
        if settled_from_piece[pi] > 0 {
            tx.stock()
                .set_layer_remaining(layer_id, p.qty - settled_from_piece[pi])?;
        }
    }
    let mut settled_now: Vec<i64> = vec![0; outstanding.len()];
    let mut last_layer: Vec<i64> = vec![0; outstanding.len()];
    for (pi, ui, take) in &plan {
        let layer_id = piece_layers[*pi];
        tx.stock().insert_consumption(&NewConsumption {
            movement_id,
            layer_id: Some(layer_id),
            qty: *take,
            unit_cost: pieces[*pi].unit_cost,
            is_unfunded: false,
        })?;
        let owed = &outstanding[*ui];
        tx.stock().insert_settlement(&NewSettlement {
            consumption_id: owed.consumption_id,
            inbound_movement_id: movement_id,
            layer_id,
            qty: *take,
            provisional_unit_cost: owed.unit_cost,
            actual_unit_cost: pieces[*pi].unit_cost,
            created_at: at,
        })?;
        settled_now[*ui] += take;
        last_layer[*ui] = layer_id;
    }
    for (ui, owed) in outstanding.iter().enumerate() {
        if settled_now[ui] > 0 && owed.settled_qty + settled_now[ui] == owed.qty {
            tx.stock()
                .settle_consumption(owed.consumption_id, last_layer[ui], at)?;
        }
    }

    if settlement_cost != 0 {
        let lines = pair_lines("STOCK.INVENTORY", "STOCK.COST", settlement_cost);
        let narration = format!(
            "Unfunded stock settled by movement {movement_id} ({})",
            item.code
        );
        post_journal(
            tx,
            business_date,
            narration,
            Source {
                source_type: "STOCK_SETTLEMENT",
                source_id: Some(movement_id),
                source_line_id: None,
            },
            lines,
            user_id,
            at,
        )?;
    }

    tx.stock().save_balance(&BalanceRow {
        item_id: item.id,
        qty: before.qty + qty,
        value: stock::cents_of_e4(after_e4),
        value_e4: internal_i64(after_e4, "stock value")?,
        last_in_date: Some(later(before.last_in_date.as_deref(), business_date)),
        last_out_date: before.last_out_date.clone(),
    })?;

    Ok(StockPosted {
        movement_id,
        kind,
        qty,
        total_cost,
        settlement_cost,
        unit_cost,
        unfunded_qty: 0,
        settled_qty: settled_total,
    })
}

/// Outbound core: FIFO allocation (optionally restricted to the layers of one
/// movement), the negative-stock gate, then the writes.
#[allow(clippy::too_many_arguments)]
fn outbound(
    tx: &dyn Tx,
    item: &ItemRow,
    kind: MovementKind,
    qty: i64,
    business_date: DateYmd,
    source: Source<'_>,
    party_name: Option<&str>,
    unit_price: Option<i64>,
    user_id: i64,
    at: &str,
    reversal_of_id: Option<i64>,
    only_layers_of: Option<i64>,
    prefer_layers_of: Option<i64>,
    gate: NegativeGate<'_>,
) -> AppResult<StockPosted> {
    stock::check_positive_qty(qty).map_err(stock_error)?;
    stock::check_movement_qty(kind, -qty).map_err(stock_error)?;
    let before = tx.stock().balance(item.id)?;

    // Layers in consumption order: F05-FR-014 puts the preferred movement's layers
    // first; within each group the order is FIFO (date, then id) (F05-BR-003).
    let mut ordered: Vec<(LayerRow, Layer)> = Vec::new();
    for r in tx
        .stock()
        .open_layers(item.id)?
        .into_iter()
        .filter(|l| only_layers_of.is_none_or(|m| l.source_movement_id == m))
    {
        let layer = Layer {
            id: r.id,
            date: parse_stored_date(&r.business_date)?,
            unit_cost: Money(r.unit_cost),
            qty_remaining: Qty(r.qty_remaining),
        };
        ordered.push((r, layer));
    }
    ordered.sort_by(|(ra, la), (rb, lb)| {
        let preferred =
            |r: &LayerRow| u8::from(prefer_layers_of.is_some_and(|m| r.source_movement_id != m));
        preferred(ra)
            .cmp(&preferred(rb))
            .then(la.date.cmp(&lb.date))
            .then(la.id.cmp(&lb.id))
    });
    let (rows, mut layers): (Vec<LayerRow>, Vec<Layer>) = ordered.into_iter().unzip();
    let alloc = fifo::allocate_in_order(&mut layers, Qty(qty), Money(item.last_cost))
        .map_err(|e| AppError::internal(format!("issue cost: {e}")))?;

    let on_hand_after = before.qty - qty;
    if on_hand_after < 0 {
        check_negative_gate(tx, item.id, before.qty, -on_hand_after, gate)?;
    }

    let out_e4 = i128::from(alloc.cost_e4);
    let before_e4 = i128::from(before.value_e4);
    let after_e4 = before_e4 - out_e4;
    let total_cost = stock::cents_of_e4(after_e4) - stock::cents_of_e4(before_e4);
    let unit_cost = stock::unit_cost_of(total_cost, qty);

    let movement_id = tx.stock().insert_movement(&NewMovement {
        item_id: item.id,
        business_date: &business_date.format(),
        kind: kind.as_str(),
        qty: -qty,
        unit_cost,
        total_cost,
        settlement_cost: 0,
        unit_price,
        source_type: source.source_type,
        source_id: source.source_id,
        source_line_id: source.source_line_id,
        party_name,
        user_id,
        reversal_of_id,
        created_at: at,
    })?;

    for c in &alloc.consumptions {
        tx.stock().insert_consumption(&NewConsumption {
            movement_id,
            layer_id: Some(c.layer_id),
            qty: c.qty.0,
            unit_cost: c.unit_cost.0,
            is_unfunded: false,
        })?;
    }
    for (layer, row) in layers.iter().zip(&rows) {
        if layer.qty_remaining.0 != row.qty_remaining {
            tx.stock()
                .set_layer_remaining(layer.id, layer.qty_remaining.0)?;
        }
    }
    if alloc.unfunded_qty.0 > 0 {
        tx.stock().insert_consumption(&NewConsumption {
            movement_id,
            layer_id: None,
            qty: alloc.unfunded_qty.0,
            unit_cost: item.last_cost,
            is_unfunded: true,
        })?;
    }

    tx.stock().save_balance(&BalanceRow {
        item_id: item.id,
        qty: on_hand_after,
        value: stock::cents_of_e4(after_e4),
        value_e4: internal_i64(after_e4, "stock value")?,
        last_in_date: before.last_in_date.clone(),
        last_out_date: Some(later(before.last_out_date.as_deref(), business_date)),
    })?;

    Ok(StockPosted {
        movement_id,
        kind,
        qty: -qty,
        total_cost,
        settlement_cost: 0,
        unit_cost,
        unfunded_qty: alloc.unfunded_qty.0,
        settled_qty: 0,
    })
}

/// F05-FR-003: an issue that takes stock below zero is refused until the user
/// acknowledges the warning (WARN), or a supervisor approves it (BLOCK). Nothing
/// is written before this check.
fn check_negative_gate(
    tx: &dyn Tx,
    item_id: i64,
    on_hand: i64,
    shortfall: i64,
    gate: NegativeGate<'_>,
) -> AppResult<()> {
    match negative_policy(tx)? {
        NegativePolicy::Allow => Ok(()),
        NegativePolicy::Warn => {
            let key = format!("{NEGATIVE_STOCK}:{item_id}");
            if gate.acknowledged.iter().any(|a| a == &key) {
                return Ok(());
            }
            let warning = negative_warning(item_id, on_hand, shortfall, key);
            Err(
                AppError::new(ErrorCode::Validation, "Please acknowledge the warnings")
                    .with_details(json!({ "warnings": [warning] })),
            )
        }
        NegativePolicy::Block => {
            if gate.approved {
                Ok(())
            } else {
                Err(AppError::new(
                    ErrorCode::ApprovalRequired,
                    "This would take stock below zero. A supervisor approval is required",
                )
                .with_details(json!({
                    "reason": "NEGATIVE_STOCK",
                    "item_id": item_id,
                    "on_hand": on_hand,
                    "shortfall": shortfall,
                })))
            }
        }
    }
}

/// The negative-stock warning for one item (F05-FR-003).
#[must_use]
pub fn negative_warning(item_id: i64, on_hand: i64, shortfall: i64, key: String) -> Warning {
    Warning {
        code: NEGATIVE_STOCK.to_string(),
        key,
        message: "Not enough stock: this takes the item below zero".to_string(),
        details: BTreeMap::from([
            ("item_id".to_string(), json!(item_id)),
            ("on_hand".to_string(), json!(on_hand)),
            ("shortfall".to_string(), json!(shortfall)),
        ]),
    }
}

pub(crate) fn stock_error(e: stock::StockError) -> AppError {
    AppError::invalid("qty", "STOCK_RULE", e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f05_fr_012_settlement_lines_debit_cost_when_cost_rises_sign_follows() {
        // Inventory falls by 10 (cost of sales rises by 10): Dr cost, Cr inventory.
        let lines = pair_lines("STOCK.INVENTORY", "STOCK.COST", -1000);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].debit, Money::from_cents(1000));
        assert_eq!(lines[1].credit, Money::from_cents(1000));
        // Inventory rises: Dr inventory, Cr cost.
        let lines = pair_lines("STOCK.INVENTORY", "STOCK.COST", 1000);
        assert!(lines[0].debit == Money::from_cents(1000));
    }

    #[test]
    fn f05_fr_012_zero_change_has_no_lines() {
        assert!(pair_lines("STOCK.INVENTORY", "STOCK.COST", 0).is_empty());
    }

    #[test]
    fn f05_br_001_negative_warning_carries_item_on_hand_and_shortfall() {
        let w = negative_warning(7, 2000, 1000, "NEGATIVE_STOCK:7".into());
        assert_eq!(w.key, "NEGATIVE_STOCK:7");
        assert_eq!(w.details["on_hand"], json!(2000));
        assert_eq!(w.details["shortfall"], json!(1000));
    }
}
