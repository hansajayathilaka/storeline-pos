//! Tests for the integrity check helper (IC-1).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use sl_testkit::{assert_integrity, in_memory_db};

const MOVEMENT: &str = "INSERT INTO stock_movements
    (item_id, business_date, type, qty, unit_cost, total_cost, source_type, user_id, created_at)
    VALUES (1, '2026-12-14', 'GRN', 5, 100, 500, 'GRN', 1, '2026-12-14T10:00:00Z')";

#[test]
fn ic1_empty_db_is_clean() {
    let db = in_memory_db().unwrap();
    assert_integrity(&db).unwrap();
}

#[test]
fn ic1_balance_matches_movements() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        conn.execute(MOVEMENT, []).unwrap();
        conn.execute(
            "INSERT INTO stock_balances (item_id, qty, value) VALUES (1, 5, 500)",
            [],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
    assert_integrity(&db).unwrap();
}

#[test]
fn ic1_detects_missing_balance_row() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        conn.execute(MOVEMENT, []).unwrap();
        Ok(())
    })
    .unwrap();
    let err = assert_integrity(&db).unwrap_err();
    assert!(err.to_string().contains("IC-1"));
}

#[test]
fn ic1_detects_balance_mismatch() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        conn.execute(MOVEMENT, []).unwrap();
        conn.execute(
            "INSERT INTO stock_balances (item_id, qty, value) VALUES (1, 3, 300)",
            [],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
    let err = assert_integrity(&db).unwrap_err();
    assert!(err.to_string().contains("IC-1"));
}
