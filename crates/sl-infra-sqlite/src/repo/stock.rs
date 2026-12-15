//! `stock_balances` read (F05): on-hand quantity and value of a set of items.

use super::{SqlResultExt, SqlTx};
use rusqlite::params_from_iter;
use rusqlite::types::Value;
use sl_app::error::AppResult;
use sl_app::ports::{StockBalanceRow, StockRepo};

impl StockRepo for SqlTx<'_> {
    fn on_hand(&self, item_ids: &[i64]) -> AppResult<Vec<StockBalanceRow>> {
        if item_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = item_ids
            .iter()
            .map(|_| "?".to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT item_id, qty, value FROM stock_balances WHERE item_id IN ({placeholders})"
        );
        let params: Vec<Value> = item_ids.iter().copied().map(Value::Integer).collect();
        let mut stmt = self.conn.prepare(&sql).app()?;
        stmt.query_map(params_from_iter(params.iter()), |r| {
            Ok(StockBalanceRow {
                item_id: r.get(0)?,
                qty: r.get(1)?,
                value: r.get(2)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }
}
