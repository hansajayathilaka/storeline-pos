//! F17-FR-004 at service level: the tax status and tax number of customers and suppliers
//! (create, update, `customers_tax_status_set` / `suppliers_tax_status_set`), and the
//! default tax code of an item (`items_create` / `items_update`). Each refusal is checked
//! to leave the stored row unchanged. Tax stays off in these tests (F17-FR-001): setting
//! the fields does not enable tax or write a tax line.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CustomerCreateRequest, CustomerIdRequest, CustomerUpdateRequest, ItemCreateRequest,
    ItemGetRequest, ItemUpdateRequest, PartyTaxStatusRequest, SupplierCreateRequest,
    SupplierIdRequest, TaxCodeCreateRequest, TaxCodeUpdateRequest,
};
use sl_testkit::TestApp;

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn setup() -> (TestApp, Ctx) {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CSH1", "CASHIER", "1111");
    (t, owner)
}

fn category_id(t: &TestApp) -> i64 {
    t.sql(|c| {
        c.query_row("SELECT id FROM categories ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
    })
}

fn code_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row("SELECT id FROM tax_codes WHERE code = ?1", [code], |r| {
            r.get(0)
        })
    })
}

fn customer_create(
    client_id: &str,
    name: &str,
    status: Option<&str>,
    no: Option<&str>,
) -> CustomerCreateRequest {
    CustomerCreateRequest {
        client_request_id: client_id.into(),
        name: name.into(),
        tax_status: status.map(str::to_string),
        tax_no: no.map(str::to_string),
        ..Default::default()
    }
}

fn customer_tax_update(id: i64, status: Option<&str>, no: Option<&str>) -> CustomerUpdateRequest {
    CustomerUpdateRequest {
        id,
        tax_status: status.map(str::to_string),
        tax_no: no.map(str::to_string),
        ..Default::default()
    }
}

fn customer_tax(t: &TestApp, id: i64) -> (String, Option<String>) {
    t.sql(|c| {
        c.query_row(
            "SELECT tax_status, tax_no FROM customers WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
}

fn supplier_tax(t: &TestApp, id: i64) -> (String, Option<String>) {
    t.sql(|c| {
        c.query_row(
            "SELECT tax_status, tax_no FROM suppliers WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
}

fn item_create(t: &TestApp, id: &str, tax_code_id: Option<i64>) -> ItemCreateRequest {
    ItemCreateRequest {
        tax_code_id,
        client_request_id: id.into(),
        code: None,
        description: "Brake pad set".into(),
        category_id: category_id(t),
        make_id: None,
        country_id: None,
        unit: "PCS".into(),
        part_no: None,
        barcode: None,
        is_stock: true,
        bin_location: None,
        fitments: vec![],
        selling_price: None,
        min_price: None,
        margin_bp: None,
        reorder_level: None,
        reorder_qty: None,
        preferred_supplier_id: None,
        notes: None,
        acknowledged_warnings: vec![],
    }
}

#[test]
fn f17_fr_004_customer_registered_needs_tax_no() {
    let (t, owner) = setup();
    assert_eq!(
        code_of(t.app.customers_create(
            &owner,
            customer_create("c-reg-1", "Registered Without No", Some("REGISTERED"), None),
        )),
        ErrorCode::Validation
    );
    // A blank number is no number.
    assert_eq!(
        code_of(t.app.customers_create(
            &owner,
            customer_create("c-reg-2", "Blank No", Some("REGISTERED"), Some("   ")),
        )),
        ErrorCode::Validation
    );
    let count: i64 = t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM customers WHERE name IN ('Registered Without No', 'Blank No')",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(count, 0, "a refused create writes no customer");
}

#[test]
fn f17_fr_004_customer_create_stores_registered_tax_no_and_reads_it_back() {
    let (t, owner) = setup();
    let res = t
        .app
        .customers_create(
            &owner,
            customer_create(
                "c-reg-3",
                "Nimal Traders",
                Some("REGISTERED"),
                Some(" TIN-555-111 "),
            ),
        )
        .unwrap();
    assert_eq!(res.customer.tax_status, "REGISTERED");
    assert_eq!(res.customer.tax_no.as_deref(), Some("TIN-555-111"));
    let card = t
        .app
        .customers_get(
            &owner,
            CustomerIdRequest {
                id: res.customer.id,
            },
        )
        .unwrap();
    assert_eq!(card.tax_status, "REGISTERED");
    assert_eq!(card.tax_no.as_deref(), Some("TIN-555-111"));
    // The create audit row carries the status.
    let diff: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log WHERE action = 'customer.created' AND entity_id = ?1",
            [res.customer.id],
            |r| r.get(0),
        )
    });
    assert!(diff.contains("REGISTERED"), "audit diff: {diff}");
}

#[test]
fn f17_fr_004_customer_default_is_unregistered_and_drops_a_number() {
    let (t, owner) = setup();
    // No status: unregistered, and a number given with it is not kept (F17-FR-004).
    let res = t
        .app
        .customers_create(
            &owner,
            customer_create("c-unr-1", "Walk In", None, Some("TIN-9")),
        )
        .unwrap();
    assert_eq!(res.customer.tax_status, "UNREGISTERED");
    assert_eq!(res.customer.tax_no, None);
    assert_eq!(
        customer_tax(&t, res.customer.id),
        ("UNREGISTERED".into(), None)
    );
}

#[test]
fn f17_fr_004_customer_unknown_status_is_refused() {
    let (t, owner) = setup();
    assert_eq!(
        code_of(t.app.customers_create(
            &owner,
            customer_create("c-bad-1", "Bad Status", Some("VIP"), None),
        )),
        ErrorCode::Validation
    );
}

#[test]
fn f17_fr_004_customer_update_sets_and_clears_tax_status() {
    let (t, owner) = setup();
    let id = t
        .app
        .customers_create(
            &owner,
            customer_create("c-upd-1", "Upd Customer", Some("REGISTERED"), Some("TIN-1")),
        )
        .unwrap()
        .customer
        .id;

    // A number only: the status stays registered, the number changes.
    let res = t
        .app
        .customers_update(&owner, customer_tax_update(id, None, Some("TIN-2")))
        .unwrap();
    assert_eq!(res.customer.tax_status, "REGISTERED");
    assert_eq!(
        customer_tax(&t, id),
        ("REGISTERED".into(), Some("TIN-2".into()))
    );

    // Exempt clears the number, whatever is sent with it.
    t.app
        .customers_update(
            &owner,
            customer_tax_update(id, Some("EXEMPT"), Some("TIN-2")),
        )
        .unwrap();
    assert_eq!(customer_tax(&t, id), ("EXEMPT".into(), None));

    // Registered again needs a number; sent with the status it is stored.
    assert_eq!(
        code_of(
            t.app
                .customers_update(&owner, customer_tax_update(id, Some("REGISTERED"), None))
        ),
        ErrorCode::Validation
    );
    assert_eq!(
        customer_tax(&t, id),
        ("EXEMPT".into(), None),
        "refused update changes nothing"
    );
    t.app
        .customers_update(
            &owner,
            customer_tax_update(id, Some("REGISTERED"), Some("TIN-3")),
        )
        .unwrap();
    assert_eq!(
        customer_tax(&t, id),
        ("REGISTERED".into(), Some("TIN-3".into()))
    );

    // The audit row of the update records the status change.
    let diff: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log WHERE action = 'customer.updated' AND entity_id = ?1
             ORDER BY id DESC LIMIT 1",
            [id],
            |r| r.get(0),
        )
    });
    assert!(
        diff.contains("tax_status") && diff.contains("tax_no"),
        "audit diff: {diff}"
    );
}

#[test]
fn f17_fr_004_customer_number_only_update_on_unregistered_is_dropped() {
    let (t, owner) = setup();
    let id = t
        .app
        .customers_create(
            &owner,
            customer_create("c-unr-2", "Plain Customer", None, None),
        )
        .unwrap()
        .customer
        .id;
    // A number alone on an unregistered party is cleared, not stored.
    t.app
        .customers_update(&owner, customer_tax_update(id, None, Some("TIN-7")))
        .unwrap();
    assert_eq!(customer_tax(&t, id), ("UNREGISTERED".into(), None));
}

#[test]
fn f17_fr_004_customer_tax_status_set_command_still_validates() {
    let (t, owner) = setup();
    let id = t
        .app
        .customers_create(
            &owner,
            customer_create("c-set-1", "Set Command", None, None),
        )
        .unwrap()
        .customer
        .id;
    assert_eq!(
        code_of(t.app.customers_tax_status_set(
            &owner,
            PartyTaxStatusRequest {
                id,
                tax_status: "REGISTERED".into(),
                tax_no: None,
            },
        )),
        ErrorCode::Validation
    );
    let updated = t
        .app
        .customers_tax_status_set(
            &owner,
            PartyTaxStatusRequest {
                id,
                tax_status: "REGISTERED".into(),
                tax_no: Some("TIN-44".into()),
            },
        )
        .unwrap();
    assert_eq!(updated.tax_no.as_deref(), Some("TIN-44"));
}

#[test]
fn f17_fr_004_supplier_tax_status_create_update_and_refusals() {
    let (t, owner) = setup();
    assert_eq!(
        code_of(t.app.suppliers_create(
            &owner,
            SupplierCreateRequest {
                client_request_id: "s-reg-1".into(),
                code: "SUP-T1".into(),
                name: "Tax Supplier".into(),
                tax_status: Some("REGISTERED".into()),
                ..Default::default()
            },
        )),
        ErrorCode::Validation
    );
    let created = t
        .app
        .suppliers_create(
            &owner,
            SupplierCreateRequest {
                client_request_id: "s-reg-2".into(),
                code: "SUP-T2".into(),
                name: "Tax Supplier Two".into(),
                tax_status: Some("REGISTERED".into()),
                tax_no: Some("TIN-SUP-2".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let id = created.supplier.id;
    assert_eq!(created.supplier.tax_status, "REGISTERED");
    assert_eq!(
        supplier_tax(&t, id),
        ("REGISTERED".into(), Some("TIN-SUP-2".into()))
    );

    // The dedicated command and the update agree; an exempt party drops its number.
    let set = t
        .app
        .suppliers_tax_status_set(
            &owner,
            PartyTaxStatusRequest {
                id,
                tax_status: "EXEMPT".into(),
                tax_no: Some("TIN-SUP-2".into()),
            },
        )
        .unwrap();
    assert_eq!(set.tax_status, "EXEMPT");
    assert_eq!(set.tax_no, None);
    assert_eq!(
        code_of(t.app.suppliers_update(
            &owner,
            sl_contract::dto::SupplierUpdateRequest {
                id,
                tax_status: Some("REGISTERED".into()),
                ..Default::default()
            },
        )),
        ErrorCode::Validation
    );
    t.app
        .suppliers_update(
            &owner,
            sl_contract::dto::SupplierUpdateRequest {
                id,
                tax_status: Some("REGISTERED".into()),
                tax_no: Some("TIN-SUP-9".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        supplier_tax(&t, id),
        ("REGISTERED".into(), Some("TIN-SUP-9".into()))
    );
    let read = t
        .app
        .suppliers_get(&owner, SupplierIdRequest { id })
        .unwrap();
    assert_eq!(read.tax_no.as_deref(), Some("TIN-SUP-9"));
}

#[test]
fn f17_fr_004_supplier_cashier_cannot_change_tax_status() {
    let (t, owner) = setup();
    let cashier = t.login("CSH1", "1111").unwrap();
    let id = t
        .app
        .suppliers_create(
            &owner,
            SupplierCreateRequest {
                client_request_id: "s-perm-1".into(),
                code: "SUP-P1".into(),
                name: "Permission Supplier".into(),
                ..Default::default()
            },
        )
        .unwrap()
        .supplier
        .id;
    assert_eq!(
        code_of(t.app.suppliers_tax_status_set(
            &cashier,
            PartyTaxStatusRequest {
                id,
                tax_status: "EXEMPT".into(),
                tax_no: None,
            },
        )),
        ErrorCode::Forbidden
    );
    assert_eq!(supplier_tax(&t, id), ("UNREGISTERED".into(), None));
}

#[test]
fn f17_fr_004_item_default_tax_code_is_set_on_create_and_update() {
    let (t, owner) = setup();
    let vat = code_id(&t, "VAT");
    let exempt = code_id(&t, "EXEMPT");

    let created = t
        .app
        .items_create(&owner, item_create(&t, "i-tax-1", Some(vat)))
        .unwrap();
    let id = created.item.id;
    let read = t
        .app
        .items_get(
            &owner,
            ItemGetRequest {
                id: Some(id),
                code: None,
                barcode: None,
            },
        )
        .unwrap();
    assert_eq!(read.tax_code_id, Some(vat));

    let row_version = read.row_version;
    t.app
        .items_update(
            &owner,
            ItemUpdateRequest {
                id,
                tax_code_id: Some(exempt),
                row_version: Some(row_version),
                ..Default::default()
            },
        )
        .unwrap();
    let after = t
        .app
        .items_get(
            &owner,
            ItemGetRequest {
                id: Some(id),
                code: None,
                barcode: None,
            },
        )
        .unwrap();
    assert_eq!(after.tax_code_id, Some(exempt));
}

#[test]
fn f17_fr_004_item_tax_code_must_exist_and_be_active() {
    let (t, owner) = setup();
    let vat = code_id(&t, "VAT");
    // Unknown id refused on create.
    assert_eq!(
        code_of(
            t.app
                .items_create(&owner, item_create(&t, "i-bad-1", Some(999_999)))
        ),
        ErrorCode::Validation
    );
    let id = t
        .app
        .items_create(&owner, item_create(&t, "i-bad-2", Some(vat)))
        .unwrap()
        .item
        .id;

    // An inactive code is refused on update, and the item keeps its code.
    let spare = t
        .app
        .tax_codes_create(
            &owner,
            TaxCodeCreateRequest {
                client_request_id: "tc-spare".into(),
                code: "SPARE".into(),
                name: "Spare".into(),
                kind: "EXEMPT".into(),
                output_account_id: None,
                input_account_id: None,
                recoverable: false,
            },
        )
        .unwrap();
    t.app
        .tax_codes_update(
            &owner,
            TaxCodeUpdateRequest {
                id: spare.id,
                name: "Spare".into(),
                output_account_id: None,
                input_account_id: None,
                recoverable: false,
                is_active: false,
            },
        )
        .unwrap();
    let row_version = t
        .app
        .items_get(
            &owner,
            ItemGetRequest {
                id: Some(id),
                code: None,
                barcode: None,
            },
        )
        .unwrap()
        .row_version;
    assert_eq!(
        code_of(t.app.items_update(
            &owner,
            ItemUpdateRequest {
                id,
                tax_code_id: Some(spare.id),
                row_version: Some(row_version),
                ..Default::default()
            },
        )),
        ErrorCode::Validation
    );
    let read = t
        .app
        .items_get(
            &owner,
            ItemGetRequest {
                id: Some(id),
                code: None,
                barcode: None,
            },
        )
        .unwrap();
    assert_eq!(read.tax_code_id, Some(vat));
}

#[test]
fn f17_fr_004_tax_stays_off_when_party_and_item_tax_is_set() {
    let (t, owner) = setup();
    let vat = code_id(&t, "VAT");
    let customer = t
        .app
        .customers_create(
            &owner,
            customer_create(
                "c-off-1",
                "Off Customer",
                Some("REGISTERED"),
                Some("TIN-OFF"),
            ),
        )
        .unwrap()
        .customer
        .id;
    t.app
        .items_create(&owner, item_create(&t, "i-off-1", Some(vat)))
        .unwrap();
    let settings = t.app.tax_settings_get(&owner, Default::default()).unwrap();
    assert!(!settings.enabled, "F17-FR-001: tax is off by default");
    let lines: i64 =
        t.sql(|c| c.query_row("SELECT COUNT(*) FROM document_tax_lines", [], |r| r.get(0)));
    assert_eq!(lines, 0, "F17-AC-001: no tax lines while tax is off");
    assert_eq!(customer_tax(&t, customer).0, "REGISTERED");
}
