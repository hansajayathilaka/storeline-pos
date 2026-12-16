//! F14 label sources (stock count, price change report), template create and versioning,
//! the decode helper and the price code key, at service level (in-memory DB, fixed clock).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;
use sl_app::AppError;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CountLineInput, CountMode, CountScope, Empty, ItemUpdateRequest, LabelItemQty,
    LabelTemplateCreateRequest, LabelTemplateKind, LabelTemplateUpdateRequest, LabelsDecodeRequest,
    LabelsJobFromCountLine, LabelsJobFromCountRequest, LabelsJobFromItemsRequest,
    LabelsJobFromPriceChangeRequest, SettingValue, SettingsUpdateRequest,
    StockCountAddLinesRequest, StockCountCreateRequest, StockCountIdRequest, StockCountListRequest,
    StockCountPostRequest, UncountedMode,
};
use sl_testkit::TestApp;

const DOT_MATRIX: i64 = 1;
const A4_SHEET: i64 = 2;
const PRICE_CODE_KEY: &str = "labels.price_code_key";

fn code_of<T: std::fmt::Debug>(r: Result<T, AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn stock_items(t: &TestApp, n: i64) -> Vec<i64> {
    t.sql(|c| {
        let mut stmt = c.prepare("SELECT id FROM items WHERE is_stock = 1 ORDER BY id LIMIT ?1")?;
        let ids = stmt
            .query_map([n], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(ids)
    })
}

/// A stock count of `items` (item id, counted thousandths), posted or left as a draft.
fn count_of(t: &TestApp, owner: &sl_app::Ctx, items: &[(i64, i64)], post: bool, tag: &str) -> i64 {
    let created = t
        .app
        .stock_count_create(
            owner,
            StockCountCreateRequest {
                client_request_id: format!("cnt-{tag}"),
                mode: CountMode::Normal,
                scope: CountScope {
                    item_ids: items.iter().map(|(id, _)| *id).collect(),
                    ..CountScope::default()
                },
                business_date: Some("2026-12-15".into()),
                note: None,
            },
        )
        .unwrap();
    let count = created.count.id;
    t.app
        .stock_count_add_lines(
            owner,
            StockCountAddLinesRequest {
                count_id: count,
                lines: items
                    .iter()
                    .map(|(item_id, counted)| CountLineInput {
                        item_id: *item_id,
                        counted_qty: *counted,
                        unit_cost: None,
                        note: None,
                        approval_token: None,
                    })
                    .collect(),
            },
        )
        .unwrap();
    if post {
        t.app
            .stock_count_post(
                owner,
                StockCountPostRequest {
                    client_request_id: format!("post-{tag}"),
                    count_id: count,
                    uncounted: UncountedMode::Keep,
                    acknowledged_warnings: vec![],
                    business_date: None,
                },
            )
            .unwrap();
    }
    count
}

fn count_job_req(tag: &str, count_id: i64, template_id: i64) -> LabelsJobFromCountRequest {
    LabelsJobFromCountRequest {
        client_request_id: format!("cj-{tag}"),
        count_id,
        template_id,
        lines: None,
        start_position: None,
    }
}

fn set_price(t: &TestApp, owner: &sl_app::Ctx, item: i64, price: i64) {
    t.app
        .items_update(
            owner,
            ItemUpdateRequest {
                id: item,
                selling_price: Some(price),
                ..Default::default()
            },
        )
        .unwrap();
}

fn price_req(tag: &str, from: &str, to: &str, qty: Option<i64>) -> LabelsJobFromPriceChangeRequest {
    LabelsJobFromPriceChangeRequest {
        client_request_id: format!("pc-{tag}"),
        template_id: DOT_MATRIX,
        from: from.into(),
        to: to.into(),
        qty_per_item: qty,
        start_position: None,
    }
}

#[test]
fn f14_fr_001_count_job_takes_counted_whole_units_of_a_posted_count() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let items = stock_items(&t, 2);
    // 3.5 units of the first item (a fraction is dropped), nothing of the second.
    let count = count_of(
        &t,
        &owner,
        &[(items[0], 3_500), (items[1], 0)],
        true,
        "posted",
    );

    let job = t
        .app
        .labels_job_from_count(&owner, count_job_req("posted", count, DOT_MATRIX))
        .unwrap();
    assert_eq!(job.source_type, "STOCK_COUNT");
    assert_eq!(job.source_id, Some(count));
    assert_eq!(job.total_labels, 3);
    assert_eq!(
        job.lines.len(),
        1,
        "a line under one whole unit is left out"
    );
    assert_eq!(job.lines[0].item_id, items[0]);
    assert_eq!(job.lines[0].qty, 3);
}

#[test]
fn f14_fr_001_count_job_refused_for_a_draft_count() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let items = stock_items(&t, 1);
    let draft = count_of(&t, &owner, &[(items[0], 2_000)], false, "draft");
    assert_eq!(
        code_of(
            t.app
                .labels_job_from_count(&owner, count_job_req("draft", draft, DOT_MATRIX))
        ),
        ErrorCode::Conflict
    );
}

#[test]
fn f14_fr_001_count_job_overrides_quantities_and_zero_leaves_a_line_out() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let items = stock_items(&t, 2);
    let count = count_of(
        &t,
        &owner,
        &[(items[0], 3_000), (items[1], 2_000)],
        true,
        "ovr",
    );
    let detail = t
        .app
        .stock_count_get(&owner, StockCountIdRequest { count_id: count })
        .unwrap();
    let first_line = detail
        .lines
        .iter()
        .find(|l| l.item_id == items[0])
        .unwrap()
        .line_no;
    let second_line = detail
        .lines
        .iter()
        .find(|l| l.item_id == items[1])
        .unwrap()
        .line_no;

    let mut req = count_job_req("ovr", count, DOT_MATRIX);
    req.lines = Some(vec![
        LabelsJobFromCountLine {
            line_no: first_line,
            qty: 5,
        },
        LabelsJobFromCountLine {
            line_no: second_line,
            qty: 0,
        },
    ]);
    let job = t.app.labels_job_from_count(&owner, req).unwrap();
    assert_eq!(job.lines.len(), 1);
    assert_eq!(job.lines[0].qty, 5);
    assert_eq!(job.total_labels, 5);

    // A line number the count does not have is refused.
    let mut bad = count_job_req("ovr-bad", count, DOT_MATRIX);
    bad.lines = Some(vec![LabelsJobFromCountLine {
        line_no: 99,
        qty: 1,
    }]);
    assert_eq!(
        code_of(t.app.labels_job_from_count(&owner, bad)),
        ErrorCode::Validation
    );
}

#[test]
fn f14_fr_009_count_line_above_one_thousand_labels_is_refused() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let items = stock_items(&t, 1);
    // 1,500 whole units: the default line is over the cap, so the job is refused.
    let count = count_of(&t, &owner, &[(items[0], 1_500_000)], true, "big");
    assert_eq!(
        code_of(
            t.app
                .labels_job_from_count(&owner, count_job_req("big", count, DOT_MATRIX))
        ),
        ErrorCode::Validation
    );
}

#[test]
fn f14_fr_001_price_change_job_lists_each_changed_item_once() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let items = stock_items(&t, 2);
    // Two manual selling price edits on one item in the same period, one on the other.
    set_price(&t, &owner, items[0], 123_400);
    set_price(&t, &owner, items[0], 125_000);
    set_price(&t, &owner, items[1], 98_000);

    let job = t
        .app
        .labels_job_from_price_change(
            &owner,
            price_req("dec", "2026-12-01", "2026-12-31", Some(2)),
        )
        .unwrap();
    assert_eq!(job.source_type, "PRICE_CHANGE");
    assert_eq!(job.source_id, None);
    let first = job.lines.iter().filter(|l| l.item_id == items[0]).count();
    assert_eq!(first, 1, "an item changed twice is listed once");
    assert!(job.lines.iter().all(|l| l.qty == 2));
    assert_eq!(job.total_labels, 2 * job.lines.len() as i64);
}

#[test]
fn f14_fr_001_price_change_job_refuses_an_empty_or_reversed_period() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let items = stock_items(&t, 1);
    set_price(&t, &owner, items[0], 110_000);

    // A period with no changes.
    assert_eq!(
        code_of(t.app.labels_job_from_price_change(
            &owner,
            price_req("none", "2040-01-01", "2040-01-31", None),
        )),
        ErrorCode::Validation
    );
    // The end before the start.
    assert_eq!(
        code_of(t.app.labels_job_from_price_change(
            &owner,
            price_req("rev", "2026-12-31", "2026-12-01", None),
        )),
        ErrorCode::Validation
    );
    // A date that is not a date.
    assert_eq!(
        code_of(t.app.labels_job_from_price_change(
            &owner,
            price_req("bad", "2026-13-01", "2026-12-31", None),
        )),
        ErrorCode::Validation
    );
}

#[test]
fn f14_fr_007_barcode_template_generates_an_internal_barcode_for_items_without_one() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item: i64 = t.sql(|c| {
        c.query_row(
            "SELECT i.id FROM items i LEFT JOIN item_barcodes b ON b.item_id = i.id
             WHERE b.id IS NULL AND i.is_stock = 1 ORDER BY i.id LIMIT 1",
            [],
            |r| r.get(0),
        )
    });
    let barcodes = |t: &TestApp| -> i64 {
        t.sql(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM item_barcodes WHERE item_id = ?1",
                [item],
                |r| r.get(0),
            )
        })
    };
    assert_eq!(barcodes(&t), 0);

    // Dot-matrix tags are text only (F14-BR-003): no barcode is made.
    t.app
        .labels_job_from_items(
            &owner,
            LabelsJobFromItemsRequest {
                client_request_id: "tag-job".into(),
                template_id: DOT_MATRIX,
                items: vec![LabelItemQty {
                    item_id: item,
                    qty: 1,
                }],
                source_type: None,
                source_id: None,
            },
        )
        .unwrap();
    assert_eq!(barcodes(&t), 0);

    // A barcode template gets one internal EAN-13, kept for the next label.
    let job = t
        .app
        .labels_job_from_items(
            &owner,
            LabelsJobFromItemsRequest {
                client_request_id: "a4-job".into(),
                template_id: A4_SHEET,
                items: vec![LabelItemQty {
                    item_id: item,
                    qty: 1,
                }],
                source_type: None,
                source_id: None,
            },
        )
        .unwrap();
    assert_eq!(barcodes(&t), 1);
    let (source, code): (String, String) = t.sql(|c| {
        c.query_row(
            "SELECT b.kind, b.barcode FROM item_barcodes b WHERE b.item_id = ?1",
            [item],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(source, "INTERNAL");
    assert_eq!(code.len(), 13, "an EAN-13");
    let printed: String = t.sql(|c| {
        c.query_row(
            "SELECT printed_values_json FROM label_job_lines WHERE job_id = ?1",
            [job.id],
            |r| r.get(0),
        )
    });
    assert!(
        printed.contains(&code),
        "the printed line carries the new barcode"
    );

    // A second job reuses it; no new barcode row.
    t.app
        .labels_job_from_items(
            &owner,
            LabelsJobFromItemsRequest {
                client_request_id: "a4-job-2".into(),
                template_id: A4_SHEET,
                items: vec![LabelItemQty {
                    item_id: item,
                    qty: 1,
                }],
                source_type: None,
                source_id: None,
            },
        )
        .unwrap();
    assert_eq!(barcodes(&t), 1);
}

#[test]
fn f14_fr_012_template_create_fills_layout_defaults_and_refuses_bad_layouts() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let created = t
        .app
        .label_templates_create(
            &owner,
            LabelTemplateCreateRequest {
                client_request_id: "tpl-create".into(),
                name: "  Small tags  ".into(),
                kind: LabelTemplateKind::DotMatrix,
                layout: Some(json!({ "tags_across": 4 })),
                is_default: None,
            },
        )
        .unwrap();
    assert_eq!(created.name, "Small tags", "the name is trimmed");
    assert!(!created.is_builtin);
    assert_eq!(created.version, 1);
    assert_eq!(created.layout["tags_across"], json!(4));
    assert_eq!(
        created.layout["positions_per_sheet"],
        json!(55),
        "a missing key is defaulted"
    );
    assert_eq!(created.layout["lines_per_tag"], json!(4));

    // Same request id replays the first result.
    let replay = t
        .app
        .label_templates_create(
            &owner,
            LabelTemplateCreateRequest {
                client_request_id: "tpl-create".into(),
                name: "Other name".into(),
                kind: LabelTemplateKind::DotMatrix,
                layout: None,
                is_default: None,
            },
        )
        .unwrap();
    assert_eq!(replay.id, created.id);

    // A duplicate name, an empty name, an unknown key, an out-of-range value, a field the
    // renderer does not draw.
    let base = |name: &str, kind: LabelTemplateKind, layout: serde_json::Value| {
        LabelTemplateCreateRequest {
            client_request_id: format!("tpl-{name}-{layout}"),
            name: name.into(),
            kind,
            layout: Some(layout),
            is_default: None,
        }
    };
    assert_eq!(
        code_of(t.app.label_templates_create(
            &owner,
            base("Small tags", LabelTemplateKind::DotMatrix, json!({}))
        )),
        ErrorCode::Conflict
    );
    assert_eq!(
        code_of(
            t.app.label_templates_create(
                &owner,
                base("   ", LabelTemplateKind::DotMatrix, json!({}))
            )
        ),
        ErrorCode::Validation
    );
    assert_eq!(
        code_of(t.app.label_templates_create(
            &owner,
            base(
                "Typo",
                LabelTemplateKind::DotMatrix,
                json!({ "tags_acros": 4 })
            )
        )),
        ErrorCode::Validation
    );
    assert_eq!(
        code_of(t.app.label_templates_create(
            &owner,
            base("Rows", LabelTemplateKind::A4Sheet, json!({ "rows": 0 }))
        )),
        ErrorCode::Validation
    );
    assert_eq!(
        code_of(t.app.label_templates_create(
            &owner,
            base(
                "Price",
                LabelTemplateKind::Thermal,
                json!({ "fields": ["cost"] })
            )
        )),
        ErrorCode::Validation
    );
    assert_eq!(
        code_of(t.app.label_templates_create(
            &owner,
            base(
                "Margins",
                LabelTemplateKind::A4Sheet,
                json!({ "margins_mm": [1, 2, 3] })
            )
        )),
        ErrorCode::Validation
    );
}

#[test]
fn f19_fr_007_template_update_bumps_version_only_on_change_and_keeps_one_default() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let roll = t
        .app
        .label_templates_create(
            &owner,
            LabelTemplateCreateRequest {
                client_request_id: "roll".into(),
                name: "Roll 58".into(),
                kind: LabelTemplateKind::Thermal,
                layout: None,
                is_default: None,
            },
        )
        .unwrap();
    assert_eq!(roll.version, 1);

    let update =
        |layout: Option<serde_json::Value>, is_default: Option<bool>| LabelTemplateUpdateRequest {
            id: roll.id,
            name: None,
            layout,
            is_default,
        };
    let first = t
        .app
        .label_templates_update(&owner, update(Some(json!({ "width_chars": 32 })), None))
        .unwrap();
    assert_eq!(first.version, 2, "a changed layout bumps the version");
    assert_eq!(first.layout["width_chars"], json!(32));
    assert_eq!(
        first.layout["barcode"],
        json!(true),
        "keys not sent keep their value"
    );

    let same = t
        .app
        .label_templates_update(&owner, update(Some(json!({ "width_chars": 32 })), None))
        .unwrap();
    assert_eq!(
        same.version, 2,
        "an unchanged layout does not bump the version"
    );

    // Making the roll the default takes the default flag from the built-in tag sheet.
    t.app
        .label_templates_update(&owner, update(None, Some(true)))
        .unwrap();
    let defaults: i64 = t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM label_templates WHERE is_default = 1",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(defaults, 1);
    let list = t
        .app
        .label_templates_list(&owner, Empty {})
        .unwrap()
        .templates;
    assert!(
        list.iter()
            .find(|tpl| tpl.id == roll.id)
            .unwrap()
            .is_default
    );
    assert!(
        !list
            .iter()
            .find(|tpl| tpl.id == DOT_MATRIX)
            .unwrap()
            .is_default
    );

    // A layout that does not check is refused and nothing changes.
    assert_eq!(
        code_of(
            t.app
                .label_templates_update(&owner, update(Some(json!({ "width_chars": 5 })), None))
        ),
        ErrorCode::Validation
    );
    let after = t
        .app
        .label_templates_list(&owner, Empty {})
        .unwrap()
        .templates;
    assert_eq!(
        after.iter().find(|tpl| tpl.id == roll.id).unwrap().version,
        2
    );
}

#[test]
fn f02_ac_003_price_code_key_is_owner_only_and_decodes_with_the_current_key() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "MGR1", "MANAGER", "3333");
    let manager = t.login("MGR1", "3333").unwrap();

    // Manager can decode with the default key: RBA = 6 0 5 = Rs 605.
    let decoded = t
        .app
        .labels_decode(&manager, LabelsDecodeRequest { code: "RBA".into() })
        .unwrap();
    assert_eq!(decoded.amount, 60_500);
    assert_eq!(decoded.text, "Rs 605.00");

    // A manager cannot change the key, and cannot see it.
    let set = |ctx: &sl_app::Ctx, key: &str| {
        t.app.settings_update(
            ctx,
            SettingsUpdateRequest {
                values: vec![SettingValue {
                    key: PRICE_CODE_KEY.into(),
                    value: json!(key),
                }],
            },
        )
    };
    assert_eq!(code_of(set(&manager, "QWERTYUIOP")), ErrorCode::Forbidden);
    // The manager's settings read is refused, or it does not list the key: either way it is hidden.
    let seen = t
        .app
        .settings_get_all(&manager, Empty {})
        .is_ok_and(|r| r.settings.iter().any(|s| s.key == PRICE_CODE_KEY));
    assert!(!seen);

    // Duplicate letters are refused; a valid key is saved by the owner.
    assert_eq!(code_of(set(&owner, "AAAAAAAAAA")), ErrorCode::Validation);
    set(&owner, "QWERTYUIOP").unwrap();

    // The new key decodes: W = 1, Q = 0, so WQ = 10 rupees. The old code no longer decodes.
    let decoded = t
        .app
        .labels_decode(&manager, LabelsDecodeRequest { code: "WQ".into() })
        .unwrap();
    assert_eq!(decoded.text, "Rs 10.00");
    assert_eq!(
        code_of(
            t.app
                .labels_decode(&manager, LabelsDecodeRequest { code: "RBA".into() })
        ),
        ErrorCode::Validation
    );
}

#[test]
fn f14_fr_009_decode_is_refused_for_a_cashier_even_with_a_valid_code() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CSH9", "CASHIER", "1111");
    let cashier = t.login("CSH9", "1111").unwrap();
    assert_eq!(
        code_of(
            t.app
                .labels_decode(&cashier, LabelsDecodeRequest { code: "RBA".into() })
        ),
        ErrorCode::Forbidden
    );
}

#[test]
fn f05_fr_030_stock_count_list_filters_by_status_and_checks_the_limit() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let items = stock_items(&t, 1);
    let posted = count_of(&t, &owner, &[(items[0], 1_000)], true, "list-posted");
    let draft = count_of(&t, &owner, &[(items[0], 1_000)], false, "list-draft");

    let all = t
        .app
        .stock_count_list(
            &owner,
            StockCountListRequest {
                status: None,
                limit: None,
            },
        )
        .unwrap()
        .counts;
    assert_eq!(all[0].id, draft, "newest first");
    assert!(all.iter().any(|c| c.id == posted));

    let only_posted = t
        .app
        .stock_count_list(
            &owner,
            StockCountListRequest {
                status: Some(sl_contract::dto::CountStatus::Posted),
                limit: Some(10),
            },
        )
        .unwrap()
        .counts;
    assert!(
        only_posted
            .iter()
            .all(|c| c.status == sl_contract::dto::CountStatus::Posted)
    );
    assert!(only_posted.iter().any(|c| c.id == posted));

    assert_eq!(
        code_of(t.app.stock_count_list(
            &owner,
            StockCountListRequest {
                status: None,
                limit: Some(0)
            },
        )),
        ErrorCode::Validation
    );
}
