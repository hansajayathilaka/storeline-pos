//! F05 stock on hand: read `stock_balances` for a set of items.

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::AppResult;
use sl_contract::dto::{StockOnHandItem, StockOnHandRequest, StockOnHandResponse};

impl App {
    pub fn stock_on_hand(
        &self,
        ctx: &Ctx,
        req: StockOnHandRequest,
    ) -> AppResult<StockOnHandResponse> {
        self.authorize(ctx, None)?;
        let rows = self.read(|tx| tx.stock().on_hand(&req.item_ids))?;
        let by_id: std::collections::BTreeMap<i64, (i64, i64)> =
            rows.iter().map(|r| (r.item_id, (r.qty, r.value))).collect();
        let on_hand = req
            .item_ids
            .iter()
            .map(|id| StockOnHandItem {
                item_id: *id,
                qty: by_id.get(id).map_or(0, |b| b.0),
                value: by_id.get(id).map_or(0, |b| b.1),
            })
            .collect();
        Ok(StockOnHandResponse { on_hand })
    }
}
