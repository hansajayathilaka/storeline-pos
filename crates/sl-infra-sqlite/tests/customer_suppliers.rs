//! Migration 0045 on a version 44 database whose import added customers as suppliers.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use rusqlite_migration::Migrations;
use sl_infra_sqlite::migrations::MIGRATIONS;

#[test]
fn f22_fr_003_migration_0045_deactivates_only_unused_customer_copies() {
    let mut conn = Connection::open_in_memory().unwrap();
    Migrations::from_slice(&MIGRATIONS[..44])
        .to_latest(&mut conn)
        .unwrap();
    // Only the parties matter here, not the item fields and users they name.
    conn.execute_batch(
        "PRAGMA foreign_keys = OFF;
         INSERT INTO customers (code, name, group_id, created_at, created_by)
         SELECT v.column1, v.column2, (SELECT min(id) FROM customer_groups), '2026-12-27T00:00:00.000Z', 1
         FROM (VALUES ('C001', 'TEST CUSTOMER ONE'),
                      ('C002', 'TEST CUSTOMER WITH A LONG NAME X'),
                      ('C003', 'TEST CUSTOMER THREE'), ('C004', 'TEST CUSTOMER FOUR'),
                      ('C005', 'TEST CUSTOMER FIVE'), ('C006', 'TEST CUSTOMER SIX')) v;
         INSERT INTO suppliers (code, name, phone, created_at, created_by) VALUES
             ('C001', 'Test Customer One', NULL, '2026-12-27T00:00:00.000Z', 1),
             ('C002', 'TEST CUSTOMER WITH A LONG NAME', NULL, '2026-12-27T00:00:00.000Z', 1),
             ('C003', 'ANOTHER COMPANY', NULL, '2026-12-27T00:00:00.000Z', 1),
             ('C004', 'TEST CUSTOMER FOUR', '0110000000', '2026-12-27T00:00:00.000Z', 1),
             ('C005', 'TEST CUSTOMER FIVE', NULL, '2026-12-27T00:00:00.000Z', 2),
             ('C006', 'TEST CUSTOMER SIX', NULL, '2026-12-27T00:00:00.000Z', 1),
             ('S001', 'TEST SUPPLIER', NULL, '2026-12-27T00:00:00.000Z', 1);
         INSERT INTO ap_entries (supplier_id, business_date, due_date, doc_type, doc_id, doc_no,
                                 amount, created_at, created_by)
         SELECT id, '2026-12-27', '2027-01-26', 'GRN', 1, 'GRN-000001', 100, '2026-12-27T00:00:00.000Z', 1
         FROM suppliers WHERE code = 'C006';",
    )
    .unwrap();

    Migrations::from_slice(MIGRATIONS)
        .to_latest(&mut conn)
        .unwrap();

    let active: Vec<String> = conn
        .prepare("SELECT code FROM suppliers WHERE is_active = 1 ORDER BY code")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    // Kept: another name, a phone number, added by a user, has a payable, a real supplier.
    assert_eq!(active, ["C003", "C004", "C005", "C006", "S001"]);
}
