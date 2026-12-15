//! F03 reference lists at service level, on the seeded fixture.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    RefEntry, RefFields, RefKey, RefKind, RefdataCreateRequest, RefdataKeyRequest,
    RefdataListRequest, RefdataMergeRequest, RefdataUpdateRequest, VehicleType,
};
use sl_testkit::TestApp;

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn list(t: &TestApp, ctx: &Ctx, kind: RefKind, inactive: bool) -> Vec<RefEntry> {
    t.app
        .refdata_list(
            ctx,
            RefdataListRequest {
                kind,
                query: None,
                include_inactive: Some(inactive),
            },
        )
        .unwrap()
        .entries
}

fn find(t: &TestApp, ctx: &Ctx, kind: RefKind, name: &str) -> RefEntry {
    list(t, ctx, kind, true)
        .into_iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in {kind:?}"))
}

fn create(
    t: &TestApp,
    ctx: &Ctx,
    kind: RefKind,
    id: &str,
    fields: RefFields,
) -> sl_app::AppResult<RefEntry> {
    t.app.refdata_create(
        ctx,
        RefdataCreateRequest {
            client_request_id: id.into(),
            kind,
            fields,
        },
    )
}

fn named(name: &str) -> RefFields {
    RefFields {
        name: name.into(),
        ..Default::default()
    }
}

fn key(id: Option<i64>) -> RefKey {
    RefKey { id, code: None }
}

fn items_with(t: &TestApp, col: &str, id: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            &format!("SELECT count(*) FROM items WHERE {col} = ?1"),
            [id],
            |r| r.get(0),
        )
    })
}

#[test]
fn f03_ac_001_rename_category_shows_on_items() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let brakes = find(&t, &owner, RefKind::Category, "BRAKES");
    let id = brakes.id.unwrap();
    let n = items_with(&t, "category_id", id);
    assert!(n > 0);

    let renamed = t
        .app
        .refdata_update(
            &owner,
            RefdataUpdateRequest {
                kind: RefKind::Category,
                key: key(Some(id)),
                fields: RefFields {
                    name: "brake parts".into(),
                    short_code: brakes.short_code.clone(),
                    default_margin_bp: brakes.default_margin_bp,
                    ..Default::default()
                },
                row_version: brakes.row_version,
            },
        )
        .unwrap();
    assert_eq!(renamed.name, "BRAKE PARTS", "F03-BR-001 upper-case");

    let shown: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM items i JOIN categories c ON c.id = i.category_id
             WHERE c.name = 'BRAKE PARTS'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(shown, n);
    // The search index shows the new name too.
    let found = t.sql(|c| {
        sl_infra_sqlite::fts::search(c, "brake parts", 500)
            .map_err(|_| rusqlite::Error::InvalidQuery)
    });
    assert_eq!(i64::try_from(found.len()).unwrap(), n);
    let audit: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log WHERE action = 'refdata.updated'",
            [],
            |r| r.get(0),
        )
    });
    assert!(audit.contains("BRAKE PARTS"), "{audit}");
}

#[test]
fn f03_ac_002_make_in_use_not_deleted() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let make_id: i64 = t.sql(|c| {
        c.query_row(
            "SELECT make_id FROM items WHERE make_id IS NOT NULL LIMIT 1",
            [],
            |r| r.get(0),
        )
    });
    let before = items_with(&t, "make_id", make_id);
    let req = RefdataKeyRequest {
        kind: RefKind::Make,
        key: key(Some(make_id)),
    };

    let usage = t.app.refdata_usage(&owner, req.clone()).unwrap();
    assert_eq!(usage.total, before);
    let err = t.app.refdata_delete(&owner, req.clone()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(err.details.unwrap()["reason"], "IN_USE");

    // Deactivated: hidden from pick-lists, still on the items.
    let off = t.app.refdata_deactivate(&owner, req).unwrap();
    assert!(!off.is_active);
    assert!(
        list(&t, &owner, RefKind::Make, false)
            .iter()
            .all(|e| e.id != Some(make_id))
    );
    assert!(
        list(&t, &owner, RefKind::Make, true)
            .iter()
            .any(|e| e.id == Some(make_id))
    );
    assert_eq!(items_with(&t, "make_id", make_id), before);

    // An unused make can be deleted.
    let fresh = create(&t, &owner, RefKind::Make, "m1", named("Unused Make")).unwrap();
    t.app
        .refdata_delete(
            &owner,
            RefdataKeyRequest {
                kind: RefKind::Make,
                key: key(fresh.id),
            },
        )
        .unwrap();
    assert!(
        list(&t, &owner, RefKind::Make, true)
            .iter()
            .all(|e| e.id != fresh.id)
    );
}

#[test]
fn f03_ac_003_merge_moves_items() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let source = find(&t, &owner, RefKind::Category, "BRAKES");
    let sid = source.id.unwrap();
    let moved_items = items_with(&t, "category_id", sid);
    let target = create(&t, &owner, RefKind::Category, "c1", named("Braking System")).unwrap();
    let tid = target.id.unwrap();

    let res = t
        .app
        .refdata_merge(
            &owner,
            RefdataMergeRequest {
                kind: RefKind::Category,
                source: key(Some(sid)),
                target: key(Some(tid)),
            },
        )
        .unwrap();
    assert_eq!(res.moved.total, moved_items);
    assert_eq!(items_with(&t, "category_id", sid), 0);
    assert_eq!(items_with(&t, "category_id", tid), moved_items);
    assert!(!find(&t, &owner, RefKind::Category, "BRAKES").is_active);

    let summary: String = t.sql(|c| {
        c.query_row(
            "SELECT summary FROM audit_log WHERE action = 'refdata.merged'",
            [],
            |r| r.get(0),
        )
    });
    assert!(summary.contains("BRAKING SYSTEM"), "{summary}");
    sl_testkit::assert_integrity(&t.db).unwrap();
}

#[test]
fn f03_fr_005_duplicate_name_ignoring_case_space_punctuation_refused() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let make = list(&t, &owner, RefKind::Make, true).remove(0);
    let messy = make.name.to_lowercase().replace(' ', "-");
    let err = create(&t, &owner, RefKind::Make, "m-dup", named(&messy)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(err.details.unwrap()["existing"]["id"], make.id.unwrap());

    // F03-BR-002: a model name is unique within its brand only.
    let model = list(&t, &owner, RefKind::VehicleModel, true).remove(0);
    let other_brand = list(&t, &owner, RefKind::VehicleBrand, true)
        .into_iter()
        .find(|b| b.id != model.brand_id)
        .unwrap();
    let fields = |brand: Option<i64>| RefFields {
        name: model.name.clone(),
        brand_id: brand,
        vehicle_type: Some(VehicleType::M),
        ..Default::default()
    };
    assert_eq!(
        code_of(create(
            &t,
            &owner,
            RefKind::VehicleModel,
            "vm1",
            fields(model.brand_id)
        )),
        ErrorCode::Conflict
    );
    assert!(
        create(
            &t,
            &owner,
            RefKind::VehicleModel,
            "vm2",
            fields(other_brand.id)
        )
        .is_ok()
    );
}

#[test]
fn f03_fr_001_units_and_field_rules() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    // Everyone reads; only item maintainers edit.
    assert!(!list(&t, &cashier, RefKind::Unit, false).is_empty());
    assert_eq!(
        code_of(create(&t, &cashier, RefKind::Make, "x", named("New Make"))),
        ErrorCode::Forbidden
    );

    let unit = create(
        &t,
        &owner,
        RefKind::Unit,
        "u1",
        RefFields {
            name: "Box".into(),
            code: Some("box".into()),
            allows_decimal: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((unit.code.as_deref(), unit.id), (Some("BOX"), None));
    // Fields that do not belong to the list are refused.
    let wrong = create(
        &t,
        &owner,
        RefKind::Make,
        "m2",
        RefFields {
            name: "Make With Parent".into(),
            parent_id: Some(1),
            ..Default::default()
        },
    );
    assert_eq!(code_of(wrong), ErrorCode::Validation);
    // Search by name key.
    let found = t
        .app
        .refdata_list(
            &owner,
            RefdataListRequest {
                kind: RefKind::Unit,
                query: Some("bo".into()),
                include_inactive: None,
            },
        )
        .unwrap()
        .entries;
    assert_eq!(found.len(), 1);
}
