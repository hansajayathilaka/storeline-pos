//! `items`, `item_barcodes`, `item_fitments`, `item_equivalents` and
//! `item_price_history` (F04 §6), with ranked FTS5 search and per-item `items_fts`
//! maintenance in the same transaction.

use super::{SqlResultExt, SqlTx, one_row, opt};
use crate::fts;
use rusqlite::types::Value;
use rusqlite::{Row, params, params_from_iter};
use sl_app::error::AppResult;
use sl_app::ports::{
    FitmentInput, FitmentRow, ItemPatch, ItemRepo, ItemRow, ItemSearchQuery, ItemSearchRow,
    NewItem, PriceHistoryRecord, PriceHistoryRow, PurchaseTerms,
};
use sl_domain::barcode::normalise_barcode;

const ITEM_COLS: &str = "i.id, i.code, i.part_no, i.description, i.make_id, m.name, i.category_id,
     c.name, i.country_id, i.unit, i.is_stock, i.bin_location, i.selling_price, i.min_price,
     i.last_cost, i.last_supplier_discount_bp, i.margin_bp, i.preferred_supplier_id,
     i.reorder_level, i.reorder_qty, i.notes, i.is_sundry, i.is_active, i.row_version,
     i.tax_code_id";

const ITEM_FROM: &str = "FROM items i
     LEFT JOIN makes m ON m.id = i.make_id
     LEFT JOIN categories c ON c.id = i.category_id";

fn row_item(r: &Row<'_>) -> rusqlite::Result<ItemRow> {
    Ok(ItemRow {
        id: r.get(0)?,
        code: r.get(1)?,
        part_no: r.get(2)?,
        description: r.get(3)?,
        make_id: r.get(4)?,
        make_name: r.get(5)?,
        category_id: r.get(6)?,
        category_name: r.get(7)?,
        country_id: r.get(8)?,
        unit: r.get(9)?,
        is_stock: r.get(10)?,
        bin_location: r.get(11)?,
        selling_price: r.get(12)?,
        min_price: r.get(13)?,
        last_cost: r.get(14)?,
        last_supplier_discount_bp: r.get(15)?,
        margin_bp: r.get(16)?,
        preferred_supplier_id: r.get(17)?,
        reorder_level: r.get(18)?,
        reorder_qty: r.get(19)?,
        notes: r.get(20)?,
        is_sundry: r.get(21)?,
        is_active: r.get(22)?,
        row_version: r.get(23)?,
        tax_code_id: r.get(24)?,
        barcodes: Vec::new(),
        fitments: Vec::new(),
    })
}

/// The vehicles display string of one item (F04-FR-018), in saved order.
fn vehicles_sql() -> &'static str {
    "(SELECT group_concat(
              CASE WHEN f.is_universal = 1 THEN 'Universal'
                   WHEN f.vehicle_model_id IS NULL THEN b.name || ' (all models)'
                   ELSE b.name || ' ' || v.name END, ', ' ORDER BY f.id)
     FROM item_fitments f
     LEFT JOIN vehicle_brands b ON b.id = f.vehicle_brand_id
     LEFT JOIN vehicle_models v ON v.id = f.vehicle_model_id
     WHERE f.item_id = i.id)"
}

impl SqlTx<'_> {
    fn barcodes(&self, id: i64) -> AppResult<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT barcode FROM item_barcodes WHERE item_id = ?1 ORDER BY id")
            .app()?;
        stmt.query_map([id], |r| r.get(0))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn fitments(&self, id: i64) -> AppResult<Vec<FitmentRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT f.vehicle_brand_id, b.name, f.vehicle_model_id, v.name, f.is_universal
                 FROM item_fitments f
                 LEFT JOIN vehicle_brands b ON b.id = f.vehicle_brand_id
                 LEFT JOIN vehicle_models v ON v.id = f.vehicle_model_id
                 WHERE f.item_id = ?1 ORDER BY f.id",
            )
            .app()?;
        stmt.query_map([id], |r| {
            Ok(FitmentRow {
                vehicle_brand_id: r.get(0)?,
                vehicle_brand_name: r.get(1)?,
                vehicle_model_id: r.get(2)?,
                vehicle_model_name: r.get(3)?,
                is_universal: r.get(4)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }
}

impl ItemRepo for SqlTx<'_> {
    fn get(&self, id: i64) -> AppResult<Option<ItemRow>> {
        let Some(mut row) = opt(self.conn.query_row(
            &format!("SELECT {ITEM_COLS} {ITEM_FROM} WHERE i.id = ?1"),
            [id],
            row_item,
        ))?
        else {
            return Ok(None);
        };
        row.barcodes = self.barcodes(id)?;
        row.fitments = self.fitments(id)?;
        Ok(Some(row))
    }

    fn find_by_code(&self, code: &str) -> AppResult<Option<ItemRow>> {
        let Some(id) =
            opt(self
                .conn
                .query_row("SELECT id FROM items WHERE code = ?1", [code], |r| r.get(0)))?
        else {
            return Ok(None);
        };
        self.get(id)
    }

    fn find_id_by_barcode(&self, barcode: &str) -> AppResult<Option<i64>> {
        let barcode = normalise_barcode(barcode);
        opt(self.conn.query_row(
            "SELECT item_id FROM item_barcodes WHERE barcode = ?1",
            [barcode],
            |r| r.get(0),
        ))
    }

    fn search(&self, q: &ItemSearchQuery) -> AppResult<Vec<ItemSearchRow>> {
        let text = q.query.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let upper = text.map(str::to_uppercase);

        let mut params: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            params.push(v);
            format!("?{}", params.len())
        };

        // Candidate ids with a rank: best (lowest) rank wins.
        let mut branches: Vec<String> = Vec::new();
        if let Some(t) = text {
            let is_digits = t.chars().all(|c| c.is_ascii_digit());
            if is_digits && t.len() >= 8 {
                let barcode = normalise_barcode(t);
                branches.push(format!(
                    "SELECT item_id AS id, 0 AS r FROM item_barcodes WHERE barcode = {}",
                    bind(barcode.into())
                ));
            }
            let u = upper.clone().unwrap_or_default();
            branches.push(format!(
                "SELECT id, 1 AS r FROM items WHERE code = {}",
                bind(u.clone().into())
            ));
            // Codes are stored upper-case, so a prefix is a plain range on the
            // unique index (no LIKE, so `%` and `_` in the text are literal).
            let upper_bound = format!("{u}\u{10FFFF}");
            branches.push(format!(
                "SELECT id, 2 AS r FROM items WHERE code >= {} AND code < {}",
                bind(u.clone().into()),
                bind(upper_bound.into())
            ));
            branches.push(format!(
                "SELECT id, 3 AS r FROM items WHERE part_no LIKE {} ESCAPE '\\'",
                bind(format!("{}%", like_escape(&u)).into())
            ));
            if let Some(fts_query) = fts::match_query(t) {
                branches.push(format!(
                    "SELECT i.id, 4 AS r FROM items_fts JOIN items i ON i.id = items_fts.rowid
                     WHERE items_fts MATCH {}",
                    bind(fts_query.into())
                ));
            }
        }
        if branches.is_empty() {
            branches.push("SELECT id, 5 AS r FROM items".to_string());
        }
        let candidates = format!(
            "SELECT id, MIN(r) AS rank FROM ({}) GROUP BY id",
            branches.join(" UNION ALL ")
        );

        // Filters, as conditions on the joined `items i`.
        let mut where_clauses: Vec<String> = Vec::new();
        if !q.include_inactive {
            where_clauses.push("i.is_active = 1".to_string());
        }
        if let Some(c) = q.category_id {
            where_clauses.push(format!("i.category_id = {}", bind(c.into())));
        }
        if let Some(m) = q.make_id {
            where_clauses.push(format!("i.make_id = {}", bind(m.into())));
        }
        if let Some(model) = q.vehicle_model_id {
            where_clauses.push(format!(
                "i.id IN (SELECT item_id FROM item_fitments
                          WHERE vehicle_model_id = {}
                             OR is_universal = 1
                             OR (vehicle_model_id IS NULL AND vehicle_brand_id =
                                 (SELECT brand_id FROM vehicle_models WHERE id = {})))",
                bind(model.into()),
                bind(model.into())
            ));
        }
        if let Some(brand) = q.vehicle_brand_id {
            where_clauses.push(format!(
                "i.id IN (SELECT item_id FROM item_fitments
                          WHERE vehicle_brand_id = {} OR is_universal = 1)",
                bind(brand.into())
            ));
        }
        if q.in_stock_only {
            where_clauses.push("COALESCE(sb.qty, 0) > 0".to_string());
        }
        let where_sql = if where_clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_clauses.join(" AND "))
        };
        let limit = q.limit.min(200);
        let limit_param = bind((limit as i64).into());

        let sql = format!(
            "SELECT i.id, i.code, i.part_no, i.description, m.name, c.name, {},
                    i.bin_location, COALESCE(sb.qty, 0), i.selling_price, i.last_cost
             FROM ({candidates}) cand
             JOIN items i ON i.id = cand.id
             LEFT JOIN makes m ON m.id = i.make_id
             LEFT JOIN categories c ON c.id = i.category_id
             LEFT JOIN stock_balances sb ON sb.item_id = i.id
             {where_sql}
             ORDER BY cand.rank, (COALESCE(sb.qty, 0) > 0) DESC, i.code
             LIMIT {limit_param}",
            vehicles_sql()
        );

        let mut stmt = self.conn.prepare(&sql).app()?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |r| {
                Ok(ItemSearchRow {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    part_no: r.get(2)?,
                    description: r.get(3)?,
                    make: r.get(4)?,
                    category: r.get(5)?,
                    vehicles: r.get(6)?,
                    bin_location: r.get(7)?,
                    on_hand: r.get(8)?,
                    selling_price: r.get(9)?,
                    last_cost: r.get(10)?,
                    equivalents: Vec::new(),
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn insert(&self, item: &NewItem, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO items (code, part_no, description, make_id, category_id, country_id,
                                    unit, is_stock, bin_location, selling_price, min_price,
                                    last_cost, margin_bp, preferred_supplier_id, reorder_level,
                                    reorder_qty, notes, created_at, created_by, tax_code_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19, ?20)",
                params![
                    item.code,
                    item.part_no,
                    item.description,
                    item.make_id,
                    item.category_id,
                    item.country_id,
                    item.unit,
                    item.is_stock,
                    item.bin_location,
                    item.selling_price,
                    item.min_price,
                    item.last_cost,
                    item.margin_bp,
                    item.preferred_supplier_id,
                    item.reorder_level,
                    item.reorder_qty,
                    item.notes,
                    at,
                    by,
                    item.tax_code_id
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update(&self, id: i64, patch: &ItemPatch, at: &str, by: i64) -> AppResult<()> {
        let mut sets: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut bind = |v: Value| -> String {
            values.push(v);
            format!("?{}", values.len())
        };
        macro_rules! field {
            ($col:literal, $opt:expr) => {
                if let Some(v) = $opt {
                    sets.push(format!("{} = {}", $col, bind(v.into())));
                }
            };
        }
        field!("code", patch.code.clone());
        field!("part_no", patch.part_no.clone());
        field!("description", patch.description.clone());
        field!("make_id", patch.make_id);
        if patch.clear_make {
            sets.push("make_id = NULL".to_string());
        }
        field!("category_id", patch.category_id);
        field!("country_id", patch.country_id);
        field!("tax_code_id", patch.tax_code_id);
        field!("unit", patch.unit.clone());
        if let Some(v) = patch.is_stock {
            sets.push(format!("is_stock = {}", bind(v.into())));
        }
        field!("bin_location", patch.bin_location.clone());
        field!("selling_price", patch.selling_price);
        field!("min_price", patch.min_price);
        field!("last_cost", patch.last_cost);
        field!("margin_bp", patch.margin_bp);
        field!("preferred_supplier_id", patch.preferred_supplier_id);
        field!("reorder_level", patch.reorder_level);
        field!("reorder_qty", patch.reorder_qty);
        field!("notes", patch.notes.clone());

        if !sets.is_empty() || patch.touch {
            sets.push("updated_at = ?".to_string());
            sets.push("updated_by = ?".to_string());
            sets.push("row_version = row_version + 1".to_string());
            values.push(at.to_string().into());
            values.push(by.into());
            values.push(id.into());
            let sql = format!("UPDATE items SET {} WHERE id = ?", sets.join(", "));
            let n = self
                .conn
                .execute(&sql, params_from_iter(values.iter()))
                .app()?;
            one_row(n, "Item")?;
            self.refresh_search(id)?;
        }
        Ok(())
    }

    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE items SET is_active = ?2, updated_at = ?3, updated_by = ?4,
                        row_version = row_version + 1 WHERE id = ?1",
                params![id, active, at, by],
            )
            .app()?;
        one_row(n, "Item")
    }

    fn add_barcode(&self, item_id: i64, barcode: &str, kind: &str) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO item_barcodes (item_id, barcode, kind, is_primary)
                 VALUES (?1, ?2, ?3, NOT EXISTS
                         (SELECT 1 FROM item_barcodes WHERE item_id = ?1 AND is_primary = 1))",
                params![item_id, barcode, kind],
            )
            .app()?;
        self.refresh_search(item_id)
    }

    fn set_fitments(&self, item_id: i64, fitments: &[FitmentInput]) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM item_fitments WHERE item_id = ?1", [item_id])
            .app()?;
        for f in fitments {
            self.conn
                .execute(
                    "INSERT INTO item_fitments
                         (item_id, vehicle_brand_id, vehicle_model_id, is_universal)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        item_id,
                        f.vehicle_brand_id,
                        f.vehicle_model_id,
                        f.is_universal
                    ],
                )
                .app()?;
        }
        self.refresh_search(item_id)
    }

    fn refresh_search(&self, item_id: i64) -> AppResult<()> {
        fts::refresh_where(self.conn, "i.id = ?1", [item_id])?;
        Ok(())
    }

    fn equivalents(&self, item_id: i64) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT CASE WHEN item_id_a = ?1 THEN item_id_b ELSE item_id_a END
                 FROM item_equivalents WHERE item_id_a = ?1 OR item_id_b = ?1",
            )
            .app()?;
        stmt.query_map([item_id], |r| r.get(0))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn price_history(&self, item_id: i64) -> AppResult<Vec<PriceHistoryRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT h.id, h.field, h.old_value, h.new_value, h.changed_at, u.code, h.source
                 FROM item_price_history h JOIN users u ON u.id = h.changed_by
                 WHERE h.item_id = ?1 ORDER BY h.id",
            )
            .app()?;
        stmt.query_map([item_id], |r| {
            Ok(PriceHistoryRow {
                id: r.get(0)?,
                field: r.get(1)?,
                old_value: r.get(2)?,
                new_value: r.get(3)?,
                changed_at: r.get(4)?,
                changed_by: r.get(5)?,
                source: r.get(6)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn set_purchase_terms(
        &self,
        item_id: i64,
        terms: &PurchaseTerms,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE items SET last_cost = ?2, last_supplier_id = ?3, last_supplier_price = ?4,
                    last_supplier_discount_bp = ?5, margin_bp = ?6,
                    selling_price = COALESCE(?7, selling_price),
                    updated_at = ?8, updated_by = ?9, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    item_id,
                    terms.last_cost,
                    terms.last_supplier_id,
                    terms.last_supplier_price,
                    terms.last_supplier_discount_bp,
                    terms.margin_bp,
                    terms.selling_price,
                    at,
                    by
                ],
            )
            .app()?;
        one_row(n, "Item")
    }

    fn add_price_history(&self, item_id: i64, entry: &PriceHistoryRecord) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO item_price_history
                     (item_id, changed_at, changed_by, field, old_value, new_value, source, source_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    item_id,
                    entry.at,
                    entry.by,
                    entry.field,
                    entry.old_value,
                    entry.new_value,
                    entry.source,
                    entry.source_id
                ],
            )
            .app()?;
        Ok(())
    }

    fn duplicate_part_make(
        &self,
        part_no: &str,
        make_id: Option<i64>,
        exclude_id: Option<i64>,
    ) -> AppResult<Option<i64>> {
        let sql = match exclude_id {
            Some(_) => {
                "SELECT id FROM items WHERE part_no = ?1 AND make_id IS ?2 AND id <> ?3 LIMIT 1"
            }
            None => "SELECT id FROM items WHERE part_no = ?1 AND make_id IS ?2 LIMIT 1",
        };
        match exclude_id {
            Some(id) => opt(self
                .conn
                .query_row(sql, params![part_no, make_id, id], |r| r.get(0))),
            None => opt(self
                .conn
                .query_row(sql, params![part_no, make_id], |r| r.get(0))),
        }
    }

    fn barcode_owner(&self, barcode: &str) -> AppResult<Option<i64>> {
        let barcode = normalise_barcode(barcode);
        opt(self.conn.query_row(
            "SELECT item_id FROM item_barcodes WHERE barcode = ?1",
            [barcode],
            |r| r.get(0),
        ))
    }

    fn next_code_sequence(&self, prefix: &str) -> AppResult<u32> {
        let max: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(CAST(trim(substr(code, length(?1) + 1)) AS INTEGER)), 0)
                 FROM items
                 WHERE code >= ?1 AND code < ?1 || char(1114111)
                   AND substr(code, length(?1) + 1) NOT GLOB '*[^0-9]*'",
                [prefix],
                |r| r.get(0),
            )
            .app()?;
        Ok(u32::try_from(max + 1).unwrap_or(u32::MAX))
    }
}

/// Escape `\`, `%` and `_` so user text matches literally in a `LIKE ... ESCAPE '\'`.
fn like_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::like_escape;

    #[test]
    fn like_wildcards_are_escaped() {
        assert_eq!(like_escape("AB_C%D\\E"), "AB\\_C\\%D\\\\E");
        assert_eq!(like_escape("PLAIN 12"), "PLAIN 12");
    }
}
