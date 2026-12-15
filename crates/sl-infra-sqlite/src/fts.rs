//! The `items_fts` search index (F04-FR-010, migration 0007).
//!
//! Rows are maintained by the code that writes items (not by triggers, because a
//! row needs joins over make, category, fitments and barcodes). Ranking and the
//! code-prefix and barcode branches arrive with the item search service.

use crate::error::Result;
use rusqlite::Connection;

/// The index row of every item matching `cond` (a condition on `i`).
fn row_select(cond: &str) -> String {
    format!(
        "INSERT INTO items_fts
             (rowid, code, part_no, description, make, category, vehicles, bin_location, barcodes)
         SELECT i.id, i.code, i.part_no, i.description, m.name, c.name,
                (SELECT group_concat(
                            CASE WHEN f.is_universal = 1 THEN 'Universal'
                                 ELSE b.name || ' ' || COALESCE(v.name, '') END, ' ')
                 FROM item_fitments f
                 LEFT JOIN vehicle_brands b ON b.id = f.vehicle_brand_id
                 LEFT JOIN vehicle_models v ON v.id = f.vehicle_model_id
                 WHERE f.item_id = i.id),
                i.bin_location,
                (SELECT group_concat(barcode, ' ') FROM item_barcodes WHERE item_id = i.id)
         FROM items i
         LEFT JOIN makes m ON m.id = i.make_id
         LEFT JOIN categories c ON c.id = i.category_id
         WHERE {cond}
         ORDER BY i.id"
    )
}

/// Rebuild the whole index from the tables. Returns the number of rows written.
/// Call inside the transaction that changed the items.
pub fn rebuild(conn: &Connection) -> Result<usize> {
    conn.execute("DELETE FROM items_fts", [])?;
    Ok(conn.execute(&row_select("1 = 1"), [])?)
}

/// Rewrite the index rows of the items matching `cond` (an SQL condition on
/// `i`, e.g. `i.category_id = ?1`), after a change to a name they show
/// (category, make, vehicle). Returns the number of rows written.
pub fn refresh_where(
    conn: &Connection,
    cond: &str,
    params: impl rusqlite::Params + Copy,
) -> Result<usize> {
    conn.execute(
        &format!("DELETE FROM items_fts WHERE rowid IN (SELECT i.id FROM items i WHERE {cond})"),
        params,
    )?;
    Ok(conn.execute(&row_select(cond), params)?)
}

/// Turn typed text into an FTS5 query: every word is a quoted prefix, all must
/// match. `None` when there is nothing to search for.
#[must_use]
pub fn match_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .map(|w| format!("\"{}\"*", w.replace('"', "\"\"")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Ids of active items matching every word of `text`, best match first.
pub fn search(conn: &Connection, text: &str, limit: u32) -> Result<Vec<i64>> {
    let Some(query) = match_query(text) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(
        "SELECT i.id FROM items_fts JOIN items i ON i.id = items_fts.rowid
         WHERE items_fts MATCH ?1 AND i.is_active = 1
         ORDER BY items_fts.rank, i.code LIMIT ?2",
    )?;
    let ids = stmt
        .query_map(rusqlite::params![query, limit], |r| r.get(0))?
        .collect::<std::result::Result<Vec<i64>, _>>()?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_query_quotes_every_word() {
        assert_eq!(
            match_query(" clutch  di135 ").as_deref(),
            Some("\"clutch\"* \"di135\"*")
        );
        assert_eq!(match_query("a\"b").as_deref(), Some("\"a\"\"b\"*"));
        assert_eq!(match_query(" - \" "), None);
    }
}
