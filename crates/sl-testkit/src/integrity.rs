//! Integrity checks (data-model-overview §4, F20-FR-008).
//!
//! IC-1 is implemented now (stock_balances == Σ stock_movements). IC-2 and IC-8
//! are stubbed until their tables and posting services land; they are wired here
//! so every posting test can call [`assert_integrity`] from day one.

use rusqlite::Connection;
use sl_infra_sqlite::Db;
use sl_infra_sqlite::Result as SqlResult;
use std::fmt;

/// Integrity check failure: one or more violations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityError(pub String);

impl fmt::Display for IntegrityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "integrity check failed: {}", self.0)
    }
}

impl std::error::Error for IntegrityError {}

/// Assert IC-1 (and, when wired, IC-2/IC-8) hold for the database.
pub fn assert_integrity(db: &Db) -> Result<(), IntegrityError> {
    let violations: Vec<String> = db
        .read(|conn| {
            let mut v = Vec::new();
            v.extend(ic1_violations(conn)?);
            v.extend(ic2_violations(conn)?);
            v.extend(ic8_violations(conn)?);
            Ok(v)
        })
        .map_err(|e| IntegrityError(e.to_string()))?;

    if violations.is_empty() {
        Ok(())
    } else {
        Err(IntegrityError(violations.join("; ")))
    }
}

// IC-1: stock_balances.qty == Σ stock_movements.qty per item, and every item
// with movements has a balance row.
fn ic1_violations(conn: &Connection) -> SqlResult<Vec<String>> {
    let mut violations = Vec::new();

    {
        let mut stmt = conn.prepare(
            "SELECT b.item_id, b.qty,
                    (SELECT COALESCE(SUM(m.qty), 0) FROM stock_movements m WHERE m.item_id = b.item_id)
             FROM stock_balances b
             WHERE b.qty <> (SELECT COALESCE(SUM(m.qty), 0) FROM stock_movements m WHERE m.item_id = b.item_id)",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            violations.push(format!(
                "IC-1: item {} balance {} != movement sum {}",
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?
            ));
        }
    }

    {
        let mut stmt = conn.prepare(
            "SELECT m.item_id FROM stock_movements m
             WHERE m.item_id NOT IN (SELECT item_id FROM stock_balances)
             GROUP BY m.item_id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            violations.push(format!(
                "IC-1: item {} has movements but no stock_balances row",
                row.get::<_, i64>(0)?
            ));
        }
    }

    Ok(violations)
}

// IC-2: Σ cost_layers.qty_remaining == on-hand (when on-hand >= 0). Wired in M3,
// once posting services create cost layers in the same transaction; until then
// there are no layers to check.
fn ic2_violations(_conn: &Connection) -> SqlResult<Vec<String>> {
    Ok(Vec::new())
}

// IC-8: no gaps in number series for posted documents. Nothing is posted yet
// (posting services arrive in M3/M4), so there is nothing to check.
fn ic8_violations(_conn: &Connection) -> SqlResult<Vec<String>> {
    Ok(Vec::new())
}
