//! Schema and migration tests (backend plan §3.4).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_infra_sqlite::Db;
use sl_infra_sqlite::migrations;

fn db() -> Db {
    Db::open_in_memory().expect("in-memory database must migrate cleanly")
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn migrations_are_append_only() {
    migrations::verify_checksums().expect("CHECKSUMS must match the migration files");
}

#[test]
fn migrations_apply_on_empty_db() {
    let db = db();
    db.read(|conn| {
        assert_eq!(migrations::current_version(conn).unwrap(), 12);
        Ok(())
    })
    .unwrap();
}

#[test]
fn schema_has_expected_tables() {
    let db = db();
    db.read(|conn| {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap();
        let tables: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();

        let expected = [
            "users",
            "roles",
            "role_permissions",
            "user_roles",
            "sessions",
            "owner_recovery",
            "approvals",
            "idempotency_keys",
            "company_profile",
            "settings",
            "number_series",
            "printer_profiles",
            "document_printer_map",
            "document_templates",
            "print_log",
            "audit_log",
            "backup_runs",
            "import_runs",
            "import_issues",
            "categories",
            "makes",
            "vehicle_brands",
            "vehicle_models",
            "countries",
            "units",
            "banks",
            "customer_groups",
            "customers",
            "suppliers",
            "commission_schemes",
            "mechanics",
            "items",
            "item_barcodes",
            "item_fitments",
            "item_equivalents",
            "item_price_history",
            "items_fts",
            "stock_movements",
            "stock_balances",
            "cost_layers",
            "cost_layer_consumptions",
            "sales_invoices",
            "sales_invoice_lines",
            "sales_tenders",
            "sales_drafts",
            "grns",
            "grn_lines",
            "grn_extra_costs",
            "grn_drafts",
            "label_templates",
            "label_jobs",
            "label_job_lines",
            "label_sheet_state",
        ];

        for name in expected {
            assert!(tables.contains(&name.to_string()), "missing table `{name}`");
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn seeded_counts_match() {
    let db = db();
    db.read(|conn| {
        assert_eq!(count(conn, "SELECT count(*) FROM users"), 1); // SYSTEM
        assert_eq!(count(conn, "SELECT count(*) FROM roles"), 5);
        assert_eq!(count(conn, "SELECT count(*) FROM units"), 7);
        assert_eq!(count(conn, "SELECT count(*) FROM number_series"), 21);
        assert_eq!(count(conn, "SELECT count(*) FROM banks"), 20);
        assert_eq!(count(conn, "SELECT count(*) FROM customer_groups"), 4);
        assert_eq!(count(conn, "SELECT count(*) FROM label_templates"), 3);
        assert_eq!(count(conn, "SELECT count(*) FROM role_permissions"), 105);

        // The reserved SYSTEM user has no secrets and is marked as a system user.
        let system: (i64, bool, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT id, is_system, password_hash, pin_hash FROM users WHERE code = 'SYSTEM'",
                [],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? == 1, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(system.0, 1);
        assert!(system.1);
        assert_eq!(system.2, None);
        assert_eq!(system.3, None);
        Ok(())
    })
    .unwrap();
}

#[test]
fn foreign_key_check_clean() {
    let db = db();
    db.read(|conn| {
        let problems: i64 = count(conn, "SELECT count(*) FROM pragma_foreign_key_check");
        assert_eq!(
            problems, 0,
            "foreign_key_check must be clean after migration"
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn f21_ac_002_update_audit_log_aborts() {
    let db = db();
    db.write(|conn| {
        conn.execute(
            "INSERT INTO audit_log (at, user_id, action) VALUES ('2026-12-14T10:00:00Z', 1, 'test')",
            [],
        )
        .unwrap();
        assert!(conn
            .execute(
                "UPDATE audit_log SET action = 'tampered' WHERE action = 'test'",
                [],
            )
            .is_err());
        assert!(conn
            .execute("DELETE FROM audit_log WHERE action = 'test'", [])
            .is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn f05_fr_005_update_stock_movement_aborts() {
    let db = db();
    db.write(|conn| {
        conn.execute(
            "INSERT INTO stock_movements
                 (item_id, business_date, type, qty, unit_cost, total_cost, source_type, user_id, created_at)
             VALUES (1, '2026-12-14', 'GRN', 5, 100, 500, 'GRN', 1, '2026-12-14T10:00:00Z')",
            [],
        )
        .unwrap();
        assert!(conn
            .execute("UPDATE stock_movements SET qty = 6 WHERE qty = 5", [])
            .is_err());
        assert!(conn
            .execute("DELETE FROM stock_movements WHERE qty = 5", [])
            .is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn f04_price_history_append_only() {
    let db = db();
    db.write(|conn| {
        conn.execute(
            "INSERT INTO item_price_history (item_id, changed_at, changed_by, field, source)
             VALUES (1, '2026-12-14T10:00:00Z', 1, 'SELLING_PRICE', 'MANUAL')",
            [],
        )
        .unwrap();
        assert!(
            conn.execute(
                "UPDATE item_price_history SET source = 'BULK' WHERE source = 'MANUAL'",
                [],
            )
            .is_err()
        );
        assert!(
            conn.execute("DELETE FROM item_price_history WHERE source = 'MANUAL'", [],)
                .is_err()
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn sales_posted_invoice_immutable() {
    let db = db();
    db.write(|conn| {
        conn.execute(
            "INSERT INTO sales_invoices
                 (number, business_date, status, salesperson_user_id, net_total, created_at, created_by)
             VALUES ('INV-000001', '2026-12-14', 'POSTED', 1, 5000, '2026-12-14T10:00:00Z', 1)",
            [],
        )
        .unwrap();
        let id = conn.last_insert_rowid();

        // A posted invoice may not change its amount...
        assert!(conn
            .execute("UPDATE sales_invoices SET net_total = 9999 WHERE id = ?1", [id])
            .is_err());

        // ...but it may be reprinted.
        assert!(conn
            .execute(
                "UPDATE sales_invoices SET printed_count = 1 WHERE id = ?1",
                [id],
            )
            .is_ok());

        // ...and voided (status POSTED -> VOID plus void fields).
        assert!(conn
            .execute(
                "UPDATE sales_invoices SET status = 'VOID', void_reason = 'mistake', voided_by = 1, voided_at = '2026-12-14T10:05:00Z' WHERE id = ?1",
                [id],
            )
            .is_ok());

        // A voided invoice cannot change again.
        assert!(conn
            .execute(
                "UPDATE sales_invoices SET printed_count = 2 WHERE id = ?1",
                [id],
            )
            .is_err());

        Ok(())
    })
    .unwrap();
}
