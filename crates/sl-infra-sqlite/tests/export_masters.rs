//! Legacy master-data package (`sl-cli export-masters`) on a synthetic source: the
//! package holds the masters only, passes the seed validation, reconciles with the seed
//! writer on a fresh database, and the adjustment rules hold. Every name, code and amount
//! is invented; no legacy data is read.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_app::seed::SeedProfile;
use sl_domain::date::DateYmd;
use sl_infra_sqlite::Db;
use sl_infra_sqlite::import::export::{self, ExportOptions};
use sl_infra_sqlite::import::plan::{FitmentPlan, Options};
use sl_infra_sqlite::import::{self, Source};
use sl_infra_sqlite::seed::{self, SeedOptions};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const SCHEMA: &str = "
CREATE TABLE stock (id INTEGER PRIMARY KEY, flag TEXT, item_code TEXT, part_no TEXT, make TEXT,
    category TEXT, country TEXT, vehicle_brand TEXT, vehicle_model TEXT, equal_to TEXT,
    description TEXT, rack TEXT, selling_price REAL, nett_price REAL, discount_pct REAL,
    margin_pct REAL, supplier_code TEXT, supplier_name TEXT, reorder_level REAL);
CREATE TABLE customer (id INTEGER PRIMARY KEY, flag TEXT, code TEXT, name TEXT, address TEXT,
    contact TEXT, num1 REAL, num2 REAL, num3 REAL, num4 REAL, num5 REAL);
CREATE TABLE supplier (id INTEGER PRIMARY KEY, flag TEXT, code TEXT, name TEXT, address TEXT,
    contact TEXT);
CREATE TABLE customer_outstanding (id INTEGER PRIMARY KEY, flag TEXT, customer_code TEXT,
    date TEXT, date_iso TEXT, ref_no TEXT, user TEXT, amount1 REAL, amount2 REAL,
    description TEXT);
CREATE TABLE supplier_outstanding (id INTEGER PRIMARY KEY, flag TEXT, supplier_code TEXT,
    date TEXT, date_iso TEXT, ref_no TEXT, amount REAL, dr_cr TEXT);
CREATE TABLE postdated_cheque (id INTEGER PRIMARY KEY, flag TEXT, date TEXT, date_iso TEXT,
    customer_code TEXT, receipt_no TEXT, cheque_ref TEXT, mode TEXT, bank TEXT, due_date TEXT,
    due_date_iso TEXT, amount REAL, status TEXT);
CREATE TABLE sales_rep (id INTEGER PRIMARY KEY, flag TEXT, code TEXT, name TEXT);
CREATE TABLE category (id INTEGER PRIMARY KEY, name TEXT);
CREATE TABLE vehicle_model (id INTEGER PRIMARY KEY, brand TEXT, model TEXT);
CREATE TABLE supplier_list (id INTEGER PRIMARY KEY, code TEXT, name TEXT);
";

/// Three-line fixed-width address (30 characters each) and a contact person (25).
fn address(a1: &str, contact_person: &str) -> String {
    format!("{a1:<30}{:<30}{:<30}{contact_person:<25}", "", "")
}

/// Phone (15), fax (15), e-mail (15), group (8), discount (8).
fn contact(phone: &str, email: &str) -> String {
    format!("{phone:<15}{:<15}{email:<15}{:<8}{:<8}", "", "", "")
}

/// A synthetic decoded extract with a few rows of every master.
fn synthetic_source(dir: &Path) -> PathBuf {
    let path = dir.join("buddhika.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let stock = [
        // code, part, make, category, brand, model, selling, nett, disc, margin, supplier, reorder, equal_to, description
        (
            "MBRK 001",
            "P-1",
            "ACME",
            "BRAKE PADS",
            "BAJAJ",
            "CT100",
            250.0,
            0.0,
            5.0,
            20.0,
            "S001",
            3.0,
            "",
            "Brake shoe",
        ),
        (
            "MBRK 002",
            "P-2",
            "",
            "BRAKE PADS",
            "",
            "",
            260.0,
            0.0,
            0.0,
            0.0,
            "",
            0.0,
            "MBRK 001",
            "Brake shoe copy",
        ),
        (
            "CLU 001",
            "C-1",
            "ACME",
            "CLUTCH",
            "NONE",
            "",
            90.0,
            0.0,
            0.0,
            0.0,
            "S001",
            0.0,
            "",
            "Clutch plate",
        ),
        (
            "ENG 001",
            "E-1",
            "",
            "",
            "HONDA",
            "CB 125",
            0.0,
            50.0,
            0.0,
            0.0,
            "",
            2.0,
            "",
            "Engine part",
        ),
    ];
    for (
        code,
        part,
        make,
        category,
        brand,
        model,
        selling,
        nett,
        disc,
        margin,
        supplier,
        reorder,
        equal,
        desc,
    ) in stock
    {
        conn.execute(
            "INSERT INTO stock (flag, item_code, part_no, make, category, country, vehicle_brand,
                vehicle_model, equal_to, description, rack, selling_price, nett_price,
                discount_pct, margin_pct, supplier_code, supplier_name, reorder_level)
             VALUES ('1', ?1, ?2, ?3, ?4, '', ?5, ?6, ?7, ?8, 'A1', ?9, ?10, ?11, ?12, ?13, '', ?14)",
            rusqlite::params![code, part, make, category, brand, model, equal, desc, selling, nett, disc, margin, supplier, reorder],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO customer (flag, code, name, address, contact, num1, num2, num4, num5)
         VALUES ('1', 'C001', 'Test Customer', ?1, ?2, 50000, 30, 0, 0)",
        rusqlite::params![
            address("1 Test Road", "Mr Tester"),
            contact("0370000001", "t@example.test")
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO supplier (flag, code, name, address, contact) VALUES ('1', 'S001', 'Test Supplier', ?1, ?2)",
        rusqlite::params![address("9 Supplier Road", ""), contact("0110000002", "")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sales_rep (flag, code, name) VALUES ('1', 'M001', 'Test Mechanic')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO category (name) VALUES ('BRAKE PADS'), ('CLUTCH')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO vehicle_model (brand, model) VALUES ('BAJAJ', 'CT100')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO supplier_list (code, name) VALUES ('S001', 'Test Supplier')",
        [],
    )
    .unwrap();
    path
}

fn plan_of(source: &Path) -> import::Plan {
    let extract = Source::open(source).unwrap().extract().unwrap();
    import::build(
        &extract,
        DateYmd::from_ymd(2026, 12, 18).unwrap(),
        "Test Motors",
        Options {
            include_opening: false,
        },
    )
}

fn options() -> ExportOptions<'static> {
    ExportOptions {
        company_name: "Test Motors",
        generated_from: "synthetic test",
    }
}

fn count(export: &export::Export, entity: &str) -> usize {
    export.summary.count(entity)
}

#[test]
fn the_package_holds_the_masters_and_passes_the_seed_validation() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));
    let export = export::to_package(&plan, &options()).unwrap();

    assert_eq!(count(&export, "items"), 4);
    assert_eq!(count(&export, "customers"), 1);
    assert_eq!(count(&export, "suppliers"), 1);
    assert_eq!(count(&export, "mechanics"), 1);
    // Two categories, plus UNCATEGORISED for the item with no legacy category.
    assert_eq!(count(&export, "categories"), 3);
    // BAJAJ CT100 from the model list, HONDA CB 125 from a fitment of an item.
    assert_eq!(count(&export, "vehicle_models"), 2);
    assert_eq!(count(&export, "equivalents"), 1, "MBRK 002 lists MBRK 001");
    assert!(
        export.file.demo_users.is_empty(),
        "no demo users in a package"
    );

    let json = export::to_json(&export.file).unwrap();
    let parsed = sl_app::seed::parse(json.as_bytes()).expect("the package parses");
    assert_eq!(parsed.company.name, "Test Motors");
    assert_eq!(parsed.items.len(), 4);
    assert!(json.contains("\"generated_from\":\"synthetic test\""));
}

#[test]
fn the_package_loads_into_a_fresh_database_with_no_rejected_rows() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));
    let export = export::to_package(&plan, &options()).unwrap();
    let json = export::to_json(&export.file).unwrap();

    let db = Db::open_in_memory().unwrap();
    let report = seed::apply(
        &db,
        json.as_bytes(),
        SeedOptions {
            profile: SeedProfile::Base,
            allow_demo_users: false,
            dry_run: false,
            source_name: "masters.json",
            app_version: "test",
            actor_user_id: 1,
            audit_action: "masters.imported",
            client: Some("test"),
            keep_company_details: false,
        },
    )
    .unwrap();
    for row in &report.rows {
        assert_eq!(row.rejected, 0, "{} rejected rows", row.entity);
    }
    assert_eq!(report.count("items").unwrap().inserted, 4);
    assert_eq!(report.count("customers").unwrap().inserted, 1);
    assert_eq!(report.count("suppliers").unwrap().inserted, 1);
    assert_eq!(report.count("mechanics").unwrap().inserted, 1);

    // A second load changes nothing.
    let again = seed::apply(
        &db,
        json.as_bytes(),
        SeedOptions {
            profile: SeedProfile::Base,
            allow_demo_users: false,
            dry_run: false,
            source_name: "masters.json",
            app_version: "test",
            actor_user_id: 1,
            audit_action: "masters.imported",
            client: Some("test"),
            keep_company_details: false,
        },
    )
    .unwrap();
    assert_eq!(again.count("items").unwrap().unchanged, 4);
    assert_eq!(again.count("items").unwrap().updated, 0);
}

#[test]
fn values_the_format_cannot_hold_are_adjusted_and_listed() {
    let dir = TempDir::new().unwrap();
    let mut plan = plan_of(&synthetic_source(dir.path()));
    let first = plan
        .items
        .iter_mut()
        .find(|i| i.code == "MBRK 001")
        .unwrap();
    first.description = "x".repeat(120);
    first.reorder_level = 2_500; // 2.5 pieces: not a whole unit
    first.selling_price = -5;
    first.fitments.push(FitmentPlan {
        brand: Some("UNKNOWN BRAND".into()),
        model: None,
        universal: false,
    });
    let export = export::to_package(&plan, &options()).unwrap();
    let item = export
        .file
        .items
        .iter()
        .find(|i| i.code == "MBRK 001")
        .unwrap();
    assert_eq!(item.description.chars().count(), 80);
    assert_eq!(
        item.reorder_level, 3_000,
        "rounded to the nearest whole unit"
    );
    assert_eq!(item.selling_price, 0, "negative price set to zero");
    assert_eq!(
        item.fitments.len(),
        1,
        "the unknown brand fitment is dropped"
    );

    let changes: Vec<&str> = export
        .summary
        .adjustments
        .iter()
        .filter(|a| a.code == "MBRK 001")
        .map(|a| a.change.as_str())
        .collect();
    assert!(
        changes.iter().any(|c| c.contains("cut to 80")),
        "{changes:?}"
    );
    assert!(changes.iter().any(|c| c.contains("rounded")), "{changes:?}");
    assert!(
        changes.iter().any(|c| c.contains("below zero")),
        "{changes:?}"
    );
    assert!(
        export.summary.dropped.is_empty(),
        "nothing is left out here"
    );
}

#[test]
fn a_blank_description_takes_the_part_number_and_is_listed() {
    let dir = TempDir::new().unwrap();
    let mut plan = plan_of(&synthetic_source(dir.path()));
    let item = plan.items.iter_mut().find(|i| i.code == "CLU 001").unwrap();
    item.description = "   ".into();
    let export = export::to_package(&plan, &options()).unwrap();
    let row = export
        .file
        .items
        .iter()
        .find(|i| i.code == "CLU 001")
        .unwrap();
    assert_eq!(row.description, "C-1");
    assert!(
        export
            .summary
            .adjustments
            .iter()
            .any(|a| a.code == "CLU 001" && a.change.contains("blank description"))
    );
}

#[test]
fn the_company_name_comes_from_the_caller() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));
    let export = export::to_package(
        &plan,
        &ExportOptions {
            company_name: "Buddhika Motors",
            generated_from: "x",
        },
    )
    .unwrap();
    assert_eq!(export.file.company.name, "Buddhika Motors");
    assert_eq!(export.file.units.len(), 7, "the usual units are included");
}

/// The source database is opened read-only and is not changed by the export.
#[test]
fn the_source_file_is_not_changed_by_the_export() {
    let dir = TempDir::new().unwrap();
    let path = synthetic_source(dir.path());
    let before = sl_infra_sqlite::import::hash_sources(&path).unwrap();
    let _ = export::to_package(&plan_of(&path), &options()).unwrap();
    assert_eq!(
        sl_infra_sqlite::import::hash_sources(&path).unwrap(),
        before
    );
}
