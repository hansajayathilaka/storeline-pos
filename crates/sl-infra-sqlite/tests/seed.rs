//! Seed importer tests (backend plan §5), against the committed fixture.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use serde_json::{Value, json};
use sl_app::seed::{SeedProfile, SeedReport};
use sl_infra_sqlite::seed::{self, SeedError, SeedOptions};
use sl_infra_sqlite::{Db, audit, fts, integrity, maintenance, secret};

const FIXTURE: &str = include_str!("../../../fixtures/seed/storeline-seed.v1.json");

fn options() -> SeedOptions<'static> {
    SeedOptions {
        profile: SeedProfile::Base,
        allow_demo_users: false,
        dry_run: false,
        source_name: "storeline-seed.v1.json",
        app_version: "0.1.0",
        actor_user_id: 1,
        audit_action: "seed.applied",
        client: Some("sl-cli"),
        keep_company_details: false,
    }
}

fn db() -> Db {
    Db::open_in_memory().unwrap()
}

fn run(db: &Db, fixture: &str) -> SeedReport {
    seed::apply(db, fixture.as_bytes(), options()).unwrap()
}

/// The fixture with a change applied.
fn edited(change: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(FIXTURE).unwrap();
    change(&mut value);
    value.to_string()
}

fn item_mut<'a>(fixture: &'a mut Value, code: &str) -> &'a mut Value {
    fixture["items"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|i| i["code"] == code)
        .unwrap()
}

fn number(db: &Db, sql: &str) -> i64 {
    db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?))
        .unwrap()
}

fn exec(db: &Db, sql: &str) {
    db.write(|c| Ok(c.execute_batch(sql)?)).unwrap();
}

/// Sum of every master row version: unchanged means no row was touched.
fn versions(db: &Db) -> i64 {
    [
        "categories",
        "makes",
        "vehicle_brands",
        "vehicle_models",
        "countries",
        "banks",
        "suppliers",
        "customers",
        "mechanics",
        "items",
        "company_profile",
        "users",
    ]
    .iter()
    .map(|t| {
        number(
            db,
            &format!("SELECT COALESCE(SUM(row_version), 0) FROM {t}"),
        )
    })
    .sum()
}

#[test]
fn seed_counts_match_fixture() {
    let db = db();
    let report = run(&db, FIXTURE);

    for (entity, file) in [
        ("company", 1),
        ("categories", 17),
        ("makes", 16),
        ("vehicle_brands", 4),
        ("vehicle_models", 13),
        ("countries", 5),
        ("units", 7),
        ("banks", 8),
        ("suppliers", 15),
        ("customers", 25),
        ("commission_schemes", 3),
        ("mechanics", 8),
        ("items", 120),
        ("barcodes", 8),
        ("equivalents", 6),
    ] {
        let row = report.count(entity).unwrap();
        assert_eq!(row.file, file, "{entity}");
        assert_eq!(
            row.inserted + row.updated + row.unchanged + row.rejected,
            row.file,
            "{entity}"
        );
        assert_eq!(row.rejected, 0, "{entity}");
    }
    // Units and banks are already there from the migrations.
    assert_eq!(report.count("units").unwrap().unchanged, 7);
    assert_eq!(report.count("banks").unwrap().unchanged, 8);
    assert_eq!(report.count("demo_users"), None);

    // 120 fixture items plus the built-in Sundry item of migration 0006.
    assert_eq!(number(&db, "SELECT count(*) FROM items"), 121);
    assert_eq!(number(&db, "SELECT count(*) FROM items_fts"), 121);
    assert_eq!(number(&db, "SELECT count(*) FROM customers"), 25);
    assert_eq!(number(&db, "SELECT count(*) FROM suppliers"), 15);
    assert_eq!(number(&db, "SELECT count(*) FROM mechanics"), 8);
    assert_eq!(
        number(
            &db,
            "SELECT count(*) FROM mechanics WHERE scheme_id IS NULL"
        ),
        2
    );
    // No stock and no balances (D5).
    assert_eq!(number(&db, "SELECT count(*) FROM stock_movements"), 0);
    integrity::check_db(&db).unwrap();
    assert_eq!(db.read(maintenance::check).unwrap(), Vec::<String>::new());
}

#[test]
fn f22_fr_002_seed_rerun_is_idempotent() {
    let db = db();
    run(&db, FIXTURE);
    let before = versions(&db);
    let history = number(&db, "SELECT count(*) FROM item_price_history");

    let report = run(&db, FIXTURE);

    for row in &report.rows {
        assert_eq!(row.unchanged, row.file, "{}", row.entity);
    }
    assert_eq!(versions(&db), before);
    assert_eq!(
        number(&db, "SELECT count(*) FROM item_price_history"),
        history
    );
    assert_eq!(number(&db, "SELECT count(*) FROM items"), 121);
    assert_eq!(number(&db, "SELECT count(*) FROM item_fitments"), 124);
    assert_eq!(number(&db, "SELECT count(*) FROM commission_schemes"), 3);
    // Every run is recorded.
    assert_eq!(number(&db, "SELECT count(*) FROM import_runs"), 2);
}

#[test]
fn seed_bumps_row_version_only_for_real_changes() {
    let db = db();
    run(&db, FIXTURE);

    let changed = edited(|f| {
        item_mut(f, "MBRK PU150 02")["selling_price"] = json!(150_000);
        // Only a child list changes here.
        item_mut(f, "MBRK CT100 01")["fitments"] = json!([{ "universal": true }]);
        f["customers"][0]["city"] = json!("Kandy");
    });
    let report = run(&db, &changed);

    let items = report.count("items").unwrap();
    assert_eq!((items.updated, items.unchanged), (2, 118));
    assert_eq!(report.count("customers").unwrap().updated, 1);
    assert_eq!(
        number(&db, "SELECT count(*) FROM items WHERE row_version = 2"),
        2
    );
    assert_eq!(
        number(
            &db,
            "SELECT count(*) FROM item_price_history
             WHERE field = 'SELLING_PRICE' AND source = 'IMPORT'
               AND old_value = 145000 AND new_value = 150000"
        ),
        1
    );
    assert_eq!(
        db.read(|c| fts::search(c, "universal \"MBRK CT100 01\"", 5))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn seed_writes_import_price_history() {
    let db = db();
    run(&db, FIXTURE);
    let priced = number(
        &db,
        "SELECT count(*) FROM items WHERE selling_price > 0 AND is_sundry = 0",
    );
    assert_eq!(
        number(
            &db,
            "SELECT count(*) FROM item_price_history
             WHERE field = 'SELLING_PRICE' AND source = 'IMPORT' AND old_value IS NULL"
        ),
        priced
    );
    assert_eq!(
        number(
            &db,
            "SELECT count(*) FROM item_price_history WHERE source <> 'IMPORT'"
        ),
        0
    );
}

#[test]
fn seed_records_import_run_and_one_audit_row() {
    let db = db();
    run(&db, FIXTURE);
    let (mode, status, hashes): (String, String, String) = db
        .read(|c| {
            Ok(c.query_row(
                "SELECT mode, status, source_hashes_json FROM import_runs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        })
        .unwrap();
    assert_eq!((mode.as_str(), status.as_str()), ("SEED", "OK"));
    let hashes: Value = serde_json::from_str(&hashes).unwrap();
    assert_eq!(hashes["storeline-seed.v1.json"].as_str().unwrap().len(), 64);
    assert_eq!(
        number(
            &db,
            "SELECT count(*) FROM audit_log
             WHERE action = 'seed.applied' AND user_id = 1 AND entity_type = 'import_run'"
        ),
        1
    );
    assert_eq!(db.read(audit::verify_chain).unwrap(), None);
}

#[test]
fn dry_run_writes_nothing() {
    let db = db();
    let report = seed::apply(
        &db,
        FIXTURE.as_bytes(),
        SeedOptions {
            dry_run: true,
            ..options()
        },
    )
    .unwrap();
    assert!(report.dry_run);
    assert_eq!(report.count("items").unwrap().inserted, 120);
    for (table, rows) in [
        ("items", 1),
        ("customers", 0),
        ("categories", 0),
        ("company_profile", 0),
        ("item_price_history", 0),
        ("import_runs", 0),
        ("audit_log", 0),
        ("items_fts", 1),
    ] {
        assert_eq!(
            number(&db, &format!("SELECT count(*) FROM {table}")),
            rows,
            "{table}"
        );
    }
}

#[test]
fn seed_invalid_file_writes_nothing() {
    let db = db();
    let bad = edited(|f| item_mut(f, "MBRK PU150 02")["unit"] = json!("BOX"));
    let error = seed::apply(&db, bad.as_bytes(), options()).unwrap_err();
    assert!(matches!(error, SeedError::Invalid(ref e) if e[0].contains("BOX")));
    assert_eq!(number(&db, "SELECT count(*) FROM categories"), 0);
}

#[test]
fn seed_refuses_db_with_posted_documents() {
    let db = db();
    exec(
        &db,
        "INSERT INTO suppliers (id, code, name, created_at, created_by)
             VALUES (900, 'S900', 'Test', '2026-12-14T10:00:00.000Z', 1);
         INSERT INTO grns (id, business_date, supplier_id, supplier_name, supplier_invoice_no,
                           payment_type, status, created_at, created_by)
             VALUES (1, '2026-12-14', 900, 'Test', 'X1', 'CREDIT', 'DRAFT',
                     '2026-12-14T10:00:00.000Z', 1);",
    );
    // A draft is not a posted document.
    run(&db, FIXTURE);
    exec(
        &db,
        "UPDATE grns SET status = 'POSTED', number = 'GRN-000001',
             posted_at = '2026-12-14T10:00:00.000Z', posted_by = 1 WHERE id = 1",
    );
    let error = seed::apply(&db, FIXTURE.as_bytes(), options()).unwrap_err();
    assert!(matches!(error, SeedError::HasPostedDocuments), "{error}");
    assert_eq!(number(&db, "SELECT count(*) FROM import_runs"), 1);
}

#[test]
fn seed_barcode_of_another_item_is_rejected() {
    let db = db();
    run(&db, FIXTURE);
    // Move a barcode from one item to another in the file.
    let moved = edited(|f| {
        let barcode = item_mut(f, "MOIL 4T2050 01")["barcodes"].take();
        item_mut(f, "MOIL 4T2050 01")["barcodes"] = json!([]);
        item_mut(f, "MOIL 4T2050 03")["barcodes"] = barcode;
    });
    let report = run(&db, &moved);
    assert_eq!(report.count("barcodes").unwrap().rejected, 1);
    assert!(report.issues[0].contains("MOIL 4T2050 03"));
    assert_eq!(number(&db, "SELECT count(*) FROM import_issues"), 1);
}

/// F04-AC-001 names an item of a model the seed does not carry (Discover 135),
/// so that one item is added to the fixture.
#[test]
fn f04_ac_001_fts_clutch_di135_finds_item() {
    let db = db();
    let with_item = edited(|f| {
        let mut item = item_mut(f, "MCLU DI125 01").clone();
        item["code"] = json!("MCCO DI135 04");
        item["description"] = json!("Clutch cover outer - Discover 135");
        item["fitments"] = json!([{ "brand": "Bajaj" }]);
        item["barcodes"] = json!([]);
        item["equivalents"] = json!([]);
        f["items"].as_array_mut().unwrap().push(item);
    });
    run(&db, &with_item);

    let codes = |text: &str| -> Vec<String> {
        db.read(|c| {
            fts::search(c, text, 50)?
                .into_iter()
                .map(|id| {
                    Ok(c.query_row("SELECT code FROM items WHERE id = ?1", [id], |r| r.get(0))?)
                })
                .collect()
        })
        .unwrap()
    };
    assert_eq!(codes("clutch di135"), ["MCCO DI135 04"]);
    assert_eq!(codes("clutch di125"), ["MCLU DI125 01"]);
    // Inactive items are hidden.
    assert!(codes("clutch boxr").iter().all(|c| c != "MCLU BOXR 01"));
}

#[test]
fn seed_demo_users_are_gated() {
    let db = db();
    let demo = SeedOptions {
        profile: SeedProfile::Demo,
        ..options()
    };
    let error = seed::apply(&db, FIXTURE.as_bytes(), demo).unwrap_err();
    assert!(matches!(error, SeedError::DemoUsersNotAllowed));
    assert_eq!(number(&db, "SELECT count(*) FROM categories"), 0);

    // The base profile creates no user.
    run(&db, FIXTURE);
    assert_eq!(number(&db, "SELECT count(*) FROM users"), 1);

    let allowed = SeedOptions {
        allow_demo_users: true,
        ..demo
    };
    let report = seed::apply(&db, FIXTURE.as_bytes(), allowed).unwrap();
    assert_eq!(report.count("demo_users").unwrap().inserted, 5);
    let hash: String = db
        .read(|c| {
            Ok(c.query_row(
                "SELECT u.pin_hash FROM users u
                 JOIN user_roles ur ON ur.user_id = u.id
                 JOIN roles r ON r.id = ur.role_id
                 WHERE u.code = 'CASH' AND r.code = 'CASHIER'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert!(secret::verify_secret("3333", &hash));

    // A second run neither duplicates users nor resets their PINs.
    let again = seed::apply(&db, FIXTURE.as_bytes(), allowed).unwrap();
    assert_eq!(again.count("demo_users").unwrap().unchanged, 5);
    assert_eq!(
        number(&db, "SELECT count(*) FROM users WHERE row_version = 1"),
        6
    );
}
