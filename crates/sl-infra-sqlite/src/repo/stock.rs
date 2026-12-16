//! F05 repositories: the stock ledger (`stock_balances`, `stock_movements`,
//! FIFO layers, consumptions, unfunded settlements) and the count and adjustment
//! documents. Every method runs inside the caller's transaction.

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::types::Value;
use rusqlite::{Row, params, params_from_iter};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{
    AdjustmentLineRow, AdjustmentRow, BalanceRow, ConsumptionRow, CountLineRow, CountRow,
    CountScopeFilter, LayerRow, MovementRow, NewAdjustment, NewAdjustmentLine, NewConsumption,
    NewCount, NewCountLine, NewLayer, NewMovement, NewSettlement, ScopeItemRow, StockBalanceRow,
    StockDocRepo, StockRepo, UnfundedRow, ValuationFilter, ValuationRow,
};

const MOVEMENT_COLS: &str = "id, item_id, business_date, type, qty, unit_cost, total_cost,
    settlement_cost, unit_price, source_type, source_id, source_line_id, party_name, user_id,
    reversal_of_id, created_at";

fn movement_of(r: &Row<'_>) -> rusqlite::Result<MovementRow> {
    Ok(MovementRow {
        id: r.get(0)?,
        item_id: r.get(1)?,
        business_date: r.get(2)?,
        kind: r.get(3)?,
        qty: r.get(4)?,
        unit_cost: r.get(5)?,
        total_cost: r.get(6)?,
        settlement_cost: r.get(7)?,
        unit_price: r.get(8)?,
        source_type: r.get(9)?,
        source_id: r.get(10)?,
        source_line_id: r.get(11)?,
        party_name: r.get(12)?,
        user_id: r.get(13)?,
        reversal_of_id: r.get(14)?,
        created_at: r.get(15)?,
    })
}

fn layer_of(r: &Row<'_>) -> rusqlite::Result<LayerRow> {
    Ok(LayerRow {
        id: r.get(0)?,
        item_id: r.get(1)?,
        business_date: r.get(2)?,
        source_movement_id: r.get(3)?,
        unit_cost: r.get(4)?,
        qty_in: r.get(5)?,
        qty_remaining: r.get(6)?,
    })
}

fn consumption_of(r: &Row<'_>) -> rusqlite::Result<ConsumptionRow> {
    Ok(ConsumptionRow {
        id: r.get(0)?,
        movement_id: r.get(1)?,
        layer_id: r.get(2)?,
        qty: r.get(3)?,
        unit_cost: r.get(4)?,
        unit_cost_e4: r.get(5)?,
        is_unfunded: r.get::<_, i64>(6)? != 0,
        settled_by_layer_id: r.get(7)?,
        settled_at: r.get(8)?,
    })
}

fn balance_of(item_id: i64, r: &Row<'_>) -> rusqlite::Result<BalanceRow> {
    Ok(BalanceRow {
        item_id,
        qty: r.get(0)?,
        value: r.get(1)?,
        value_e4: r.get(2)?,
        last_in_date: r.get(3)?,
        last_out_date: r.get(4)?,
    })
}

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

    fn balance(&self, item_id: i64) -> AppResult<BalanceRow> {
        let row = opt(self.conn.query_row(
            "SELECT qty, value, value_e4, last_in_date, last_out_date
             FROM stock_balances WHERE item_id = ?1",
            params![item_id],
            |r| balance_of(item_id, r),
        ))?;
        Ok(row.unwrap_or_else(|| BalanceRow::empty(item_id)))
    }

    fn save_balance(&self, b: &BalanceRow) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO stock_balances (item_id, qty, value, value_e4, last_in_date, last_out_date)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(item_id) DO UPDATE SET
                    qty = excluded.qty,
                    value = excluded.value,
                    value_e4 = excluded.value_e4,
                    last_in_date = excluded.last_in_date,
                    last_out_date = excluded.last_out_date",
                params![
                    b.item_id,
                    b.qty,
                    b.value,
                    b.value_e4,
                    b.last_in_date,
                    b.last_out_date
                ],
            )
            .app()?;
        Ok(())
    }

    fn insert_movement(&self, m: &NewMovement<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO stock_movements
                    (item_id, business_date, type, qty, unit_cost, total_cost, settlement_cost,
                     unit_price, source_type, source_id, source_line_id, party_name, user_id,
                     reversal_of_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    m.item_id,
                    m.business_date,
                    m.kind,
                    m.qty,
                    m.unit_cost,
                    m.total_cost,
                    m.settlement_cost,
                    m.unit_price,
                    m.source_type,
                    m.source_id,
                    m.source_line_id,
                    m.party_name,
                    m.user_id,
                    m.reversal_of_id,
                    m.created_at
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn movement(&self, id: i64) -> AppResult<Option<MovementRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {MOVEMENT_COLS} FROM stock_movements WHERE id = ?1"),
            params![id],
            movement_of,
        ))
    }

    fn item_movements(&self, item_id: i64) -> AppResult<Vec<MovementRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {MOVEMENT_COLS} FROM stock_movements WHERE item_id = ?1 ORDER BY id"
            ))
            .app()?;
        stmt.query_map(params![item_id], movement_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn has_reversal(&self, movement_id: i64) -> AppResult<bool> {
        self.conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM stock_movements WHERE reversal_of_id = ?1)",
                params![movement_id],
                |r| r.get::<_, bool>(0),
            )
            .app()
    }

    fn has_movement_kind(&self, item_id: i64, kind: &str) -> AppResult<bool> {
        self.conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM stock_movements WHERE item_id = ?1 AND type = ?2)",
                params![item_id, kind],
                |r| r.get::<_, bool>(0),
            )
            .app()
    }

    fn insert_layer(&self, l: &NewLayer<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO cost_layers
                    (item_id, business_date, source_movement_id, unit_cost, qty_in, qty_remaining)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![
                    l.item_id,
                    l.business_date,
                    l.source_movement_id,
                    l.unit_cost,
                    l.qty_in
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn layer(&self, id: i64) -> AppResult<Option<LayerRow>> {
        opt(self.conn.query_row(
            "SELECT id, item_id, business_date, source_movement_id, unit_cost, qty_in, qty_remaining
             FROM cost_layers WHERE id = ?1",
            params![id],
            layer_of,
        ))
    }

    fn open_layers(&self, item_id: i64) -> AppResult<Vec<LayerRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, item_id, business_date, source_movement_id, unit_cost, qty_in, qty_remaining
                 FROM cost_layers WHERE item_id = ?1 AND qty_remaining > 0
                 ORDER BY business_date, id",
            )
            .app()?;
        stmt.query_map(params![item_id], layer_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn set_layer_remaining(&self, id: i64, remaining: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE cost_layers SET qty_remaining = ?2 WHERE id = ?1",
                params![id, remaining],
            )
            .app()?;
        one_row(n, "cost layer")
    }

    fn insert_consumption(&self, c: &NewConsumption) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO cost_layer_consumptions
                    (movement_id, layer_id, qty, unit_cost, unit_cost_e4, is_unfunded)
                 VALUES (?1, ?2, ?3, ?4, ?4 * 10000, ?5)",
                params![
                    c.movement_id,
                    c.layer_id,
                    c.qty,
                    c.unit_cost,
                    i64::from(c.is_unfunded)
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn consumptions_of(&self, movement_id: i64) -> AppResult<Vec<ConsumptionRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, movement_id, layer_id, qty, unit_cost, unit_cost_e4, is_unfunded,
                        settled_by_layer_id, settled_at
                 FROM cost_layer_consumptions WHERE movement_id = ?1 ORDER BY id",
            )
            .app()?;
        stmt.query_map(params![movement_id], consumption_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn unfunded_outstanding(&self, item_id: i64) -> AppResult<Vec<UnfundedRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT c.id, c.movement_id, m.item_id, m.business_date, c.qty,
                        COALESCE(s.settled, 0), c.unit_cost
                 FROM cost_layer_consumptions c
                 JOIN stock_movements m ON m.id = c.movement_id
                 LEFT JOIN (SELECT consumption_id, SUM(qty) AS settled
                            FROM unfunded_settlements GROUP BY consumption_id) s
                        ON s.consumption_id = c.id
                 WHERE c.is_unfunded = 1 AND m.item_id = ?1
                   AND c.qty > COALESCE(s.settled, 0)
                 ORDER BY m.business_date, c.id",
            )
            .app()?;
        stmt.query_map(params![item_id], |r| {
            Ok(UnfundedRow {
                consumption_id: r.get(0)?,
                movement_id: r.get(1)?,
                item_id: r.get(2)?,
                business_date: r.get(3)?,
                qty: r.get(4)?,
                settled_qty: r.get(5)?,
                unit_cost: r.get(6)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn settle_consumption(&self, consumption_id: i64, layer_id: i64, at: &str) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE cost_layer_consumptions SET settled_by_layer_id = ?2, settled_at = ?3
                 WHERE id = ?1 AND settled_by_layer_id IS NULL",
                params![consumption_id, layer_id, at],
            )
            .app()?;
        one_row(n, "unfunded consumption")
    }

    fn insert_settlement(&self, s: &NewSettlement<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO unfunded_settlements
                    (consumption_id, inbound_movement_id, layer_id, qty,
                     provisional_unit_cost, actual_unit_cost, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    s.consumption_id,
                    s.inbound_movement_id,
                    s.layer_id,
                    s.qty,
                    s.provisional_unit_cost,
                    s.actual_unit_cost,
                    s.created_at
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn valuation(&self, as_of: &str, filter: &ValuationFilter) -> AppResult<Vec<ValuationRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT i.id, i.code, i.description, i.unit,
                        COALESCE(SUM(m.qty), 0),
                        COALESCE(SUM(m.total_cost + m.settlement_cost), 0)
                 FROM items i
                 LEFT JOIN stock_movements m
                        ON m.item_id = i.id AND m.business_date <= ?1
                 WHERE i.is_stock = 1
                   AND (?2 IS NULL OR i.category_id = ?2)
                   AND (?3 IS NULL OR i.make_id = ?3)
                 GROUP BY i.id, i.code, i.description, i.unit
                 HAVING ?4 = 1
                     OR COALESCE(SUM(m.qty), 0) <> 0
                     OR COALESCE(SUM(m.total_cost + m.settlement_cost), 0) <> 0
                 ORDER BY i.code",
            )
            .app()?;
        stmt.query_map(
            params![
                as_of,
                filter.category_id,
                filter.make_id,
                i64::from(filter.include_zero)
            ],
            |r| {
                Ok(ValuationRow {
                    item_id: r.get(0)?,
                    code: r.get(1)?,
                    description: r.get(2)?,
                    unit: r.get(3)?,
                    qty: r.get(4)?,
                    value: r.get(5)?,
                })
            },
        )
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn scope_items(&self, scope: &CountScopeFilter) -> AppResult<Vec<ScopeItemRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT i.id, i.bin_location, COALESCE(b.qty, 0)
                 FROM items i
                 LEFT JOIN stock_balances b ON b.item_id = i.id
                 WHERE i.is_stock = 1 AND i.is_active = 1
                   AND (?1 IS NULL OR i.category_id = ?1)
                   AND (?2 IS NULL OR i.make_id = ?2)
                   AND (?3 IS NULL OR i.preferred_supplier_id = ?3)
                   AND (?4 IS NULL OR i.bin_location >= ?4)
                   AND (?5 IS NULL OR i.bin_location <= ?5)
                 ORDER BY i.id",
            )
            .app()?;
        let rows = stmt
            .query_map(
                params![
                    scope.category_id,
                    scope.make_id,
                    scope.supplier_id,
                    scope.bin_from,
                    scope.bin_to
                ],
                |r| {
                    Ok(ScopeItemRow {
                        item_id: r.get(0)?,
                        bin_location: r.get(1)?,
                        qty: r.get(2)?,
                    })
                },
            )
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        if scope.item_ids.is_empty() {
            return Ok(rows);
        }
        Ok(rows
            .into_iter()
            .filter(|r| scope.item_ids.contains(&r.item_id))
            .collect())
    }

    fn stock_violations(&self) -> AppResult<Vec<String>> {
        crate::integrity::violations(self.conn).map_err(AppError::from)
    }
}

const COUNT_COLS: &str = "id, number, mode, status, business_date, scope_json, zero_uncounted,
    note, snapshot_at, created_at, created_by, posted_at, posted_by, cancelled_at, cancelled_by,
    row_version";

fn count_of(r: &Row<'_>) -> rusqlite::Result<CountRow> {
    Ok(CountRow {
        id: r.get(0)?,
        number: r.get(1)?,
        mode: r.get(2)?,
        status: r.get(3)?,
        business_date: r.get(4)?,
        scope_json: r.get(5)?,
        zero_uncounted: r.get::<_, i64>(6)? != 0,
        note: r.get(7)?,
        snapshot_at: r.get(8)?,
        created_at: r.get(9)?,
        created_by: r.get(10)?,
        posted_at: r.get(11)?,
        posted_by: r.get(12)?,
        cancelled_at: r.get(13)?,
        cancelled_by: r.get(14)?,
        row_version: r.get(15)?,
    })
}

const COUNT_LINE_SELECT: &str = "SELECT l.id, l.count_id, l.line_no, l.item_id, i.code,
    i.description, i.bin_location, i.unit, i.last_cost, l.system_qty, l.counted_qty, l.unit_cost,
    l.counted_by, l.counted_at, l.note, l.approval_id
    FROM stock_count_lines l JOIN items i ON i.id = l.item_id";

fn count_line_of(r: &Row<'_>) -> rusqlite::Result<CountLineRow> {
    Ok(CountLineRow {
        id: r.get(0)?,
        count_id: r.get(1)?,
        line_no: r.get(2)?,
        item_id: r.get(3)?,
        item_code: r.get(4)?,
        item_description: r.get(5)?,
        bin_location: r.get(6)?,
        unit: r.get(7)?,
        last_cost: r.get(8)?,
        system_qty: r.get(9)?,
        counted_qty: r.get(10)?,
        unit_cost: r.get(11)?,
        counted_by: r.get(12)?,
        counted_at: r.get(13)?,
        note: r.get(14)?,
        approval_id: r.get(15)?,
    })
}

const ADJ_COLS: &str = "id, number, reason, status, business_date, note, created_at, created_by,
    updated_at, updated_by, posted_at, posted_by, row_version";

fn adjustment_of(r: &Row<'_>) -> rusqlite::Result<AdjustmentRow> {
    Ok(AdjustmentRow {
        id: r.get(0)?,
        number: r.get(1)?,
        reason: r.get(2)?,
        status: r.get(3)?,
        business_date: r.get(4)?,
        note: r.get(5)?,
        created_at: r.get(6)?,
        created_by: r.get(7)?,
        updated_at: r.get(8)?,
        updated_by: r.get(9)?,
        posted_at: r.get(10)?,
        posted_by: r.get(11)?,
        row_version: r.get(12)?,
    })
}

fn adjustment_line_of(r: &Row<'_>) -> rusqlite::Result<AdjustmentLineRow> {
    Ok(AdjustmentLineRow {
        id: r.get(0)?,
        adjustment_id: r.get(1)?,
        line_no: r.get(2)?,
        item_id: r.get(3)?,
        item_code: r.get(4)?,
        item_description: r.get(5)?,
        unit: r.get(6)?,
        is_stock: r.get::<_, i64>(7)? != 0,
        last_cost: r.get(8)?,
        qty: r.get(9)?,
        unit_cost: r.get(10)?,
        note: r.get(11)?,
        stock_movement_id: r.get(12)?,
    })
}

impl StockDocRepo for SqlTx<'_> {
    fn insert_count(&self, c: &NewCount<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO stock_counts
                    (mode, status, business_date, scope_json, zero_uncounted, note, snapshot_at,
                     created_at, created_by, row_version)
                 VALUES (?1, 'DRAFT', ?2, ?3, 0, ?4, ?5, ?6, ?7, 1)",
                params![
                    c.mode,
                    c.business_date,
                    c.scope_json,
                    c.note,
                    c.snapshot_at,
                    c.created_at,
                    c.created_by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn count(&self, id: i64) -> AppResult<Option<CountRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {COUNT_COLS} FROM stock_counts WHERE id = ?1"),
            params![id],
            count_of,
        ))
    }

    fn counts(&self, status: Option<&str>, limit: i64) -> AppResult<Vec<CountRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {COUNT_COLS} FROM stock_counts
                 WHERE (?1 IS NULL OR status = ?1) ORDER BY id DESC LIMIT ?2"
            ))
            .app()?;
        stmt.query_map(params![status, limit], count_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn save_count(&self, c: &CountRow) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE stock_counts SET number = ?2, status = ?3, zero_uncounted = ?4, note = ?5,
                    posted_at = ?6, posted_by = ?7, cancelled_at = ?8, cancelled_by = ?9,
                    row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    c.id,
                    c.number,
                    c.status,
                    i64::from(c.zero_uncounted),
                    c.note,
                    c.posted_at,
                    c.posted_by,
                    c.cancelled_at,
                    c.cancelled_by
                ],
            )
            .app()?;
        one_row(n, "stock count")
    }

    fn insert_count_line(&self, l: &NewCountLine<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO stock_count_lines (count_id, line_no, item_id, system_qty, note)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![l.count_id, l.line_no, l.item_id, l.system_qty, l.note],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn count_lines(&self, count_id: i64) -> AppResult<Vec<CountLineRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{COUNT_LINE_SELECT} WHERE l.count_id = ?1 ORDER BY l.line_no"
            ))
            .app()?;
        stmt.query_map(params![count_id], count_line_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn count_line(&self, id: i64) -> AppResult<Option<CountLineRow>> {
        opt(self.conn.query_row(
            &format!("{COUNT_LINE_SELECT} WHERE l.id = ?1"),
            params![id],
            count_line_of,
        ))
    }

    fn save_count_line(&self, l: &CountLineRow) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE stock_count_lines SET counted_qty = ?2, unit_cost = ?3, counted_by = ?4,
                    counted_at = ?5, note = ?6, approval_id = ?7
                 WHERE id = ?1",
                params![
                    l.id,
                    l.counted_qty,
                    l.unit_cost,
                    l.counted_by,
                    l.counted_at,
                    l.note,
                    l.approval_id
                ],
            )
            .app()?;
        one_row(n, "count line")
    }

    fn insert_adjustment(&self, a: &NewAdjustment<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO stock_adjustments
                    (reason, status, business_date, note, created_at, created_by, updated_at,
                     updated_by, row_version)
                 VALUES (?1, 'DRAFT', ?2, ?3, ?4, ?5, ?4, ?5, 1)",
                params![a.reason, a.business_date, a.note, a.at, a.by],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn adjustment(&self, id: i64) -> AppResult<Option<AdjustmentRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {ADJ_COLS} FROM stock_adjustments WHERE id = ?1"),
            params![id],
            adjustment_of,
        ))
    }

    fn save_adjustment(&self, a: &AdjustmentRow) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE stock_adjustments SET number = ?2, reason = ?3, status = ?4,
                    business_date = ?5, note = ?6, updated_at = ?7, updated_by = ?8,
                    posted_at = ?9, posted_by = ?10, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    a.id,
                    a.number,
                    a.reason,
                    a.status,
                    a.business_date,
                    a.note,
                    a.updated_at,
                    a.updated_by,
                    a.posted_at,
                    a.posted_by
                ],
            )
            .app()?;
        one_row(n, "stock adjustment")
    }

    fn adjustment_lines(&self, adjustment_id: i64) -> AppResult<Vec<AdjustmentLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.id, l.adjustment_id, l.line_no, l.item_id, i.code, i.description, i.unit,
                        i.is_stock, i.last_cost, l.qty, l.unit_cost, l.note, l.stock_movement_id
                 FROM stock_adjustment_lines l JOIN items i ON i.id = l.item_id
                 WHERE l.adjustment_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        stmt.query_map(params![adjustment_id], adjustment_line_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn replace_adjustment_lines(
        &self,
        adjustment_id: i64,
        lines: &[NewAdjustmentLine<'_>],
    ) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM stock_adjustment_lines WHERE adjustment_id = ?1",
                params![adjustment_id],
            )
            .app()?;
        for l in lines {
            self.conn
                .execute(
                    "INSERT INTO stock_adjustment_lines
                        (adjustment_id, line_no, item_id, qty, unit_cost, note)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        adjustment_id,
                        l.line_no,
                        l.item_id,
                        l.qty,
                        l.unit_cost,
                        l.note
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn set_adjustment_line_movement(&self, line_id: i64, movement_id: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE stock_adjustment_lines SET stock_movement_id = ?2
                 WHERE id = ?1 AND stock_movement_id IS NULL",
                params![line_id, movement_id],
            )
            .app()?;
        one_row(n, "adjustment line")
    }
}
