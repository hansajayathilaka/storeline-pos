//! F10 customers, F12 suppliers and F15 mechanics at service level.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_contract::ErrorCode;
use sl_contract::dto::{
    CustomerCreateRequest, CustomerGroup, CustomerIdRequest, CustomerSearchRequest,
    CustomerUpdateRequest, MechanicCreateRequest, MechanicIdRequest, MechanicUpdateRequest,
    SupplierCreateRequest, SupplierSearchRequest, SupplierUpdateRequest,
};
use sl_testkit::TestApp;

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

/// The diff of the last audit row of `action` for one record.
fn audit_diff(t: &TestApp, action: &str, id: i64) -> serde_json::Value {
    let json: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log
             WHERE action = ?1 AND entity_id = ?2 ORDER BY id DESC LIMIT 1",
            rusqlite::params![action, id],
            |r| r.get(0),
        )
    });
    serde_json::from_str(&json).unwrap()
}

#[test]
fn f10_fr_001_customer_code_auto() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();

    // Empty code → derived from the first letter of the name (S0002, after the
    // seeded S0001).
    let res = t
        .app
        .customers_create(
            &cashier,
            CustomerCreateRequest {
                client_request_id: "cust-1".into(),
                code: None,
                name: "Saman Perera".into(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(res.customer.code, "S0002");

    // Explicit code is honoured.
    let explicit = t
        .app
        .customers_create(
            &cashier,
            CustomerCreateRequest {
                client_request_id: "cust-2".into(),
                code: Some("MYCUST".into()),
                name: "Explicit Code".into(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(explicit.customer.code, "MYCUST");

    // A manager (customers.edit) may also create; a storekeeper may not.
    t.create_user(&owner, "STORE1", "STOREKEEPER", "2222");
    let storekeeper = t.login("STORE1", "2222").unwrap();
    let denied = t.app.customers_create(
        &storekeeper,
        CustomerCreateRequest {
            client_request_id: "cust-3".into(),
            code: None,
            name: "Nope".into(),
            ..Default::default()
        },
    );
    assert_eq!(code_of(denied), ErrorCode::Forbidden);
}

#[test]
fn f10_fr_001_customer_search_and_card() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let res = t
        .app
        .customers_search(
            &owner,
            CustomerSearchRequest {
                query: Some("lakmal".into()),
                group: None,
                include_inactive: None,
                limit: None,
            },
        )
        .unwrap();
    assert_eq!(res.customers.len(), 1);
    assert_eq!(res.customers[0].name, "Lakmal Auto Garage");

    let card = t
        .app
        .customers_card(
            &owner,
            CustomerIdRequest {
                id: res.customers[0].id,
            },
        )
        .unwrap();
    assert_eq!(card.balance, 0);
    assert_eq!(card.customer.group, CustomerGroup::Mechanic);
}

#[test]
fn f12_fr_001_supplier_create_and_short_name_default() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "STORE1", "STOREKEEPER", "2222");
    let storekeeper = t.login("STORE1", "2222").unwrap();

    let res = t
        .app
        .suppliers_create(
            &storekeeper,
            SupplierCreateRequest {
                client_request_id: "sup-1".into(),
                code: "S099".into(),
                name: "New Distributor".into(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(res.supplier.code, "S099");
    // short_name defaults to the first 8 characters of the code (F12 §6).
    assert_eq!(res.supplier.short_name, "S099");

    let found = t
        .app
        .suppliers_search(
            &storekeeper,
            SupplierSearchRequest {
                query: Some("NEW DIST".into()),
                include_inactive: None,
                limit: None,
            },
        )
        .unwrap();
    assert_eq!(found.suppliers.len(), 1);
}

#[test]
fn f15_fr_001_mechanic_crud() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "MGR1", "MANAGER", "3333");
    let manager = t.login("MGR1", "3333").unwrap();

    let created = t
        .app
        .mechanics_create(
            &manager,
            MechanicCreateRequest {
                client_request_id: "mech-1".into(),
                code: "B-01".into(),
                name: "Nimal Silva".into(),
                garage_name: Some("Nimal Garage".into()),
                area: Some("Kurunegala".into()),
                mobile: Some("077 555 0200".into()),
                nic: None,
                scheme_id: None,
                customer_id: None,
                notes: None,
            },
        )
        .unwrap();
    assert_eq!(created.code, "B-01");
    assert_eq!(created.commission_rate_bp, 0);

    let updated = t
        .app
        .mechanics_update(
            &manager,
            MechanicUpdateRequest {
                id: created.id,
                name: Some("Nimal Fernando".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.name, "Nimal Fernando");

    let card = t
        .app
        .mechanics_card(&manager, MechanicIdRequest { id: created.id })
        .unwrap();
    assert_eq!(card.attributed_sales, 0);

    let deactivated = t
        .app
        .mechanics_deactivate(&manager, MechanicIdRequest { id: created.id })
        .unwrap();
    assert!(!deactivated.is_active);
}

#[test]
fn f10_fr_002_create_only_user_cannot_set_credit_terms() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let create = |ctx: &sl_app::Ctx, id: &str, f: &dyn Fn(&mut CustomerCreateRequest)| {
        let mut req = CustomerCreateRequest {
            client_request_id: id.into(),
            name: format!("Credit {id}"),
            ..Default::default()
        };
        f(&mut req);
        t.app.customers_create(ctx, req)
    };

    // A cashier (customers.create only) may not set a limit, days or a hold.
    for (id, f) in [
        (
            "limit",
            Box::new(|r: &mut CustomerCreateRequest| r.credit_limit = Some(100_000))
                as Box<dyn Fn(&mut CustomerCreateRequest)>,
        ),
        ("days", Box::new(|r| r.credit_days = Some(30))),
        ("hold", Box::new(|r| r.on_hold = Some(true))),
    ] {
        assert_eq!(
            code_of(create(&cashier, id, &*f)),
            ErrorCode::Forbidden,
            "{id}"
        );
    }
    // Zero / false / absent are the defaults and fine.
    let plain = create(&cashier, "plain", &|r| {
        r.credit_limit = Some(0);
        r.on_hold = Some(false);
    })
    .unwrap();
    assert_eq!(plain.customer.credit_limit, 0);
    assert!(!plain.customer.on_hold);

    // The Owner can, but never a negative limit.
    let ok = create(&owner, "owner-limit", &|r| r.credit_limit = Some(250_000)).unwrap();
    assert_eq!(ok.customer.credit_limit, 250_000);
    assert_eq!(
        code_of(create(&owner, "neg", &|r| r.credit_limit = Some(-1))),
        ErrorCode::Validation
    );
    assert_eq!(
        code_of(t.app.customers_update(
            &owner,
            sl_contract::dto::CustomerUpdateRequest {
                id: ok.customer.id,
                credit_limit: Some(-500),
                ..Default::default()
            },
        )),
        ErrorCode::Validation
    );
}

#[test]
fn f21_fr_001_a_change_of_only_the_supplier_bank_account_is_audited() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let id = t
        .app
        .suppliers_create(
            &owner,
            SupplierCreateRequest {
                client_request_id: "sup-bank".into(),
                code: "S098".into(),
                name: "Bank Change Supplier".into(),
                bank_account_no: Some("111".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .supplier
        .id;
    t.app
        .suppliers_update(
            &owner,
            SupplierUpdateRequest {
                id,
                bank_account_no: Some("222".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        audit_diff(&t, "supplier.updated", id),
        serde_json::json!({ "bank_account_no": ["111", "222"] })
    );
}

#[test]
fn f21_fr_001_a_change_of_only_the_customer_credit_days_is_audited() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let id = t
        .app
        .customers_create(
            &owner,
            CustomerCreateRequest {
                client_request_id: "cust-days".into(),
                name: "Credit Days".into(),
                credit_days: Some(30),
                ..Default::default()
            },
        )
        .unwrap()
        .customer
        .id;
    t.app
        .customers_update(
            &owner,
            CustomerUpdateRequest {
                id,
                credit_days: Some(60),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        audit_diff(&t, "customer.updated", id),
        serde_json::json!({ "credit_days": [30, 60] })
    );
}
