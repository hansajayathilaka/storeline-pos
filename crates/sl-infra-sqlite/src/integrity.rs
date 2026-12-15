//! Integrity checks IC-1…IC-8 (data-model-overview §4, F20-FR-008).
//!
//! Used in production by `sl-cli check` and the scheduled integrity job, and by
//! every posting test through `sl-testkit::assert_integrity`.
//!
//! Implemented now: IC-1 (stock balance = Σ movements), IC-2 (Σ open FIFO layers
//! = on-hand when on-hand ≥ 0) and IC-8 (no gaps in the number series of posted
//! documents). IC-3…IC-7 are added with their tables (M3–M5).

use crate::db::Db;
use crate::error::Result;
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::fmt;

/// Integrity check failure: one or more violations, or the check itself failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityError(pub String);

impl fmt::Display for IntegrityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "integrity check failed: {}", self.0)
    }
}

impl std::error::Error for IntegrityError {}

/// Run every implemented check and return `Err` listing all violations.
pub fn check_db(db: &Db) -> std::result::Result<(), IntegrityError> {
    let violations = db
        .read(violations)
        .map_err(|e| IntegrityError(e.to_string()))?;
    if violations.is_empty() {
        Ok(())
    } else {
        Err(IntegrityError(violations.join("; ")))
    }
}

/// Every violation found by the implemented checks (empty when all hold).
pub fn violations(conn: &Connection) -> Result<Vec<String>> {
    let mut v = ic1_violations(conn)?;
    v.extend(ic2_violations(conn)?);
    v.extend(ic5_violations(conn)?);
    v.extend(ic8_violations(conn)?);
    Ok(v)
}

/// IC-5: every journal entry balances (Σ debit = Σ credit, F16-BR-001) and has
/// at least two lines. The posting code checks this before it writes; this
/// check catches anything that slipped past it.
pub fn ic5_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.number, COALESCE(SUM(l.debit), 0), COALESCE(SUM(l.credit), 0), COUNT(l.id)
         FROM journal_entries e LEFT JOIN journal_lines l ON l.entry_id = e.id
         GROUP BY e.id, e.number
         HAVING COUNT(l.id) < 2 OR SUM(l.debit) <> SUM(l.credit)
            OR SUM(l.debit) IS NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    let mut violations = Vec::new();
    for row in rows {
        let (id, number, debit, credit, lines) = row?;
        violations.push(format!(
            "IC-5: entry {number} (id {id}) debit {debit} != credit {credit} over {lines} line(s)"
        ));
    }
    Ok(violations)
}

/// IC-1: `stock_balances.qty` = Σ `stock_movements.qty` per item, and every item
/// with movements has a balance row.
pub fn ic1_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut violations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT i.item_id, b.qty, COALESCE(m.total, 0)
         FROM (SELECT item_id FROM stock_balances
               UNION SELECT item_id FROM stock_movements) i
         LEFT JOIN stock_balances b ON b.item_id = i.item_id
         LEFT JOIN (SELECT item_id, SUM(qty) AS total FROM stock_movements GROUP BY item_id) m
                ON m.item_id = i.item_id
         WHERE b.item_id IS NULL OR b.qty <> COALESCE(m.total, 0)
         ORDER BY i.item_id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let item: i64 = row.get(0)?;
        let balance: Option<i64> = row.get(1)?;
        let total: i64 = row.get(2)?;
        violations.push(match balance {
            None => format!("IC-1: item {item} has movements but no stock_balances row"),
            Some(b) => format!("IC-1: item {item} balance {b} != movement sum {total}"),
        });
    }
    Ok(violations)
}

/// IC-2: Σ `cost_layers.qty_remaining` = on-hand for every item whose on-hand
/// (`stock_balances.qty`, 0 when there is no row) is ≥ 0.
pub fn ic2_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut violations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT i.item_id, COALESCE(b.qty, 0), COALESCE(l.remaining, 0)
         FROM (SELECT item_id FROM stock_balances
               UNION SELECT item_id FROM cost_layers) i
         LEFT JOIN stock_balances b ON b.item_id = i.item_id
         LEFT JOIN (SELECT item_id, SUM(qty_remaining) AS remaining
                    FROM cost_layers GROUP BY item_id) l
                ON l.item_id = i.item_id
         WHERE COALESCE(b.qty, 0) >= 0
           AND COALESCE(b.qty, 0) <> COALESCE(l.remaining, 0)
         ORDER BY i.item_id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        violations.push(format!(
            "IC-2: item {} on-hand {} != open layer qty {}",
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?
        ));
    }
    Ok(violations)
}

/// Number series → the document table and the statuses that hold a number.
/// Extend this list as each posting document type lands.
const NUMBERED_DOCUMENTS: &[(&str, &str, &str)] = &[
    ("INV", "sales_invoices", "status IN ('POSTED', 'VOID')"),
    ("GRN", "grns", "status IN ('POSTED', 'REVERSED')"),
];

/// IC-8: the numbers of posted documents in each series are contiguous and end
/// at `next_number − 1`. For a yearly series (`<prefix><YYYY>-<n>`) each year is
/// contiguous and the current year (`last_reset_year`) ends at `next_number − 1`.
pub fn ic8_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut violations = Vec::new();
    for (code, table, posted) in NUMBERED_DOCUMENTS {
        let series: Option<(String, i64, String, Option<i64>)> = conn
            .query_row(
                "SELECT prefix, next_number, reset_policy, last_reset_year
                 FROM number_series WHERE code = ?1",
                [code],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })?;
        let Some((prefix, next_number, reset_policy, last_reset_year)) = series else {
            violations.push(format!("IC-8: number series {code} is missing"));
            continue;
        };
        let yearly = reset_policy == "YEARLY";

        // Numbers grouped by period (year for a yearly series, 0 otherwise).
        let mut periods: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        let sql = format!("SELECT id, number FROM {table} WHERE {posted} ORDER BY id");
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let number: Option<String> = row.get(1)?;
            match number
                .as_deref()
                .and_then(|n| parse_number(n, &prefix, yearly))
            {
                Some((period, n)) => periods.entry(period).or_default().push(n),
                None => violations.push(format!(
                    "IC-8: {table} id {id} number {number:?} does not match series {code}"
                )),
            }
        }

        for (period, numbers) in &mut periods {
            numbers.sort_unstable();
            for pair in numbers.windows(2) {
                if pair[1] != pair[0] + 1 {
                    violations.push(format!(
                        "IC-8: series {code}{} jumps from {} to {}",
                        period_label(*period, yearly),
                        pair[0],
                        pair[1]
                    ));
                }
            }
        }

        let current_period = if yearly { last_reset_year } else { Some(0) };
        if let Some(current) = current_period
            && let Some(last) = periods.get(&current).and_then(|n| n.last())
            && *last != next_number - 1
        {
            violations.push(format!(
                "IC-8: series {code}{} last posted number {last} but next_number is {next_number}",
                period_label(current, yearly)
            ));
        }
    }
    Ok(violations)
}

fn parse_number(number: &str, prefix: &str, yearly: bool) -> Option<(i64, i64)> {
    let rest = number.strip_prefix(prefix)?;
    if yearly {
        let (year, n) = rest.split_once('-')?;
        if year.len() != 4 {
            return None;
        }
        Some((parse_digits(year)?, parse_digits(n)?))
    } else {
        Some((0, parse_digits(rest)?))
    }
}

fn parse_digits(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn period_label(period: i64, yearly: bool) -> String {
    if yearly {
        format!(" year {period}")
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_number_never_and_yearly() {
        assert_eq!(parse_number("INV-000042", "INV-", false), Some((0, 42)));
        assert_eq!(
            parse_number("INV-2026-000042", "INV-", true),
            Some((2026, 42))
        );
        assert_eq!(parse_number("GRN-000001", "INV-", false), None);
        assert_eq!(parse_number("INV-00A001", "INV-", false), None);
        assert_eq!(parse_number("INV-000001", "INV-", true), None);
    }
}
