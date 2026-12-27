//! Reference lists (F03 §7): `categories`, `makes`, `vehicle_brands`,
//! `vehicle_models`, `countries`, `units`, `banks`.

use super::{SqlResultExt, SqlTx, one_row, opt};
use crate::fts;
use rusqlite::params;
use rusqlite::types::Value;
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{RefId, RefMerge, RefRepo, RefValues};
use sl_contract::dto::{RefEntry, RefKind, RefUsage, RefUsageCount, VehicleType};

fn table(kind: RefKind) -> &'static str {
    match kind {
        RefKind::Category => "categories",
        RefKind::Make => "makes",
        RefKind::VehicleBrand => "vehicle_brands",
        RefKind::VehicleModel => "vehicle_models",
        RefKind::Country => "countries",
        RefKind::Unit => "units",
        RefKind::Bank => "banks",
    }
}

/// Columns: id, code, name, is_active, parent_id, default_margin_bp,
/// short_code, brand_id, brand_name, vehicle_type, allows_decimal, row_version.
fn select(kind: RefKind) -> &'static str {
    match kind {
        RefKind::Category => {
            "SELECT t.id, NULL, t.name, t.is_active, t.parent_id, t.default_margin_bp,
                    t.short_code, NULL, NULL, NULL, NULL, t.row_version FROM categories t"
        }
        RefKind::Make => {
            "SELECT t.id, NULL, t.name, t.is_active, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
                    t.row_version FROM makes t"
        }
        RefKind::VehicleBrand => {
            "SELECT t.id, NULL, t.name, t.is_active, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
                    t.row_version FROM vehicle_brands t"
        }
        RefKind::VehicleModel => {
            "SELECT t.id, NULL, t.name, t.is_active, NULL, NULL, t.short_code, t.brand_id, b.name,
                    t.vehicle_type, NULL, t.row_version
             FROM vehicle_models t JOIN vehicle_brands b ON b.id = t.brand_id"
        }
        RefKind::Country => {
            "SELECT t.id, NULL, t.name, t.is_active, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
                    t.row_version FROM countries t"
        }
        RefKind::Unit => {
            "SELECT NULL, t.code, t.name, t.is_active, NULL, NULL, NULL, NULL, NULL, NULL,
                    t.allows_decimal, NULL FROM units t"
        }
        RefKind::Bank => {
            "SELECT t.id, t.code, t.name, t.is_active, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
                    t.row_version FROM banks t"
        }
    }
}

fn order(kind: RefKind) -> &'static str {
    match kind {
        RefKind::VehicleModel => "ORDER BY b.name, t.name",
        RefKind::Unit | RefKind::Bank => "ORDER BY t.code",
        _ => "ORDER BY t.name",
    }
}

fn key_col(kind: RefKind) -> &'static str {
    if kind.keyed_by_code() {
        "t.code"
    } else {
        "t.id"
    }
}

fn key_value(id: &RefId) -> Value {
    match id {
        RefId::Id(i) => Value::Integer(*i),
        RefId::Code(c) => Value::Text(c.clone()),
    }
}

fn entry(kind: RefKind, r: &rusqlite::Row<'_>) -> rusqlite::Result<RefEntry> {
    let vt: Option<String> = r.get(9)?;
    Ok(RefEntry {
        kind,
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        is_active: r.get(3)?,
        parent_id: r.get(4)?,
        default_margin_bp: r.get(5)?,
        short_code: r.get(6)?,
        brand_id: r.get(7)?,
        brand_name: r.get(8)?,
        vehicle_type: vt.map(|v| {
            if v == "T" {
                VehicleType::T
            } else {
                VehicleType::M
            }
        }),
        allows_decimal: r.get(10)?,
        row_version: r.get(11)?,
    })
}

/// What refers to an entry: `(label, table, column)`.
fn references(kind: RefKind) -> &'static [(&'static str, &'static str, &'static str)] {
    match kind {
        RefKind::Category => &[
            ("items", "items", "category_id"),
            ("categories", "categories", "parent_id"),
        ],
        RefKind::Make => &[("items", "items", "make_id")],
        RefKind::VehicleBrand => &[
            ("vehicle_models", "vehicle_models", "brand_id"),
            ("item_fitments", "item_fitments", "vehicle_brand_id"),
        ],
        RefKind::VehicleModel => &[("item_fitments", "item_fitments", "vehicle_model_id")],
        RefKind::Country => &[("items", "items", "country_id")],
        RefKind::Unit => &[("items", "items", "unit")],
        RefKind::Bank => &[
            ("bank_accounts", "bank_accounts", "bank_id"),
            ("cheques", "cheques", "bank_id"),
            ("sales_tenders", "sales_tenders", "bank_id"),
        ],
    }
}

/// Items whose search row shows this entry's name.
fn fts_condition(kind: RefKind) -> Option<&'static str> {
    match kind {
        RefKind::Category => Some("i.category_id = ?1"),
        RefKind::Make => Some("i.make_id = ?1"),
        RefKind::VehicleBrand => {
            Some("i.id IN (SELECT item_id FROM item_fitments WHERE vehicle_brand_id = ?1)")
        }
        RefKind::VehicleModel => {
            Some("i.id IN (SELECT item_id FROM item_fitments WHERE vehicle_model_id = ?1)")
        }
        _ => None,
    }
}

impl SqlTx<'_> {
    fn refresh_search(&self, kind: RefKind, id: &RefId) -> AppResult<()> {
        if let (Some(cond), RefId::Id(i)) = (fts_condition(kind), id) {
            fts::refresh_where(self.conn, cond, [*i])?;
        }
        Ok(())
    }
}

impl RefRepo for SqlTx<'_> {
    fn list(&self, kind: RefKind, include_inactive: bool) -> AppResult<Vec<RefEntry>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{} WHERE (?1 OR t.is_active = 1) {}",
                select(kind),
                order(kind)
            ))
            .app()?;
        stmt.query_map([include_inactive], |r| entry(kind, r))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn get(&self, kind: RefKind, id: &RefId) -> AppResult<Option<RefEntry>> {
        opt(self.conn.query_row(
            &format!("{} WHERE {} = ?1", select(kind), key_col(kind)),
            [key_value(id)],
            |r| entry(kind, r),
        ))
    }

    fn insert(&self, kind: RefKind, v: &RefValues, at: &str, by: i64) -> AppResult<RefId> {
        let c = self.conn;
        match kind {
            RefKind::Category => c.execute(
                "INSERT INTO categories (name, name_key, short_code, parent_id, default_margin_bp,
                                         created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![v.name, v.name_key, v.short_code, v.parent_id, v.default_margin_bp, at, by],
            ),
            RefKind::Make | RefKind::VehicleBrand => c.execute(
                &format!(
                    "INSERT INTO {} (name, name_key, created_at, created_by) VALUES (?1, ?2, ?3, ?4)",
                    table(kind)
                ),
                params![v.name, v.name_key, at, by],
            ),
            RefKind::VehicleModel => c.execute(
                "INSERT INTO vehicle_models (brand_id, name, name_key, short_code, vehicle_type,
                                             created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![v.brand_id, v.name, v.name_key, v.short_code, v.vehicle_type, at, by],
            ),
            RefKind::Country => c.execute(
                "INSERT INTO countries (name, created_at, created_by) VALUES (?1, ?2, ?3)",
                params![v.name, at, by],
            ),
            RefKind::Unit => c.execute(
                "INSERT INTO units (code, name, allows_decimal) VALUES (?1, ?2, ?3)",
                params![v.code, v.name, v.allows_decimal.unwrap_or(false)],
            ),
            RefKind::Bank => c.execute(
                "INSERT INTO banks (code, name, created_at, created_by) VALUES (?1, ?2, ?3, ?4)",
                params![v.code, v.name, at, by],
            ),
        }
        .app()?;
        Ok(match kind {
            RefKind::Unit => RefId::Code(v.code.clone().unwrap_or_default()),
            _ => RefId::Id(c.last_insert_rowid()),
        })
    }

    fn update(&self, kind: RefKind, id: &RefId, v: &RefValues, at: &str, by: i64) -> AppResult<()> {
        let c = self.conn;
        let key = key_value(id);
        let n = match kind {
            RefKind::Category => c.execute(
                "UPDATE categories SET name = ?2, name_key = ?3, short_code = ?4, parent_id = ?5,
                        default_margin_bp = ?6, updated_at = ?7, updated_by = ?8,
                        row_version = row_version + 1
                 WHERE id = ?1",
                params![key, v.name, v.name_key, v.short_code, v.parent_id, v.default_margin_bp, at, by],
            ),
            RefKind::Make | RefKind::VehicleBrand => c.execute(
                &format!(
                    "UPDATE {} SET name = ?2, name_key = ?3, updated_at = ?4, updated_by = ?5,
                            row_version = row_version + 1 WHERE id = ?1",
                    table(kind)
                ),
                params![key, v.name, v.name_key, at, by],
            ),
            RefKind::VehicleModel => c.execute(
                "UPDATE vehicle_models SET brand_id = ?2, name = ?3, name_key = ?4, short_code = ?5,
                        vehicle_type = ?6, updated_at = ?7, updated_by = ?8,
                        row_version = row_version + 1
                 WHERE id = ?1",
                params![key, v.brand_id, v.name, v.name_key, v.short_code, v.vehicle_type, at, by],
            ),
            RefKind::Country => c.execute(
                "UPDATE countries SET name = ?2, updated_at = ?3, updated_by = ?4,
                        row_version = row_version + 1 WHERE id = ?1",
                params![key, v.name, at, by],
            ),
            RefKind::Unit => c.execute(
                "UPDATE units SET name = ?2, allows_decimal = ?3 WHERE code = ?1",
                params![key, v.name, v.allows_decimal.unwrap_or(false)],
            ),
            RefKind::Bank => c.execute(
                "UPDATE banks SET code = ?2, name = ?3, updated_at = ?4, updated_by = ?5,
                        row_version = row_version + 1 WHERE id = ?1",
                params![key, v.code, v.name, at, by],
            ),
        }
        .app()?;
        one_row(n, "Entry")?;
        self.refresh_search(kind, id)
    }

    fn set_active(
        &self,
        kind: RefKind,
        id: &RefId,
        active: bool,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = if kind == RefKind::Unit {
            self.conn
                .execute(
                    "UPDATE units SET is_active = ?2 WHERE code = ?1",
                    params![key_value(id), active],
                )
                .app()?
        } else {
            self.conn
                .execute(
                    &format!(
                        "UPDATE {} SET is_active = ?2, updated_at = ?3, updated_by = ?4,
                                row_version = row_version + 1 WHERE id = ?1",
                        table(kind)
                    ),
                    params![key_value(id), active, at, by],
                )
                .app()?
        };
        one_row(n, "Entry")
    }

    fn delete(&self, kind: RefKind, id: &RefId) -> AppResult<()> {
        let col = if kind.keyed_by_code() { "code" } else { "id" };
        let n = self
            .conn
            .execute(
                &format!("DELETE FROM {} WHERE {col} = ?1", table(kind)),
                [key_value(id)],
            )
            .app()?;
        one_row(n, "Entry")
    }

    fn usage(&self, kind: RefKind, id: &RefId) -> AppResult<RefUsage> {
        let mut by_entity = Vec::new();
        let mut total = 0;
        for (label, tbl, col) in references(kind) {
            let count: i64 = self
                .conn
                .query_row(
                    &format!("SELECT count(*) FROM {tbl} WHERE {col} = ?1"),
                    [key_value(id)],
                    |r| r.get(0),
                )
                .app()?;
            if count > 0 {
                total += count;
                by_entity.push(RefUsageCount {
                    entity: (*label).to_string(),
                    count,
                });
            }
        }
        Ok(RefUsage { total, by_entity })
    }

    fn rebrand_model_fitments(&self, model_id: i64, brand_id: i64) -> AppResult<i64> {
        // An item holding the model under two brands would collide on the unique
        // index once both rows carry the same brand: keep the oldest row.
        self.conn
            .execute(
                "DELETE FROM item_fitments
                 WHERE vehicle_model_id = ?1
                   AND id NOT IN (SELECT min(id) FROM item_fitments
                                  WHERE vehicle_model_id = ?1 GROUP BY item_id)",
                [model_id],
            )
            .app()?;
        let n = self
            .conn
            .execute(
                "UPDATE item_fitments SET vehicle_brand_id = ?2 WHERE vehicle_model_id = ?1",
                params![model_id, brand_id],
            )
            .app()?;
        self.refresh_search(RefKind::VehicleModel, &RefId::Id(model_id))?;
        Ok(i64::try_from(n).unwrap_or(i64::MAX))
    }

    fn remove_covered_fitments(&self, brand_id: i64) -> AppResult<i64> {
        let n = self
            .conn
            .execute(
                "DELETE FROM item_fitments
                 WHERE vehicle_brand_id = ?1 AND vehicle_model_id IS NOT NULL
                   AND item_id IN (SELECT item_id FROM item_fitments
                                   WHERE vehicle_brand_id = ?1
                                     AND vehicle_model_id IS NULL AND is_universal = 0)",
                [brand_id],
            )
            .app()?;
        self.refresh_search(RefKind::VehicleBrand, &RefId::Id(brand_id))?;
        Ok(i64::try_from(n).unwrap_or(i64::MAX))
    }

    fn merge(
        &self,
        kind: RefKind,
        source: &RefId,
        target: &RefId,
        at: &str,
        by: i64,
    ) -> AppResult<RefMerge> {
        let (src, dst) = (key_value(source), key_value(target));
        if kind == RefKind::Category {
            // Children of the source move under the target: keep two levels.
            let target_has_parent: bool = self
                .conn
                .query_row(
                    "SELECT parent_id IS NOT NULL FROM categories WHERE id = ?1",
                    [&dst],
                    |r| r.get(0),
                )
                .app()?;
            let source_has_children: bool = self
                .conn
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM categories WHERE parent_id = ?1)",
                    [&src],
                    |r| r.get(0),
                )
                .app()?;
            if target_has_parent && source_has_children {
                return Err(AppError::invalid(
                    "target",
                    "TOO_DEEP",
                    "The source has sub-categories; merge it into a top-level category",
                ));
            }
        }
        if kind == RefKind::VehicleBrand {
            // Two models with the same name cannot sit under one brand
            // (F03-FR-005): report them instead of failing on the index.
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT s.name FROM vehicle_models s
                     JOIN vehicle_models d ON d.brand_id = ?2 AND d.name_key = s.name_key
                     WHERE s.brand_id = ?1 ORDER BY s.name",
                )
                .app()?;
            let names = stmt
                .query_map(params![src, dst], |r| r.get::<_, String>(0))
                .app()?
                .collect::<rusqlite::Result<Vec<_>>>()
                .app()?;
            if !names.is_empty() {
                return Err(AppError::conflict(
                    "Both brands have a model with the same name. Merge those models first",
                )
                .with_details(serde_json::json!({
                    "reason": "NAME_COLLISION",
                    "names": names,
                })));
            }
        }
        // Cheques and tenders keep the bank they were recorded with: history is
        // never rewritten, so a bank they name cannot be merged away (F03-BR-008).
        if kind == RefKind::Bank {
            let used: bool = self
                .conn
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM cheques WHERE bank_id = ?1)
                         OR EXISTS (SELECT 1 FROM sales_tenders WHERE bank_id = ?1)",
                    [&src],
                    |r| r.get(0),
                )
                .app()?;
            if used {
                return Err(AppError::conflict(
                    "Cheques or payments name this bank, so it cannot be merged; deactivate it instead",
                )
                .with_details(serde_json::json!({ "reason": "IN_HISTORY" })));
            }
        }
        // An item that already fits the target must not get a second, identical
        // fitment row: drop the source's row instead of moving it. The count is
        // returned to the caller, so the merge never removes rows silently.
        let mut duplicates: i64 = 0;
        match kind {
            RefKind::VehicleModel => {
                let n = self
                    .conn
                    .execute(
                        "DELETE FROM item_fitments
                         WHERE vehicle_model_id = ?1
                           AND item_id IN (SELECT item_id FROM item_fitments
                                           WHERE vehicle_model_id = ?2)",
                        params![src, dst],
                    )
                    .app()?;
                duplicates = i64::try_from(n).unwrap_or(i64::MAX);
            }
            RefKind::VehicleBrand => {
                let n = self
                    .conn
                    .execute(
                        "DELETE FROM item_fitments
                         WHERE vehicle_brand_id = ?1 AND vehicle_model_id IS NULL
                           AND is_universal = 0
                           AND item_id IN (SELECT item_id FROM item_fitments
                                           WHERE vehicle_brand_id = ?2
                                             AND vehicle_model_id IS NULL AND is_universal = 0)",
                        params![src, dst],
                    )
                    .app()?;
                duplicates = i64::try_from(n).unwrap_or(i64::MAX);
            }
            _ => {}
        }
        let mut moved = Vec::new();
        let mut total = 0;
        for (label, tbl, col) in references(kind) {
            let n = match (*tbl, kind) {
                ("items", _) => self.conn.execute(
                    &format!(
                        "UPDATE items SET {col} = ?2, updated_at = ?3, updated_by = ?4,
                                row_version = row_version + 1 WHERE {col} = ?1"
                    ),
                    params![src, dst, at, by],
                ),
                // A fitment that moves to another model also takes its brand.
                ("item_fitments", RefKind::VehicleModel) => self.conn.execute(
                    "UPDATE item_fitments SET vehicle_model_id = ?2,
                            vehicle_brand_id = (SELECT brand_id FROM vehicle_models WHERE id = ?2)
                     WHERE vehicle_model_id = ?1",
                    params![src, dst],
                ),
                _ => self.conn.execute(
                    &format!("UPDATE {tbl} SET {col} = ?2 WHERE {col} = ?1"),
                    params![src, dst],
                ),
            }
            .app()?;
            if n > 0 {
                total += i64::try_from(n).unwrap_or(i64::MAX);
                moved.push(RefUsageCount {
                    entity: (*label).to_string(),
                    count: i64::try_from(n).unwrap_or(i64::MAX),
                });
            }
        }
        if let (RefKind::VehicleBrand, RefId::Id(brand)) = (kind, target) {
            duplicates += self.remove_covered_fitments(*brand)?;
        }
        self.refresh_search(kind, target)?;
        Ok(RefMerge {
            moved: RefUsage {
                total,
                by_entity: moved,
            },
            duplicate_fitments_removed: duplicates,
        })
    }
}
