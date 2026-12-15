//! F05 stock on hand: read `stock_balances` for a set of items.

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use sl_contract::dto::{StockOnHandItem, StockOnHandRequest, StockOnHandResponse};
use sl_contract::permissions::ITEMS_VIEW_COST;

/// SQLite's default host-parameter limit is 999 (older builds); stay under it.
pub const MAX_ON_HAND_ITEMS: usize = 500;

impl App {
    pub fn stock_on_hand(
        &self,
        ctx: &Ctx,
        req: StockOnHandRequest,
    ) -> AppResult<StockOnHandResponse> {
        let actor = self.authorize(ctx, None)?;
        if req.item_ids.len() > MAX_ON_HAND_ITEMS {
            return Err(AppError::invalid(
                "item_ids",
                "TOO_MANY",
                format!("Ask for at most {MAX_ON_HAND_ITEMS} items at a time"),
            ));
        }
        let can_see_cost = actor.allows(ITEMS_VIEW_COST);
        let rows = self.read(|tx| tx.stock().on_hand(&req.item_ids))?;
        let by_id: std::collections::BTreeMap<i64, (i64, i64)> =
            rows.iter().map(|r| (r.item_id, (r.qty, r.value))).collect();
        let on_hand = req
            .item_ids
            .iter()
            .map(|id| StockOnHandItem {
                item_id: *id,
                qty: by_id.get(id).map_or(0, |b| b.0),
                value: can_see_cost.then(|| by_id.get(id).map_or(0, |b| b.1)),
            })
            .collect();
        Ok(StockOnHandResponse { on_hand })
    }
}
