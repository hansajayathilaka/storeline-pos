//! F04 item catalogue at service level, on the seeded fixture.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ApproveRequest, ItemCreateRequest, ItemFitmentInput, ItemGetRequest, ItemIdRequest,
    ItemSearchRequest, ItemUpdateRequest,
};
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp};

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn item_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| c.query_row("SELECT id FROM items WHERE code = ?1", [code], |r| r.get(0)))
}

fn cat_id(t: &TestApp, short: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM categories WHERE short_code = ?1",
            [short],
            |r| r.get(0),
        )
    })
}

fn make_id(t: &TestApp, name: &str) -> i64 {
    t.sql(|c| c.query_row("SELECT id FROM makes WHERE name = ?1", [name], |r| r.get(0)))
}

fn model_id(t: &TestApp, name: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM vehicle_models WHERE name = ?1",
            [name],
            |r| r.get(0),
        )
    })
}

fn brand_id(t: &TestApp, name: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM vehicle_brands WHERE name = ?1",
            [name],
            |r| r.get(0),
        )
    })
}

fn create_req(id: &str, description: &str, category_id: i64) -> ItemCreateRequest {
    ItemCreateRequest {
        tax_code_id: None,
        client_request_id: id.into(),
        code: None,
        description: description.into(),
        category_id,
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

fn search(t: &TestApp, ctx: &Ctx, query: Option<&str>) -> Vec<sl_contract::dto::ItemSearchHit> {
    t.app
        .items_search(
            ctx,
            ItemSearchRequest {
                query: query.map(str::to_string),
                category_id: None,
                make_id: None,
                vehicle_model_id: None,
                vehicle_brand_id: None,
                in_stock_only: None,
                include_inactive: None,
                limit: Some(200),
            },
        )
        .unwrap()
        .hits
}

#[test]
fn f04_ac_001_search_clutch_di135() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();

    // "clutch" finds the clutch plates via FTS (description / category).
    let hits = search(&t, &owner, Some("clutch"));
    assert!(!hits.is_empty());
    assert!(hits.iter().any(|h| h.code == "MCLU DI125 01"));

    // The code prefix "MCLU DI125" ranks the exact Discover 125 clutch first.
    let prefix = search(&t, &owner, Some("MCLU DI125"));
    assert!(prefix.iter().any(|h| h.code == "MCLU DI125 01"));
}

#[test]
fn f04_ac_002_exact_barcode_returns_single_item() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();

    let item = t
        .app
        .items_get(
            &owner,
            ItemGetRequest {
                id: None,
                code: None,
                barcode: Some("4791000241604".into()),
            },
        )
        .unwrap();
    assert_eq!(item.code, "MSPK CT100 01");

    let hits = search(&t, &owner, Some("4791000241604"));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].code, "MSPK CT100 01");
}

#[test]
fn f04_ac_003_all_models_fitment_matches_any_brand_model() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let bajaj = brand_id(&t, "Bajaj");
    let pulsar = model_id(&t, "PULSAR 150");
    let cat = cat_id(&t, "CLU");

    t.app
        .items_create(
            &owner,
            ItemCreateRequest {
                tax_code_id: None,
                client_request_id: "allmodels".into(),
                code: Some("MALLM TEST 01".into()),
                description: "All-models test part".into(),
                category_id: cat,
                make_id: None,
                country_id: None,
                unit: "PCS".into(),
                part_no: None,
                barcode: None,
                is_stock: true,
                bin_location: None,
                fitments: vec![ItemFitmentInput {
                    vehicle_brand_id: Some(bajaj),
                    vehicle_model_id: None,
                    is_universal: false,
                }],
                selling_price: None,
                min_price: None,
                margin_bp: None,
                reorder_level: None,
                reorder_qty: None,
                preferred_supplier_id: None,
                notes: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();

    let hits = t
        .app
        .items_search(
            &owner,
            ItemSearchRequest {
                query: None,
                category_id: None,
                make_id: None,
                vehicle_model_id: Some(pulsar),
                vehicle_brand_id: None,
                in_stock_only: None,
                include_inactive: None,
                limit: Some(200),
            },
        )
        .unwrap()
        .hits;
    assert!(hits.iter().any(|h| h.code == "MALLM TEST 01"));
}

#[test]
fn f04_ac_004_cashier_card_hides_cost_and_margin() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let id = item_id(&t, "MCLU DI125 01");

    let owner_card = t.app.items_card(&owner, ItemIdRequest { id }).unwrap();
    assert!(owner_card.item.last_cost.is_some());
    assert!(owner_card.item.margin_bp.is_some());
    assert!(owner_card.fifo_value.is_some());

    let cashier_card = t.app.items_card(&cashier, ItemIdRequest { id }).unwrap();
    assert_eq!(cashier_card.item.last_cost, None);
    assert_eq!(cashier_card.item.margin_bp, None);
    assert_eq!(cashier_card.fifo_value, None);
    // Selling price stays visible.
    assert!(cashier_card.item.selling_price > 0);
}

#[test]
fn f04_ac_005_duplicate_barcode_refused() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let cat = cat_id(&t, "CLU");
    let mut req = create_req("barcode-dup", "Clutch copy", cat);
    req.code = Some("MCLU DUP 01".into());
    req.barcode = Some("4791000241604".into());
    let err = t.app.items_create(&owner, req).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(
        err.details.unwrap()["item_id"],
        item_id(&t, "MSPK CT100 01")
    );
}

#[test]
fn f04_fr_007_price_change_writes_history_and_needs_permission() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "STORE1", "STOREKEEPER", "2222");
    t.create_user(&owner, "MGR1", "MANAGER", "3333");
    let storekeeper = t.login("STORE1", "2222").unwrap();
    let manager = t.login("MGR1", "3333").unwrap();
    let id = item_id(&t, "MCLU DI125 01");

    // Storekeeper has items.edit but not items.edit_price.
    let forbidden = t.app.items_update(
        &storekeeper,
        ItemUpdateRequest {
            id,
            selling_price: Some(200000),
            ..Default::default()
        },
    );
    assert_eq!(code_of(forbidden), ErrorCode::Forbidden);

    let before: i64 = t.sql(|c| {
        c.query_row("SELECT selling_price FROM items WHERE id = ?1", [id], |r| {
            r.get(0)
        })
    });
    let updated = t
        .app
        .items_update(
            &manager,
            ItemUpdateRequest {
                id,
                selling_price: Some(before + 100),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.item.selling_price, before + 100);
    let history: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM item_price_history
             WHERE item_id = ?1 AND field = 'SELLING_PRICE'",
            [id],
            |r| r.get(0),
        )
    });
    assert!(history >= 1);
}

fn approve_last_cost(
    t: &TestApp,
    requester: &Ctx,
    approver: (&str, &str),
    item: i64,
) -> Result<sl_contract::dto::ApproveResponse, sl_app::AppError> {
    t.app.auth_approve(
        requester,
        ApproveRequest {
            action: "items.last_cost.approve".into(),
            approver_code: approver.0.into(),
            secret: approver.1.into(),
            reason: "cost correction".into(),
            entity_type: Some("item".into()),
            entity_id: Some(item),
        },
    )
}

fn set_last_cost(
    t: &TestApp,
    ctx: &Ctx,
    id: i64,
    token: Option<String>,
) -> Result<sl_contract::dto::ItemUpdateResponse, sl_app::AppError> {
    t.app.items_update(
        ctx,
        ItemUpdateRequest {
            id,
            last_cost: Some(150000),
            approval_token: token,
            ..Default::default()
        },
    )
}

#[test]
fn f04_br_003_last_cost_edit_needs_owner_approval() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "MGR1", "MANAGER", "3333");
    let manager = t.login("MGR1", "3333").unwrap();
    let id = item_id(&t, "MCLU DI125 01");

    // Without an approval token: refused.
    assert_eq!(
        code_of(set_last_cost(&t, &manager, id, None)),
        ErrorCode::ApprovalRequired
    );

    // Owner approves the manual cost edit.
    let approval = approve_last_cost(&t, &manager, (OWNER_CODE, OWNER_PASSWORD), id).unwrap();
    let updated = set_last_cost(&t, &manager, id, Some(approval.approval_token)).unwrap();
    assert_eq!(updated.item.last_cost, Some(150000));
}

#[test]
fn f04_br_003_manager_cannot_approve_own_last_cost_change() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "MGR1", "MANAGER", "3333");
    t.create_user(&owner, "MGR2", "MANAGER", "4444");
    let manager = t.login("MGR1", "3333").unwrap();
    let id = item_id(&t, "MCLU DI125 01");

    // A Manager holds items.edit_price but not the Owner-only approval.
    assert_eq!(
        code_of(approve_last_cost(&t, &manager, ("MGR1", "3333"), id)),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(approve_last_cost(&t, &manager, ("MGR2", "4444"), id)),
        ErrorCode::Forbidden
    );
    // The old action (items.edit_price) no longer buys a last-cost change.
    let weak = t
        .app
        .auth_approve(
            &manager,
            ApproveRequest {
                action: "items.edit_price".into(),
                approver_code: "MGR2".into(),
                secret: "4444".into(),
                reason: "x".into(),
                entity_type: Some("item".into()),
                entity_id: Some(id),
            },
        )
        .unwrap();
    assert_eq!(
        code_of(set_last_cost(&t, &manager, id, Some(weak.approval_token))),
        ErrorCode::ApprovalRequired
    );
    // The Owner may not approve for themself; they just edit.
    assert_eq!(
        code_of(approve_last_cost(
            &t,
            &owner,
            (OWNER_CODE, OWNER_PASSWORD),
            id
        )),
        ErrorCode::Forbidden
    );
    assert_eq!(
        set_last_cost(&t, &owner, id, None).unwrap().item.last_cost,
        Some(150000)
    );
}

#[test]
fn f04_br_003_last_cost_token_bound_to_item_and_requester() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "MGR1", "MANAGER", "3333");
    t.create_user(&owner, "MGR2", "MANAGER", "4444");
    let manager = t.login("MGR1", "3333").unwrap();
    let other = t.login("MGR2", "4444").unwrap();
    let id = item_id(&t, "MCLU DI125 01");
    let other_item = id + 1;

    // A token issued for another item is refused, and is not burnt.
    let for_other =
        approve_last_cost(&t, &manager, (OWNER_CODE, OWNER_PASSWORD), other_item).unwrap();
    assert_eq!(
        code_of(set_last_cost(
            &t,
            &manager,
            id,
            Some(for_other.approval_token.clone())
        )),
        ErrorCode::ApprovalRequired
    );

    // A token issued to MGR1 cannot be spent by MGR2.
    let mine = approve_last_cost(&t, &manager, (OWNER_CODE, OWNER_PASSWORD), id).unwrap();
    assert_eq!(
        code_of(set_last_cost(
            &t,
            &other,
            id,
            Some(mine.approval_token.clone())
        )),
        ErrorCode::ApprovalRequired
    );
    // The rightful requester still can, once.
    assert!(set_last_cost(&t, &manager, id, Some(mine.approval_token.clone())).is_ok());
    let again = ItemUpdateRequest {
        id,
        last_cost: Some(160000),
        approval_token: Some(mine.approval_token),
        ..Default::default()
    };
    assert_eq!(
        code_of(t.app.items_update(&manager, again)),
        ErrorCode::ApprovalRequired
    );
}

#[test]
fn f04_fr_014_deactivated_item_hidden_from_search_default() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let id = item_id(&t, "MCLU DI125 01");
    let deactivated = t
        .app
        .items_deactivate(&owner, ItemIdRequest { id })
        .unwrap();
    assert!(!deactivated.is_active);

    let default = search(&t, &owner, Some("MCLU DI125 01"));
    assert!(default.iter().all(|h| h.id != id));

    let including = t
        .app
        .items_search(
            &owner,
            ItemSearchRequest {
                query: Some("MCLU DI125 01".into()),
                category_id: None,
                make_id: None,
                vehicle_model_id: None,
                vehicle_brand_id: None,
                in_stock_only: None,
                include_inactive: Some(true),
                limit: Some(200),
            },
        )
        .unwrap()
        .hits;
    assert!(including.iter().any(|h| h.id == id));
}

#[test]
fn f13_ac_007_quick_add_item_found_by_search() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "STORE1", "STOREKEEPER", "2222");
    let storekeeper = t.login("STORE1", "2222").unwrap();
    let cat = cat_id(&t, "CLU");

    let mut req = create_req("quick-add", "Clutch spring - Pulsar 180", cat);
    req.barcode = Some("8901234567890".into());
    let created = t.app.items_create(&storekeeper, req).unwrap();
    let code = created.item.code.clone();
    assert!(!code.is_empty());

    // The new item is found by search and by its barcode immediately.
    let hits = search(&t, &storekeeper, Some(&code));
    assert!(hits.iter().any(|h| h.code == code));
    let by_barcode = search(&t, &storekeeper, Some("8901234567890"));
    assert_eq!(by_barcode.len(), 1);
    assert_eq!(by_barcode[0].code, code);
}

#[test]
fn rule9_items_create_repeated_request_returns_first_result() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let cat = cat_id(&t, "CLU");
    let req = create_req("req-42", "Idempotent clutch", cat);
    let first = t.app.items_create(&owner, req.clone()).unwrap();
    let again = t.app.items_create(&owner, req).unwrap();
    assert_eq!(first.item, again.item);
    let count: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM items WHERE description = 'Idempotent clutch'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(count, 1);
}

#[test]
fn rule8_duplicate_part_make_warns_then_acknowledged() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let cat = cat_id(&t, "CLU");
    let make = make_id(&t, "BAJAJ GENUINE");

    let mut req = create_req("dup-part", "Clutch copy 2", cat);
    req.code = Some("MCLU DUP2 01".into());
    req.make_id = Some(make);
    req.part_no = Some("BA86329".into());

    // First attempt without acknowledgement: validation error carrying the warning.
    let err = t.app.items_create(&owner, req.clone()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    let warnings = &err.details.unwrap()["warnings"];
    assert_eq!(warnings[0]["key"], "DUPLICATE_PART_NO");

    // Acknowledged: created with the warning in the response.
    req.acknowledged_warnings = vec!["DUPLICATE_PART_NO".into()];
    let res = t.app.items_create(&owner, req).unwrap();
    assert_eq!(res.warnings.len(), 1);
    assert_eq!(res.warnings[0].key, "DUPLICATE_PART_NO");
}

#[test]
fn f04_fr_004_generate_barcode_and_suggest_code() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let cat = cat_id(&t, "CLU");
    let di125 = model_id(&t, "DISCOVER 125");

    // Code suggestion: motorcycle type + category short code + model short code.
    let suggested = t
        .app
        .items_suggest_code(
            &owner,
            sl_contract::dto::ItemSuggestCodeRequest {
                category_id: cat,
                vehicle_type: sl_contract::dto::ItemCodeType::M,
                vehicle_model_id: Some(di125),
            },
        )
        .unwrap();
    assert!(
        suggested.code.starts_with("MCLU DI125 "),
        "{}",
        suggested.code
    );

    // Internal EAN-13 generation for an existing item.
    let id = item_id(&t, "MCLU DI125 01");
    let barcode_res = t
        .app
        .items_generate_barcode(&owner, ItemIdRequest { id })
        .unwrap();
    assert!(barcode_res.barcode.starts_with('2'));
    assert_eq!(barcode_res.barcode.len(), 13);
    // The new barcode is searchable immediately.
    let hit = t
        .app
        .items_get(
            &owner,
            ItemGetRequest {
                id: None,
                code: None,
                barcode: Some(barcode_res.barcode),
            },
        )
        .unwrap();
    assert_eq!(hit.id, id);
}

#[test]
fn f21_ac_001_price_change_audit_diff() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "MGR1", "MANAGER", "3333");
    let manager = t.login("MGR1", "3333").unwrap();
    let id = item_id(&t, "MCLU DI125 01");
    let before: i64 = t.sql(|c| {
        c.query_row("SELECT selling_price FROM items WHERE id = ?1", [id], |r| {
            r.get(0)
        })
    });
    t.app
        .items_update(
            &manager,
            ItemUpdateRequest {
                id,
                selling_price: Some(before + 500),
                ..Default::default()
            },
        )
        .unwrap();

    let diff: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log WHERE action = 'item.updated'",
            [],
            |r| r.get(0),
        )
    });
    let diff: serde_json::Value = serde_json::from_str(&diff).unwrap();
    assert_eq!(
        diff["selling_price"],
        serde_json::json!([before, before + 500])
    );
}

#[test]
fn sec_009_stock_on_hand_value_only_with_view_cost() {
    use sl_contract::dto::StockOnHandRequest;
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let id = item_id(&t, "MCLU DI125 01");
    let req = || StockOnHandRequest { item_ids: vec![id] };

    let for_cashier = t.app.stock_on_hand(&cashier, req()).unwrap();
    assert_eq!(for_cashier.on_hand[0].value, None);
    let json = serde_json::to_string(&for_cashier).unwrap();
    assert!(!json.contains("value"), "{json}");
    let for_owner = t.app.stock_on_hand(&owner, req()).unwrap();
    assert_eq!(for_owner.on_hand[0].value, Some(0));
}

#[test]
fn f05_fr_001_stock_on_hand_caps_the_item_list() {
    use sl_contract::dto::StockOnHandRequest;
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let ok = StockOnHandRequest {
        item_ids: (1..=500).collect(),
    };
    assert!(t.app.stock_on_hand(&owner, ok).is_ok());
    let too_many = StockOnHandRequest {
        item_ids: (1..=501).collect(),
    };
    assert_eq!(
        code_of(t.app.stock_on_hand(&owner, too_many)),
        ErrorCode::Validation
    );
}

#[test]
fn f04_fr_010_code_prefix_search_treats_wildcards_literally() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let all = search(&t, &owner, None).len();
    assert!(all > 20);
    // `%`, `_` and `\` are text, not LIKE wildcards: nothing starts with them.
    for q in ["%", "_", "M%", "MCLU_DI125", "\\", "%%%"] {
        let hits = search(&t, &owner, Some(q));
        assert!(
            hits.len() < all,
            "query {q:?} matched all {all} items as a wildcard"
        );
    }
    assert!(search(&t, &owner, Some("%")).is_empty());
    // A real prefix still works, in any case.
    let hits = search(&t, &owner, Some("mclu di125"));
    assert!(hits.iter().any(|h| h.code == "MCLU DI125 01"));
}
