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

fn vehicle_brand_named(t: &TestApp, owner: &Ctx, id: &str, name: &str) -> RefEntry {
    create(t, owner, RefKind::VehicleBrand, id, named(name)).unwrap()
}

fn model_in(t: &TestApp, owner: &Ctx, id: &str, brand: i64, name: &str) -> RefEntry {
    create(
        t,
        owner,
        RefKind::VehicleModel,
        id,
        RefFields {
            name: name.into(),
            brand_id: Some(brand),
            vehicle_type: Some(VehicleType::M),
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn f03_fr_004_brand_merge_with_same_model_name_is_a_conflict_with_details() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let a = vehicle_brand_named(&t, &owner, "b-a", "Zeta Motors");
    let b = vehicle_brand_named(&t, &owner, "b-b", "Zeta Cycles");
    model_in(&t, &owner, "m-a1", a.id.unwrap(), "Pulse 150");
    model_in(&t, &owner, "m-a2", a.id.unwrap(), "Unique A");
    model_in(&t, &owner, "m-b1", b.id.unwrap(), "pulse-150");

    let err = t
        .app
        .refdata_merge(
            &owner,
            RefdataMergeRequest {
                kind: RefKind::VehicleBrand,
                source: key(a.id),
                target: key(b.id),
            },
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    let details = err.details.unwrap();
    assert_eq!(details["reason"], "NAME_COLLISION");
    assert_eq!(details["names"], serde_json::json!(["PULSE 150"]));
    // Nothing moved, the source is still active.
    let models_of_a: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM vehicle_models WHERE brand_id = ?1",
            [a.id.unwrap()],
            |r| r.get(0),
        )
    });
    assert_eq!(models_of_a, 2);
    assert!(find(&t, &owner, RefKind::VehicleBrand, "Zeta Motors").is_active);
}

#[test]
fn f03_br_003_cross_brand_model_merge_is_refused_and_moves_nothing() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let a = vehicle_brand_named(&t, &owner, "b-ma", "Brand Alpha");
    let b = vehicle_brand_named(&t, &owner, "b-mb", "Brand Beta");
    let (aid, bid) = (a.id.unwrap(), b.id.unwrap());
    let src = model_in(&t, &owner, "m-ca", aid, "Carry").id.unwrap();
    let dst = model_in(&t, &owner, "m-cb", bid, "Carry Two").id.unwrap();
    let item: i64 =
        t.sql(|c| c.query_row("SELECT id FROM items ORDER BY id LIMIT 1", [], |r| r.get(0)));
    t.sql(|c| {
        c.execute(
            "INSERT INTO item_fitments (item_id, vehicle_brand_id, vehicle_model_id)
             VALUES (?1, ?2, ?3)",
            rusqlite::params![item, aid, src],
        )?;
        Ok(())
    });

    let err = t
        .app
        .refdata_merge(
            &owner,
            RefdataMergeRequest {
                kind: RefKind::VehicleModel,
                source: key(Some(src)),
                target: key(Some(dst)),
            },
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(err.details.unwrap()["reason"], "BRAND_MISMATCH");
    // The fitment keeps its original brand and model; the source stays active.
    let (brand, model): (i64, i64) = t.sql(|c| {
        c.query_row(
            "SELECT vehicle_brand_id, vehicle_model_id FROM item_fitments WHERE item_id = ?1",
            [item],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!((brand, model), (aid, src));
    assert!(find(&t, &owner, RefKind::VehicleModel, "CARRY").is_active);
}

#[test]
fn f03_fr_004_model_merge_does_not_duplicate_fitments() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let brand = vehicle_brand_named(&t, &owner, "b-x", "Merge Brand");
    let bid = brand.id.unwrap();
    let src = model_in(&t, &owner, "m-src", bid, "Old Name").id.unwrap();
    let dst = model_in(&t, &owner, "m-dst", bid, "New Name").id.unwrap();
    let ids: Vec<i64> = t.sql(|c| {
        let mut s = c.prepare("SELECT id FROM items ORDER BY id LIMIT 3")?;
        s.query_map([], |r| r.get(0))?.collect()
    });
    // item 0 fits both models, item 1 only the source, item 2 only the target.
    t.sql(|c| {
        for (item, model) in [(ids[0], src), (ids[0], dst), (ids[1], src), (ids[2], dst)] {
            c.execute(
                "INSERT INTO item_fitments (item_id, vehicle_brand_id, vehicle_model_id)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![item, bid, model],
            )?;
        }
        Ok(())
    });

    let res = t
        .app
        .refdata_merge(
            &owner,
            RefdataMergeRequest {
                kind: RefKind::VehicleModel,
                source: key(Some(src)),
                target: key(Some(dst)),
            },
        )
        .unwrap();
    // Item 0's source fitment was dropped (it already fitted the target); the
    // other source fitment moved. The drop is reported, not silent.
    assert_eq!(res.duplicate_fitments_removed, 1);
    assert_eq!(res.moved.total, 1);
    let summary: String = t.sql(|c| {
        c.query_row(
            "SELECT summary FROM audit_log WHERE action = 'refdata.merged'
             ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
    });
    assert!(
        summary.contains("1 duplicate fitment(s) removed"),
        "{summary}"
    );

    let per_item: Vec<(i64, i64)> = t.sql(|c| {
        let mut s = c.prepare(
            "SELECT item_id, count(*) FROM item_fitments
             WHERE vehicle_model_id = ?1 GROUP BY item_id ORDER BY item_id",
        )?;
        s.query_map([dst], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    });
    assert_eq!(per_item, [(ids[0], 1), (ids[1], 1), (ids[2], 1)]);
    let left_on_source: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM item_fitments WHERE vehicle_model_id = ?1",
            [src],
            |r| r.get(0),
        )
    });
    assert_eq!(left_on_source, 0);
    sl_testkit::assert_integrity(&t.db).unwrap();
}

// ── Reactivate, brand move, short code, permission (F03-AC-004…009) ──────────

fn entry_key(kind: RefKind, id: Option<i64>) -> RefdataKeyRequest {
    RefdataKeyRequest { kind, key: key(id) }
}

#[test]
fn f03_ac_004_duplicate_of_inactive_entry_can_be_reactivated() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let ngk = find(&t, &owner, RefKind::Make, "NGK");
    let id = ngk.id.unwrap();
    let items = items_with(&t, "make_id", id);
    t.app
        .refdata_deactivate(&owner, entry_key(RefKind::Make, ngk.id))
        .unwrap();

    let err = create(&t, &owner, RefKind::Make, "ngk-again", named("ngk")).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    let details = err.details.unwrap();
    assert_eq!(details["reason"], "DUPLICATE");
    assert_eq!(details["existing"]["id"], id);
    assert_eq!(details["existing"]["is_active"], false);

    let back = t
        .app
        .refdata_reactivate(&owner, entry_key(RefKind::Make, ngk.id))
        .unwrap();
    assert!(back.is_active);
    assert_eq!(back.name, "NGK");
    assert!(
        list(&t, &owner, RefKind::Make, false)
            .iter()
            .any(|e| e.id == ngk.id)
    );
    assert_eq!(items_with(&t, "make_id", id), items);
    let audited: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM audit_log WHERE action = 'refdata.reactivated'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(audited, 1);
}

#[test]
fn f03_ac_005_moving_a_model_to_another_brand_rebrands_its_fitments() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let tvs = find(&t, &owner, RefKind::VehicleBrand, "TVS").id.unwrap();
    let bajaj = find(&t, &owner, RefKind::VehicleBrand, "Bajaj").id.unwrap();
    let model = model_in(&t, &owner, "m-move", tvs, "Zest").id.unwrap();
    let items: Vec<i64> = t.sql(|c| {
        let mut stmt = c.prepare("SELECT id FROM items ORDER BY id LIMIT 3")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect()
    });
    for item in &items {
        t.sql(|c| {
            c.execute("DELETE FROM item_fitments WHERE item_id = ?1", [item])?;
            c.execute(
                "INSERT INTO item_fitments (item_id, vehicle_brand_id, vehicle_model_id)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![item, tvs, model],
            )
        });
    }

    t.app
        .refdata_update(
            &owner,
            RefdataUpdateRequest {
                kind: RefKind::VehicleModel,
                key: key(Some(model)),
                fields: RefFields {
                    name: "Zest".into(),
                    brand_id: Some(bajaj),
                    vehicle_type: Some(VehicleType::M),
                    ..Default::default()
                },
                row_version: None,
            },
        )
        .unwrap();

    let rebranded: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM item_fitments
             WHERE vehicle_model_id = ?1 AND vehicle_brand_id = ?2",
            [model, bajaj],
            |r| r.get(0),
        )
    });
    assert_eq!(rebranded, 3);
    let indexed: Vec<String> = t.sql(|c| {
        let mut stmt = c.prepare("SELECT vehicles FROM items_fts WHERE rowid IN (?1, ?2, ?3)")?;
        let rows = stmt.query_map([items[0], items[1], items[2]], |r| r.get(0))?;
        rows.collect()
    });
    assert_eq!(indexed, vec!["Bajaj ZEST"; 3]);
    let diff: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log WHERE action = 'refdata.updated'
             ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
    });
    let diff: serde_json::Value = serde_json::from_str(&diff).unwrap();
    assert_eq!(diff["brand"], serde_json::json!(["TVS", "Bajaj"]));
    assert_eq!(diff["fitments_changed"], 3);
}

#[test]
fn f03_ac_008_repeated_category_short_code_names_the_holder() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let fields = RefFields {
        name: "Brake fluids".into(),
        short_code: Some("brk".into()),
        ..Default::default()
    };

    let err = create(&t, &owner, RefKind::Category, "brk2", fields).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert!(err.message.contains("BRAKES"), "{}", err.message);
    let details = err.details.unwrap();
    assert_eq!(details["field"], "short_code");
    assert_eq!(details["existing"]["name"], "BRAKES");
}

#[test]
fn f03_ac_009_cashier_cannot_write_reference_lists() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH9", "CASHIER", "1111");
    let cashier = t.login("CASH9", "1111").unwrap();
    let ngk = find(&t, &owner, RefKind::Make, "NGK").id;
    let other = find(&t, &owner, RefKind::Make, "MOTUL").id;

    let codes = [
        code_of(create(&t, &cashier, RefKind::Make, "c9", named("X MAKE"))),
        code_of(t.app.refdata_update(
            &cashier,
            RefdataUpdateRequest {
                kind: RefKind::Make,
                key: key(ngk),
                fields: named("NGK 2"),
                row_version: None,
            },
        )),
        code_of(
            t.app
                .refdata_deactivate(&cashier, entry_key(RefKind::Make, ngk)),
        ),
        code_of(
            t.app
                .refdata_reactivate(&cashier, entry_key(RefKind::Make, ngk)),
        ),
        code_of(
            t.app
                .refdata_delete(&cashier, entry_key(RefKind::Make, ngk)),
        ),
        code_of(t.app.refdata_merge(
            &cashier,
            RefdataMergeRequest {
                kind: RefKind::Make,
                source: key(ngk),
                target: key(other),
            },
        )),
    ];
    assert_eq!(codes, [ErrorCode::Forbidden; 6]);
}

/// The vehicles of an item as `(brand, model)`.
fn fitments_of(t: &TestApp, item: i64) -> Vec<(i64, Option<i64>)> {
    t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT vehicle_brand_id, vehicle_model_id FROM item_fitments
             WHERE item_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([item], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    })
}

/// Give the first item exactly these vehicles.
fn fit_first_item(t: &TestApp, rows: &[(i64, Option<i64>)]) -> i64 {
    let item: i64 = t.sql(|c| c.query_row("SELECT min(id) FROM items", [], |r| r.get(0)));
    t.sql(|c| c.execute("DELETE FROM item_fitments WHERE item_id = ?1", [item]));
    for (brand, model) in rows {
        t.sql(|c| {
            c.execute(
                "INSERT INTO item_fitments (item_id, vehicle_brand_id, vehicle_model_id)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![item, brand, model],
            )
        });
    }
    item
}

#[test]
fn f04_br_006_moving_a_model_drops_it_where_all_models_are_fitted() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let from = vehicle_brand_named(&t, &owner, "b-from", "Zeta Motors")
        .id
        .unwrap();
    let to = vehicle_brand_named(&t, &owner, "b-to", "Omega Cycles")
        .id
        .unwrap();
    let model = model_in(&t, &owner, "m-cover", from, "Zest").id.unwrap();
    let item = fit_first_item(&t, &[(to, None), (from, Some(model))]);

    t.app
        .refdata_update(
            &owner,
            RefdataUpdateRequest {
                kind: RefKind::VehicleModel,
                key: key(Some(model)),
                fields: RefFields {
                    name: "Zest".into(),
                    brand_id: Some(to),
                    vehicle_type: Some(VehicleType::M),
                    ..Default::default()
                },
                row_version: None,
            },
        )
        .unwrap();

    assert_eq!(fitments_of(&t, item), vec![(to, None)]);
}

#[test]
fn f04_br_006_merging_brands_drops_models_covered_by_all_models() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let from = vehicle_brand_named(&t, &owner, "b-from", "Zeta Motors")
        .id
        .unwrap();
    let to = vehicle_brand_named(&t, &owner, "b-to", "Omega Cycles")
        .id
        .unwrap();
    let model = model_in(&t, &owner, "m-merge", from, "Zest").id.unwrap();
    let item = fit_first_item(&t, &[(to, None), (from, Some(model))]);

    let merged = t
        .app
        .refdata_merge(
            &owner,
            RefdataMergeRequest {
                kind: RefKind::VehicleBrand,
                source: key(Some(from)),
                target: key(Some(to)),
            },
        )
        .unwrap();

    assert_eq!(merged.duplicate_fitments_removed, 1);
    assert_eq!(fitments_of(&t, item), vec![(to, None)]);
}

fn bank(t: &TestApp, ctx: &Ctx, id: &str, code: &str, name: &str) -> i64 {
    let fields = RefFields {
        name: name.into(),
        code: Some(code.into()),
        ..Default::default()
    };
    create(t, ctx, RefKind::Bank, id, fields)
        .unwrap()
        .id
        .unwrap()
}

#[test]
fn f03_br_008_a_bank_with_an_account_is_not_deleted_and_merges_with_it() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let used = bank(&t, &owner, "bank-a", "TESTA", "Test Bank A");
    let target = bank(&t, &owner, "bank-b", "TESTB", "Test Bank B");
    let inserted = t.sql(|c| {
        c.execute(
            "INSERT INTO bank_accounts (name, bank_id, account_no, gl_account_id,
                                        created_at, created_by)
             SELECT 'Test account', ?1, '1', id, '2026-01-01T00:00:00Z', 1 FROM gl_accounts
             WHERE id NOT IN (SELECT gl_account_id FROM bank_accounts) ORDER BY id LIMIT 1",
            [used],
        )
    });
    assert_eq!(inserted, 1);

    let refused = t.app.refdata_delete(
        &owner,
        RefdataKeyRequest {
            kind: RefKind::Bank,
            key: key(Some(used)),
        },
    );
    assert_eq!(code_of(refused), ErrorCode::Conflict);

    let merged = t
        .app
        .refdata_merge(
            &owner,
            RefdataMergeRequest {
                kind: RefKind::Bank,
                source: key(Some(used)),
                target: key(Some(target)),
            },
        )
        .unwrap();
    assert_eq!(merged.moved.total, 1);
}
