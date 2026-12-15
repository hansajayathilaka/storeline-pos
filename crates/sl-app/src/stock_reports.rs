//! F05 stock reports: item history with running balances (F05-FR-004), valuation
//! as of a date (F05-FR-015) and the stock integrity check (F05-AC-005).
//!
//! Cost and value fields are only filled for holders of `items.view_cost`
//! (SEC-009). Quantities are shown to everyone with `stock.view`.

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::gl_entries::resolve_date;
use crate::ledger::parse_date;
use crate::ports::{MovementRow, ValuationFilter};
use sl_contract::common::Empty;
use sl_contract::dto::{
    StockHistory, StockHistoryLine, StockHistoryRequest, StockIntegrityReport, StockValuation,
    StockValuationRequest, ValuationItem,
};
use sl_contract::permissions::{ITEMS_VIEW_COST, STOCK_VIEW};
use sl_domain::stock;

/// Value a movement adds to the item: its cost change plus unfunded settlements.
fn value_change(m: &MovementRow) -> i64 {
    m.total_cost + m.settlement_cost
}

impl App {
    /// F05-FR-004: every movement of one item in posting order, with the running
    /// quantity and value. Movements before `from` form the opening balance.
    pub fn stock_history(&self, ctx: &Ctx, req: StockHistoryRequest) -> AppResult<StockHistory> {
        let actor = self.authorize(ctx, Some(STOCK_VIEW))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        let from = req
            .from
            .as_deref()
            .map(|d| parse_date("from", d).map(|d| d.format()))
            .transpose()?;
        let to = req
            .to
            .as_deref()
            .map(|d| parse_date("to", d).map(|d| d.format()))
            .transpose()?;
        self.read(|tx| {
            let item = tx
                .items()
                .get(req.item_id)?
                .ok_or_else(|| AppError::not_found("Item not found"))?;
            let movements = tx.stock().item_movements(item.id)?;
            let before = |m: &MovementRow| {
                from.as_deref()
                    .is_some_and(|f| m.business_date.as_str() < f)
            };
            let in_range = |m: &MovementRow| {
                !before(m) && to.as_deref().is_none_or(|t| m.business_date.as_str() <= t)
            };

            let opening_qty: i64 = movements.iter().filter(|m| before(m)).map(|m| m.qty).sum();
            let opening_value: i64 = movements
                .iter()
                .filter(|m| before(m))
                .map(value_change)
                .sum();

            let mut run_qty = opening_qty;
            let mut run_value = opening_value;
            let mut lines = Vec::new();
            for m in movements.iter().filter(|m| in_range(m)) {
                run_qty += m.qty;
                run_value += value_change(m);
                lines.push(StockHistoryLine {
                    movement_id: m.id,
                    business_date: m.business_date.clone(),
                    kind: m.kind.clone(),
                    qty: m.qty,
                    unit_cost: show.then_some(m.unit_cost),
                    total_cost: show.then_some(m.total_cost),
                    settlement_cost: show.then_some(m.settlement_cost),
                    running_qty: run_qty,
                    running_value: show.then_some(run_value),
                    source_type: m.source_type.clone(),
                    source_id: m.source_id,
                    source_line_id: m.source_line_id,
                    party_name: m.party_name.clone(),
                    reversal_of_id: m.reversal_of_id,
                    created_at: m.created_at.clone(),
                });
            }
            Ok(StockHistory {
                item_id: item.id,
                item_code: item.code,
                item_description: item.description,
                unit: item.unit,
                opening_qty,
                opening_value: show.then_some(opening_value),
                closing_qty: run_qty,
                closing_value: show.then_some(run_value),
                lines,
            })
        })
    }

    /// F05-FR-015: quantity and value of every item as of a date (default today).
    /// Only movements dated on or before that day count.
    pub fn stock_valuation(
        &self,
        ctx: &Ctx,
        req: StockValuationRequest,
    ) -> AppResult<StockValuation> {
        let actor = self.authorize(ctx, Some(STOCK_VIEW))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        let as_of = resolve_date(self, "as_of", req.as_of.as_deref())?;
        let filter = ValuationFilter {
            category_id: req.category_id,
            make_id: req.make_id,
            include_zero: req.include_zero,
        };
        self.read(|tx| {
            let rows = tx.stock().valuation(&as_of.format(), &filter)?;
            let mut total = 0i64;
            let mut items = Vec::with_capacity(rows.len());
            for r in rows {
                total += r.value;
                items.push(ValuationItem {
                    item_id: r.item_id,
                    item_code: r.code,
                    item_description: r.description,
                    unit: r.unit,
                    qty: r.qty,
                    unit_cost: (show && r.qty != 0).then(|| stock::unit_cost_of(r.value, r.qty)),
                    value: show.then_some(r.value),
                });
            }
            Ok(StockValuation {
                as_of: as_of.format(),
                items,
                total_value: show.then_some(total),
            })
        })
    }

    /// F05-AC-005: run the stock integrity checks (IC-1 to IC-11) and list every
    /// violation. An empty list means the stock ledger is consistent.
    pub fn stock_integrity_check(&self, ctx: &Ctx, _req: Empty) -> AppResult<StockIntegrityReport> {
        self.authorize(ctx, Some(STOCK_VIEW))?;
        self.read(|tx| {
            let violations = tx.stock().stock_violations()?;
            Ok(StockIntegrityReport {
                ok: violations.is_empty(),
                violations,
            })
        })
    }
}
