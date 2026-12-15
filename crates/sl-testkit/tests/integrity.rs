//! Tests for the integrity checks (IC-1, IC-2, IC-8).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_testkit::integrity::{ic1_violations, ic2_violations};
use sl_testkit::{assert_integrity, in_memory_db};

const TS: &str = "2026-12-14T10:00:00.000Z";

/// A stock item (id 2); the seeded SUNDRY item (id 1) is non-stock and may not
/// have movements (F05-BR-002).
fn stock_item(conn: &Connection) {
    conn.execute(
        &format!(
            "INSERT INTO items (id, code, description, unit, created_at, created_by)
             VALUES (2, 'MBRK CT100 01', 'Brake shoe CT100', 'PCS', '{TS}', 1)"
        ),
        [],
    )
    .unwrap();
}

/// A 5-unit receipt (qty in thousandths) for item 2; returns the movement id.
fn movement(conn: &Connection) -> i64 {
    conn.execute(
        &format!(
            "INSERT INTO stock_movements
                 (item_id, business_date, type, qty, unit_cost, total_cost, source_type, user_id, created_at)
             VALUES (2, '2026-12-14', 'GRN', 5000, 100, 500, 'GRN', 1, '{TS}')"
        ),
        [],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn balance(conn: &Connection, qty: i64) {
    conn.execute(
        "INSERT INTO stock_balances (item_id, qty, value) VALUES (2, ?1, 500)",
        [qty],
    )
    .unwrap();
}

fn layer(conn: &Connection, movement_id: i64, remaining: i64) {
    conn.execute(
        "INSERT INTO cost_layers (item_id, business_date, source_movement_id, unit_cost, qty_in, qty_remaining)
         VALUES (2, '2026-12-14', ?1, 100, 5000, ?2)",
        [movement_id, remaining],
    )
    .unwrap();
}

fn expect_violation(db: &sl_infra_sqlite::Db, ic: &str) {
    let err = assert_integrity(db).unwrap_err().to_string();
    assert!(err.contains(ic), "expected {ic} violation, got: {err}");
}

#[test]
fn ic1_empty_db_is_clean() {
    let db = in_memory_db().unwrap();
    assert_integrity(&db).unwrap();
}

#[test]
fn ic1_ic2_balance_matches_movements_and_layers() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        stock_item(conn);
        let mv = movement(conn);
        balance(conn, 5000);
        layer(conn, mv, 5000);
        Ok(())
    })
    .unwrap();
    // This fixture posts no journal and no exact value, so only the IC-1 and
    // IC-2 rules it names are checked here; the posting tests run all of them.
    db.read(|conn| {
        assert!(ic1_violations(conn).unwrap().is_empty());
        assert!(ic2_violations(conn).unwrap().is_empty());
        Ok(())
    })
    .unwrap();
}

#[test]
fn ic1_detects_missing_balance_row() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        stock_item(conn);
        let mv = movement(conn);
        layer(conn, mv, 5000);
        Ok(())
    })
    .unwrap();
    expect_violation(&db, "IC-1");
}

#[test]
fn ic1_detects_balance_mismatch() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        stock_item(conn);
        let mv = movement(conn);
        balance(conn, 3000);
        layer(conn, mv, 3000);
        Ok(())
    })
    .unwrap();
    expect_violation(&db, "IC-1");
}

#[test]
fn ic2_detects_layers_out_of_step_with_on_hand() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        stock_item(conn);
        let mv = movement(conn);
        balance(conn, 5000);
        layer(conn, mv, 4000);
        Ok(())
    })
    .unwrap();
    expect_violation(&db, "IC-2");
}

#[test]
fn ic2_detects_missing_layers() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        stock_item(conn);
        movement(conn);
        balance(conn, 5000);
        Ok(())
    })
    .unwrap();
    expect_violation(&db, "IC-2");
}

#[test]
fn ic2_skips_negative_on_hand() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        stock_item(conn);
        conn.execute(
            &format!(
                "INSERT INTO stock_movements
                     (item_id, business_date, type, qty, unit_cost, total_cost, source_type, user_id, created_at)
                 VALUES (2, '2026-12-14', 'SALE', -2000, 100, -200, 'SALE', 1, '{TS}')"
            ),
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stock_balances (item_id, qty, value) VALUES (2, -2000, -200)",
            [],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
    // IC-2 only: negative on-hand has no layers to match (the value rules are
    // checked by the posting tests).
    db.read(|conn| {
        assert!(ic2_violations(conn).unwrap().is_empty());
        Ok(())
    })
    .unwrap();
}

fn post_invoice(conn: &Connection, id: i64, number: &str) {
    conn.execute(
        &format!(
            "INSERT INTO sales_invoices (id, business_date, status, salesperson_user_id, created_at, created_by)
             VALUES ({id}, '2026-12-14', 'DRAFT', 1, '{TS}', 1)"
        ),
        [],
    )
    .unwrap();
    conn.execute(
        &format!(
            "UPDATE sales_invoices SET status = 'POSTED', number = '{number}', posted_at = '{TS}', posted_by = 1
             WHERE id = {id}"
        ),
        [],
    )
    .unwrap();
}

fn set_next(conn: &Connection, code: &str, next: i64) {
    conn.execute(
        "UPDATE number_series SET next_number = ?1 WHERE code = ?2",
        rusqlite::params![next, code],
    )
    .unwrap();
}

#[test]
fn ic8_contiguous_series_is_clean() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        post_invoice(conn, 1, "INV-000001");
        post_invoice(conn, 2, "INV-000002");
        post_invoice(conn, 3, "INV-000003");
        set_next(conn, "INV", 4);
        // A draft holds no number and does not count.
        conn.execute(
            &format!(
                "INSERT INTO sales_invoices (id, business_date, status, salesperson_user_id, created_at, created_by)
                 VALUES (4, '2026-12-14', 'DRAFT', 1, '{TS}', 1)"
            ),
            [],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
    assert_integrity(&db).unwrap();
}

#[test]
fn ic8_series_started_above_one_is_clean() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        post_invoice(conn, 1, "INV-005000");
        post_invoice(conn, 2, "INV-005001");
        set_next(conn, "INV", 5002);
        Ok(())
    })
    .unwrap();
    assert_integrity(&db).unwrap();
}

#[test]
fn ic8_detects_gap_in_series() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        post_invoice(conn, 1, "INV-000001");
        post_invoice(conn, 2, "INV-000003");
        set_next(conn, "INV", 4);
        Ok(())
    })
    .unwrap();
    expect_violation(&db, "IC-8: series INV jumps from 1 to 3");
}

#[test]
fn ic8_detects_next_number_out_of_step() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        post_invoice(conn, 1, "INV-000001");
        post_invoice(conn, 2, "INV-000002");
        // next_number never advanced: the next posting would reuse a number.
        set_next(conn, "INV", 2);
        Ok(())
    })
    .unwrap();
    expect_violation(&db, "IC-8");
}

#[test]
fn ic8_detects_number_outside_series_format() {
    let db = in_memory_db().unwrap();
    db.write(|conn| {
        post_invoice(conn, 1, "X-1");
        Ok(())
    })
    .unwrap();
    expect_violation(&db, "IC-8");
}
