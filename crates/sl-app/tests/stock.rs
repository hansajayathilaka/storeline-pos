//! F05 inventory ledger core at service level: FIFO issues, unfunded issues and
//! settlement, reversals, stock counts (including the opening count), stock
//! adjustments, history, valuation and integrity.
//!
//! Money is integer cents (LKR 100.00 is `10_000`); quantities are thousandths
//! (one unit is `1_000`). Every posting test ends with the integrity checks.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;
use sl_app::Ctx;
use sl_app::inventory::{
    self, Issue, NegativeGate, Receipt, Source, StockPosted, movement_lines, post_journal,
};
use sl_app::ports::NewApEntry;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    AdjustmentReason, ApproveRequest, CountLineInput, CountMode, CountScope, ItemCreateRequest,
    PeriodCloseRequest, PeriodsSetupRequest, RolesCreateRequest, SettingValue,
    SettingsUpdateRequest, StockAdjustment, StockAdjustmentCreateRequest, StockAdjustmentIdRequest,
    StockAdjustmentLineInput, StockAdjustmentPostRequest, StockAdjustmentUpdateRequest,
    StockCountAddLinesRequest, StockCountCreateRequest, StockCountDetail, StockCountIdRequest,
    StockCountPostRequest, StockCountPostResponse, StockHistoryRequest, StockIntegrityReport,
    StockValuationRequest, UncountedMode,
};
use sl_domain::date::DateYmd;
use sl_domain::stock::MovementKind;
use sl_testkit::app::START;
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp, assert_integrity};

struct Fx {
    t: TestApp,
    owner: Ctx,
    sk: Ctx,
    mgr: Ctx,
    cat: i64,
    owner_id: i64,
    /// The supplier the test receipts are owed to (F13: every credit receipt is a payable).
    supplier: i64,
}

fn fx() -> Fx {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.app
        .periods_setup(
            &owner,
            PeriodsSetupRequest {
                client_request_id: "fy-2026".into(),
                start_year: 2026,
            },
        )
        .unwrap();
    t.create_user(&owner, "SK1", "STOREKEEPER", "1111");
    t.create_user(&owner, "MGR1", "MANAGER", "2222");
    let sk = t.login("SK1", "sk1-pass").unwrap();
    let mgr = t.login("MGR1", "mgr1-pass").unwrap();
    let cat: i64 = t.sql(|c| {
        c.query_row("SELECT id FROM categories ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
    });
    let owner_id = user_id(&t, OWNER_CODE);
    let supplier = t
        .app
        .suppliers_create(
            &owner,
            sl_contract::dto::SupplierCreateRequest {
                client_request_id: "sup-fixture".into(),
                code: "SUPF".into(),
                name: "Fixture supplier".into(),
                short_name: None,
                address1: None,
                address2: None,
                address3: None,
                city: None,
                contact_person: None,
                mobile: None,
                phone: None,
                email: None,
                terms_days: None,
                bank_name: None,
                bank_account_no: None,
                notes: None,
                tax_status: None,
                tax_no: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .supplier
        .id;
    Fx {
        t,
        owner,
        sk,
        mgr,
        cat,
        owner_id,
        supplier,
    }
}

fn user_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| c.query_row("SELECT id FROM users WHERE code = ?1", [code], |r| r.get(0)))
}

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn new_item(f: &Fx, tag: &str, is_stock: bool) -> i64 {
    f.t.app
        .items_create(
            &f.owner,
            ItemCreateRequest {
                tax_code_id: None,
                client_request_id: format!("item-{tag}"),
                code: None,
                description: format!("Stock test part {tag}"),
                category_id: f.cat,
                make_id: None,
                country_id: None,
                unit: "PCS".into(),
                part_no: None,
                barcode: None,
                is_stock,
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
            },
        )
        .unwrap()
        .item
        .id
}

fn set_last_cost(f: &Fx, item: i64, cost: i64) {
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET last_cost = ?2 WHERE id = ?1",
            (item, cost),
        )
    });
}

fn source(kind: &'static str) -> Source<'static> {
    Source {
        source_type: kind,
        source_id: None,
        source_line_id: None,
    }
}

/// Receive stock and post its journal, as a purchase document would.
fn receive(f: &Fx, item: i64, qty: i64, cost: i64, date: &str) -> StockPosted {
    let day = DateYmd::parse(date).unwrap();
    f.t.app
        .write(|tx| {
            let posted = inventory::receive(
                tx,
                &Receipt {
                    item_id: item,
                    kind: MovementKind::Grn,
                    qty,
                    unit_cost: cost,
                    business_date: day,
                    source: source("GRN"),
                    party_name: None,
                    unit_price: None,
                    user_id: f.owner_id,
                    at: START,
                },
            )?
            .expect("stock item");
            post_journal(
                tx,
                day,
                "Test receipt".into(),
                source("GRN"),
                movement_lines(MovementKind::Grn, posted.total_cost),
                f.owner_id,
                START,
            )?;
            // The credit to payables is an open item owed to the supplier (IC-4).
            tx.purchasing().insert_ap_entry(&NewApEntry {
                supplier_id: f.supplier,
                business_date: &day.format(),
                due_date: Some(&day.format()),
                doc_type: "GRN",
                doc_id: posted.movement_id,
                doc_no: "TEST-RECEIPT",
                supplier_invoice_no: None,
                amount: posted.total_cost,
                at: START,
                by: f.owner_id,
            })?;
            Ok(posted)
        })
        .unwrap()
}

/// Issue stock as a sale would, with the negative-stock acknowledgements given.
fn sell(
    f: &Fx,
    item: i64,
    qty: i64,
    date: &str,
    acks: &[String],
) -> sl_app::AppResult<StockPosted> {
    let day = DateYmd::parse(date).unwrap();
    f.t.app.write(|tx| {
        let posted = inventory::issue(
            tx,
            &Issue {
                item_id: item,
                kind: MovementKind::Sale,
                qty,
                business_date: day,
                source: source("SALE"),
                party_name: None,
                unit_price: None,
                user_id: f.owner_id,
                at: START,
                gate: NegativeGate {
                    acknowledged: acks,
                    approved: false,
                },
            },
        )?
        .expect("stock item");
        post_journal(
            tx,
            day,
            "Test sale".into(),
            source("SALE"),
            movement_lines(MovementKind::Sale, posted.total_cost),
            f.owner_id,
            START,
        )?;
        Ok(posted)
    })
}

fn balance(t: &TestApp, item: i64) -> (i64, i64) {
    t.sql(|c| {
        c.query_row(
            "SELECT qty, value FROM stock_balances WHERE item_id = ?1",
            [item],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
}

/// Open layers as `(unit cost, remaining)`, oldest first.
fn layers(t: &TestApp, item: i64) -> Vec<(i64, i64)> {
    t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT unit_cost, qty_remaining FROM cost_layers
             WHERE item_id = ?1 AND qty_remaining > 0 ORDER BY business_date, id",
        )?;
        let rows = stmt.query_map([item], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    })
}

/// Movements of an item as `(kind, qty, total cost, settlement cost)`, in order.
fn movements(t: &TestApp, item: i64) -> Vec<(String, i64, i64, i64)> {
    t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT type, qty, total_cost, settlement_cost FROM stock_movements
             WHERE item_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.collect()
    })
}

fn count_rows(t: &TestApp, sql: &str) -> i64 {
    t.sql(|c| c.query_row(sql, [], |r| r.get(0)))
}

fn create_count(
    f: &Fx,
    who: &Ctx,
    tag: &str,
    mode: CountMode,
    items: Vec<i64>,
    date: &str,
) -> StockCountDetail {
    f.t.app
        .stock_count_create(
            who,
            StockCountCreateRequest {
                client_request_id: tag.into(),
                mode,
                scope: CountScope {
                    item_ids: items,
                    ..CountScope::default()
                },
                business_date: Some(date.into()),
                note: None,
            },
        )
        .unwrap()
}

fn enter(
    who: &Ctx,
    f: &Fx,
    count: i64,
    lines: Vec<CountLineInput>,
) -> sl_app::AppResult<StockCountDetail> {
    f.t.app.stock_count_add_lines(
        who,
        StockCountAddLinesRequest {
            count_id: count,
            lines,
        },
    )
}

fn line(item: i64, counted: i64, cost: Option<i64>) -> CountLineInput {
    CountLineInput {
        item_id: item,
        counted_qty: counted,
        unit_cost: cost,
        note: None,
        approval_token: None,
    }
}

fn post_count(
    f: &Fx,
    who: &Ctx,
    count: i64,
    tag: &str,
) -> sl_app::AppResult<StockCountPostResponse> {
    post_count_on(f, who, count, tag, None)
}

/// Post a count on `date` (its posting date, F05-FR-023); `None` posts today.
fn post_count_on(
    f: &Fx,
    who: &Ctx,
    count: i64,
    tag: &str,
    date: Option<&str>,
) -> sl_app::AppResult<StockCountPostResponse> {
    f.t.app.stock_count_post(
        who,
        StockCountPostRequest {
            client_request_id: tag.into(),
            count_id: count,
            uncounted: UncountedMode::Keep,
            acknowledged_warnings: vec![],
            business_date: date.map(str::to_string),
        },
    )
}

fn adjustment_draft(
    f: &Fx,
    who: &Ctx,
    tag: &str,
    reason: AdjustmentReason,
    lines: Vec<StockAdjustmentLineInput>,
) -> StockAdjustment {
    f.t.app
        .stock_adjustment_create(
            who,
            StockAdjustmentCreateRequest {
                client_request_id: tag.into(),
                reason,
                business_date: Some("2026-12-15".into()),
                note: None,
                lines,
            },
        )
        .unwrap()
}

fn adj_line(item: i64, qty: i64) -> StockAdjustmentLineInput {
    StockAdjustmentLineInput {
        item_id: item,
        qty,
        unit_cost: None,
        note: None,
    }
}

fn post_adjustment(
    f: &Fx,
    who: &Ctx,
    id: i64,
    tag: &str,
    acks: Vec<String>,
    token: Option<String>,
) -> sl_app::AppResult<sl_contract::dto::StockAdjustmentPostResponse> {
    f.t.app.stock_adjustment_post(
        who,
        StockAdjustmentPostRequest {
            client_request_id: tag.into(),
            adjustment_id: id,
            acknowledged_warnings: acks,
            approval_token: token,
        },
    )
}

fn warnings_of(err: &sl_app::AppError) -> Vec<String> {
    err.details.as_ref().map_or_else(Vec::new, |d| {
        d["warnings"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|w| w["key"].as_str().unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn integrity_clean(f: &Fx) {
    assert_integrity(&f.t.db).expect("integrity checks IC-1..IC-11");
    let report: StockIntegrityReport =
        f.t.app
            .stock_integrity_check(&f.owner, sl_contract::common::Empty {})
            .unwrap();
    assert!(
        report.ok,
        "stock integrity violations: {:?}",
        report.violations
    );
}

#[test]
fn f05_ac_001_fifo_sale_consumes_oldest_layer_first() {
    let f = fx();
    let item = new_item(&f, "fifo", true);
    receive(&f, item, 5_000, 10_000, "2026-12-01");
    receive(&f, item, 5_000, 12_000, "2026-12-02");

    let posted = sell(&f, item, 7_000, "2026-12-05", &[]).unwrap();
    // 5 units at 100.00 and 2 units at 120.00.
    assert_eq!(posted.total_cost, -74_000);
    assert_eq!(posted.unfunded_qty, 0);
    assert_eq!(layers(&f.t, item), vec![(12_000, 3_000)]);
    assert_eq!(balance(&f.t, item), (3_000, 36_000));

    // The history shows the running balance that the stock balance holds.
    let history =
        f.t.app
            .stock_history(
                &f.owner,
                StockHistoryRequest {
                    item_id: item,
                    from: None,
                    to: None,
                },
            )
            .unwrap();
    assert_eq!(history.lines.len(), 3);
    assert_eq!(history.closing_qty, 3_000);
    assert_eq!(history.closing_value, Some(36_000));
    assert_eq!(history.lines.last().unwrap().running_qty, 3_000);
    integrity_clean(&f);
}

#[test]
fn f05_ac_002_unfunded_issue_settles_on_receipt() {
    let f = fx();
    let item = new_item(&f, "unfunded", true);
    set_last_cost(&f, item, 12_000);
    receive(&f, item, 2_000, 10_000, "2026-12-01");

    // Selling 3 with 2 on hand needs an acknowledgement (F05-AC-002).
    let err = sell(&f, item, 3_000, "2026-12-05", &[]).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(warnings_of(&err), vec![format!("NEGATIVE_STOCK:{item}")]);
    assert_eq!(
        balance(&f.t, item),
        (2_000, 20_000),
        "nothing written before the warning"
    );

    let ack = vec![format!("NEGATIVE_STOCK:{item}")];
    let posted = sell(&f, item, 3_000, "2026-12-05", &ack).unwrap();
    assert_eq!(posted.unfunded_qty, 1_000);
    assert_eq!(posted.total_cost, -32_000);
    assert_eq!(balance(&f.t, item), (-1_000, -12_000));

    // Receiving 10 at 130.00 settles the owed unit at its actual cost.
    let receipt = receive(&f, item, 10_000, 13_000, "2026-12-08");
    assert_eq!(receipt.settled_qty, 1_000);
    assert_eq!(receipt.settlement_cost, -1_000);
    assert_eq!(balance(&f.t, item), (9_000, 117_000));
    assert_eq!(layers(&f.t, item), vec![(13_000, 9_000)]);

    let settled = count_rows(&f.t, "SELECT COUNT(*) FROM unfunded_settlements");
    assert_eq!(settled, 1);
    let settlement_journals = count_rows(
        &f.t,
        "SELECT COUNT(*) FROM journal_entries WHERE source_type = 'STOCK_SETTLEMENT'",
    );
    assert_eq!(settlement_journals, 1);
    integrity_clean(&f);
}

#[test]
fn f05_ac_003_count_loss_takes_fifo_and_preview_matches_post() {
    let f = fx();
    let item = new_item(&f, "count", true);
    receive(&f, item, 4_000, 10_000, "2026-12-01");
    receive(&f, item, 6_000, 12_000, "2026-12-02");

    let count = create_count(
        &f,
        &f.sk,
        "cnt-loss",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    assert_eq!(count.lines.len(), 1);
    assert_eq!(count.lines[0].system_qty, 10_000);
    enter(&f.sk, &f, count.count.id, vec![line(item, 8_000, None)]).unwrap();

    let preview =
        f.t.app
            .stock_count_variance(
                &f.sk,
                StockCountIdRequest {
                    count_id: count.count.id,
                },
            )
            .unwrap();
    assert_eq!(preview.rows[0].difference, Some(-2_000));
    assert_eq!(preview.loss_value, Some(20_000));

    let posted = post_count(&f, &f.mgr, count.count.id, "post-loss").unwrap();
    assert_eq!(posted.movements, 1);
    assert_eq!(posted.loss_value, Some(20_000));
    assert!(posted.count.number.as_deref().unwrap().starts_with("CNT"));

    let moves = movements(&f.t, item);
    assert_eq!(moves.last().unwrap().0, "COUNT_LOSS");
    assert_eq!(moves.last().unwrap().1, -2_000);
    assert_eq!(moves.last().unwrap().2, -20_000);
    assert_eq!(layers(&f.t, item), vec![(10_000, 2_000), (12_000, 6_000)]);
    // 40.00 + 120.00 on hand (112.00), less the 20.00 FIFO loss.
    assert_eq!(balance(&f.t, item), (8_000, 92_000));
    integrity_clean(&f);
}

#[test]
fn f05_ac_004_failed_count_post_rolls_back_stock_and_number() {
    let f = fx();
    let item = new_item(&f, "rollback", true);
    receive(&f, item, 4_000, 10_000, "2026-06-10");
    let count = create_count(
        &f,
        &f.sk,
        "cnt-rollback",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    enter(&f.sk, &f, count.count.id, vec![line(item, 2_000, None)]).unwrap();

    // Close the June period: the journal of the count cannot post.
    let june: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= '2026-06-10' AND end_date >= '2026-06-10'",
            [],
            |r| r.get(0),
        )
    });
    f.t.app
        .periods_close(
            &f.owner,
            PeriodCloseRequest {
                period_id: june,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();

    let before_moves = movements(&f.t, item).len();
    // The count posts on a June date a Manager may back-date to: the June period is closed.
    let err = post_count_on(
        &f,
        &f.mgr,
        count.count.id,
        "post-rollback",
        Some("2026-06-10"),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::PeriodClosed);
    assert_eq!(
        movements(&f.t, item).len(),
        before_moves,
        "no movement survives the failed post"
    );
    assert_eq!(balance(&f.t, item), (4_000, 40_000));
    assert_eq!(
        count_rows(
            &f.t,
            "SELECT COUNT(*) FROM stock_counts WHERE status = 'POSTED'"
        ),
        0
    );
    assert_eq!(
        count_rows(
            &f.t,
            "SELECT COUNT(*) FROM number_series WHERE code = 'CNT' AND next_number > 1"
        ),
        0
    );
    integrity_clean(&f);
}

#[test]
fn f05_ac_005_mixed_operations_keep_integrity_clean() {
    let f = fx();
    let a = new_item(&f, "mix-a", true);
    let b = new_item(&f, "mix-b", true);
    set_last_cost(&f, a, 11_000);
    receive(&f, a, 5_000, 10_000, "2026-12-01");
    receive(&f, b, 3_000, 20_000, "2026-12-01");
    sell(&f, a, 2_000, "2026-12-03", &[]).unwrap();
    sell(&f, a, 4_000, "2026-12-04", &[format!("NEGATIVE_STOCK:{a}")]).unwrap();
    receive(&f, a, 1_000, 14_000, "2026-12-05");

    let count = create_count(
        &f,
        &f.sk,
        "mix-count",
        CountMode::Normal,
        vec![a, b],
        "2026-12-15",
    );
    enter(
        &f.sk,
        &f,
        count.count.id,
        vec![line(a, 500, None), line(b, 3_500, Some(21_000))],
    )
    .unwrap();
    post_count(&f, &f.mgr, count.count.id, "mix-post").unwrap();

    let adj = adjustment_draft(
        &f,
        &f.sk,
        "mix-adj",
        AdjustmentReason::Damaged,
        vec![adj_line(b, -1_000)],
    );
    post_adjustment(&f, &f.mgr, adj.id, "mix-adj-post", vec![], None).unwrap();

    let debits = count_rows(&f.t, "SELECT COALESCE(SUM(debit), 0) FROM journal_lines");
    let credits = count_rows(&f.t, "SELECT COALESCE(SUM(credit), 0) FROM journal_lines");
    assert_eq!(debits, credits, "every journal balances");
    integrity_clean(&f);
}

#[test]
fn f05_br_002_non_stock_items_never_move_stock_or_count() {
    let f = fx();
    let service = new_item(&f, "service", false);
    let count = create_count(
        &f,
        &f.sk,
        "cnt-service",
        CountMode::Normal,
        vec![service],
        "2026-12-15",
    );
    assert!(
        count.lines.is_empty(),
        "a non-stock item is not in the count"
    );
    let err = enter(&f.sk, &f, count.count.id, vec![line(service, 1_000, None)]).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(
        count_rows(
            &f.t,
            &format!("SELECT COUNT(*) FROM stock_movements WHERE item_id = {service}")
        ),
        0
    );
}

#[test]
fn f05_br_004_opening_count_repeat_needs_owner_approval() {
    let f = fx();
    let item = new_item(&f, "opening", true);

    // First opening count: no approval needed (F05-BR-004).
    let first = create_count(
        &f,
        &f.sk,
        "open-1",
        CountMode::Opening,
        vec![item],
        "2026-12-15",
    );
    assert_eq!(first.lines[0].system_qty, 0);
    enter(
        &f.sk,
        &f,
        first.count.id,
        vec![line(item, 5_000, Some(10_000))],
    )
    .unwrap();
    let posted = post_count(&f, &f.mgr, first.count.id, "open-1-post").unwrap();
    assert_eq!(posted.gain_value, Some(50_000));
    assert_eq!(movements(&f.t, item).last().unwrap().0, "OPENING");
    assert_eq!(balance(&f.t, item), (5_000, 50_000));

    // A repeat opening count of the same item needs an Owner approval.
    let second = create_count(
        &f,
        &f.sk,
        "open-2",
        CountMode::Opening,
        vec![item],
        "2026-12-15",
    );
    let err = enter(
        &f.sk,
        &f,
        second.count.id,
        vec![line(item, 7_000, Some(10_000))],
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::ApprovalRequired);

    let token =
        f.t.app
            .auth_approve(
                &f.sk,
                ApproveRequest {
                    action: "stock.opening.approve".into(),
                    approver_code: OWNER_CODE.into(),
                    secret: OWNER_PASSWORD.into(),
                    reason: "stock recount after theft".into(),
                    entity_type: Some("item".into()),
                    entity_id: Some(item),
                },
            )
            .unwrap()
            .approval_token;
    let mut entry = line(item, 7_000, Some(10_000));
    entry.approval_token = Some(token);
    let detail = enter(&f.sk, &f, second.count.id, vec![entry]).unwrap();
    assert!(detail.lines[0].approved);

    post_count(&f, &f.mgr, second.count.id, "open-2-post").unwrap();
    assert_eq!(balance(&f.t, item), (7_000, 70_000));
    integrity_clean(&f);
}

#[test]
fn f05_fr_030_storekeeper_drafts_manager_posts_adjustment() {
    let f = fx();
    let item = new_item(&f, "adj-perm", true);
    receive(&f, item, 5_000, 10_000, "2026-12-01");

    let draft = adjustment_draft(
        &f,
        &f.sk,
        "adj-draft",
        AdjustmentReason::Damaged,
        vec![adj_line(item, -1_000)],
    );
    assert_eq!(draft.status, sl_contract::dto::AdjustmentStatus::Draft);

    // A Storekeeper cannot post (F05 permissions matrix).
    let denied = post_adjustment(&f, &f.sk, draft.id, "adj-sk-post", vec![], None).unwrap_err();
    assert_eq!(denied.code, ErrorCode::Forbidden);

    let posted = post_adjustment(&f, &f.mgr, draft.id, "adj-mgr-post", vec![], None).unwrap();
    assert_eq!(posted.movements, 1);
    assert_eq!(posted.loss_value, Some(10_000));
    assert!(
        posted
            .adjustment
            .number
            .as_deref()
            .unwrap()
            .starts_with("ADJ")
    );
    assert_eq!(movements(&f.t, item).last().unwrap().0, "ADJUST_OUT");
    assert_eq!(balance(&f.t, item), (4_000, 40_000));
    assert_eq!(
        count_rows(
            &f.t,
            "SELECT COUNT(*) FROM audit_log WHERE action = 'stock_adjustment.posted'"
        ),
        1,
        "posting writes its audit row (SEC-008)"
    );

    // A posted adjustment never changes; the draft update is refused.
    let changed = f.t.app.stock_adjustment_update(
        &f.sk,
        StockAdjustmentUpdateRequest {
            adjustment_id: draft.id,
            row_version: None,
            reason: AdjustmentReason::Lost,
            note: None,
            lines: vec![adj_line(item, -2_000)],
        },
    );
    assert_eq!(code_of(changed), ErrorCode::Conflict);
    integrity_clean(&f);
}

#[test]
fn f05_br_001_adjustment_negative_stock_warns_then_acknowledged() {
    let f = fx();
    let item = new_item(&f, "adj-neg", true);
    set_last_cost(&f, item, 12_000);
    receive(&f, item, 1_000, 10_000, "2026-12-01");

    let draft = adjustment_draft(
        &f,
        &f.sk,
        "adj-neg-draft",
        AdjustmentReason::OwnUse,
        vec![adj_line(item, -2_000)],
    );
    let err = post_adjustment(&f, &f.mgr, draft.id, "adj-neg-1", vec![], None).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(warnings_of(&err), vec![format!("NEGATIVE_STOCK:{item}")]);

    let ack = vec![format!("NEGATIVE_STOCK:{item}")];
    let posted = post_adjustment(&f, &f.mgr, draft.id, "adj-neg-2", ack, None).unwrap();
    assert_eq!(posted.warnings.len(), 1);
    // 1 unit at 100.00 and 1 unfunded unit at last cost 120.00.
    assert_eq!(posted.loss_value, Some(22_000));
    assert_eq!(balance(&f.t, item), (-1_000, -12_000));
    integrity_clean(&f);
}

#[test]
fn f05_br_001_block_policy_needs_supervisor_approval() {
    let f = fx();
    let item = new_item(&f, "adj-block", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    f.t.app
        .settings_update(
            &f.owner,
            SettingsUpdateRequest {
                values: vec![SettingValue {
                    key: "stock.negative_policy".into(),
                    value: json!("BLOCK"),
                }],
            },
        )
        .unwrap();

    let draft = adjustment_draft(
        &f,
        &f.sk,
        "adj-block-draft",
        AdjustmentReason::Lost,
        vec![adj_line(item, -2_000)],
    );
    let err = post_adjustment(&f, &f.mgr, draft.id, "adj-block-1", vec![], None).unwrap_err();
    assert_eq!(err.code, ErrorCode::ApprovalRequired);
    assert_eq!(
        balance(&f.t, item),
        (1_000, 10_000),
        "blocked before any write"
    );

    let token =
        f.t.app
            .auth_approve(
                &f.mgr,
                ApproveRequest {
                    action: "stock.adjust.approve".into(),
                    approver_code: OWNER_CODE.into(),
                    secret: OWNER_PASSWORD.into(),
                    reason: "write off".into(),
                    entity_type: Some("stock_adjustment".into()),
                    entity_id: Some(draft.id),
                },
            )
            .unwrap()
            .approval_token;
    post_adjustment(&f, &f.mgr, draft.id, "adj-block-2", vec![], Some(token)).unwrap();
    assert_eq!(balance(&f.t, item).0, -1_000);
    integrity_clean(&f);
}

#[test]
fn f05_fr_015_valuation_as_of_past_date_excludes_later_receipts() {
    let f = fx();
    let item = new_item(&f, "valuation", true);
    receive(&f, item, 2_000, 10_000, "2026-12-01");
    receive(&f, item, 3_000, 12_000, "2026-12-08");

    let find = |as_of: &str| {
        let v =
            f.t.app
                .stock_valuation(
                    &f.owner,
                    StockValuationRequest {
                        as_of: Some(as_of.into()),
                        category_id: None,
                        make_id: None,
                        include_zero: false,
                    },
                )
                .unwrap();
        v.items.into_iter().find(|i| i.item_id == item).unwrap()
    };
    let past = find("2026-12-05");
    assert_eq!((past.qty, past.value), (2_000, Some(20_000)));
    let now = find("2026-12-15");
    assert_eq!((now.qty, now.value), (5_000, Some(56_000)));
}

#[test]
fn f05_fr_005_reversal_restores_layers_at_original_cost() {
    let f = fx();
    let item = new_item(&f, "reversal", true);
    receive(&f, item, 5_000, 10_000, "2026-12-01");
    receive(&f, item, 5_000, 12_000, "2026-12-02");
    let sold = sell(&f, item, 7_000, "2026-12-05", &[]).unwrap();

    let reversal =
        f.t.app
            .write(|tx| {
                let day = DateYmd::parse("2026-12-05").unwrap();
                let r = inventory::reverse(
                    tx,
                    sold.movement_id,
                    day,
                    f.owner_id,
                    START,
                    NegativeGate::default(),
                )?;
                // Reversing the sale reverses its cost of sales journal.
                post_journal(
                    tx,
                    day,
                    "Reverse test sale".into(),
                    source("SALE"),
                    movement_lines(MovementKind::Sale, r.total_cost),
                    f.owner_id,
                    START,
                )?;
                Ok(r)
            })
            .unwrap();
    assert_eq!(reversal.total_cost, 74_000);
    assert_eq!(
        layers(&f.t, item),
        vec![(10_000, 5_000), (12_000, 3_000), (12_000, 2_000)]
    );
    assert_eq!(balance(&f.t, item), (10_000, 110_000));

    let again = f.t.app.write(|tx| {
        inventory::reverse(
            tx,
            sold.movement_id,
            DateYmd::parse("2026-12-05").unwrap(),
            f.owner_id,
            START,
            NegativeGate::default(),
        )
    });
    assert_eq!(code_of(again), ErrorCode::Conflict);
    integrity_clean(&f);
}

#[test]
fn f05_fr_005_reversal_of_unfunded_issue_is_refused() {
    let f = fx();
    let item = new_item(&f, "unfunded-rev", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    let sold = sell(
        &f,
        item,
        2_000,
        "2026-12-03",
        &[format!("NEGATIVE_STOCK:{item}")],
    )
    .unwrap();
    assert_eq!(sold.unfunded_qty, 1_000);
    let res = f.t.app.write(|tx| {
        inventory::reverse(
            tx,
            sold.movement_id,
            DateYmd::parse("2026-12-03").unwrap(),
            f.owner_id,
            START,
            NegativeGate::default(),
        )
    });
    let err = res.expect_err("unfunded reversal refused");
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(err.details.unwrap()["reason"], json!("UNFUNDED_REVERSAL"));
}

#[test]
fn f05_br_009_repeat_adjustment_create_returns_first_result() {
    let f = fx();
    let item = new_item(&f, "idem", true);
    receive(&f, item, 2_000, 10_000, "2026-12-01");
    let gain_line = StockAdjustmentLineInput {
        item_id: item,
        qty: 1_000,
        unit_cost: Some(10_000),
        note: None,
    };
    let first = adjustment_draft(
        &f,
        &f.sk,
        "adj-idem",
        AdjustmentReason::Found,
        vec![gain_line.clone()],
    );
    let repeat = adjustment_draft(
        &f,
        &f.sk,
        "adj-idem",
        AdjustmentReason::Found,
        vec![gain_line],
    );
    assert_eq!(first.id, repeat.id);
    assert_eq!(
        count_rows(&f.t, "SELECT COUNT(*) FROM stock_adjustments"),
        1
    );
    let fetched: StockAdjustment =
        f.t.app
            .stock_adjustment_get(
                &f.sk,
                StockAdjustmentIdRequest {
                    adjustment_id: first.id,
                },
            )
            .unwrap();
    assert_eq!(fetched.lines.len(), 1);
    assert!(
        count_rows(
            &f.t,
            "SELECT COUNT(*) FROM audit_log WHERE action = 'stock_adjustment.created'"
        ) >= 1
    );
}

#[test]
fn f05_fr_025_count_post_repeat_returns_first_result() {
    let f = fx();
    let item = new_item(&f, "count-idem", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    let count = create_count(
        &f,
        &f.sk,
        "cnt-idem",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    enter(
        &f.sk,
        &f,
        count.count.id,
        vec![line(item, 2_000, Some(10_000))],
    )
    .unwrap();
    let first = post_count(&f, &f.mgr, count.count.id, "cnt-idem-post").unwrap();
    let repeat = post_count(&f, &f.mgr, count.count.id, "cnt-idem-post").unwrap();
    assert_eq!(first.count.number, repeat.count.number);
    // The receipt, then one COUNT_GAIN of 1 unit: a repeat posts nothing new.
    assert_eq!(
        count_rows(
            &f.t,
            &format!("SELECT COUNT(*) FROM stock_movements WHERE item_id = {item}")
        ),
        2
    );
    assert_eq!(balance(&f.t, item), (2_000, 20_000));
    integrity_clean(&f);
}

#[test]
fn f05_fr_020_cancelled_count_changes_nothing() {
    let f = fx();
    let item = new_item(&f, "cancel", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    let count = create_count(
        &f,
        &f.sk,
        "cnt-cancel",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    enter(&f.sk, &f, count.count.id, vec![line(item, 0, None)]).unwrap();
    f.t.app
        .stock_count_cancel(
            &f.sk,
            StockCountIdRequest {
                count_id: count.count.id,
            },
        )
        .unwrap();
    let err = post_count(&f, &f.mgr, count.count.id, "cnt-cancel-post").unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(balance(&f.t, item), (1_000, 10_000));
}

#[test]
fn f05_fr_015_valuation_hides_value_without_cost_permission() {
    let f = fx();
    let item = new_item(&f, "no-cost", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    // A role that sees stock but not cost (SEC-009).
    f.t.app
        .roles_create(
            &f.owner,
            RolesCreateRequest {
                client_request_id: "role-stock-view".into(),
                code: "STOCKVIEW".into(),
                name: "Stock viewer".into(),
                permissions: vec!["stock.view".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    f.t.create_user(&f.owner, "VIEW1", "STOCKVIEW", "3333");
    let viewer = f.t.login("VIEW1", "view1-pass").unwrap();
    let manager_view =
        f.t.app
            .stock_valuation(
                &f.mgr,
                StockValuationRequest {
                    as_of: None,
                    category_id: None,
                    make_id: None,
                    include_zero: false,
                },
            )
            .unwrap();
    assert!(manager_view.total_value.is_some(), "managers see cost");
    let sk_view =
        f.t.app
            .stock_valuation(
                &viewer,
                StockValuationRequest {
                    as_of: None,
                    category_id: None,
                    make_id: None,
                    include_zero: false,
                },
            )
            .unwrap();
    assert!(
        sk_view.total_value.is_none(),
        "storekeepers do not see value"
    );
    assert!(sk_view.items.iter().all(|i| i.value.is_none()));
}

#[test]
fn f05_br_006_count_post_needs_a_counted_line() {
    let f = fx();
    let item = new_item(&f, "nothing", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    let count = create_count(
        &f,
        &f.sk,
        "cnt-empty",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    let err = post_count(&f, &f.mgr, count.count.id, "cnt-empty-post").unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
}

// ── Regression tests for the slice 8–11 review (F05) ────────────────────────

#[test]
fn f05_fr_014_issue_layers_first_takes_the_preferred_receipt_before_fifo() {
    // MAJOR 2 at the engine: the preferred receipt (newer, 120.00) is consumed first;
    // FIFO would take the older 80.00 layer.
    let f = fx();
    let item = new_item(&f, "prefer", true);
    receive(&f, item, 5_000, 8_000, "2026-12-01");
    let newer = receive(&f, item, 5_000, 12_000, "2026-12-05");
    let day = DateYmd::parse("2026-12-15").unwrap();
    let posted =
        f.t.app
            .write(|tx| {
                let posted = inventory::issue_layers_first(
                    tx,
                    &Issue {
                        item_id: item,
                        kind: MovementKind::PurchaseReturn,
                        qty: 3_000,
                        business_date: day,
                        source: source("PURCHASE_RETURN"),
                        party_name: None,
                        unit_price: None,
                        user_id: f.owner_id,
                        at: START,
                        gate: NegativeGate::default(),
                    },
                    newer.movement_id,
                )?
                .expect("stock item");
                post_journal(
                    tx,
                    day,
                    "Test return".into(),
                    source("PURCHASE_RETURN"),
                    movement_lines(MovementKind::PurchaseReturn, posted.total_cost),
                    f.owner_id,
                    START,
                )?;
                Ok(posted)
            })
            .unwrap();
    assert_eq!(posted.total_cost, -36_000, "3 units at 120.00");
    assert_eq!(balance(&f.t, item), (7_000, 64_000));
}

#[test]
fn f05_fr_023_only_a_stock_adjust_approver_posts_a_count() {
    // MAJOR 5: posting adjusts stock, so it needs stock.adjust.approve (Manager, Owner).
    // A storekeeper may start and enter a count; an opening count posts the same way.
    let f = fx();
    let item = new_item(&f, "post-perm", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    let count = create_count(
        &f,
        &f.sk,
        "perm-count",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    enter(&f.sk, &f, count.count.id, vec![line(item, 800, None)]).unwrap();
    assert_eq!(
        code_of_stock(post_count(&f, &f.sk, count.count.id, "perm-sk")),
        ErrorCode::Forbidden
    );
    assert_eq!(balance(&f.t, item), (1_000, 10_000), "nothing posted");
    post_count(&f, &f.mgr, count.count.id, "perm-mgr").unwrap();
    assert_eq!(balance(&f.t, item), (800, 8_000));
    integrity_clean(&f);
}

fn code_of_stock<T: std::fmt::Debug>(r: sl_app::AppResult<T>) -> ErrorCode {
    r.expect_err("expected an error").code
}

#[test]
fn f05_fr_023_a_count_started_in_a_closed_period_posts_on_its_posting_date() {
    // MINOR: the count was started in June, which is now closed. The count is dated when
    // it posts, so posting in December works; posting into June still fails.
    let f = fx();
    let item = new_item(&f, "count-date", true);
    receive(&f, item, 4_000, 10_000, "2026-06-10");
    let count = create_count(
        &f,
        &f.sk,
        "count-june",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    enter(&f.sk, &f, count.count.id, vec![line(item, 2_000, None)]).unwrap();
    let june: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= '2026-06-10' AND end_date >= '2026-06-10'",
            [],
            |r| r.get(0),
        )
    });
    f.t.app
        .periods_close(
            &f.owner,
            PeriodCloseRequest {
                period_id: june,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    let posted = post_count(&f, &f.mgr, count.count.id, "count-dec").unwrap();
    assert_eq!(posted.count.business_date, "2026-12-15");
    assert_eq!(balance(&f.t, item), (2_000, 20_000));
    integrity_clean(&f);
}

#[test]
fn f05_fr_031_a_storekeeper_cannot_back_date_an_adjustment() {
    let f = fx();
    let item = new_item(&f, "adj-bd", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    let res = f.t.app.stock_adjustment_create(
        &f.sk,
        StockAdjustmentCreateRequest {
            client_request_id: "adj-bd-sk".into(),
            reason: AdjustmentReason::Lost,
            business_date: Some("2026-12-01".into()),
            note: None,
            lines: vec![adj_line(item, -500)],
        },
    );
    assert_eq!(code_of_stock(res), ErrorCode::Forbidden);
    let adj = f.t.app.stock_adjustment_create(
        &f.mgr,
        StockAdjustmentCreateRequest {
            client_request_id: "adj-bd-mgr".into(),
            reason: AdjustmentReason::Lost,
            business_date: Some("2026-12-01".into()),
            note: None,
            lines: vec![adj_line(item, -500)],
        },
    );
    assert!(adj.is_ok(), "a manager may back-date: {adj:?}");
}

#[test]
fn f05_fr_031_open_stock_documents_block_the_period_close() {
    // MINOR: a draft adjustment and an open count dated in the period stop it closing.
    let f = fx();
    let item = new_item(&f, "close-drafts", true);
    receive(&f, item, 1_000, 10_000, "2026-12-01");
    adjustment_draft(
        &f,
        &f.sk,
        "close-adj",
        AdjustmentReason::Lost,
        vec![adj_line(item, -100)],
    );
    create_count(
        &f,
        &f.sk,
        "close-count",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    let december: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= '2026-12-15' AND end_date >= '2026-12-15'",
            [],
            |r| r.get(0),
        )
    });
    let err =
        f.t.app
            .periods_close(
                &f.owner,
                PeriodCloseRequest {
                    period_id: december,
                    acknowledged_warnings: vec![],
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(
        err.details
            .as_ref()
            .and_then(|d| d.get("count"))
            .and_then(|c| c.as_i64()),
        Some(2),
        "the draft adjustment and the open count"
    );
}

/// The month of `date` (2026-06-10 style) as a period id, for closing it.
fn period_of(f: &Fx, date: &str) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= ?1 AND end_date >= ?1",
            [date],
            |r| r.get(0),
        )
    })
}

#[test]
fn f05_fr_031_a_zero_value_adjustment_into_a_closed_period_is_refused() {
    // MINOR: a zero-cost line posts no journal, and the journal was the only place the
    // closed period was checked. The period is now checked before any movement is written.
    let f = fx();
    let item = new_item(&f, "zero-adj-closed", true);
    // One unit at one cent. Issuing one thousandth of it is worth 0.001 cents: zero value.
    receive(&f, item, 1_000, 1, "2026-06-10");
    f.t.app
        .periods_close(
            &f.owner,
            PeriodCloseRequest {
                period_id: period_of(&f, "2026-06-10"),
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    let draft =
        f.t.app
            .stock_adjustment_create(
                &f.mgr,
                StockAdjustmentCreateRequest {
                    client_request_id: "zero-adj-june".into(),
                    reason: AdjustmentReason::Lost,
                    business_date: Some("2026-06-10".into()),
                    note: None,
                    lines: vec![adj_line(item, -1)],
                },
            )
            .unwrap();
    let before = movements(&f.t, item).len();
    let err =
        post_adjustment(&f, &f.mgr, draft.id, "zero-adj-june-post", vec![], None).unwrap_err();
    assert_eq!(err.code, ErrorCode::PeriodClosed);
    assert_eq!(
        movements(&f.t, item).len(),
        before,
        "no movement was written"
    );
    assert_eq!(balance(&f.t, item), (1_000, 1));
    integrity_clean(&f);
}

#[test]
fn f05_fr_023_a_zero_value_count_into_a_closed_period_is_refused() {
    // MINOR: as the adjustment above: a zero-cost loss posts no journal. The count
    // stays open, and no movement is written.
    let f = fx();
    let item = new_item(&f, "zero-count-closed", true);
    receive(&f, item, 1_000, 1, "2026-06-10");
    let count = create_count(
        &f,
        &f.sk,
        "zero-count-june",
        CountMode::Normal,
        vec![item],
        "2026-12-15",
    );
    // One thousandth short: a loss worth 0.001 cents, which rounds to zero.
    enter(&f.sk, &f, count.count.id, vec![line(item, 999, None)]).unwrap();
    f.t.app
        .periods_close(
            &f.owner,
            PeriodCloseRequest {
                period_id: period_of(&f, "2026-06-10"),
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    let before = movements(&f.t, item).len();
    let err = post_count_on(
        &f,
        &f.mgr,
        count.count.id,
        "zero-count-june-post",
        Some("2026-06-10"),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::PeriodClosed);
    assert_eq!(
        movements(&f.t, item).len(),
        before,
        "no movement was written"
    );
    assert_eq!(balance(&f.t, item), (1_000, 1));
    integrity_clean(&f);
}
