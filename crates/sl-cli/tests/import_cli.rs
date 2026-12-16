//! `sl-cli import` end to end on a synthetic, anonymised source (F22).
//!
//! Every name, code and amount is invented. The source is created in a temporary
//! folder with the same table and column names as the decoded legacy extract.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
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
";

/// Build a small synthetic source in `dir` and return the database path.
fn synthetic_source(dir: &Path) -> PathBuf {
    let path = dir.join("buddhika.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stock (flag, item_code, description, category, selling_price, nett_price,
            discount_pct, margin_pct, supplier_code, reorder_level)
         VALUES ('1', 'MBRK 001', 'Test brake shoe', 'BRAKE PADS', 250.0, 180.0, 5.0, 20.0, '', 3.0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO customer (flag, code, name, address, contact, num1, num2, num3, num4, num5)
         VALUES ('1', 'A0001', 'TEST CUSTOMER', '', '', 0, 0, 0, 0, 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO customer_outstanding (flag, customer_code, date, ref_no, amount1, amount2)
         VALUES ('1', 'A0001', '21-05-26', 'INV-1', 1000.50, 1000.50)",
        [],
    )
    .unwrap();
    conn.execute("INSERT INTO category (name) VALUES ('BRAKE PADS')", [])
        .unwrap();
    path
}

fn sl_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sl-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn path_str(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn f22_fr_002_dry_run_writes_no_target_and_leaves_the_source_unchanged() {
    let dir = TempDir::new().unwrap();
    let source = synthetic_source(dir.path());
    let before = std::fs::read(&source).unwrap();
    let target = dir.path().join("out").join("store.db");
    let report = dir.path().join("dry.md");

    let out = sl_cli(&[
        "import",
        "--source",
        path_str(&source),
        "--target",
        path_str(&target),
        "--dry-run",
        "--report",
        path_str(&report),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(!target.exists(), "a dry run must not create the target");
    assert!(report.is_file(), "the dry-run report is written");
    assert!(text(&out).contains("dry run: nothing was written"));
    assert_eq!(
        std::fs::read(&source).unwrap(),
        before,
        "source bytes unchanged"
    );
}

#[test]
fn f22_fr_002_real_import_writes_target_and_report_and_a_rerun_is_refused() {
    let dir = TempDir::new().unwrap();
    let source = synthetic_source(dir.path());
    let before = std::fs::read(&source).unwrap();
    let target = dir.path().join("store.db");
    let report = dir.path().join("import.md");

    let out = sl_cli(&[
        "import",
        "--source",
        path_str(&source),
        "--target",
        path_str(&target),
        "--report",
        path_str(&report),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(target.is_file(), "a real run creates the target");
    let body = std::fs::read_to_string(&report).unwrap();
    assert!(
        body.contains("Source unchanged"),
        "report states the source was unchanged"
    );
    assert_eq!(
        std::fs::read(&source).unwrap(),
        before,
        "source bytes unchanged"
    );

    // The same target now holds data, so a second real run must refuse before writing.
    let again = sl_cli(&[
        "import",
        "--source",
        path_str(&source),
        "--target",
        path_str(&target),
        "--report",
        path_str(&dir.path().join("again.md")),
    ]);
    assert!(
        !again.status.success(),
        "a rerun into a non-empty target is refused"
    );
    assert!(
        !dir.path().join("again.md").exists(),
        "nothing is reported for a refused run"
    );
}

#[test]
fn f22_fr_005_clean_default_writes_the_missing_pieces_csv_and_skips_balances() {
    let dir = TempDir::new().unwrap();
    let source = synthetic_source(dir.path());
    let target = dir.path().join("clean.db");
    let report = dir.path().join("clean.md");

    let out = sl_cli(&[
        "import",
        "--source",
        path_str(&source),
        "--target",
        path_str(&target),
        "--report",
        path_str(&report),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    let csv = dir.path().join("clean.csv");
    let body = std::fs::read_to_string(&csv).expect("the CSV is written next to the report");
    assert!(body.starts_with("kind,outcome,missing,"));
    assert!(
        body.contains("Customer open item,Not imported (clean go-live)"),
        "the skipped open item is listed"
    );
    let md = std::fs::read_to_string(&report).unwrap();
    assert!(md.contains("NOT imported (clean go-live)"));
    assert!(md.contains("Opening receivables stored: Rs 0.00"));
    assert!(text(&out).contains("balances: NOT imported"));
}

#[test]
fn f22_fr_002_include_opening_imports_the_open_items() {
    let dir = TempDir::new().unwrap();
    let source = synthetic_source(dir.path());
    let target = dir.path().join("opening.db");
    let report = dir.path().join("opening.md");

    let out = sl_cli(&[
        "import",
        "--source",
        path_str(&source),
        "--target",
        path_str(&target),
        "--include-opening",
        "--report",
        path_str(&report),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    let md = std::fs::read_to_string(&report).unwrap();
    assert!(md.contains("IMPORTED (--include-opening)"));
    assert!(
        md.contains("Opening receivables stored: Rs 1000.50"),
        "{md}"
    );
    assert!(md.contains("Source unchanged (SHA-256 before and after): yes"));
}

#[test]
fn f22_fr_005_a_dry_run_with_a_report_also_writes_the_csv() {
    let dir = TempDir::new().unwrap();
    let source = synthetic_source(dir.path());
    let report = dir.path().join("plan.md");
    let out = sl_cli(&[
        "import",
        "--source",
        path_str(&source),
        "--dry-run",
        "--report",
        path_str(&report),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(dir.path().join("plan.csv").is_file());
    assert!(text(&out).contains("missing pieces written to"));
}

#[test]
fn f22_fr_002_a_real_run_without_a_target_is_refused() {
    let dir = TempDir::new().unwrap();
    let source = synthetic_source(dir.path());
    let out = sl_cli(&["import", "--source", path_str(&source)]);
    assert!(!out.status.success());
    assert!(text(&out).contains("--target is required"));
}

#[test]
fn f22_fr_001_a_missing_source_is_refused() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("nope.db");
    let out = sl_cli(&["import", "--source", path_str(&missing), "--dry-run"]);
    assert!(!out.status.success());
}
