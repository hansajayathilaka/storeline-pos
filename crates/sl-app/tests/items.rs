//! F04 item catalogue at service level, on the seeded fixture.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ApproveRequest, ItemCodeType, ItemCreateRequest, ItemFitmentInput, ItemGetRequest,
    ItemIdRequest, ItemSearchRequest, ItemSuggestCodeRequest, ItemUpdateRequest, RefFields, RefKey,
    RefKind, RefdataCreateRequest, RefdataKeyRequest, SettingValue, SettingsUpdateRequest,
    VehicleType,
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

// ── Vehicles, make and category (F04-BR-006…010) ─────────────────────────────

fn model_fit(model: i64) -> ItemFitmentInput {
    ItemFitmentInput {
        vehicle_model_id: Some(model),
        ..Default::default()
    }
}

fn all_models(brand: i64) -> ItemFitmentInput {
    ItemFitmentInput {
        vehicle_brand_id: Some(brand),
        ..Default::default()
    }
}

fn new_item(t: &TestApp, ctx: &Ctx, request: &str, fitments: Vec<ItemFitmentInput>) -> i64 {
    let mut req = create_req(
        request,
        &format!("Vehicle test {request}"),
        cat_id(t, "CLU"),
    );
    req.fitments = fitments;
    t.app.items_create(ctx, req).unwrap().item.id
}

fn get(t: &TestApp, ctx: &Ctx, id: i64) -> sl_contract::dto::Item {
    t.app
        .items_get(
            ctx,
            ItemGetRequest {
                id: Some(id),
                ..Default::default()
            },
        )
        .unwrap()
}

fn update(
    t: &TestApp,
    ctx: &Ctx,
    req: ItemUpdateRequest,
) -> sl_app::AppResult<sl_contract::dto::Item> {
    t.app.items_update(ctx, req).map(|r| r.item)
}

fn found_by_model(t: &TestApp, ctx: &Ctx, model: i64, id: i64) -> Option<String> {
    t.app
        .items_search(
            ctx,
            ItemSearchRequest {
                vehicle_model_id: Some(model),
                limit: Some(200),
                ..Default::default()
            },
        )
        .unwrap()
        .hits
        .into_iter()
        .find(|h| h.id == id)
        .map(|h| h.vehicles.unwrap_or_default())
}

fn audit_diff(t: &TestApp, id: i64) -> serde_json::Value {
    let json: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log
             WHERE action = 'item.updated' AND entity_id = ?1 ORDER BY id DESC LIMIT 1",
            [id],
            |r| r.get(0),
        )
    });
    serde_json::from_str(&json).unwrap()
}

fn deactivate(t: &TestApp, ctx: &Ctx, kind: RefKind, id: i64) {
    t.app
        .refdata_deactivate(
            ctx,
            RefdataKeyRequest {
                kind,
                key: RefKey {
                    id: Some(id),
                    code: None,
                },
            },
        )
        .unwrap();
}

#[test]
fn f04_ac_006_search_finds_item_by_either_vehicle() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let (ct100, king) = (model_id(&t, "CT100"), model_id(&t, "KING"));
    let id = new_item(&t, &owner, "ac6", vec![model_fit(ct100), model_fit(king)]);

    let text = Some("Bajaj CT100, TVS KING".to_string());
    assert_eq!(found_by_model(&t, &owner, ct100, id), text);
    assert_eq!(found_by_model(&t, &owner, king, id), text);
}

#[test]
fn f04_ac_012_filter_by_one_brands_model_excludes_the_other_brands() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    // Two brands with a model of the same name.
    let x1 = |brand: &str, request: &str| {
        t.app
            .refdata_create(
                &owner,
                RefdataCreateRequest {
                    client_request_id: request.into(),
                    kind: RefKind::VehicleModel,
                    fields: RefFields {
                        name: "X1".into(),
                        brand_id: Some(brand_id(&t, brand)),
                        vehicle_type: Some(VehicleType::M),
                        ..Default::default()
                    },
                },
            )
            .unwrap()
            .id
            .unwrap()
    };
    let (honda, tvs) = (x1("Honda", "x1-honda"), x1("TVS", "x1-tvs"));
    let id = new_item(&t, &owner, "ac12", vec![model_fit(honda)]);

    assert!(found_by_model(&t, &owner, honda, id).is_some());
    assert_eq!(found_by_model(&t, &owner, tvs, id), None);
}

#[test]
fn f04_ac_007_removing_a_vehicle_updates_search_and_audit() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let (ct100, king) = (model_id(&t, "CT100"), model_id(&t, "KING"));
    let id = new_item(&t, &owner, "ac7", vec![model_fit(ct100), model_fit(king)]);
    let before = get(&t, &owner, id);

    let after = update(
        &t,
        &owner,
        ItemUpdateRequest {
            id,
            fitments: Some(vec![model_fit(king)]),
            row_version: Some(before.row_version),
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(after.row_version, before.row_version + 1);
    assert_eq!(found_by_model(&t, &owner, ct100, id), None);
    assert_eq!(
        audit_diff(&t, id)["vehicles"],
        serde_json::json!(["Bajaj CT100, TVS KING", "TVS KING"])
    );
}

#[test]
fn f04_br_010_stale_row_version_refuses_a_vehicles_only_update() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let id = new_item(&t, &owner, "stale", vec![model_fit(model_id(&t, "CT100"))]);
    let version = get(&t, &owner, id).row_version;
    let change = |fitments| ItemUpdateRequest {
        id,
        fitments: Some(fitments),
        row_version: Some(version),
        ..Default::default()
    };

    update(&t, &owner, change(vec![])).unwrap();
    let second = update(&t, &owner, change(vec![model_fit(model_id(&t, "KING"))]));
    assert_eq!(code_of(second), ErrorCode::Conflict);
    assert!(get(&t, &owner, id).fitments.is_empty());
}

#[test]
fn f04_ac_008_update_without_vehicles_leaves_them() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let id = new_item(&t, &owner, "ac8", vec![model_fit(model_id(&t, "CT100"))]);
    let before = get(&t, &owner, id);

    let after = update(
        &t,
        &owner,
        ItemUpdateRequest {
            id,
            bin_location: Some("Z-9".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(after.fitments, before.fitments);
    assert_eq!(audit_entries_naming_vehicles(&t, id), 0);
}

fn audit_entries_naming_vehicles(t: &TestApp, id: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM audit_log
             WHERE action = 'item.updated' AND entity_id = ?1
               AND diff_json LIKE '%\"vehicles\"%'",
            [id],
            |r| r.get(0),
        )
    })
}

#[test]
fn f04_ac_009_all_models_replaces_the_single_model() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let (bajaj, ct100) = (brand_id(&t, "Bajaj"), model_id(&t, "CT100"));
    let id = new_item(&t, &owner, "ac9", vec![model_fit(ct100)]);

    let after = update(
        &t,
        &owner,
        ItemUpdateRequest {
            id,
            fitments: Some(vec![model_fit(ct100), all_models(bajaj)]),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(after.fitments.len(), 1);
    assert_eq!(
        search(&t, &owner, Some("Vehicle test ac9"))[0]
            .vehicles
            .as_deref(),
        Some("Bajaj (all models)")
    );
}

#[test]
fn f04_br_007_model_with_another_brand_is_refused() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let mut req = create_req("br7", "Mismatch", cat_id(&t, "CLU"));
    req.fitments = vec![ItemFitmentInput {
        vehicle_brand_id: Some(brand_id(&t, "TVS")),
        vehicle_model_id: Some(model_id(&t, "CT100")),
        is_universal: false,
    }];

    let err = t.app.items_create(&owner, req).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert!(err.details.unwrap().to_string().contains("BRAND_MISMATCH"));
}

#[test]
fn f04_br_008_inactive_vehicle_is_kept_but_not_newly_added() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let (ct100, king) = (model_id(&t, "CT100"), model_id(&t, "KING"));
    let held = new_item(&t, &owner, "br8a", vec![model_fit(ct100)]);
    let other = new_item(&t, &owner, "br8b", vec![]);
    deactivate(&t, &owner, RefKind::VehicleModel, ct100);
    let set = |id, fitments| ItemUpdateRequest {
        id,
        fitments: Some(fitments),
        ..Default::default()
    };

    update(
        &t,
        &owner,
        set(held, vec![model_fit(ct100), model_fit(king)]),
    )
    .unwrap();
    let added = update(&t, &owner, set(other, vec![model_fit(ct100)]));
    assert_eq!(code_of(added), ErrorCode::Validation);

    // A model of a deactivated brand cannot be added either (F03-BR-006).
    deactivate(&t, &owner, RefKind::VehicleBrand, brand_id(&t, "TVS"));
    let hidden = update(&t, &owner, set(other, vec![model_fit(king)]));
    assert_eq!(code_of(hidden), ErrorCode::Validation);
}

#[test]
fn f04_ac_010_inactive_make_stays_editable_but_cannot_be_chosen() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let ngk = make_id(&t, "NGK");
    let mut req = create_req("ac10", "Has NGK", cat_id(&t, "SPK"));
    req.make_id = Some(ngk);
    let held = t.app.items_create(&owner, req).unwrap().item.id;
    let other = new_item(&t, &owner, "ac10b", vec![]);
    deactivate(&t, &owner, RefKind::Make, ngk);

    update(
        &t,
        &owner,
        ItemUpdateRequest {
            id: held,
            make_id: Some(ngk),
            description: Some("Has NGK, edited".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let chosen = update(
        &t,
        &owner,
        ItemUpdateRequest {
            id: other,
            make_id: Some(ngk),
            ..Default::default()
        },
    );
    assert_eq!(code_of(chosen), ErrorCode::Validation);
}

#[test]
fn f04_ac_011_clearing_the_make() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let ngk = make_id(&t, "NGK");
    let mut req = create_req("ac11", "Clear make", cat_id(&t, "SPK"));
    req.make_id = Some(ngk);
    let id = t.app.items_create(&owner, req).unwrap().item.id;

    let both = update(
        &t,
        &owner,
        ItemUpdateRequest {
            id,
            make_id: Some(ngk),
            clear_make: true,
            ..Default::default()
        },
    );
    assert_eq!(code_of(both), ErrorCode::Validation);

    let after = update(
        &t,
        &owner,
        ItemUpdateRequest {
            id,
            clear_make: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(after.make_id, None);
    assert_eq!(audit_diff(&t, id)["make"], serde_json::json!(["NGK", null]));
}

#[test]
fn f04_br_011_suggested_code_has_no_vehicle_letter_when_vehicles_are_off() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let cat = cat_id(&t, "CLU");
    let suggest = || {
        t.app
            .items_suggest_code(
                &owner,
                ItemSuggestCodeRequest {
                    category_id: cat,
                    vehicle_type: ItemCodeType::G,
                    vehicle_model_id: None,
                },
            )
            .unwrap()
            .code
    };
    let set_vehicles = |on: bool| {
        t.app
            .settings_update(
                &owner,
                SettingsUpdateRequest {
                    values: vec![SettingValue {
                        key: "modules.vehicles".into(),
                        value: serde_json::json!(on),
                    }],
                },
            )
            .unwrap();
    };
    assert!(suggest().starts_with("GCLU "), "on by default");

    set_vehicles(false);
    let code = suggest();
    assert!(code.starts_with("CLU "), "{code}");
    // An item saved without a code takes the same suggestion, and the next one follows it.
    let created = t
        .app
        .items_create(&owner, create_req("br11", "Plain item", cat))
        .unwrap();
    assert_eq!(created.item.code, code);
    let next = suggest();
    assert!(next.starts_with("CLU "), "{next}");
    assert_ne!(next, code);

    set_vehicles(true);
    assert!(suggest().starts_with("GCLU "));
}
