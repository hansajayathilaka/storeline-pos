//! F22 master-data package import from the UI, at service level: preview writes nothing,
//! apply writes masters, the import run and the audit row in one transaction, a repeat
//! changes nothing, the owner keeps the company details, posted documents refuse the
//! import, only the owner may import, and a bad file is refused with the reason.
//!
//! The package is synthetic (no legacy data).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CompanyUpdateRequest, MastersImportApplyRequest, MastersImportPreviewRequest,
};
use sl_testkit::{TestApp, assert_integrity};

/// A small, valid package: two categories, one make, one brand and model, a supplier, a
/// customer, a mechanic and two items (the first lists the second as an equivalent).
fn package() -> Value {
    json!({
        "format": "storeline-seed",
        "version": 1,
        "generated_from": "synthetic test package",
        "company": {
            "name": "Test Motors", "proprietor": "", "address1": "", "address2": "",
            "address3": "", "phone1": "", "phone2": "", "email": "", "br_no": "",
            "tax_reg_no": "", "tagline": "", "footer": ""
        },
        "categories": [
            {"short_code": "BRK", "name": "BRAKES", "default_margin_bp": 0},
            {"short_code": "CLU", "name": "CLUTCH", "default_margin_bp": 0}
        ],
        "makes": ["ACME"],
        "vehicle_brands": ["Bajaj"],
        "vehicle_models": [
            {"brand": "Bajaj", "name": "CT100", "short_code": "CT100", "vehicle_type": "M"}
        ],
        "countries": ["Sri Lanka"],
        "units": [{"code": "PCS", "name": "Pieces", "allows_decimal": false}],
        "banks": [],
        "suppliers": [{
            "code": "S001", "name": "Test Supplier", "short_name": "TS", "city": "",
            "mobile": "", "terms_days": 30, "is_active": true,
            "address1": "1 Supplier Road"
        }],
        "customers": [{
            "code": "C001", "name": "Test Customer", "address1": "", "address2": "",
            "address3": "", "city": "", "mobile": "", "phone": "", "group": "RETAIL",
            "credit_limit": 0, "credit_days": 0, "on_hold": false, "is_active": true,
            "email": "customer@example.test"
        }],
        "mechanics": [{
            "code": "M001", "name": "Test Mechanic", "garage_name": "", "mobile": "",
            "commission_rate_bp": 0, "is_active": true
        }],
        "items": [
            {
                "code": "ITM001", "part_no": "P1", "description": "Test brake shoe",
                "category": "BRK", "make": "ACME", "unit": "PCS", "is_stock": true,
                "bin_location": "A1", "selling_price": 10000, "min_price": null,
                "last_cost": 5000, "margin_bp": 1000, "last_supplier_discount_bp": 0,
                "reorder_level": 0, "reorder_qty": 0, "preferred_supplier": "S001",
                "barcodes": [], "fitments": [{"brand": "Bajaj", "model": "CT100"}],
                "equivalents": ["ITM002"], "is_active": true
            },
            {
                "code": "ITM002", "part_no": "P2", "description": "Test clutch plate",
                "category": "CLU", "make": null, "unit": "PCS", "is_stock": true,
                "bin_location": "", "selling_price": 2500, "min_price": null,
                "last_cost": 1200, "margin_bp": 1000, "last_supplier_discount_bp": 0,
                "reorder_level": 0, "reorder_qty": 0, "preferred_supplier": null,
                "barcodes": [], "fitments": [{"universal": true}], "equivalents": [],
                "is_active": true
            }
        ],
        "demo_users": []
    })
}

fn text(value: &Value) -> String {
    value.to_string()
}

fn owner(t: &TestApp) -> Ctx {
    t.setup_owner().0
}

fn preview(
    t: &TestApp,
    ctx: &Ctx,
    content: String,
) -> sl_app::AppResult<sl_contract::dto::MastersImportPreviewResponse> {
    t.app.masters_import_preview(
        ctx,
        MastersImportPreviewRequest {
            content,
            file_name: Some("C:\\files\\masters-test.json".into()),
        },
    )
}

fn apply(
    t: &TestApp,
    ctx: &Ctx,
    content: String,
    key: &str,
) -> sl_app::AppResult<sl_contract::dto::MastersImportApplyResponse> {
    t.app.masters_import_apply(
        ctx,
        MastersImportApplyRequest {
            content,
            client_request_id: key.into(),
            file_name: Some("masters-test.json".into()),
        },
    )
}

fn count(t: &TestApp, table: &str) -> i64 {
    t.sql(|c| c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)))
}

/// Row counts before the test acts: a fresh database already holds migration rows.
fn snapshot(t: &TestApp) -> std::collections::BTreeMap<String, i64> {
    [
        "items",
        "customers",
        "suppliers",
        "mechanics",
        "import_runs",
        "item_fitments",
        "item_equivalents",
    ]
    .into_iter()
    .map(|table| (table.to_string(), count(t, table)))
    .collect()
}

/// Rows added to `table` since `base` was taken.
fn grew(t: &TestApp, base: &std::collections::BTreeMap<String, i64>, table: &str) -> i64 {
    count(t, table) - base[table]
}

fn item_count(counts: &[sl_contract::dto::MastersImportCount], entity: &str) -> i64 {
    counts
        .iter()
        .find(|c| c.entity == entity)
        .map_or(-1, |c| c.inserted)
}

#[test]
fn preview_reports_the_counts_and_writes_nothing() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let base = snapshot(&t);
    let res = preview(&t, &ctx, text(&package())).unwrap();
    assert!(res.can_apply, "{:?}", res.errors);
    assert_eq!(res.company_name, "Test Motors");
    assert!(res.blocked_reason.is_none());
    assert!(res.errors.is_empty());
    assert_eq!(item_count(&res.counts, "items"), 2);
    assert_eq!(item_count(&res.counts, "customers"), 1);
    assert_eq!(item_count(&res.counts, "suppliers"), 1);
    assert_eq!(item_count(&res.counts, "mechanics"), 1);
    assert_eq!(item_count(&res.counts, "categories"), 2);
    // Nothing was kept: the preview is rolled back.
    assert_eq!(grew(&t, &base, "items"), 0);
    assert_eq!(grew(&t, &base, "customers"), 0);
    assert_eq!(grew(&t, &base, "import_runs"), 0);
}

#[test]
fn apply_imports_the_masters_with_their_fitments_and_equivalents() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let base = snapshot(&t);
    let res = apply(&t, &ctx, text(&package()), "apply-1").unwrap();
    assert_eq!(res.company_name, "Test Motors");
    assert_eq!(res.source_name, "masters-test.json");
    assert!(res.issues.is_empty());
    assert_eq!(item_count(&res.counts, "items"), 2);
    assert_eq!(grew(&t, &base, "items"), 2);
    assert_eq!(grew(&t, &base, "customers"), 1);
    assert_eq!(grew(&t, &base, "suppliers"), 1);
    assert_eq!(grew(&t, &base, "mechanics"), 1);
    assert_eq!(grew(&t, &base, "item_fitments"), 2);
    assert_eq!(grew(&t, &base, "item_equivalents"), 1);
    // The customer's e-mail and the supplier's address came through the new fields.
    let email: String = t.sql(|c| {
        c.query_row("SELECT email FROM customers WHERE code = 'C001'", [], |r| {
            r.get(0)
        })
    });
    assert_eq!(email, "customer@example.test");
    let address: String = t.sql(|c| {
        c.query_row(
            "SELECT address1 FROM suppliers WHERE code = 'S001'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(address, "1 Supplier Road");
    assert_integrity(&t.db).unwrap();
}

#[test]
fn a_repeat_changes_nothing_and_a_repeated_request_id_returns_the_stored_result() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let base = snapshot(&t);
    let first = apply(&t, &ctx, text(&package()), "apply-1").unwrap();
    let again = apply(&t, &ctx, text(&package()), "apply-2").unwrap();
    assert_eq!(
        item_count(&again.counts, "items"),
        0,
        "a new request id re-imports"
    );
    let unchanged = again
        .counts
        .iter()
        .find(|c| c.entity == "items")
        .unwrap()
        .unchanged;
    assert_eq!(unchanged, 2);
    assert_eq!(grew(&t, &base, "items"), 2);

    // The same request id is answered from the stored result: no new run, same answer.
    let replay = apply(&t, &ctx, text(&package()), "apply-1").unwrap();
    assert_eq!(replay.applied_at, first.applied_at);
    assert_eq!(replay.counts, first.counts);
    assert_eq!(grew(&t, &base, "import_runs"), 2);
}

#[test]
fn the_run_and_the_audit_row_record_who_imported_what() {
    let t = TestApp::new();
    let ctx = owner(&t);
    apply(&t, &ctx, text(&package()), "apply-audit").unwrap();
    let (user, source): (i64, String) = t.sql(|c| {
        c.query_row(
            "SELECT user_id, source_path FROM import_runs ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(source, "masters-test.json");
    assert_eq!(user, 2, "the owner's user id");
    let audit: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM audit_log WHERE action = 'masters.imported' AND user_id = ?1",
            [user],
            |r| r.get(0),
        )
    });
    assert_eq!(audit, 1);
}

#[test]
fn apply_keeps_the_company_details_the_owner_entered() {
    let t = TestApp::new();
    let ctx = owner(&t);
    t.app
        .company_update(
            &ctx,
            CompanyUpdateRequest {
                business_name: "Old Name".into(),
                proprietor: "Owner Name".into(),
                address1: "12 Main Street".into(),
                address2: "Kurunegala".into(),
                address3: String::new(),
                phone1: "037 000 0000".into(),
                phone2: String::new(),
                email: String::new(),
                registration_no: "REG-1".into(),
                tax_registration_no: String::new(),
                tagline: String::new(),
                document_footer: String::new(),
                row_version: None,
            },
        )
        .unwrap();
    apply(&t, &ctx, text(&package()), "apply-company").unwrap();
    let profile = t
        .app
        .company_get(&ctx, sl_contract::common::Empty {})
        .unwrap();
    assert_eq!(
        profile.business_name, "Test Motors",
        "the name comes from the package"
    );
    assert_eq!(profile.address1, "12 Main Street");
    assert_eq!(profile.phone1, "037 000 0000");
    assert_eq!(profile.registration_no, "REG-1");
}

#[test]
fn posted_documents_refuse_the_import_before_anything_is_written() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let base = snapshot(&t);
    apply(&t, &ctx, text(&package()), "apply-first").unwrap();
    // A stock movement is a posted fact: the database is no longer empty.
    t.sql(|c| {
        c.execute(
            "INSERT INTO stock_movements
                 (item_id, business_date, type, qty, unit_cost, total_cost, source_type,
                  user_id, created_at)
             VALUES (
                 (SELECT id FROM items WHERE code = 'ITM001'), '2026-12-18', 'OPENING',
                 1000, 5000, 5000, 'TEST', 2, '2026-12-18T04:30:00.000Z')",
            [],
        )
    });
    let runs_before = grew(&t, &base, "import_runs");

    let res = preview(&t, &ctx, text(&package())).unwrap();
    assert!(!res.can_apply);
    assert!(res.blocked_reason.is_some());
    assert!(res.counts.is_empty());

    let error = apply(&t, &ctx, text(&package()), "apply-refused").unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(
        error.details.as_ref().unwrap()["reason"],
        "POSTED_DOCUMENTS"
    );
    assert_eq!(
        grew(&t, &base, "import_runs"),
        runs_before,
        "a refused import leaves no run"
    );
}

#[test]
fn only_the_owner_may_import() {
    let t = TestApp::new();
    let owner_ctx = owner(&t);
    let base = snapshot(&t);
    t.create_user(&owner_ctx, "CASH1", "CASHIER", "2468");
    let cashier = t.login("CASH1", "cash1-pass").unwrap();

    let error = apply(&t, &cashier, text(&package()), "apply-cashier").unwrap_err();
    assert_eq!(error.code, ErrorCode::Forbidden);
    let error = preview(&t, &cashier, text(&package())).unwrap_err();
    assert_eq!(error.code, ErrorCode::Forbidden);
    assert_eq!(grew(&t, &base, "items"), 0);
}

#[test]
fn a_file_that_is_not_a_package_is_refused_as_invalid_file() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let base = snapshot(&t);
    let error = apply(&t, &ctx, "{\"hello\": true}".into(), "apply-bad").unwrap_err();
    assert_eq!(error.code, ErrorCode::Validation);
    assert_eq!(
        error.details.as_ref().unwrap()["errors"][0]["code"],
        "INVALID_FILE"
    );

    let error = preview(&t, &ctx, "   ".into()).unwrap_err();
    assert_eq!(
        error.details.as_ref().unwrap()["errors"][0]["code"],
        "INVALID_FILE"
    );
    assert_eq!(grew(&t, &base, "items"), 0);
}

#[test]
fn a_package_that_breaks_a_rule_is_listed_and_not_written() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let base = snapshot(&t);
    let mut bad = package();
    bad["items"][0]["category"] = json!("NOPE");
    let res = preview(&t, &ctx, text(&bad)).unwrap();
    assert!(!res.can_apply);
    assert!(
        res.errors
            .iter()
            .any(|e| e.contains("unknown category `NOPE`")),
        "{:?}",
        res.errors
    );
    assert!(res.counts.is_empty());

    let error = apply(&t, &ctx, text(&bad), "apply-invalid").unwrap_err();
    assert_eq!(error.code, ErrorCode::Validation);
    let listed = error.details.as_ref().unwrap()["errors"]
        .as_array()
        .unwrap();
    assert!(
        listed
            .iter()
            .any(|e| e["message"].as_str().unwrap().contains("NOPE"))
    );
    assert_eq!(grew(&t, &base, "items"), 0);
}

#[test]
fn the_request_id_is_required() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let base = snapshot(&t);
    let error = apply(&t, &ctx, text(&package()), "").unwrap_err();
    assert_eq!(error.code, ErrorCode::Validation);
    assert_eq!(grew(&t, &base, "items"), 0);
}
