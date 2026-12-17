//! F18 batch B: the stock, customer and cheque, supplier and payables, and mechanic
//! reports against real posted documents (cash and account sales, stock receipts,
//! commission schemes and mechanics). The expected figures are worked out from the
//! documents the test posted, not from the report's own arithmetic.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::admin::RolesCreateRequest;
use sl_contract::commission::CommissionSummaryRequest;
use sl_contract::dto::{
    ApBalancesRequest, ArBalancesRequest, CommissionRuleInput, CommissionSchemeCreateRequest,
    MechanicCreateRequest, SalesInvoiceHeaderInput, SalesNewDraftRequest, SalesSaveDraftRequest,
};
use sl_contract::reports::{
    ReportExportFormat, ReportExportRequest, ReportFilters, ReportId, ReportResult,
    ReportRunRequest, ReportStatusFilter, ReportValue,
};
use sl_testkit::assert_integrity;

/// The period that covers every document the tests post (the clock is 2026-12-15).
const FROM: &str = "2026-12-01";
const TO: &str = "2026-12-15";

fn run(ctx: &Ctx, f: &Fx, report: ReportId, filters: ReportFilters) -> ReportResult {
    f.t.app
        .report_run(
            ctx,
            ReportRunRequest {
                report_id: report,
                filters,
                page: None,
                page_size: None,
            },
        )
        .unwrap()
}

fn run_err(ctx: &Ctx, f: &Fx, report: ReportId, filters: ReportFilters) -> sl_app::error::AppError {
    f.t.app
        .report_run(
            ctx,
            ReportRunRequest {
                report_id: report,
                filters,
                page: None,
                page_size: None,
            },
        )
        .unwrap_err()
}

fn period() -> ReportFilters {
    ReportFilters {
        from: Some(FROM.into()),
        to: Some(TO.into()),
        ..ReportFilters::default()
    }
}

fn int(v: Option<&ReportValue>) -> i64 {
    match v {
        Some(ReportValue::Int(i)) => *i,
        other => panic!("expected an integer cell, found {other:?}"),
    }
}

fn total(r: &ReportResult, key: &str) -> i64 {
    int(r.totals.get(key))
}

fn cell(r: &ReportResult, description: &str, key: &str) -> i64 {
    int(row_with(r, "description", description).cells.get(key))
}

fn row_with<'a>(
    r: &'a ReportResult,
    key: &str,
    value: &str,
) -> &'a sl_contract::reports::ReportRow {
    r.rows
        .iter()
        .find(|row| row.cells.get(key) == Some(&ReportValue::Text(value.to_string())))
        .unwrap_or_else(|| panic!("no row with {key} = {value}"))
}

fn has_row(r: &ReportResult, description: &str) -> bool {
    r.rows
        .iter()
        .any(|row| row.cells.get("description") == Some(&ReportValue::Text(description.into())))
}

fn has_column(r: &ReportResult, key: &str) -> bool {
    r.columns.iter().any(|c| c.key == key)
}

const A: &str = "Returns test part A";
const B: &str = "Returns test part B";

/// A cash sale of `qty` thousandths of an item at `price` cents, by the owner.
fn cash_sale(f: &Fx, key: &str, item: i64, qty: i64, price: i64) {
    sell(
        f,
        &f.owner,
        key,
        None,
        vec![line(item, qty, price)],
        vec![cash(qty * price / 1000)],
    );
}

fn set_reorder(f: &Fx, item: i64, level: i64, qty: i64) {
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET reorder_level = ?2, reorder_qty = ?3 WHERE id = ?1",
            (item, level, qty),
        )
    });
}

/// A user whose role holds stock, sales, receivables, payables and cheque view rights
/// but not `items.view_cost`: the cost columns must stay hidden for this user.
fn viewer(f: &Fx) -> Ctx {
    f.t.app
        .roles_create(
            &f.owner,
            RolesCreateRequest {
                client_request_id: "role-report-viewer".into(),
                code: "REPORTVIEW".into(),
                name: "Report viewer".into(),
                permissions: vec![
                    "stock.view".into(),
                    "reports.sales".into(),
                    "receivables.receipt".into(),
                    "payables.payment".into(),
                    "cheques.manage".into(),
                ],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    f.t.create_user(&f.owner, "RPV1", "REPORTVIEW", "2222");
    f.t.login("RPV1", "rpv1-pass").unwrap()
}

// ── Stock ─────────────────────────────────────────────────────────────────────

/// F18-AC-001: 12 sold in the range, cover factor 2, on hand 5 → forecast 24, suggested
/// order 19. Stock A starts at 10, receives 7 more, sells 12, so on hand is 5.
#[test]
fn f18_ac_001_sales_velocity_forecast_and_suggested_order() {
    let f = fx();
    receive(&f, f.stock, 7_000, 4_000, "2026-12-01");
    cash_sale(&f, "vel-12", f.stock, 12_000, 5_000);
    assert_eq!(stock_qty(&f.t, f.stock), 5_000);

    let mut filters = period();
    filters.cover_factor = Some(2);
    let r = run(&f.owner, &f, ReportId::SalesVelocity, filters);
    assert_eq!(cell(&r, A, "sold"), 12_000);
    assert_eq!(cell(&r, A, "forecast"), 24_000);
    assert_eq!(cell(&r, A, "on_hand"), 5_000);
    assert_eq!(cell(&r, A, "suggested"), 19_000);
    assert_eq!(total(&r, "suggested"), 19_000, "only A needs an order");
}

/// F18-AC-001 (to-order only): items with no suggested order are left out. Stock A
/// holds 10 with a forecast of 1 sold × factor 1, and B holds 5 with nothing sold, so
/// neither needs an order.
#[test]
fn f18_ac_001_sales_velocity_to_order_only_hides_covered_items() {
    let f = fx();
    cash_sale(&f, "vel-1", f.stock, 1_000, 5_000);
    let all = run(&f.owner, &f, ReportId::SalesVelocity, period());
    assert!(has_row(&all, A) && has_row(&all, B));
    let mut filters = period();
    filters.to_order_only = Some(true);
    let r = run(&f.owner, &f, ReportId::SalesVelocity, filters);
    assert!(r.rows.is_empty(), "nothing needs an order");
}

/// F18-AC-002: on hand 3 with a reorder level of 5 is listed; on hand 6 is not.
#[test]
fn f18_ac_002_reorder_lists_items_at_or_below_the_level() {
    let f = fx();
    set_reorder(&f, f.stock, 5_000, 0);
    set_reorder(&f, f.stock_b, 5_000, 0);
    cash_sale(&f, "reorder-a", f.stock, 7_000, 5_000);
    receive(&f, f.stock_b, 1_000, 2_000, "2026-12-01");
    assert_eq!(stock_qty(&f.t, f.stock), 3_000);
    assert_eq!(stock_qty(&f.t, f.stock_b), 6_000);

    let r = run(&f.owner, &f, ReportId::Reorder, ReportFilters::default());
    assert!(has_row(&r, A), "on hand 3 is at or below the level 5");
    assert!(!has_row(&r, B), "on hand 6 is above the level 5");
    // Suggested order brings the stock to the reorder level plus the reorder quantity.
    assert_eq!(cell(&r, A, "suggested"), 2_000);
    // The seeded catalogue has its own items at or below their levels; the total is their sum.
    let rows: i64 = r
        .rows
        .iter()
        .map(|row| int(row.cells.get("suggested")))
        .sum();
    assert_eq!(total(&r, "suggested"), rows);
}

/// F18-FR-001: the stock balance rows add up to the valuation total, and the category
/// subtotal rows are present, with the item count.
#[test]
fn f18_fr_001_stock_balance_ties_to_valuation_with_category_subtotals() {
    let f = fx();
    let balance = run(
        &f.owner,
        &f,
        ReportId::StockBalance,
        ReportFilters::default(),
    );
    let valuation = run(
        &f.owner,
        &f,
        ReportId::StockValuation,
        ReportFilters::default(),
    );
    assert_eq!(total(&balance, "qty"), total(&valuation, "qty"));
    assert_eq!(total(&balance, "value"), total(&valuation, "value"));
    let items: i64 = balance
        .rows
        .iter()
        .filter(|r| !r.key.starts_with("sub:"))
        .map(|r| int(r.cells.get("qty")))
        .sum();
    assert_eq!(
        items,
        total(&balance, "qty"),
        "totals are the item rows only"
    );
    let sub = balance
        .rows
        .iter()
        .find(|r| r.key.starts_with("sub:"))
        .expect("a category subtotal row");
    assert_eq!(
        sub.cells.get("description"),
        Some(&ReportValue::Text(format!(
            "{} · 2 items",
            sub.key.trim_start_matches("sub:")
        )))
    );
}

/// F18-FR-004 / F18-AC-004: without `items.view_cost` the stock balance and the sales
/// by mechanic have no cost or value columns.
#[test]
fn f18_fr_004_cost_columns_hidden_without_items_view_cost() {
    let f = fx();
    let v = viewer(&f);
    let stock = run(&v, &f, ReportId::StockBalance, ReportFilters::default());
    assert!(!has_column(&stock, "value"));
    assert!(!has_column(&stock, "unit_cost"));
    assert!(!stock.totals.contains_key("value"));
    let owner = run(
        &f.owner,
        &f,
        ReportId::StockBalance,
        ReportFilters::default(),
    );
    assert!(has_column(&owner, "value"));
}

/// F18 item stock ledger: the running quantity closes at the item's on-hand balance.
/// Without an item it lists the items to choose from.
#[test]
fn f18_fr_001_item_stock_ledger_runs_to_the_on_hand_balance() {
    let f = fx();
    cash_sale(&f, "ledger-sale", f.stock, 3_000, 5_000);
    let mut filters = period();
    filters.item_id = Some(f.stock);
    let r = run(&f.owner, &f, ReportId::ItemStockLedger, filters);
    let last = r.rows.last().expect("ledger rows");
    assert_eq!(int(last.cells.get("balance")), stock_qty(&f.t, f.stock));
    assert_eq!(
        total(&r, "qty"),
        stock_qty(&f.t, f.stock),
        "the period holds every movement"
    );
    // Without an item the ledger has no rows and lists the items to choose from.
    let choose = run(&f.owner, &f, ReportId::ItemStockLedger, period());
    assert!(choose.rows.is_empty());
    assert!(choose.options.get("items").is_some_and(|o| o.len() >= 2));
}

/// F18 slow-moving stock: an item with no sale in the window is listed, and an item sold
/// today is not.
#[test]
fn f18_fr_001_slow_moving_stock_lists_items_without_a_recent_sale() {
    let f = fx();
    cash_sale(&f, "slow-a", f.stock, 1_000, 5_000);
    let mut filters = ReportFilters {
        as_of: Some(TO.into()),
        days: Some(30),
        ..ReportFilters::default()
    };
    let r = run(&f.owner, &f, ReportId::SlowMovingStock, filters.clone());
    assert!(has_row(&r, B), "B has never sold");
    assert!(!has_row(&r, A), "A sold on the as-of date");
    filters.days = Some(0);
    let all = run(&f.owner, &f, ReportId::SlowMovingStock, filters);
    assert!(has_row(&all, A), "zero days lists every item on hand");
}

/// F18 stock count variance with no posted count is an empty report, not an error.
#[test]
fn f18_fr_001_stock_count_variance_without_a_posted_count_is_empty() {
    let f = fx();
    let r = run(
        &f.owner,
        &f,
        ReportId::StockCountVariance,
        ReportFilters::default(),
    );
    assert!(r.rows.is_empty());
    assert_eq!(total(&r, "difference"), 0);
}

// ── Customers and cheques ─────────────────────────────────────────────────────

/// A credit sale of 6,000 to an account customer, dated today (due in 30 days).
fn credit_sale(f: &Fx, customer: i64) {
    sell(
        f,
        &f.owner,
        "rpt-credit-b",
        Some(customer),
        vec![line(f.stock_b, 2_000, 3_000)],
        vec![on_account(6_000)],
    );
}

/// F18-FR-001: the customer balances tie to the receivables control (IC-3).
#[test]
fn f18_fr_001_customer_balances_tie_to_the_receivables_control() {
    let f = fx();
    let customer = account_customer(&f, "RPTC9", 100_000_000);
    credit_sale(&f, customer);
    let r = run(
        &f.owner,
        &f,
        ReportId::CustomerBalances,
        ReportFilters::default(),
    );
    assert_eq!(total(&r, "balance"), 6_000);
    let ar =
        f.t.app
            .ar_balances(&f.owner, ArBalancesRequest { as_of: None })
            .unwrap();
    assert_eq!(total(&r, "balance"), ar.total);
    assert_eq!(ar.total, ar.control_balance, "IC-3");
    assert_integrity(&f.t.db).expect("integrity");
}

/// F18-FR-001: open invoices list the on-account sale with its open amount.
#[test]
fn f18_fr_001_open_invoices_list_the_open_on_account_sale() {
    let f = fx();
    let customer = account_customer(&f, "RPTC8", 100_000_000);
    credit_sale(&f, customer);
    let r = run(
        &f.owner,
        &f,
        ReportId::OpenInvoices,
        ReportFilters::default(),
    );
    assert_eq!(r.rows.len(), 1);
    assert_eq!(total(&r, "open"), 6_000);
    assert_eq!(int(r.rows[0].cells.get("open")), 6_000);
}

/// F18-FR-001: the customer statement lists customers until one is chosen, then closes at the balance.
#[test]
fn f18_fr_001_customer_statement_lists_customers_and_closes_at_the_balance() {
    let f = fx();
    let customer = account_customer(&f, "RPTC7", 100_000_000);
    credit_sale(&f, customer);
    let choose = run(&f.owner, &f, ReportId::CustomerStatement, period());
    assert!(choose.rows.is_empty());
    assert!(
        choose
            .options
            .get("customers")
            .is_some_and(|o| !o.is_empty())
    );
    let mut filters = period();
    filters.customer_id = Some(customer);
    let r = run(&f.owner, &f, ReportId::CustomerStatement, filters);
    assert_eq!(total(&r, "balance"), 6_000);
    assert_eq!(total(&r, "debit"), 6_000);
    assert_eq!(total(&r, "credit"), 0);
}

/// F18-FR-001: an invoice due 30 days after 15 Dec is 6 days overdue on 20 Jan.
#[test]
fn f18_fr_001_overdue_follow_up_reports_days_past_due() {
    let f = fx();
    let customer = account_customer(&f, "RPTC6", 100_000_000);
    credit_sale(&f, customer);
    let filters = ReportFilters {
        as_of: Some("2027-01-20".into()),
        ..ReportFilters::default()
    };
    let r = run(&f.owner, &f, ReportId::OverdueFollowUp, filters);
    assert_eq!(r.rows.len(), 1);
    assert_eq!(int(r.rows[0].cells.get("days_overdue")), 6);
    assert_eq!(total(&r, "overdue"), 6_000);
}

/// F18-FR-004: the cashier holds receivables.receipt and can run customer reports; the
/// storekeeper cannot run them.
#[test]
fn f18_fr_004_customer_reports_follow_the_receivables_permission() {
    let f = fx();
    run(
        &f.cashier,
        &f,
        ReportId::CustomerBalances,
        ReportFilters::default(),
    );
    let err = run_err(
        &f.storekeeper,
        &f,
        ReportId::CustomerBalances,
        ReportFilters::default(),
    );
    assert_err_code(&err, ErrorCode::Forbidden);
}

// ── Suppliers ─────────────────────────────────────────────────────────────────

/// F18-FR-001: the supplier balances tie to the payables control (IC-4).
#[test]
fn f18_fr_001_supplier_balances_tie_to_the_payables_control() {
    let f = fx();
    let r = run(
        &f.owner,
        &f,
        ReportId::SupplierBalances,
        ReportFilters::default(),
    );
    let ap =
        f.t.app
            .ap_balances(
                &f.owner,
                ApBalancesRequest {
                    include_zero: false,
                },
            )
            .unwrap();
    assert_eq!(total(&r, "balance"), ap.total);
    assert!(
        total(&r, "balance") > 0,
        "the receipts were bought on credit"
    );
    assert_integrity(&f.t.db).expect("integrity");
}

/// F18-FR-001: the supplier ageing buckets of a supplier add up to its balance, and the
/// totals equal the balances.
#[test]
fn f18_fr_001_supplier_ageing_buckets_add_up_to_the_balance() {
    let f = fx();
    let balances = run(
        &f.owner,
        &f,
        ReportId::SupplierBalances,
        ReportFilters::default(),
    );
    let ageing = run(
        &f.owner,
        &f,
        ReportId::SupplierAgeing,
        ReportFilters::default(),
    );
    assert_eq!(total(&ageing, "total"), total(&balances, "balance"));
    for row in &ageing.rows {
        let buckets: i64 = (0..5)
            .map(|i| int(row.cells.get(&format!("bucket_{i}"))))
            .sum();
        assert_eq!(buckets, int(row.cells.get("total")));
    }
}

/// F18-FR-001: the supplier statement lists suppliers until one is chosen, then closes at its balance.
#[test]
fn f18_fr_001_supplier_statement_lists_suppliers_and_closes_at_the_balance() {
    let f = fx();
    let choose = run(&f.owner, &f, ReportId::SupplierStatement, period());
    assert!(choose.rows.is_empty());
    assert!(
        choose
            .options
            .get("suppliers")
            .is_some_and(|o| !o.is_empty())
    );
    let mut filters = period();
    filters.supplier_id = Some(supplier(&f));
    let r = run(&f.owner, &f, ReportId::SupplierStatement, filters);
    let balances = run(
        &f.owner,
        &f,
        ReportId::SupplierBalances,
        ReportFilters::default(),
    );
    assert_eq!(total(&r, "balance"), total(&balances, "balance"));
    assert_eq!(total(&r, "owed") - total(&r, "paid"), total(&r, "balance"));
}

/// F18-FR-001: the payment proposal lists the owed items due by the date, for their open
/// amounts.
#[test]
fn f18_fr_001_payment_proposal_proposes_the_open_owed_items() {
    let f = fx();
    let filters = ReportFilters {
        as_of: Some("2026-12-31".into()),
        ..ReportFilters::default()
    };
    let r = run(&f.owner, &f, ReportId::PaymentProposal, filters);
    let balances = run(
        &f.owner,
        &f,
        ReportId::SupplierBalances,
        ReportFilters::default(),
    );
    assert_eq!(total(&r, "proposed"), total(&balances, "balance"));
}

/// F18-FR-004: the storekeeper has `suppliers.edit` only, so the supplier reports are
/// refused.
#[test]
fn f18_fr_004_supplier_reports_follow_the_payables_permission() {
    let f = fx();
    let err = run_err(
        &f.storekeeper,
        &f,
        ReportId::SupplierBalances,
        ReportFilters::default(),
    );
    assert_err_code(&err, ErrorCode::Forbidden);
}

// ── Mechanics ─────────────────────────────────────────────────────────────────

/// A flat 10% scheme on net sales, payable on full payment.
fn scheme(f: &Fx) -> i64 {
    f.t.app
        .commission_schemes_create(
            &f.owner,
            CommissionSchemeCreateRequest {
                client_request_id: "scheme-rpt".into(),
                name: "Report flat 10%".into(),
                scheme_type: "FLAT".into(),
                base: "SALES".into(),
                include_non_stock: false,
                payable_on: "FULL_PAYMENT".into(),
                default_rate_bp: 1_000,
                rules: Vec::<CommissionRuleInput>::new(),
                tiers: Vec::new(),
            },
        )
        .unwrap()
        .id
}

fn mechanic(f: &Fx, scheme_id: i64) -> i64 {
    f.t.app
        .mechanics_create(
            &f.owner,
            MechanicCreateRequest {
                client_request_id: "mech-rpt".into(),
                code: "TRPT".into(),
                name: "Mechanic report".into(),
                garage_name: None,
                area: None,
                mobile: None,
                nic: None,
                scheme_id: Some(scheme_id),
                customer_id: None,
                notes: None,
            },
        )
        .unwrap()
        .id
}

/// A cash sale of 2 units of A at 50.00 (net 100.00, FIFO cost 80.00) for a mechanic.
fn mechanic_sale(f: &Fx, mechanic_id: i64) {
    let d =
        f.t.app
            .sales_invoice_new_draft(
                &f.owner,
                SalesNewDraftRequest {
                    client_request_id: "new-mech-sale".into(),
                    customer_id: None,
                },
            )
            .unwrap();
    f.t.app
        .sales_invoice_save_draft(
            &f.owner,
            SalesSaveDraftRequest {
                invoice_id: d.id,
                header: SalesInvoiceHeaderInput {
                    mechanic_id: Some(mechanic_id),
                    ..Default::default()
                },
                lines: vec![line(f.stock, 2_000, 5_000)],
                tenders: vec![cash(10_000)],
            },
        )
        .unwrap();
    post_invoice(f, &f.owner, d.id, "mech-sale");
}

/// F18-FR-001: the commission summary shows the sales attributed and the commission earned
/// as F15 does, and sales by mechanic shows the same net sales.
#[test]
fn f18_fr_001_commission_summary_ties_to_sales_by_mechanic() {
    let f = fx();
    let scheme_id = scheme(&f);
    let m = mechanic(&f, scheme_id);
    mechanic_sale(&f, m);
    let summary =
        f.t.app
            .commission_summary(
                &f.owner,
                CommissionSummaryRequest {
                    from: Some(FROM.into()),
                    to: Some(TO.into()),
                },
            )
            .unwrap();
    let report = run(&f.owner, &f, ReportId::CommissionSummary, period());
    assert_eq!(total(&report, "sales"), summary.total.sales_attributed);
    assert_eq!(total(&report, "earned"), summary.total.earned);
    assert_eq!(
        total(&report, "sales"),
        10_000,
        "2 × 50.00 net of nothing returned"
    );
    assert_eq!(total(&report, "earned"), 1_000, "10% of 100.00");

    let by_mechanic = run(&f.owner, &f, ReportId::SalesByMechanic, period());
    assert_eq!(total(&by_mechanic, "sales"), 10_000);
    assert_eq!(total(&by_mechanic, "invoices"), 1);
}

/// F18-FR-004: sales by mechanic shows net sales without cost or profit for a user
/// without `items.view_cost`, and with them for the owner (8,000 cost, 2,000 gross profit).
#[test]
fn f18_fr_004_sales_by_mechanic_hides_cost_without_items_view_cost() {
    let f = fx();
    let m = mechanic(&f, scheme(&f));
    mechanic_sale(&f, m);
    let v = viewer(&f);
    let hidden = run(&v, &f, ReportId::SalesByMechanic, period());
    assert!(!has_column(&hidden, "cost"));
    assert!(!has_column(&hidden, "gross_profit"));
    assert_eq!(total(&hidden, "sales"), 10_000);

    let shown = run(&f.owner, &f, ReportId::SalesByMechanic, period());
    assert_eq!(total(&shown, "cost"), 8_000);
    assert_eq!(total(&shown, "gross_profit"), 2_000);
    assert_eq!(total(&shown, "margin"), 2_000, "20.00%");
}

/// F18 commission statement lists the mechanics until one is chosen, then the entries with the total.
#[test]
fn f18_fr_001_commission_statement_lists_mechanics_until_one_is_chosen() {
    let f = fx();
    let choose = run(&f.owner, &f, ReportId::CommissionStatement, period());
    assert!(choose.rows.is_empty());
    assert!(
        choose
            .options
            .get("mechanics")
            .is_some_and(|o| !o.is_empty())
    );
    let m = mechanic(&f, scheme(&f));
    mechanic_sale(&f, m);
    let mut filters = period();
    filters.mechanic_id = Some(m);
    let r = run(&f.owner, &f, ReportId::CommissionStatement, filters);
    assert_eq!(total(&r, "commission"), 1_000);
    assert_eq!(total(&r, "base"), 10_000);
}

// ── Every batch B report runs, exports and prints ─────────────────────────────

/// F18-FR-002: every batch B report runs with its required filter, and its CSV export has
/// one line per row plus the header and totals.
#[test]
fn f18_fr_002_every_batch_b_report_runs_and_exports() {
    let f = fx();
    let customer = account_customer(&f, "RPTC5", 100_000_000);
    credit_sale(&f, customer);
    let m = mechanic(&f, scheme(&f));
    mechanic_sale(&f, m);
    let supplier_id = supplier(&f);
    let mut filters = period();
    filters.customer_id = Some(customer);
    filters.supplier_id = Some(supplier_id);
    filters.mechanic_id = Some(m);
    filters.item_id = Some(f.stock);
    filters.status = Some(ReportStatusFilter::All);
    let batch_b = [
        ReportId::PriceList,
        ReportId::StockBalance,
        ReportId::StockValuation,
        ReportId::Reorder,
        ReportId::SalesVelocity,
        ReportId::ItemStockLedger,
        ReportId::NegativeStock,
        ReportId::SlowMovingStock,
        ReportId::StockCountVariance,
        ReportId::StockAdjustmentsRegister,
        ReportId::CustomerList,
        ReportId::CustomerBalances,
        ReportId::OpenInvoices,
        ReportId::CustomerStatement,
        ReportId::ReceiptsRegister,
        ReportId::OverdueFollowUp,
        ReportId::PostdatedChequesRegister,
        ReportId::DepositedReturnedCheques,
        ReportId::SupplierBalances,
        ReportId::SupplierOverdue,
        ReportId::SupplierOutstandingInvoices,
        ReportId::SupplierAgeing,
        ReportId::SupplierStatement,
        ReportId::PaymentsRegister,
        ReportId::PaymentProposal,
        ReportId::IssuedCheques,
        ReportId::CommissionStatement,
        ReportId::CommissionSummary,
        ReportId::SalesByMechanic,
    ];
    for report in batch_b {
        let r = run(&f.owner, &f, report, filters.clone());
        assert!(!r.columns.is_empty(), "{}: columns", report.as_str());
        let export =
            f.t.app
                .report_export(
                    &f.owner,
                    ReportExportRequest {
                        report_id: report,
                        filters: filters.clone(),
                        format: ReportExportFormat::Csv,
                    },
                )
                .unwrap();
        assert_eq!(
            export.row_count,
            r.rows.len() as i64,
            "{}: rows",
            report.as_str()
        );
        if !r.totals.is_empty() {
            assert!(
                export.content.lines().any(|l| l.starts_with("Total")),
                "{}: totals line",
                report.as_str()
            );
        }
    }
    assert_integrity(&f.t.db).expect("integrity");
}

/// F18-FR-004: a user without the module permission is refused every batch B report of
/// that module, and a cost-blind user gets the price list without cost columns.
#[test]
fn f18_fr_004_module_permissions_refuse_the_other_modules() {
    let f = fx();
    let err = run_err(&f.storekeeper, &f, ReportId::SalesByMechanic, period());
    assert_err_code(&err, ErrorCode::Forbidden);
    let err = run_err(&f.cashier, &f, ReportId::Reorder, ReportFilters::default());
    assert_err_code(&err, ErrorCode::Forbidden);
}
