//! F22 data import tests on a synthetic, anonymised source (no real shop data).
//!
//! The source is created inside a temporary folder with the same table and column
//! names as the decoded extract. Every name, code and amount here is invented.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_domain::date::DateYmd;
use sl_infra_sqlite::import::{self, RunInfo, Severity, Source, plan::Plan};
use sl_infra_sqlite::{Db, maintenance};
use std::collections::BTreeMap;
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
";

/// A customer address in the fixed-width layout: three 30-character lines and a
/// 25-character contact person.
fn address(a1: &str, contact_person: &str) -> String {
    format!("{a1:<30}{:<30}{:<30}{contact_person:<25}", "", "")
}

/// Customer contact: phone (15), fax (15), e-mail (15), group (8), discount (8).
fn contact(phone: &str, email: &str) -> String {
    format!("{phone:<15}{:<15}{email:<15}{:<8}{:<8}", "", "", "")
}

/// Build the synthetic source in `dir` and return the database path.
fn synthetic_source(dir: &Path) -> PathBuf {
    let path = dir.join("buddhika.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(SCHEMA).unwrap();

    let stock = [
        // (code, description, make, category, brand, model, selling, nett, disc, margin, supplier, reorder, equal_to, rack)
        (
            "MBRK CT100 01",
            "Brake shoe CT100",
            "TESTMAKE",
            "BRAKE PADS",
            "BAJAJ THRE/WHEE",
            "RE 4S",
            250.0,
            180.0,
            5.0,
            20.0,
            "SUP001",
            3.0,
            "",
            "a1",
        ),
        (
            "MBRK CT100 01 ",
            "Brake shoe copy",
            "TESTMAKE",
            "BRAKE PADS",
            "",
            "",
            260.0,
            190.0,
            0.0,
            0.0,
            "",
            0.0,
            "",
            "",
        ),
        (
            "9 9/9 9",
            "Slash code\u{2500}\u{2502} item",
            "",
            "brake-pads",
            "",
            "",
            2.675,
            0.0,
            0.0,
            0.0,
            "XX",
            -1.0,
            "",
            "",
        ),
        (
            "ENG 001",
            "Engine part",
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
            "MBRK CT100 01",
            "",
        ),
        (
            "BEAD 1", "Bead", "", "BEADING", "NEWBRAND", "NEWMODEL", 10.0, 12.0, 0.0, 0.0, "S 9",
            0.0, "", "",
        ),
        (
            "LONGDESC", "", "", "ENGINE", "", "", 5.0, 3.0, 0.0, 0.0, "", 0.0, "", "",
        ),
        (
            "AB#12", "Clean me", "", "ENGINE", "", "", 7.0, 4.0, 0.0, 0.0, "", 0.0, "", "",
        ),
    ];
    for (
        code,
        desc,
        make,
        cat,
        brand,
        model,
        sell,
        nett,
        disc,
        margin,
        sup,
        reorder,
        equal,
        rack,
    ) in stock
    {
        let desc = if code == "LONGDESC" {
            "X".repeat(85)
        } else {
            desc.to_string()
        };
        conn.execute(
            "INSERT INTO stock (flag, item_code, part_no, make, category, vehicle_brand, vehicle_model,
                equal_to, description, rack, selling_price, nett_price, discount_pct, margin_pct,
                supplier_code, supplier_name, reorder_level)
             VALUES ('1', ?1, '', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, '', ?14)",
            rusqlite::params![code, make, cat, brand, model, equal, desc, rack, sell, nett, disc, margin, sup, reorder],
        )
        .unwrap();
    }

    for (code, name, a1, contact_person, phone, email) in [
        (
            "a0001",
            "TEST CUSTOMER ONE",
            "12 TEST ROAD",
            "TEST PERSON",
            "0771112233",
            "t@ex.lk",
        ),
        (
            "A0002",
            "TEST CUSTOMER TWO",
            "4 SAMPLE LANE",
            "",
            "0112223344",
            "",
        ),
        ("A0001", "DUPLICATE OF ONE", "", "", "", ""),
        ("ZZ9", "TEST NO OPEN", "", "", "", ""),
        ("A0003", "", "", "", "", ""),
    ] {
        let num1 = if code == "A0002" { 50_000.0 } else { 0.0 };
        let num2 = if code == "a0001" { 30.0 } else { 0.0 };
        let (num4, num5) = if code == "a0001" {
            (500.0, 100.0)
        } else {
            (0.0, 0.0)
        };
        conn.execute(
            "INSERT INTO customer (flag, code, name, address, contact, num1, num2, num3, num4, num5)
             VALUES ('1', ?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8)",
            rusqlite::params![
                code,
                name,
                address(a1, contact_person),
                contact(phone, email),
                num1,
                num2,
                num4,
                num5
            ],
        )
        .unwrap();
    }

    for (code, name, a1, phone) in [
        ("SUP001", "TEST SUPPLIER", "7 SUPPLY STREET", "0112345678"),
        ("S 9", "SPACE SUPPLIER", "", "0771234567"),
        ("sup001", "DUPLICATE SUPPLIER", "", ""),
    ] {
        let contact = format!("{phone:<15}{:<2}{:<2}{:<1}", "", "", "");
        conn.execute(
            "INSERT INTO supplier (flag, code, name, address, contact)
             VALUES ('1', ?1, ?2, ?3, ?4)",
            rusqlite::params![
                code,
                name,
                format!("{a1:<30}{:<30}{:<30}{:<25}", "", "", ""),
                contact
            ],
        )
        .unwrap();
    }

    // Open customer items: (flag, customer, date, ref, balance, invoice)
    for (flag, cust, date, reference, balance, invoice) in [
        ("1", "A0001", "21-05-26", "INV-1", 1000.50, 1000.50),
        ("1", "A0002", "00-12-12", "R-2", -200.25, -200.25),
        ("1", "NOPE", "10-11-25", "INV-3", 400.0, 400.0),
        ("1", "A0002", "03-03-26", "INV-4", 0.0, 75.0),
        ("8", "A0001", "04-04-26", "INV-5", 0.0, 60.0),
        ("1", "a0001", "01-06-26", "", 99.999, 99.999),
    ] {
        conn.execute(
            "INSERT INTO customer_outstanding (flag, customer_code, date, ref_no, amount1, amount2)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![flag, cust, date, reference, balance, invoice],
        )
        .unwrap();
    }

    for (flag, code, amount) in [
        ("1", "SUP001", -5000.0),
        ("1", "SUP001", -1000.5),
        ("1", "XX9", -300.0),
        ("8", "SUP001", 0.0),
    ] {
        conn.execute(
            "INSERT INTO supplier_outstanding (flag, supplier_code, date, ref_no, amount, dr_cr)
             VALUES (?1, ?2, '01-01-26', 'P-1', ?3, 'C')",
            rusqlite::params![flag, code, amount],
        )
        .unwrap();
    }

    // Post-dated cheques: (customer, mode, bank, due, amount, status)
    for (cust, mode, bank, due, amount, status) in [
        ("A0001", "123456", "COMERCIAL 1255", "21-05-27", 2500.5, "P"),
        ("A0001", "654321", "", "21-06-27", 100.0, "P"),
        ("A0002", "cash", "HNB", "21-07-27", 300.0, "P"),
        ("NOPE", "7", "HNB", "21-08-27", 50.0, "P"),
        ("A0002", "8", "HNB", "01-01-01", 75.0, "P"),
    ] {
        conn.execute(
            "INSERT INTO postdated_cheque (flag, customer_code, receipt_no, cheque_ref, mode, bank,
                due_date, amount, status)
             VALUES ('1', ?1, 'R-9', 'remarks', ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![cust, mode, bank, due, amount, status],
        )
        .unwrap();
    }

    for (code, name) in [("A-1", "TEST MECHANIC"), ("B2", "TEST SALES"), ("M-7", "")] {
        conn.execute(
            "INSERT INTO sales_rep (flag, code, name) VALUES ('1', ?1, ?2)",
            rusqlite::params![code, name],
        )
        .unwrap();
    }

    for name in ["BRAKE PADS", "brake-pads", "ENGINE"] {
        conn.execute("INSERT INTO category (name) VALUES (?1)", [name])
            .unwrap();
    }
    for (brand, model) in [
        ("BAJAJ THRE/WHEE", "RE 4S"),
        ("HONDA", "CB 125"),
        ("ALL MODEL", "ANY"),
    ] {
        conn.execute(
            "INSERT INTO vehicle_model (brand, model) VALUES (?1, ?2)",
            [brand, model],
        )
        .unwrap();
    }
    path
}

fn plan_of(path: &Path) -> Plan {
    let source = Source::open(path).unwrap();
    let extract = source.extract().unwrap();
    import::build(
        &extract,
        DateYmd::from_ymd(2026, 12, 16).unwrap(),
        "Buddhika Motors",
    )
}

fn run_info(path: &Path) -> RunInfo<'static> {
    RunInfo {
        mode: "TRIAL",
        started_at: "2026-12-16T10:00:00.000Z".into(),
        finished_at: "2026-12-16T10:00:01.000Z".into(),
        source_names: "buddhika.db".into(),
        hashes: import::hash_sources(path).unwrap(),
        app_version: "test",
    }
}

fn has_issue(plan: &Plan, severity: Severity, needle: &str) -> bool {
    plan.issues
        .iter()
        .any(|i| i.severity == severity && i.problem.contains(needle))
}

#[test]
fn f22_fr_003_stock_codes_are_cleaned_and_duplicates_skipped() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));

    let codes: Vec<&str> = plan.items.iter().map(|i| i.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "MBRK CT100 01",
            "9 9-9 9",
            "ENG 001",
            "BEAD 1",
            "LONGDESC",
            "AB12"
        ],
        "the trailing-space copy of an item code is a duplicate and is skipped"
    );
    assert!(has_issue(&plan, Severity::Error, "duplicate item code"));
    assert!(has_issue(
        &plan,
        Severity::Info,
        "code changed to the stored form"
    ));
    assert!(
        plan.issues
            .iter()
            .any(|i| i.file == "STOCK.DAT" && i.problem.contains("non-printable"))
    );
    let long = plan.items.iter().find(|i| i.code == "LONGDESC").unwrap();
    assert_eq!(
        long.description.chars().count(),
        80,
        "descriptions are cut to 80 characters"
    );
    assert!(has_issue(&plan, Severity::Warning, "longer than 80"));
}

#[test]
fn f22_fr_003_money_rounds_to_cents_and_percentages_to_basis_points() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));

    let slash = plan.items.iter().find(|i| i.code == "9 9-9 9").unwrap();
    assert_eq!(
        slash.selling_price, 268,
        "2.675 rounds half up to 268 cents"
    );
    assert_eq!(slash.last_cost, 0);
    assert_eq!(slash.reorder_level, 0, "a negative reorder level becomes 0");

    let shoe = plan
        .items
        .iter()
        .find(|i| i.code == "MBRK CT100 01")
        .unwrap();
    assert_eq!(shoe.selling_price, 25_000);
    assert_eq!(shoe.last_cost, 18_000);
    assert_eq!(shoe.discount_bp, 500);
    assert_eq!(shoe.margin_bp, 2000);
    assert_eq!(
        shoe.reorder_level, 3000,
        "quantities are stored in thousandths"
    );

    assert!(has_issue(&plan, Severity::Warning, "selling price is zero"));
    assert!(has_issue(
        &plan,
        Severity::Warning,
        "cost (nett price) is zero"
    ));
    assert!(has_issue(&plan, Severity::Warning, "below the cost"));
}

#[test]
fn f22_fr_003_reference_lists_merge_and_fill_from_items() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));

    let names: Vec<&str> = plan.categories.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"BRAKE PADS"));
    assert!(
        !names.contains(&"brake-pads"),
        "same name ignoring case and punctuation is merged"
    );
    assert!(
        names.contains(&"BEADING"),
        "a category found only on items is created"
    );
    assert!(
        names.contains(&"UNCATEGORISED"),
        "a blank item category goes to UNCATEGORISED"
    );
    assert!(has_issue(&plan, Severity::Info, "duplicate category"));
    assert!(has_issue(
        &plan,
        Severity::Warning,
        "category is not in the category list"
    ));

    let brands: Vec<&str> = plan.brands.iter().map(|b| b.name.as_str()).collect();
    assert!(
        brands.contains(&"NEWBRAND"),
        "a brand found only on items is created"
    );
    assert!(
        !brands.iter().any(|b| b.starts_with("ALL MODEL")),
        "generic brands are not created"
    );

    let bajaj = plan
        .models
        .iter()
        .find(|m| m.name == "RE 4S")
        .expect("model from the vehicle list");
    assert_eq!(bajaj.vehicle_type, "T", "a three-wheeler brand is typed T");
    let honda = plan.models.iter().find(|m| m.name == "CB 125").unwrap();
    assert_eq!(honda.vehicle_type, "M");

    let universal = plan.items.iter().find(|i| i.code == "9 9-9 9").unwrap();
    assert!(
        universal.fitments[0].universal,
        "an item with no brand is universal"
    );
    let fitted = plan
        .items
        .iter()
        .find(|i| i.code == "MBRK CT100 01")
        .unwrap();
    assert_eq!(fitted.fitments[0].brand.as_deref(), Some("BAJAJ THRE/WHEE"));
    assert_eq!(fitted.fitments[0].model.as_deref(), Some("RE 4S"));

    assert_eq!(
        plan.equivalents.len(),
        1,
        "a code whose equal-to item is imported is linked"
    );
    assert_eq!(
        plan.equivalents[0],
        ("ENG 001".into(), "MBRK CT100 01".into())
    );
}

#[test]
fn f22_fr_003_parties_and_mechanics_map_fixed_width_fields() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));

    let customers: Vec<&str> = plan.customers.iter().map(|c| c.code.as_str()).collect();
    assert_eq!(customers, ["A0001", "A0002", "ZZ9", "A0003"]);
    assert!(has_issue(&plan, Severity::Error, "duplicate customer code"));

    let one = plan.customers.iter().find(|c| c.code == "A0001").unwrap();
    assert_eq!(one.address1, "12 TEST ROAD");
    assert_eq!(one.contact_person, "TEST PERSON");
    assert_eq!(one.mobile, "0771112233", "a 07 number is a mobile");
    assert_eq!(one.phone, "");
    assert_eq!(one.email, "t@ex.lk");
    assert_eq!(one.period_days, Some(30));

    let two = plan.customers.iter().find(|c| c.code == "A0002").unwrap();
    assert_eq!(two.phone, "0112223344", "a non-07 number is a landline");
    assert_eq!(two.credit_limit, 5_000_000);
    assert_eq!(two.period_days, None);

    let blank = plan.customers.iter().find(|c| c.code == "A0003").unwrap();
    assert_eq!(blank.name, "A0003", "a blank name falls back to the code");

    let suppliers: Vec<&str> = plan.suppliers.iter().map(|s| s.code.as_str()).collect();
    assert_eq!(suppliers, ["SUP001", "S-9"]);
    assert!(has_issue(&plan, Severity::Info, "code changed"));
    let s9 = plan.suppliers.iter().find(|s| s.code == "S-9").unwrap();
    assert_eq!(s9.short_name, "S-9");
    let sup = plan.suppliers.iter().find(|s| s.code == "SUP001").unwrap();
    assert_eq!(sup.short_name, "SUP001");
    assert_eq!(sup.address1, "7 SUPPLY STREET");
    assert_eq!(sup.mobile, "");
    assert_eq!(sup.phone, "0112345678");
    assert!(has_issue(&plan, Severity::Error, "duplicate supplier code"));

    let mechanics: Vec<&str> = plan.mechanics.iter().map(|m| m.code.as_str()).collect();
    assert_eq!(
        mechanics,
        ["A-1", "M-7"],
        "sales reps with a dash are mechanics"
    );
    assert_eq!(
        plan.reference_reps,
        ["B2"],
        "other sales reps are reference only"
    );
}

#[test]
fn f22_ac_002_opening_items_reconcile_per_customer() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));

    // Open items: 100050 + (-20025) + 40000 (unknown customer) + 10000 (99.999 rounded).
    assert_eq!(plan.legacy_open_total, 130_025);
    assert_eq!(plan.open_skipped_total, 40_000);
    let imported: i64 = plan.opening.iter().map(|o| o.amount).sum();
    assert_eq!(imported, plan.legacy_open_total - plan.open_skipped_total);

    let per_customer: BTreeMap<&str, i64> = plan
        .customer_recon
        .iter()
        .map(|r| (r.code.as_str(), r.imported_open - r.legacy_open))
        .collect();
    assert_eq!(
        per_customer["A0001"], 0,
        "A0001 imported equals the legacy open balance"
    );
    assert_eq!(per_customer["A0002"], 0);
    assert_eq!(
        per_customer["NOPE"], -40_000,
        "the unknown customer's item is listed as a difference"
    );

    let credit = plan.opening.iter().find(|o| o.amount < 0).unwrap();
    assert_eq!(credit.doc_type, "OPENING_CREDIT");
    assert!(credit.due_date.is_none());
    assert_eq!(
        credit.business_date, "2026-12-16",
        "an invalid date falls back to the import date"
    );

    let owed = plan.opening.iter().find(|o| o.rec == 1).unwrap();
    assert_eq!(owed.doc_type, "OPENING");
    assert_eq!(
        owed.due_date.as_deref(),
        Some("2026-06-20"),
        "21-05-26 plus the 30-day period"
    );
    let blank_ref = plan.opening.iter().find(|o| o.rec == 6).unwrap();
    assert_eq!(blank_ref.doc_no, "OPEN-6");
    assert_eq!(
        blank_ref.due_date.as_deref(),
        Some("2026-07-01"),
        "01-06-26 plus the customer period"
    );

    assert!(has_issue(
        &plan,
        Severity::Error,
        "customer not in the customer master"
    ));
    assert!(has_issue(&plan, Severity::Info, "zero balance"));
}

#[test]
fn f22_fr_004_post_dated_cheques_are_imported_or_listed_as_issues() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));

    assert_eq!(
        plan.cheques.len(),
        2,
        "two of five pending cheques are complete enough to import"
    );
    let first = &plan.cheques[0];
    assert_eq!(first.bank, "COMERCIAL");
    assert_eq!(
        first.branch, "1255",
        "the first word is the bank, the rest the branch"
    );
    assert_eq!(first.cheque_no, "123456");
    assert_eq!(first.cheque_date, "2027-05-21");
    assert_eq!(first.amount, 250_050);
    assert_eq!(
        plan.pdc_legacy_total,
        250_050 + 10_000 + 30_000 + 5_000 + 7_500
    );
    assert_eq!(plan.pdc_imported_total, 250_050 + 7_500);

    assert!(has_issue(&plan, Severity::Error, "bank is blank"));
    assert!(has_issue(
        &plan,
        Severity::Error,
        "cheque number is not recorded"
    ));
    assert!(has_issue(
        &plan,
        Severity::Error,
        "customer not in the customer master"
    ));
    assert!(has_issue(&plan, Severity::Warning, "placeholder"));
    assert!(has_issue(&plan, Severity::Info, "no branch"));
}

#[test]
fn f22_fr_005_supplier_balances_are_listed_not_imported() {
    let dir = TempDir::new().unwrap();
    let plan = plan_of(&synthetic_source(dir.path()));

    let sup = plan
        .supplier_balances
        .iter()
        .find(|s| s.code == "SUP001")
        .unwrap();
    assert_eq!(
        sup.owed, 600_050,
        "purchases owed to the supplier, in cents"
    );
    assert_eq!(sup.open_items, 2);
    assert_eq!(sup.name.as_deref(), Some("TEST SUPPLIER"));
    let unknown = plan
        .supplier_balances
        .iter()
        .find(|s| s.code == "XX9")
        .unwrap();
    assert!(unknown.name.is_none());
    assert!(has_issue(
        &plan,
        Severity::Warning,
        "not in the supplier master"
    ));
}

#[test]
fn f22_fr_002_fresh_import_writes_everything_and_a_rerun_is_refused() {
    let dir = TempDir::new().unwrap();
    let path = synthetic_source(dir.path());
    let plan = plan_of(&path);
    let db = Db::open_in_memory().unwrap();

    let written = import::apply(&db, &plan, &run_info(&path)).unwrap();
    assert_eq!(written.stored["items"], 6);
    assert_eq!(written.stored["customers"], 4);
    assert_eq!(written.stored["suppliers"], 2);
    assert_eq!(written.stored["mechanics"], 2);
    assert_eq!(written.stored["cheques"], 2);
    assert_eq!(
        written.opening_total, 90_025,
        "stored open receivables equal the plan"
    );
    assert_eq!(written.cheques_total, 257_550);

    let company: String = db
        .read(|c| {
            Ok(
                c.query_row("SELECT name FROM company_profile WHERE id = 1", [], |r| {
                    r.get(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(company, "Buddhika Motors");

    let (runs, issues): (i64, i64) = db
        .read(|c| {
            Ok((
                c.query_row(
                    "SELECT count(*) FROM import_runs WHERE mode = 'TRIAL'",
                    [],
                    |r| r.get(0),
                )?,
                c.query_row(
                    "SELECT count(*) FROM import_issues WHERE run_id = ?1",
                    [written.run_id],
                    |r| r.get(0),
                )?,
            ))
        })
        .unwrap();
    assert_eq!(runs, 1);
    assert_eq!(
        issues as usize,
        plan.issues.len(),
        "every issue is recorded"
    );

    let problems = db.read(maintenance::check).unwrap();
    assert!(
        problems.iter().all(|p| p.contains("IC-3")),
        "only the receivables control check differs until the opening journal is posted: {problems:?}"
    );

    let again = import::apply(&db, &plan, &run_info(&path));
    assert!(
        again.is_err(),
        "a second import into the same database is refused"
    );
}

#[test]
fn f22_fr_002_a_database_with_master_data_is_refused_before_any_write() {
    let dir = TempDir::new().unwrap();
    let path = synthetic_source(dir.path());
    let plan = plan_of(&path);
    let db = Db::open_in_memory().unwrap();
    db.write(|c| {
        c.execute(
            "INSERT INTO customers (code, name, group_id, created_at, created_by)
             VALUES ('KEEP1', 'ALREADY HERE', 1, '2026-01-01T00:00:00.000Z', 1)",
            [],
        )?;
        Ok(())
    })
    .unwrap();

    let err = import::apply(&db, &plan, &run_info(&path)).unwrap_err();
    assert!(err.to_string().contains("empty database"), "{err}");
    let items: i64 = db
        .read(|c| {
            Ok(
                c.query_row("SELECT count(*) FROM items WHERE is_sundry = 0", [], |r| {
                    r.get(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(items, 0, "nothing was written");
}

#[test]
fn f22_ac_003_the_source_is_read_only_and_unchanged() {
    let dir = TempDir::new().unwrap();
    let path = synthetic_source(dir.path());
    let before = import::hash_sources(&path).unwrap();
    let _plan = plan_of(&path);
    let after = import::hash_sources(&path).unwrap();
    assert_eq!(before, after);

    let read_only =
        Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert!(
        read_only.execute("DELETE FROM stock", []).is_err(),
        "the source cannot be written"
    );
}

#[test]
fn f22_fr_001_a_file_that_is_not_an_extract_is_refused() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("other.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE stock (id INTEGER PRIMARY KEY);")
        .unwrap();
    drop(conn);
    let err = Source::open(&path).err().expect("must be refused");
    assert!(err.to_string().contains("not a legacy extract"), "{err}");
}
