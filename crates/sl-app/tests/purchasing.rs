//! F13 goods receiving, pricing, payables and purchase returns at service level:
//! acceptance criteria F13-AC-001..007, business rules F13-BR-001..005, posting
//! effects (stock, payables, GL), reversal rules, rollback, idempotency and
//! permissions. Money is integer cents; quantities are thousandths.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;
use sl_app::AppError;
use sl_app::Ctx;
use sl_app::inventory::{self, Issue, NegativeGate, Source};
use sl_contract::ErrorCode;
use sl_contract::dto::{ApproveRequest, RolesCreateRequest, SettingValue, SettingsUpdateRequest};
use sl_contract::dto::{
    GrnCalculateLineRequest, GrnDetail, GrnIdRequest, GrnLineInput, GrnNewDraftRequest,
    GrnPaymentType, GrnPostRequest, GrnPostResponse, GrnRegisterRequest, GrnReverseRequest,
    GrnSaveDraftRequest, GrnSearchRequest, GrnStatus, ItemCreateRequest, ItemSearchRequest,
    PeriodsSetupRequest, PurchaseReturnFromGrnRequest, PurchaseReturnIdRequest,
    PurchaseReturnLineInput, PurchaseReturnNewDraftRequest, PurchaseReturnPostRequest,
    PurchaseReturnSaveDraftRequest, RefundType, SupplierCreateRequest,
};
use sl_domain::stock::MovementKind;
use sl_testkit::app::START;
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp, assert_integrity};

struct Fx {
    t: TestApp,
    owner: Ctx,
    sk: Ctx,
    mgr: Ctx,
    cat: i64,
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
    let supplier = t
        .app
        .suppliers_create(
            &owner,
            SupplierCreateRequest {
                client_request_id: "sup-1".into(),
                code: "SUP1".into(),
                name: "Lanka Parts Supply".into(),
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
        supplier,
    }
}

fn new_item(f: &Fx, tag: &str, price: i64) -> i64 {
    f.t.app
        .items_create(
            &f.owner,
            ItemCreateRequest {
                tax_code_id: None,
                client_request_id: format!("item-{tag}"),
                code: None,
                description: format!("Test part {tag}"),
                category_id: f.cat,
                make_id: None,
                country_id: None,
                unit: "PCS".into(),
                part_no: None,
                barcode: None,
                is_stock: true,
                bin_location: None,
                fitments: vec![],
                selling_price: Some(price),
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

fn line(item: i64, qty: i64, price: i64) -> GrnLineInput {
    GrnLineInput {
        item_id: item,
        qty,
        supplier_price: Some(price),
        discount_bp: None,
        margin_bp: None,
        selling_price: None,
        update_price: None,
        label_qty: None,
    }
}

fn save(
    f: &Fx,
    ctx: &Ctx,
    grn_id: i64,
    invoice: &str,
    lines: Vec<GrnLineInput>,
    payment: GrnPaymentType,
) -> GrnDetail {
    f.t.app
        .grn_save_draft(
            ctx,
            GrnSaveDraftRequest {
                grn_id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some(invoice.into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: payment,
                notes: None,
                lines,
                extra_costs: vec![],
            },
        )
        .unwrap()
}

fn draft(f: &Fx, ctx: &Ctx, tag: &str) -> GrnDetail {
    f.t.app
        .grn_new_draft(
            ctx,
            GrnNewDraftRequest {
                client_request_id: format!("draft-{tag}"),
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
            },
        )
        .unwrap()
}

fn post(
    f: &Fx,
    ctx: &Ctx,
    grn_id: i64,
    tag: &str,
    acks: Vec<&str>,
) -> Result<GrnPostResponse, AppError> {
    f.t.app.grn_post(
        ctx,
        GrnPostRequest {
            client_request_id: format!("post-{tag}"),
            grn_id,
            acknowledged_warnings: acks.into_iter().map(String::from).collect(),
        },
    )
}

/// A posted credit GRN of the given lines.
fn receive(f: &Fx, tag: &str, invoice: &str, lines: Vec<GrnLineInput>) -> GrnPostResponse {
    let d = draft(f, &f.sk, tag);
    save(f, &f.sk, d.id, invoice, lines, GrnPaymentType::Credit);
    post(f, &f.mgr, d.id, tag, vec![]).unwrap()
}

fn stock(t: &TestApp, item: i64) -> (i64, i64) {
    t.sql(|c| {
        c.query_row(
            "SELECT qty, value FROM stock_balances WHERE item_id = ?1",
            [item],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .or(Ok((0, 0)))
    })
}

fn ap_balance(t: &TestApp, supplier: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM ap_entries WHERE supplier_id = ?1",
            [supplier],
            |r| r.get(0),
        )
    })
}

fn gl_balance(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(l.debit - l.credit), 0) FROM journal_lines l
             JOIN gl_accounts a ON a.id = l.account_id WHERE a.code = ?1",
            [code],
            |r| r.get(0),
        )
    })
}

fn item_row(t: &TestApp, item: i64) -> (i64, i64, i64, i64) {
    t.sql(|c| {
        c.query_row(
            "SELECT last_cost, selling_price, last_supplier_price, margin_bp FROM items WHERE id = ?1",
            [item],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
    })
}

fn price_history_count(t: &TestApp, item: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM item_price_history WHERE item_id = ?1",
            [item],
            |r| r.get(0),
        )
    })
}

fn code_of<T: std::fmt::Debug>(r: Result<T, AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn grn_number(g: &GrnDetail) -> String {
    g.number.clone().expect("posted GRN has a number")
}

#[test]
fn f13_ac_001_discount_then_margin_rounds_to_the_retail_price() {
    let f = fx();
    // Price 500.00, discount 10 %, margin 35 %: cost 450.00; 607.50 → 607 → 605.
    let r =
        f.t.app
            .grn_calculate_line(
                &f.sk,
                GrnCalculateLineRequest {
                    supplier_price: 50_000,
                    discount_bp: Some(1_000),
                    unit_cost: None,
                    margin_bp: Some(3_500),
                    current_selling_price: Some(70_000),
                },
            )
            .unwrap();
    assert_eq!(r.unit_cost, 45_000);
    assert_eq!(r.selling_price, 60_500);
    // The change from the current price is shown (F13-FR-004): 70.00 → 605.00.
    assert_eq!(r.price_change_bp, Some(-1_357));
}

#[test]
fn f13_ac_002_margin_on_cost_rounds_by_the_retail_rules() {
    let f = fx();
    let calc = |cost: i64, margin: i32| {
        f.t.app
            .grn_calculate_line(
                &f.sk,
                GrnCalculateLineRequest {
                    supplier_price: cost,
                    discount_bp: None,
                    unit_cost: None,
                    margin_bp: Some(margin),
                    current_selling_price: None,
                },
            )
            .unwrap()
            .selling_price
    };
    assert_eq!(calc(12_000, 2_500), 15_000, "cost 120 at 25 % is 150");
    // Cost 101 at 30 %: 131.30 → 131 → retail rounding 130 (Rs 10 and above).
    assert_eq!(calc(10_100, 3_000), 13_000);
}

#[test]
fn f13_ac_003_the_second_line_takes_the_first_lines_discount_and_margin() {
    let f = fx();
    let a = new_item(&f, "ac3a", 0);
    let b = new_item(&f, "ac3b", 0);
    let d = draft(&f, &f.sk, "ac3");
    let mut first = line(a, 2_000, 50_000);
    first.discount_bp = Some(1_000);
    first.margin_bp = Some(3_500);
    let second = line(b, 1_000, 20_000);
    let saved = save(
        &f,
        &f.sk,
        d.id,
        "AC3",
        vec![first, second],
        GrnPaymentType::Credit,
    );
    assert_eq!(saved.lines[0].discount_bp, Some(1_000));
    assert_eq!(saved.lines[0].margin_bp, 3_500);
    assert_eq!(
        saved.lines[1].discount_bp,
        Some(1_000),
        "discount from line 1"
    );
    assert_eq!(saved.lines[1].margin_bp, 3_500, "margin from line 1");
    assert_eq!(saved.lines[1].unit_cost, Some(18_000));
    // Cost 180.00 at 35 % is 243.00 → 243 → 240 (retail rounding), i.e. Rs 240.00.
    assert_eq!(saved.lines[1].selling_price, 24_000);
}

#[test]
fn f13_ac_004_posting_raises_stock_payables_and_the_journal_balances() {
    let f = fx();
    let a = new_item(&f, "ac4a", 0);
    let b = new_item(&f, "ac4b", 0);
    let posted = receive(
        &f,
        "ac4",
        "INV-4",
        vec![line(a, 10_000, 12_000), line(b, 2_000, 5_000)],
    );
    assert_eq!(grn_number(&posted.grn), "GRN-000001");
    assert_eq!(posted.grn.status, GrnStatus::Posted);
    assert_eq!(posted.movements, 2);
    assert_eq!(stock(&f.t, a), (10_000, 120_000));
    assert_eq!(stock(&f.t, b), (2_000, 10_000));
    // The supplier balance rises by the grand total: 1,200.00 + 100.00.
    assert_eq!(posted.grn.totals.grand_total, Some(130_000));
    assert_eq!(ap_balance(&f.t, f.supplier), 130_000);
    assert_eq!(
        gl_balance(&f.t, "1300"),
        130_000,
        "inventory debited at landed cost"
    );
    assert_eq!(gl_balance(&f.t, "2000"), -130_000, "payables credited");
    assert!(posted.journal_number.starts_with("JE-"));
    assert_integrity(&f.t.db).expect("IC-1..IC-11 hold after a GRN");
}

#[test]
fn f13_ac_005_return_of_three_units_uses_the_grn_layer_cost_and_lowers_the_balance() {
    let f = fx();
    let a = new_item(&f, "ac5", 0);
    let g = receive(&f, "ac5", "INV-5", vec![line(a, 10_000, 12_000)]);
    let cost = 12_000;
    let grn_line = g.grn.lines[0].id;

    let prefilled =
        f.t.app
            .purchase_return_from_grn(
                &f.mgr,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-from-5".into(),
                    grn_id: g.grn.id,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    assert_eq!(
        prefilled.lines[0].qty, 10_000,
        "pre-filled with the whole returnable qty"
    );
    assert_eq!(prefilled.lines[0].returnable_qty, Some(10_000));

    let saved =
        f.t.app
            .purchase_return_save_draft(
                &f.mgr,
                PurchaseReturnSaveDraftRequest {
                    return_id: prefilled.id,
                    business_date: None,
                    reason: "Damaged in transit".into(),
                    refund_type: RefundType::Payable,
                    notes: None,
                    lines: vec![PurchaseReturnLineInput {
                        grn_line_id: Some(grn_line),
                        item_id: a,
                        qty: 3_000,
                    }],
                },
            )
            .unwrap();
    assert_eq!(saved.lines[0].unit_cost, Some(cost));
    assert_eq!(saved.total, Some(36_000));

    let before = ap_balance(&f.t, f.supplier);
    let posted =
        f.t.app
            .purchase_return_post(
                &f.mgr,
                PurchaseReturnPostRequest {
                    client_request_id: "post-pr-5".into(),
                    return_id: prefilled.id,
                    acknowledged_warnings: vec![],
                    approval_token: None,
                },
            )
            .unwrap();
    assert_eq!(posted.purchase_return.number.as_deref(), Some("PR-000001"));
    assert_eq!(
        ap_balance(&f.t, f.supplier),
        before - 36_000,
        "balance lowered by 3 × cost"
    );
    assert_eq!(stock(&f.t, a), (7_000, 84_000));
    // The stock left at the GRN's own layer cost.
    let movement_cost: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT unit_cost FROM stock_movements WHERE type = 'PURCHASE_RETURN'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(movement_cost, cost);
    assert_integrity(&f.t.db).expect("integrity after a purchase return");
}

#[test]
fn f13_ac_006_a_duplicate_supplier_invoice_warns_and_needs_acknowledgement() {
    let f = fx();
    let a = new_item(&f, "ac6", 0);
    receive(&f, "ac6a", "DUP-1", vec![line(a, 1_000, 1_000)]);
    let d = draft(&f, &f.sk, "ac6b");
    save(
        &f,
        &f.sk,
        d.id,
        "DUP-1",
        vec![line(a, 1_000, 1_000)],
        GrnPaymentType::Credit,
    );
    let v =
        f.t.app
            .grn_validate(&f.sk, GrnIdRequest { grn_id: d.id })
            .unwrap();
    let w = v
        .warnings
        .iter()
        .find(|w| w.code == "DUPLICATE_SUPPLIER_INVOICE")
        .expect("duplicate invoice warning");
    assert!(w.message.contains("GRN-000001"));
    assert_eq!(
        code_of(post(&f, &f.mgr, d.id, "ac6b", vec![])),
        ErrorCode::Validation
    );
    post(&f, &f.mgr, d.id, "ac6c", vec!["DUPLICATE_SUPPLIER_INVOICE"]).unwrap();
}

#[test]
fn f13_ac_007_quick_created_item_is_usable_on_a_grn_and_found_by_search() {
    let f = fx();
    let created =
        f.t.app
            .items_create(
                &f.owner,
                ItemCreateRequest {
                    tax_code_id: None,
                    client_request_id: "quick-7".into(),
                    code: None,
                    description: "Quick brake pad 7".into(),
                    category_id: f.cat,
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
                },
            )
            .unwrap()
            .item;
    let d = draft(&f, &f.sk, "ac7");
    let saved = save(
        &f,
        &f.sk,
        d.id,
        "AC7",
        vec![line(created.id, 1_000, 2_500)],
        GrnPaymentType::Credit,
    );
    assert_eq!(saved.lines[0].item_code, created.code);
    let hits =
        f.t.app
            .items_search(
                &f.sk,
                ItemSearchRequest {
                    query: Some("Quick brake pad 7".into()),
                    ..ItemSearchRequest::default()
                },
            )
            .unwrap();
    assert!(hits.hits.iter().any(|h| h.id == created.id));
}

#[test]
fn f13_br_001_extra_costs_spread_by_value_exactly_into_landed_layers() {
    let f = fx();
    let a = new_item(&f, "br1a", 0);
    let b = new_item(&f, "br1b", 0);
    let c = new_item(&f, "br1c", 0);
    let d = draft(&f, &f.sk, "br1");
    // Values: 30.00, 10.00 and 20.00 → 60.00 of goods; Rs 10.00 of freight.
    let saved =
        f.t.app
            .grn_save_draft(
                &f.sk,
                GrnSaveDraftRequest {
                    grn_id: d.id,
                    supplier_id: f.supplier,
                    business_date: Some("2026-12-15".into()),
                    supplier_invoice_no: Some("BR1".into()),
                    supplier_invoice_date: None,
                    supplier_invoice_total: None,
                    payment_type: GrnPaymentType::Credit,
                    notes: None,
                    lines: vec![
                        line(a, 3_000, 1_000),
                        line(b, 1_000, 1_000),
                        line(c, 1_000, 2_000),
                    ],
                    extra_costs: vec![sl_contract::dto::GrnExtraCostInput {
                        description: "Freight".into(),
                        amount: 1_000,
                        payable_to: sl_contract::dto::ExtraCostPayee::Supplier,
                        payee_supplier_id: None,
                        gl_account_id: None,
                    }],
                },
            )
            .unwrap();
    assert_eq!(saved.totals.extra_cost_total, Some(1_000));
    let posted = post(&f, &f.mgr, d.id, "br1", vec![]).unwrap();
    // 1,000 cents over 3,000 : 1,000 : 2,000 → 500, 166.67 and 333.33: 500, 167, 333.
    let shares: Vec<i64> = posted
        .grn
        .lines
        .iter()
        .map(|l| l.extra_cost_share.unwrap())
        .collect();
    assert_eq!(shares, vec![500, 167, 333]);
    assert_eq!(shares.iter().sum::<i64>(), 1_000);
    let landed = stock(&f.t, a).1 + stock(&f.t, b).1 + stock(&f.t, c).1;
    assert_eq!(landed, 7_000, "landed value = goods + freight");
    assert_eq!(ap_balance(&f.t, f.supplier), 7_000);
    assert_integrity(&f.t.db).expect("IC-1..IC-11 hold with spread costs");
}

#[test]
fn f13_br_002_selling_price_rules_and_zero_margin_keeps_the_price() {
    let f = fx();
    let item = new_item(&f, "br2", 17_500);
    let d = draft(&f, &f.sk, "br2");
    let mut l = line(item, 1_000, 12_000);
    l.margin_bp = Some(0);
    let saved = save(&f, &f.sk, d.id, "BR2", vec![l], GrnPaymentType::Credit);
    assert_eq!(
        saved.lines[0].selling_price, 17_500,
        "zero margin keeps the current price"
    );
    assert_eq!(saved.lines[0].previous_selling_price, Some(17_500));
    assert!(!saved.lines[0].update_price, "no change, nothing to update");
}

#[test]
fn f13_br_004_quantities_must_be_positive() {
    let f = fx();
    let item = new_item(&f, "br4", 0);
    let d = draft(&f, &f.sk, "br4");
    let err =
        f.t.app
            .grn_save_draft(
                &f.sk,
                GrnSaveDraftRequest {
                    grn_id: d.id,
                    supplier_id: f.supplier,
                    business_date: None,
                    supplier_invoice_no: Some("BR4".into()),
                    supplier_invoice_date: None,
                    supplier_invoice_total: None,
                    payment_type: GrnPaymentType::Credit,
                    notes: None,
                    lines: vec![line(item, 0, 1_000)],
                    extra_costs: vec![],
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
}

#[test]
fn f13_br_005_newest_purchase_sets_cost_and_selling_price_only_on_update() {
    let f = fx();
    let item = new_item(&f, "br5", 20_000);
    // First GRN: the price is kept (update_price off).
    let d1 = draft(&f, &f.sk, "br5a");
    let mut keep = line(item, 1_000, 12_000);
    keep.update_price = Some(false);
    keep.margin_bp = Some(5_000);
    save(&f, &f.sk, d1.id, "BR5A", vec![keep], GrnPaymentType::Credit);
    post(&f, &f.mgr, d1.id, "br5a", vec![]).unwrap();
    let (last_cost, selling, last_supplier_price, margin) = item_row(&f.t, item);
    assert_eq!(last_cost, 12_000, "the newest purchase sets the cost");
    assert_eq!(
        selling, 20_000,
        "the selling price stays until update_price"
    );
    assert_eq!(last_supplier_price, 12_000);
    assert_eq!(margin, 5_000);
    assert_eq!(price_history_count(&f.t, item), 0);

    // Second GRN: update the selling price; history is written.
    let d2 = draft(&f, &f.sk, "br5b");
    let mut up = line(item, 1_000, 13_000);
    up.margin_bp = Some(3_000);
    save(&f, &f.sk, d2.id, "BR5B", vec![up], GrnPaymentType::Credit);
    post(&f, &f.mgr, d2.id, "br5b", vec![]).unwrap();
    let (last_cost, selling, _, _) = item_row(&f.t, item);
    assert_eq!(last_cost, 13_000);
    // Cost 130.00 at 30 % is 169.00 → 169 → 170 (retail rounding).
    assert_eq!(selling, 17_000);
    assert_eq!(price_history_count(&f.t, item), 1);
    assert_integrity(&f.t.db).expect("integrity after price updates");
}

#[test]
fn f13_fr_008_a_draft_is_saved_and_resumed_without_touching_stock_or_payables() {
    let f = fx();
    let item = new_item(&f, "fr8", 0);
    let d = draft(&f, &f.sk, "fr8");
    save(
        &f,
        &f.sk,
        d.id,
        "FR8",
        vec![line(item, 2_000, 3_000)],
        GrnPaymentType::Credit,
    );
    let resumed =
        f.t.app
            .grn_get(&f.sk, GrnIdRequest { grn_id: d.id })
            .unwrap();
    assert_eq!(resumed.status, GrnStatus::Draft);
    assert_eq!(resumed.lines.len(), 1);
    assert_eq!(resumed.totals.net_total, Some(6_000));
    assert_eq!(stock(&f.t, item), (0, 0));
    assert_eq!(ap_balance(&f.t, f.supplier), 0);
    // A draft that has no stock lines or invoice number cannot be posted.
    let blank = draft(&f, &f.sk, "fr8b");
    let v =
        f.t.app
            .grn_validate(&f.sk, GrnIdRequest { grn_id: blank.id })
            .unwrap();
    assert!(v.errors.iter().any(|e| e.field == "supplier_invoice_no"));
}

#[test]
fn f13_fr_010_supplier_payables_lists_open_items_and_the_balance() {
    let f = fx();
    let a = new_item(&f, "pay", 0);
    let g = receive(&f, "pay", "PAY-1", vec![line(a, 2_000, 5_000)]);
    let r =
        f.t.app
            .supplier_payables_get(
                &f.mgr,
                sl_contract::dto::SupplierIdRequest { id: f.supplier },
            )
            .unwrap();
    assert_eq!(Some(r.balance), g.grn.totals.grand_total);
    assert_eq!(r.open_items.len(), 1);
    assert_eq!(r.open_items[0].doc_type, "GRN");
    assert_eq!(r.open_items[0].open_amount, 10_000);
    assert_eq!(
        r.open_items[0].supplier_invoice_no.as_deref(),
        Some("PAY-1")
    );
    let payables = |ctx: &Ctx| {
        f.t.app
            .supplier_payables_get(ctx, sl_contract::dto::SupplierIdRequest { id: f.supplier })
    };
    assert_eq!(
        payables(&f.mgr).unwrap().balance,
        10_000,
        "payables viewers see the balance"
    );
    // F12 / users-and-roles: stock.view is not a payables permission.
    assert_eq!(
        payables(&f.sk).unwrap_err().code,
        ErrorCode::Forbidden,
        "a storekeeper (stock.view only) cannot see supplier balances"
    );
}

#[test]
fn f13_fr_010_cash_grn_credits_cash_and_raises_no_payable() {
    let f = fx();
    let item = new_item(&f, "fr10", 0);
    let d = draft(&f, &f.sk, "fr10");
    save(
        &f,
        &f.sk,
        d.id,
        "CASH-1",
        vec![line(item, 1_000, 5_000)],
        GrnPaymentType::Cash,
    );
    post(&f, &f.mgr, d.id, "fr10", vec![]).unwrap();
    assert_eq!(gl_balance(&f.t, "1000"), -5_000, "cash paid");
    assert_eq!(ap_balance(&f.t, f.supplier), 0, "no payable");
    assert_integrity(&f.t.db).expect("integrity after a cash GRN");
}

#[test]
fn f13_fr_010_posting_is_rolled_back_when_the_journal_cannot_post() {
    let f = fx();
    let item = new_item(&f, "rollback", 0);
    let d = draft(&f, &f.sk, "rollback");
    save(
        &f,
        &f.sk,
        d.id,
        "RB-1",
        vec![line(item, 1_000, 5_000)],
        GrnPaymentType::Credit,
    );
    // Remove the payables mapping: the journal cannot post after the stock is in.
    f.t.sql(|c| {
        c.execute(
            "DELETE FROM posting_map WHERE event_key = 'GRN.PAYABLE'",
            [],
        )
        .map(|_| ())
    });
    let err = post(&f, &f.mgr, d.id, "rollback", vec![]).unwrap_err();
    assert_eq!(
        err.code,
        ErrorCode::Conflict,
        "the posting map has no GRN.PAYABLE account"
    );
    assert_eq!(stock(&f.t, item), (0, 0), "no stock survives");
    assert_eq!(ap_balance(&f.t, f.supplier), 0);
    let status: String = f.t.sql(|c| {
        c.query_row("SELECT status FROM grns WHERE id = ?1", [d.id], |r| {
            r.get(0)
        })
    });
    assert_eq!(status, "DRAFT");
    let numbers: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM grns WHERE number IS NOT NULL",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(numbers, 0, "no GRN number was used");
    let moves: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r.get(0)));
    assert_eq!(moves, 0);
    assert_integrity(&f.t.db).expect("integrity after the rollback");
}

#[test]
fn f13_fr_010_replaying_a_post_returns_the_same_grn_without_stock_twice() {
    let f = fx();
    let item = new_item(&f, "idem", 0);
    let d = draft(&f, &f.sk, "idem");
    save(
        &f,
        &f.sk,
        d.id,
        "IDEM-1",
        vec![line(item, 1_000, 5_000)],
        GrnPaymentType::Credit,
    );
    let first = post(&f, &f.mgr, d.id, "idem", vec![]).unwrap();
    let again = post(&f, &f.mgr, d.id, "idem", vec![]).unwrap();
    assert_eq!(first.grn, again.grn);
    assert_eq!(stock(&f.t, item), (1_000, 5_000));
}

#[test]
fn f13_fr_012_a_grn_whose_stock_was_sold_cannot_be_reversed() {
    let f = fx();
    let a = new_item(&f, "fr12a", 0);
    let g = receive(&f, "fr12", "INV-12", vec![line(a, 4_000, 1_000)]);
    // A sale of two units (no sales module yet: issue the stock the way a sale does).
    f.t.app
        .write(|tx| {
            inventory::issue(
                tx,
                &Issue {
                    item_id: a,
                    kind: MovementKind::Sale,
                    qty: 2_000,
                    business_date: sl_domain::date::DateYmd::parse("2026-12-15").unwrap(),
                    source: Source {
                        source_type: "SALE",
                        source_id: None,
                        source_line_id: None,
                    },
                    party_name: None,
                    unit_price: None,
                    user_id: 1,
                    at: START,
                    gate: NegativeGate::default(),
                },
            )
            .map(|_| ())
        })
        .unwrap();
    let err =
        f.t.app
            .grn_reverse(
                &f.owner,
                GrnReverseRequest {
                    client_request_id: "rev-12".into(),
                    grn_id: g.grn.id,
                    reason: "Wrong supplier".into(),
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(
        err.details
            .as_ref()
            .and_then(|d| d.get("reason"))
            .and_then(|r| r.as_str()),
        Some("STOCK_SOLD")
    );
    assert_eq!(stock(&f.t, a), (2_000, 2_000), "2 units left at Rs 10.00");
}

#[test]
fn f13_fr_012_a_grn_with_allocated_payment_cannot_be_reversed() {
    let f = fx();
    let a = new_item(&f, "fr12b", 0);
    let g = receive(&f, "fr12b", "INV-12B", vec![line(a, 1_000, 1_000)]);
    let entry: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM ap_entries WHERE doc_type = 'GRN'",
            [],
            |r| r.get(0),
        )
    });
    // A payment of 500 allocated to the open item (payments are deferred; the table is the rule).
    f.t.sql(|c| {
        c.execute(
            "INSERT INTO ap_entries (supplier_id, business_date, due_date, doc_type, doc_id, doc_no, amount, created_at, created_by)
             SELECT supplier_id, '2026-12-15', NULL, 'SUPPLIER_PAYMENT', 9001, 'SP-TEST', -500, ?2, 1
             FROM ap_entries WHERE id = ?1",
            rusqlite::params![entry, START],
        )?;
        c.execute(
            "INSERT INTO ap_allocations (owed_entry_id, settle_entry_id, amount, source_type, source_id, business_date, allocated_at, allocated_by)
             VALUES (?1, (SELECT id FROM ap_entries WHERE doc_type = 'SUPPLIER_PAYMENT'), 500, 'SUPPLIER_PAYMENT', 9001, '2026-12-15', ?2, 1)",
            rusqlite::params![entry, START],
        )
        .map(|_| ())
    });
    let err =
        f.t.app
            .grn_reverse(
                &f.owner,
                GrnReverseRequest {
                    client_request_id: "rev-12b".into(),
                    grn_id: g.grn.id,
                    reason: "Paid already".into(),
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(
        err.details
            .as_ref()
            .and_then(|d| d.get("reason"))
            .and_then(|r| r.as_str()),
        Some("PAYMENT_ALLOCATED")
    );
}

#[test]
fn f13_fr_012_an_unsold_grn_reverses_stock_payables_and_the_journal() {
    let f = fx();
    let a = new_item(&f, "fr12c", 0);
    let g = receive(&f, "fr12c", "INV-12C", vec![line(a, 1_000, 2_000)]);
    let rev =
        f.t.app
            .grn_reverse(
                &f.owner,
                GrnReverseRequest {
                    client_request_id: "rev-12c".into(),
                    grn_id: g.grn.id,
                    reason: "Entered twice".into(),
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    assert_eq!(rev.status, GrnStatus::Reversed);
    assert_eq!(stock(&f.t, a), (0, 0));
    assert_eq!(ap_balance(&f.t, f.supplier), 0);
    assert_eq!(gl_balance(&f.t, "1300"), 0);
    assert_eq!(gl_balance(&f.t, "2000"), 0);
    assert_integrity(&f.t.db).expect("integrity after a GRN reversal");
}

#[test]
fn f13_fr_020_free_form_return_uses_the_last_cost_and_can_refund_cash() {
    let f = fx();
    let a = new_item(&f, "fr20", 0);
    receive(&f, "fr20", "INV-20", vec![line(a, 5_000, 4_000)]);
    let d =
        f.t.app
            .purchase_return_new_draft(
                &f.mgr,
                PurchaseReturnNewDraftRequest {
                    client_request_id: "pr-free-20".into(),
                    supplier_id: f.supplier,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    let saved =
        f.t.app
            .purchase_return_save_draft(
                &f.mgr,
                PurchaseReturnSaveDraftRequest {
                    return_id: d.id,
                    business_date: None,
                    reason: "Wrong model".into(),
                    refund_type: RefundType::Cash,
                    notes: None,
                    lines: vec![PurchaseReturnLineInput {
                        grn_line_id: None,
                        item_id: a,
                        qty: 1_000,
                    }],
                },
            )
            .unwrap();
    assert_eq!(
        saved.lines[0].unit_cost,
        Some(4_000),
        "free-form return values at the last cost"
    );
    let before = ap_balance(&f.t, f.supplier);
    let posted =
        f.t.app
            .purchase_return_post(
                &f.mgr,
                PurchaseReturnPostRequest {
                    client_request_id: "post-pr-20".into(),
                    return_id: d.id,
                    acknowledged_warnings: vec![],
                    approval_token: None,
                },
            )
            .unwrap();
    assert_eq!(posted.purchase_return.total, Some(4_000));
    assert_eq!(
        ap_balance(&f.t, f.supplier),
        before,
        "cash refund: the payable is not touched"
    );
    assert_integrity(&f.t.db).expect("integrity after a cash refund return");
}

#[test]
fn f13_fr_020_return_quantity_is_capped_and_a_reason_is_required() {
    let f = fx();
    let a = new_item(&f, "fr20b", 0);
    let g = receive(&f, "fr20b", "INV-20B", vec![line(a, 10_000, 1_000)]);
    let grn_line = g.grn.lines[0].id;
    let d =
        f.t.app
            .purchase_return_from_grn(
                &f.mgr,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-cap".into(),
                    grn_id: g.grn.id,
                    business_date: None,
                },
            )
            .unwrap();
    let too_many = f.t.app.purchase_return_save_draft(
        &f.mgr,
        PurchaseReturnSaveDraftRequest {
            return_id: d.id,
            business_date: None,
            reason: "x".into(),
            refund_type: RefundType::Payable,
            notes: None,
            lines: vec![PurchaseReturnLineInput {
                grn_line_id: Some(grn_line),
                item_id: a,
                qty: 10_001,
            }],
        },
    );
    assert_eq!(code_of(too_many), ErrorCode::Validation);

    let no_reason =
        f.t.app
            .purchase_return_save_draft(
                &f.mgr,
                PurchaseReturnSaveDraftRequest {
                    return_id: d.id,
                    business_date: None,
                    reason: "  ".into(),
                    refund_type: RefundType::Payable,
                    notes: None,
                    lines: vec![PurchaseReturnLineInput {
                        grn_line_id: Some(grn_line),
                        item_id: a,
                        qty: 4_000,
                    }],
                },
            )
            .unwrap();
    assert!(no_reason.reason.is_empty());
    assert_eq!(
        code_of(f.t.app.purchase_return_post(
            &f.mgr,
            PurchaseReturnPostRequest {
                client_request_id: "post-no-reason".into(),
                return_id: d.id,
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )),
        ErrorCode::Validation
    );
}

#[test]
fn f13_fr_020_a_posted_return_cannot_change_and_returns_after_posting_see_less() {
    let f = fx();
    let a = new_item(&f, "fr20c", 0);
    let g = receive(&f, "fr20c", "INV-20C", vec![line(a, 4_000, 1_000)]);
    let grn_line = g.grn.lines[0].id;
    let d =
        f.t.app
            .purchase_return_from_grn(
                &f.mgr,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-20c".into(),
                    grn_id: g.grn.id,
                    business_date: None,
                },
            )
            .unwrap();
    f.t.app
        .purchase_return_save_draft(
            &f.mgr,
            PurchaseReturnSaveDraftRequest {
                return_id: d.id,
                business_date: None,
                reason: "Faulty".into(),
                refund_type: RefundType::Payable,
                notes: None,
                lines: vec![PurchaseReturnLineInput {
                    grn_line_id: Some(grn_line),
                    item_id: a,
                    qty: 1_000,
                }],
            },
        )
        .unwrap();
    f.t.app
        .purchase_return_post(
            &f.mgr,
            PurchaseReturnPostRequest {
                client_request_id: "post-20c".into(),
                return_id: d.id,
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();
    let edit = f.t.app.purchase_return_save_draft(
        &f.mgr,
        PurchaseReturnSaveDraftRequest {
            return_id: d.id,
            business_date: None,
            reason: "Changed".into(),
            refund_type: RefundType::Payable,
            notes: None,
            lines: vec![],
        },
    );
    assert_eq!(code_of(edit), ErrorCode::Conflict);
    let again =
        f.t.app
            .purchase_return_from_grn(
                &f.mgr,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-20c-2".into(),
                    grn_id: g.grn.id,
                    business_date: None,
                },
            )
            .unwrap();
    assert_eq!(
        again.lines[0].qty, 3_000,
        "only the 3 units not yet returned are offered"
    );
    let printed =
        f.t.app
            .purchase_return_print(&f.mgr, PurchaseReturnIdRequest { return_id: d.id })
            .unwrap();
    assert!(printed.content.contains("PURCHASE RETURN PR-000001"));
    assert_eq!(printed.copy_no, 1);
}

#[test]
fn f13_perm_storekeeper_drafts_but_cannot_post_reverse_or_see_costs_in_the_register() {
    let f = fx();
    let item = new_item(&f, "perm", 0);
    let d = draft(&f, &f.sk, "perm");
    save(
        &f,
        &f.sk,
        d.id,
        "PERM-1",
        vec![line(item, 1_000, 2_000)],
        GrnPaymentType::Credit,
    );
    assert_eq!(
        code_of(post(&f, &f.sk, d.id, "perm-sk", vec![])),
        ErrorCode::Forbidden
    );
    let g = post(&f, &f.mgr, d.id, "perm-mgr", vec![]).unwrap();
    assert_eq!(
        code_of(f.t.app.grn_reverse(
            &f.sk,
            GrnReverseRequest {
                client_request_id: "rev-perm".into(),
                grn_id: g.grn.id,
                reason: "no".into(),
                business_date: None,
            },
        )),
        ErrorCode::Forbidden
    );
    // The storekeeper role sees costs by default; take items.view_cost away to test SEC-009.
    let sk_cost =
        f.t.app
            .grn_get(&f.sk, GrnIdRequest { grn_id: g.grn.id })
            .unwrap();
    assert_eq!(sk_cost.lines[0].value, Some(2_000));
    f.t.sql(|c| {
        c.execute(
            "DELETE FROM role_permissions WHERE role_id = (SELECT id FROM roles WHERE code = 'STOREKEEPER')
               AND permission = 'items.view_cost'",
            [],
        )
        .map(|_| ())
    });
    let sk = f.t.login("SK1", "sk1-pass").unwrap();
    let view =
        f.t.app
            .grn_get(&sk, GrnIdRequest { grn_id: g.grn.id })
            .unwrap();
    assert_eq!(
        view.lines[0].unit_cost, None,
        "SEC-009: no cost without items.view_cost"
    );
    assert_eq!(view.lines[0].value, None);
    let reg =
        f.t.app
            .grn_register(
                &sk,
                GrnRegisterRequest {
                    from: "2026-12-01".into(),
                    to: "2026-12-31".into(),
                    supplier_id: None,
                },
            )
            .unwrap();
    assert_eq!(reg.rows.len(), 1);
    assert_eq!(reg.total_value, None);
    assert_eq!(reg.rows[0].value, None);
    let reg_mgr =
        f.t.app
            .grn_register(
                &f.mgr,
                GrnRegisterRequest {
                    from: "2026-12-01".into(),
                    to: "2026-12-31".into(),
                    supplier_id: Some(f.supplier),
                },
            )
            .unwrap();
    assert_eq!(reg_mgr.total_value, Some(2_000));
}

#[test]
fn f13_search_finds_grns_by_invoice_and_status() {
    let f = fx();
    let a = new_item(&f, "search", 0);
    let g = receive(&f, "search", "SRCH-77", vec![line(a, 1_000, 1_000)]);
    let rows =
        f.t.app
            .grn_search(
                &f.sk,
                GrnSearchRequest {
                    query: Some("SRCH-7".into()),
                    supplier_id: None,
                    status: Some(GrnStatus::Posted),
                    from: None,
                    to: None,
                    limit: None,
                },
            )
            .unwrap();
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.rows[0].id, g.grn.id);
    let printed =
        f.t.app
            .grn_print(&f.sk, GrnIdRequest { grn_id: g.grn.id })
            .unwrap();
    assert!(printed.content.contains("GOODS RECEIVED NOTE GRN-000001"));
    assert_eq!(printed.copy_no, 1);
}

// ── Regression tests for the slice 8–11 review (F05 / F13) ──────────────────

fn ap_rows(t: &TestApp, doc_type: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM ap_entries WHERE doc_type = ?1",
            [doc_type],
            |r| r.get(0),
        )
    })
}

fn supplier_extra(amount: i64) -> sl_contract::dto::GrnExtraCostInput {
    sl_contract::dto::GrnExtraCostInput {
        description: "Freight".into(),
        amount,
        payable_to: sl_contract::dto::ExtraCostPayee::Supplier,
        payee_supplier_id: None,
        gl_account_id: None,
    }
}

/// A credit GRN dated `date` and entered by `ctx`, posted by `ctx`.
fn receive_dated(
    f: &Fx,
    ctx: &Ctx,
    tag: &str,
    date: &str,
    item: i64,
    qty: i64,
    price: i64,
) -> GrnPostResponse {
    let d =
        f.t.app
            .grn_new_draft(
                ctx,
                GrnNewDraftRequest {
                    client_request_id: format!("draft-{tag}"),
                    supplier_id: f.supplier,
                    business_date: Some(date.into()),
                },
            )
            .unwrap();
    f.t.app
        .grn_save_draft(
            ctx,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some(date.into()),
                supplier_invoice_no: Some(tag.into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![line(item, qty, price)],
                extra_costs: vec![],
            },
        )
        .unwrap();
    post(f, ctx, d.id, tag, vec![]).unwrap()
}

/// A role that can draft and post a GRN but may not back-date (no documents.backdate)
/// and may not see costs (no items.view_cost).
fn create_role(f: &Fx, code: &str, permissions: &[&str]) {
    f.t.app
        .roles_create(
            &f.owner,
            RolesCreateRequest {
                client_request_id: format!("role-{code}"),
                code: code.into(),
                name: code.into(),
                permissions: permissions.iter().map(|p| (*p).to_string()).collect(),
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
}

#[test]
fn f13_fr_010_cash_grn_with_a_supplier_extra_writes_only_the_extra_payable() {
    // MAJOR 1: a cash GRN has no payable for its goods, but a supplier extra is owed.
    // The goods row used to be written with amount 0 and violated the CHECK.
    let f = fx();
    let item = new_item(&f, "cash-extra", 0);
    let d = draft(&f, &f.sk, "cash-extra");
    f.t.app
        .grn_save_draft(
            &f.sk,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some("CASH-X".into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Cash,
                notes: None,
                lines: vec![line(item, 1_000, 5_000)],
                extra_costs: vec![supplier_extra(1_000)],
            },
        )
        .unwrap();
    let posted = post(&f, &f.mgr, d.id, "cash-extra", vec![]).unwrap();

    assert_eq!(ap_rows(&f.t, "GRN"), 0, "the cash goods owe nothing");
    assert_eq!(ap_rows(&f.t, "GRN_EXTRA_COST"), 1, "the freight is owed");
    assert_eq!(ap_balance(&f.t, f.supplier), 1_000);
    assert_eq!(gl_balance(&f.t, "1000"), -5_000, "goods paid in cash");
    // F16 party lines: the payable names the supplier it is owed to.
    let party: (String, i64) = f.t.sql(|c| {
        c.query_row(
            "SELECT l.party_type, l.party_id FROM journal_lines l
             WHERE l.entry_id = (SELECT journal_entry_id FROM grns WHERE id = ?1)
               AND l.credit = 1000",
            [posted.grn.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(party, ("SUPPLIER".to_string(), f.supplier));
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f13_fr_021_linked_return_consumes_its_grn_layers_before_an_older_receipt() {
    // MAJOR 2 (F05-FR-014): an older layer at 80.00 is present. A return of 3 units of
    // the 120.00 GRN must take those units at 120.00, not FIFO's 80.00.
    let f = fx();
    let item = new_item(&f, "layers", 0);
    receive_dated(&f, &f.mgr, "layers-old", "2026-12-01", item, 5_000, 8_000);
    let newer = receive_dated(&f, &f.mgr, "layers-new", "2026-12-05", item, 5_000, 12_000);
    assert_eq!(stock(&f.t, item), (10_000, 100_000));
    let newer_line = newer.grn.lines[0].id;

    let pr =
        f.t.app
            .purchase_return_from_grn(
                &f.mgr,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-layers".into(),
                    grn_id: newer.grn.id,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    f.t.app
        .purchase_return_save_draft(
            &f.mgr,
            PurchaseReturnSaveDraftRequest {
                return_id: pr.id,
                business_date: None,
                reason: "Damaged in transit".into(),
                refund_type: RefundType::Payable,
                notes: None,
                lines: vec![PurchaseReturnLineInput {
                    grn_line_id: Some(newer_line),
                    item_id: item,
                    qty: 3_000,
                }],
            },
        )
        .unwrap();
    f.t.app
        .purchase_return_post(
            &f.mgr,
            PurchaseReturnPostRequest {
                client_request_id: "post-pr-layers".into(),
                return_id: pr.id,
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();

    // 2 units left of the newer layer at 120.00 (24,000) plus 5 at 80.00 (40,000).
    // FIFO would have left 2 at 80.00 and 5 at 120.00 = 76,000.
    assert_eq!(stock(&f.t, item), (7_000, 64_000));
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f13_fr_012_reversing_a_grn_keeps_ic6_after_an_intervening_movement() {
    // Fractional costs (1.5 units at 3.33) leave rounding remainders in the balance once
    // another movement on the same item has run. The reversal of the later GRN must still
    // leave the inventory account equal to stock value (IC-6).
    let f = fx();
    let item = new_item(&f, "ic6", 0);
    let first = receive_dated(&f, &f.mgr, "ic6-a", "2026-12-01", item, 1_500, 333);
    let second = receive_dated(&f, &f.mgr, "ic6-b", "2026-12-03", item, 1_500, 333);
    assert_integrity(&f.t.db).unwrap();

    // The intervening movement: a return from the first GRN (its own layers).
    let pr =
        f.t.app
            .purchase_return_from_grn(
                &f.mgr,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-ic6".into(),
                    grn_id: first.grn.id,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    f.t.app
        .purchase_return_save_draft(
            &f.mgr,
            PurchaseReturnSaveDraftRequest {
                return_id: pr.id,
                business_date: None,
                reason: "Short supply".into(),
                refund_type: RefundType::Payable,
                notes: None,
                lines: vec![PurchaseReturnLineInput {
                    grn_line_id: Some(first.grn.lines[0].id),
                    item_id: item,
                    qty: 500,
                }],
            },
        )
        .unwrap();
    f.t.app
        .purchase_return_post(
            &f.mgr,
            PurchaseReturnPostRequest {
                client_request_id: "post-pr-ic6".into(),
                return_id: pr.id,
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();
    assert_integrity(&f.t.db).unwrap();

    f.t.app
        .grn_reverse(
            &f.mgr,
            GrnReverseRequest {
                client_request_id: "rev-ic6".into(),
                grn_id: second.grn.id,
                reason: "Entered twice".into(),
                business_date: None,
            },
        )
        .unwrap();
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f13_fr_020_under_block_a_return_that_leaves_stock_negative_needs_an_approval_token() {
    let f = fx();
    let a = new_item(&f, "pr-block", 0);
    receive(&f, "pr-block", "INV-BLK", vec![line(a, 1_000, 4_000)]);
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
    // A free-form return of 2 units when 1 is on hand.
    let d =
        f.t.app
            .purchase_return_new_draft(
                &f.mgr,
                PurchaseReturnNewDraftRequest {
                    client_request_id: "pr-block".into(),
                    supplier_id: f.supplier,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    f.t.app
        .purchase_return_save_draft(
            &f.mgr,
            PurchaseReturnSaveDraftRequest {
                return_id: d.id,
                business_date: None,
                reason: "Wrong model".into(),
                refund_type: RefundType::Payable,
                notes: None,
                lines: vec![PurchaseReturnLineInput {
                    grn_line_id: None,
                    item_id: a,
                    qty: 2_000,
                }],
            },
        )
        .unwrap();
    let post_with = |token: Option<String>| {
        f.t.app.purchase_return_post(
            &f.mgr,
            PurchaseReturnPostRequest {
                client_request_id: format!("post-pr-block-{}", token.is_some()),
                return_id: d.id,
                acknowledged_warnings: vec![],
                approval_token: token,
            },
        )
    };
    // F05-FR-003: APPROVAL_REQUIRED (not a conflict) and nothing is written.
    assert_eq!(code_of(post_with(None)), ErrorCode::ApprovalRequired);
    assert_eq!(stock(&f.t, a), (1_000, 4_000));

    let token =
        f.t.app
            .auth_approve(
                &f.mgr,
                ApproveRequest {
                    action: "stock.adjust.approve".into(),
                    approver_code: OWNER_CODE.into(),
                    secret: OWNER_PASSWORD.into(),
                    reason: "return short stock".into(),
                    entity_type: Some("purchase_return".into()),
                    entity_id: Some(d.id),
                },
            )
            .unwrap()
            .approval_token;
    post_with(Some(token)).unwrap();
    assert_eq!(stock(&f.t, a), (-1_000, -4_000));
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f13_sec_009_grn_totals_are_absent_without_items_view_cost() {
    let f = fx();
    let item = new_item(&f, "sec9", 0);
    let g = receive(&f, "sec9", "INV-SEC9", vec![line(item, 1_000, 4_000)]);
    create_role(&f, "RECV", &["stock.receive", "stock.view"]);
    f.t.create_user(&f.owner, "RCV1", "RECV", "4444");
    let rcv = f.t.login("RCV1", "rcv1-pass").unwrap();

    let hidden =
        f.t.app
            .grn_get(&rcv, GrnIdRequest { grn_id: g.grn.id })
            .unwrap();
    assert_eq!(hidden.totals.gross, None, "SEC-009: costs are hidden");
    assert_eq!(hidden.totals.net_total, None);
    assert_eq!(hidden.totals.discount_total, None);
    assert_eq!(hidden.totals.grand_total, None);
    assert_eq!(hidden.lines[0].value, None);

    let shown =
        f.t.app
            .grn_get(&f.mgr, GrnIdRequest { grn_id: g.grn.id })
            .unwrap();
    assert_eq!(shown.totals.gross, Some(4_000));
    assert_eq!(shown.totals.net_total, Some(4_000));
}

#[test]
fn f13_fr_008_back_dating_a_grn_draft_needs_documents_backdate() {
    let f = fx();
    let req = |tag: &str, date: &str| GrnNewDraftRequest {
        client_request_id: tag.into(),
        supplier_id: f.supplier,
        business_date: Some(date.into()),
    };
    assert_eq!(
        code_of(f.t.app.grn_new_draft(&f.sk, req("bd-sk", "2026-12-01"))),
        ErrorCode::Forbidden,
        "a storekeeper cannot back-date"
    );
    f.t.app
        .grn_new_draft(&f.mgr, req("bd-mgr", "2026-12-01"))
        .expect("a manager (documents.backdate) can");
}

#[test]
fn f13_fr_008_a_future_dated_grn_draft_is_refused_on_create_and_save() {
    let f = fx();
    assert_eq!(
        code_of(f.t.app.grn_new_draft(
            &f.mgr,
            GrnNewDraftRequest {
                client_request_id: "fut-new".into(),
                supplier_id: f.supplier,
                business_date: Some("2026-12-16".into()),
            },
        )),
        ErrorCode::Validation
    );
    let d = draft(&f, &f.mgr, "fut-save");
    assert_eq!(
        code_of(f.t.app.grn_save_draft(
            &f.mgr,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-16".into()),
                supplier_invoice_no: None,
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![],
                extra_costs: vec![],
            },
        )),
        ErrorCode::Validation
    );
}

#[test]
fn f13_fr_008_a_draft_date_is_checked_again_when_it_is_posted() {
    // The draft is dated today by a Manager. The day passes; the draft is now back-dated,
    // so a poster without documents.backdate is refused, and nothing moves.
    let f = fx();
    let item = new_item(&f, "recheck", 0);
    create_role(&f, "POSTER", &["stock.receive", "stock.receive.post"]);
    f.t.create_user(&f.owner, "POST1", "POSTER", "3333");
    let d = draft(&f, &f.mgr, "recheck");
    save(
        &f,
        &f.mgr,
        d.id,
        "RECHK",
        vec![line(item, 1_000, 4_000)],
        GrnPaymentType::Credit,
    );

    // A new day: the sessions have idled out, so everyone signs in again.
    f.t.clock.advance_minutes(24 * 60);
    let poster = f.t.login("POST1", "post1-pass").unwrap();
    let mgr = f.t.login("MGR1", "mgr1-pass").unwrap();
    assert_eq!(
        code_of(post(&f, &poster, d.id, "recheck-poster", vec![])),
        ErrorCode::Forbidden
    );
    assert_eq!(stock(&f.t, item), (0, 0));
    post(&f, &mgr, d.id, "recheck-mgr", vec![]).expect("a manager may back-date");
}

#[test]
fn f13_fr_020_a_return_draft_is_checked_for_back_dating() {
    let f = fx();
    assert_eq!(
        code_of(f.t.app.purchase_return_new_draft(
            &f.sk,
            PurchaseReturnNewDraftRequest {
                client_request_id: "pr-bd".into(),
                supplier_id: f.supplier,
                business_date: Some("2026-12-01".into()),
            },
        )),
        ErrorCode::Forbidden
    );
}

fn account_of(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row("SELECT id FROM gl_accounts WHERE code = ?1", [code], |r| {
            r.get(0)
        })
    })
}

/// An extra cost paid to another account (`OTHER`).
fn extra_to(account: i64, amount: i64) -> sl_contract::dto::GrnExtraCostInput {
    sl_contract::dto::GrnExtraCostInput {
        description: "Carriage".into(),
        amount,
        payable_to: sl_contract::dto::ExtraCostPayee::Other,
        payee_supplier_id: None,
        gl_account_id: Some(account),
    }
}

/// A role that receives stock but cannot see costs (no `items.view_cost`), and its user.
fn restricted_receiver(f: &Fx) -> Ctx {
    create_role(f, "RECV", &["stock.receive", "stock.view"]);
    f.t.create_user(&f.owner, "RCV1", "RECV", "4444");
    f.t.login("RCV1", "rcv1-pass").unwrap()
}

#[test]
fn f13_fr_006_an_extra_cost_cannot_credit_a_control_account() {
    // MAJOR 1: a GRN that credited AP or inventory directly would break IC-4 and IC-6.
    // The draft refuses it on save, and a row written past the service is refused at
    // posting. An expense account is still accepted.
    let f = fx();
    let item = new_item(&f, "extra-control", 0);
    for control in ["2000", "1300"] {
        let account = account_of(&f.t, control);
        let d = draft(&f, &f.sk, &format!("extra-{control}"));
        let saved = f.t.app.grn_save_draft(
            &f.sk,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some(format!("CTRL-{control}")),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![line(item, 1_000, 5_000)],
                extra_costs: vec![extra_to(account, 300)],
            },
        );
        assert_eq!(
            code_of(saved),
            ErrorCode::Validation,
            "save, control {control}"
        );

        // Past the service: the row is written into the draft and posting must refuse it.
        save(
            &f,
            &f.sk,
            d.id,
            &format!("CTRL-{control}"),
            vec![line(item, 1_000, 5_000)],
            GrnPaymentType::Credit,
        );
        f.t.sql(|c| {
            c.execute(
                &format!(
                    "INSERT INTO grn_extra_costs (grn_id, description, amount, payable_to, gl_account_id)
                     VALUES ({}, 'Carriage', 300, 'OTHER', {account})",
                    d.id
                ),
                [],
            )
            .map(|_| ())
        });
        assert_eq!(
            code_of(post(&f, &f.mgr, d.id, &format!("ctrl-{control}"), vec![])),
            ErrorCode::Validation,
            "post, control {control}"
        );
        assert_eq!(
            f.t.sql(
                |c| c.query_row("SELECT status FROM grns WHERE id = ?1", [d.id], |r| r
                    .get::<_, String>(0))
            ),
            "DRAFT"
        );
    }
    assert_eq!(ap_rows(&f.t, "GRN"), 0, "nothing was posted");
    assert_eq!(gl_balance(&f.t, "2000"), 0);
    assert_eq!(gl_balance(&f.t, "1300"), 0);
    assert_integrity(&f.t.db).unwrap();

    // Another payee (accrued expenses, 2400: a liability that is not a control account)
    // takes the extra cost: it is credited there.
    let accrued = account_of(&f.t, "2400");
    let d = draft(&f, &f.sk, "extra-freight");
    f.t.app
        .grn_save_draft(
            &f.sk,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some("FREIGHT-1".into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![line(item, 1_000, 5_000)],
                extra_costs: vec![extra_to(accrued, 300)],
            },
        )
        .unwrap();
    post(&f, &f.mgr, d.id, "freight", vec![]).unwrap();
    assert_eq!(
        gl_balance(&f.t, "2400"),
        -300,
        "the carriage is owed to the payee"
    );
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f13_fr_011_a_reversed_grn_prints_as_reversed_and_counts_no_copy() {
    // MINOR: printing a reversed GRN failed, because the immutability trigger refuses
    // a change to a REVERSED GRN. It now prints REVERSED and counts no copy.
    let f = fx();
    let item = new_item(&f, "print-rev", 0);
    let g = receive(&f, "print-rev", "PRINT-1", vec![line(item, 1_000, 4_000)]);
    let id = g.grn.id;
    assert_eq!(
        f.t.app
            .grn_print(&f.mgr, GrnIdRequest { grn_id: id })
            .unwrap()
            .copy_no,
        1
    );
    f.t.app
        .grn_reverse(
            &f.mgr,
            GrnReverseRequest {
                client_request_id: "rev-print".into(),
                grn_id: id,
                reason: "Wrong supplier".into(),
                business_date: None,
            },
        )
        .unwrap();
    let after =
        f.t.app
            .grn_print(&f.mgr, GrnIdRequest { grn_id: id })
            .unwrap();
    assert!(
        after.content.contains("*** REVERSED ***"),
        "{}",
        after.content
    );
    assert_eq!(after.copy_no, 1, "a reversed GRN is not a counted copy");
    let printed: i64 = f.t.sql(|c| {
        c.query_row("SELECT printed_count FROM grns WHERE id = ?1", [id], |r| {
            r.get(0)
        })
    });
    assert_eq!(printed, 1);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f13_fr_012_reversal_keeps_ic6_when_the_posting_map_moved_after_posting() {
    // MINOR: the reversal found the inventory line by today's posting-map key. Here the
    // key is remapped after the GRN posts, and the reversal must still take the inventory
    // line by its control kind, so the inventory account stays equal to stock (IC-6).
    // The scenario is the fractional-cost one above, where the reversed value can differ
    // by a cent from the GRN's own debit.
    let f = fx();
    let item = new_item(&f, "remap-ic6", 0);
    let first = receive_dated(&f, &f.mgr, "remap-a", "2026-12-01", item, 1_500, 333);
    let second = receive_dated(&f, &f.mgr, "remap-b", "2026-12-03", item, 1_500, 333);
    let pr =
        f.t.app
            .purchase_return_from_grn(
                &f.mgr,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-remap".into(),
                    grn_id: first.grn.id,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    f.t.app
        .purchase_return_save_draft(
            &f.mgr,
            PurchaseReturnSaveDraftRequest {
                return_id: pr.id,
                business_date: None,
                reason: "Short supply".into(),
                refund_type: RefundType::Payable,
                notes: None,
                lines: vec![PurchaseReturnLineInput {
                    grn_line_id: Some(first.grn.lines[0].id),
                    item_id: item,
                    qty: 500,
                }],
            },
        )
        .unwrap();
    f.t.app
        .purchase_return_post(
            &f.mgr,
            PurchaseReturnPostRequest {
                client_request_id: "post-pr-remap".into(),
                return_id: pr.id,
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();
    // The GRN.INVENTORY key now points at a plain asset (the go-live check refuses this).
    f.t.sql(|c| {
        c.execute(
            "UPDATE posting_map SET account_id = (SELECT id FROM gl_accounts WHERE code = '1500')
             WHERE event_key = 'GRN.INVENTORY' AND qualifier IS NULL",
            [],
        )
        .map(|_| ())
    });
    f.t.app
        .grn_reverse(
            &f.mgr,
            GrnReverseRequest {
                client_request_id: "rev-remap".into(),
                grn_id: second.grn.id,
                reason: "Entered twice".into(),
                business_date: None,
            },
        )
        .unwrap();
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f13_sec_009_supplier_price_and_discount_are_absent_without_items_view_cost() {
    // MINOR: the supplier price and discount are purchase costs (SEC-009): absent in the
    // GRN, the register and the printed copy without items.view_cost.
    let f = fx();
    let item = new_item(&f, "sec9-price", 0);
    let mut priced = line(item, 1_000, 4_000);
    priced.discount_bp = Some(1_000);
    let g = receive(&f, "sec9-price", "INV-SEC9P", vec![priced]);
    let rcv = restricted_receiver(&f);
    let id = g.grn.id;

    let hidden = f.t.app.grn_get(&rcv, GrnIdRequest { grn_id: id }).unwrap();
    assert_eq!(hidden.lines[0].supplier_price, None);
    assert_eq!(hidden.lines[0].discount_bp, None);
    let reg =
        f.t.app
            .grn_register(
                &rcv,
                GrnRegisterRequest {
                    from: "2026-12-01".into(),
                    to: "2026-12-31".into(),
                    supplier_id: None,
                },
            )
            .unwrap();
    assert_eq!(reg.rows[0].supplier_price, None);
    assert_eq!(reg.rows[0].discount_bp, None);
    let printed =
        f.t.app
            .grn_print(&rcv, GrnIdRequest { grn_id: id })
            .unwrap();
    assert!(!printed.content.contains("40.00"), "{}", printed.content);

    let shown =
        f.t.app
            .grn_get(&f.mgr, GrnIdRequest { grn_id: id })
            .unwrap();
    assert_eq!(shown.lines[0].supplier_price, Some(4_000));
    assert_eq!(shown.lines[0].discount_bp, Some(1_000));
    let reg_mgr =
        f.t.app
            .grn_register(
                &f.mgr,
                GrnRegisterRequest {
                    from: "2026-12-01".into(),
                    to: "2026-12-31".into(),
                    supplier_id: None,
                },
            )
            .unwrap();
    assert_eq!(reg_mgr.rows[0].supplier_price, Some(4_000));
    assert!(
        f.t.app
            .grn_print(&f.mgr, GrnIdRequest { grn_id: id })
            .unwrap()
            .content
            .contains("40.00")
    );
}

#[test]
fn f13_sec_009_a_restricted_user_resaving_a_draft_keeps_its_stored_price() {
    // MINOR: a user who cannot see the price re-saves a draft without it. The stored
    // price and discount of the same line are kept, not re-priced from the item.
    let f = fx();
    let item = new_item(&f, "sec9-resave", 0);
    let rcv = restricted_receiver(&f);
    let d = draft(&f, &rcv, "sec9-resave");
    let mut priced = line(item, 1_000, 4_000);
    priced.discount_bp = Some(1_000);
    f.t.app
        .grn_save_draft(
            &rcv,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some("RESAVE-1".into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![priced],
                extra_costs: vec![],
            },
        )
        .unwrap();
    let bare = GrnLineInput {
        item_id: item,
        qty: 1_000,
        supplier_price: None,
        discount_bp: None,
        margin_bp: None,
        selling_price: None,
        update_price: None,
        label_qty: None,
    };
    f.t.app
        .grn_save_draft(
            &rcv,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some("RESAVE-1".into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![bare],
                extra_costs: vec![],
            },
        )
        .unwrap();
    let seen =
        f.t.app
            .grn_get(&f.mgr, GrnIdRequest { grn_id: d.id })
            .unwrap();
    assert_eq!(seen.lines[0].supplier_price, Some(4_000));
    assert_eq!(seen.lines[0].discount_bp, Some(1_000));
}

#[test]
fn f13_fr_012_a_reversed_grn_leaves_no_open_payables() {
    // MINOR: the reversal's row offsets the GRN's rows, but the open-items list showed
    // both sides. A reversed GRN's rows are dead: none is open, and the balance is zero.
    let f = fx();
    let item = new_item(&f, "open-rev", 0);
    let d = draft(&f, &f.sk, "open-rev");
    f.t.app
        .grn_save_draft(
            &f.sk,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some("OPEN-1".into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![line(item, 1_000, 5_000)],
                extra_costs: vec![supplier_extra(300)],
            },
        )
        .unwrap();
    let g = post(&f, &f.mgr, d.id, "open-rev", vec![]).unwrap();
    let before =
        f.t.app
            .supplier_payables_get(
                &f.owner,
                sl_contract::parties::SupplierIdRequest { id: f.supplier },
            )
            .unwrap();
    assert_eq!(
        before.open_items.len(),
        2,
        "the goods and the freight are owed"
    );
    assert_eq!(before.balance, 5_300);
    f.t.app
        .grn_reverse(
            &f.mgr,
            GrnReverseRequest {
                client_request_id: "rev-open".into(),
                grn_id: g.grn.id,
                reason: "Duplicate".into(),
                business_date: None,
            },
        )
        .unwrap();
    let after =
        f.t.app
            .supplier_payables_get(
                &f.owner,
                sl_contract::parties::SupplierIdRequest { id: f.supplier },
            )
            .unwrap();
    assert!(after.open_items.is_empty(), "{:?}", after.open_items);
    assert_eq!(after.balance, 0);
    assert_integrity(&f.t.db).unwrap();
}
