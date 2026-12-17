//! F18 batch A: the sales and purchasing reports against real posted documents (sales
//! invoices, sales returns, quotations, insurance bills, GRNs, purchase returns and
//! item price edits). Every expected figure is worked out from the documents the test
//! posted, not from the report's own arithmetic.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ApproveRequest, DocLineInput, GrnLineInput, GrnNewDraftRequest, GrnPaymentType, GrnPostRequest,
    GrnSaveDraftRequest, InsuranceBillCreateRequest, InsuranceBillHeaderInput,
    InsuranceBillIdRequest, ItemUpdateRequest, PurchaseReturnFromGrnRequest,
    PurchaseReturnLineInput, PurchaseReturnPostRequest, PurchaseReturnSaveDraftRequest,
    QuotationHeaderInput, QuotationIdRequest, QuotationNewDraftRequest, QuotationSaveRequest,
    RefundType, RolesCreateRequest, SalesPostRequest, SalesReturnFromInvoiceRequest,
    SalesReturnPostRequest, SalesReturnSaveDraftRequest, SupplierCreateRequest,
};
use sl_contract::reports::{
    ReportExportFormat, ReportExportRequest, ReportFilters, ReportId, ReportResult,
    ReportRunRequest, ReportValue,
};
use sl_contract::returns::{
    ReturnCondition, ReturnReasonCode, ReturnRefundMethod, SalesReturnLineInput,
};
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, assert_integrity};

const DAY: &str = "2026-12-15";

/// Two stock items with FIFO layers (A: 10 at 40.00, B: 5 at 20.00), a cash sale by the
/// cashier, a credit sale by the owner to a customer, and a partial return of the
/// cashier's sale (one unit of A, restocked at its layer cost).
struct Scene {
    f: Fx,
    cash_invoice: i64,
}

fn scene() -> Scene {
    let f = fx();
    let customer = account_customer(&f, "RPTC1", 100_000_000);
    let cash_invoice = sell(
        &f,
        &f.cashier,
        "rpt-cash",
        None,
        vec![line(f.stock, 3_000, 5_000)],
        vec![cash(15_000)],
    )
    .invoice
    .id;
    let _credit_invoice = sell(
        &f,
        &f.owner,
        "rpt-credit",
        Some(customer),
        vec![line(f.stock_b, 2_000, 3_000)],
        vec![on_account(6_000)],
    )
    .invoice
    .id;
    post_partial_return(&f, cash_invoice);
    assert_integrity(&f.t.db).expect("integrity");
    Scene { f, cash_invoice }
}

/// One unit of the invoice's first line returned for restock, paid back in cash.
fn post_partial_return(f: &Fx, invoice: i64) {
    let detail =
        f.t.app
            .sales_return_from_invoice(
                &f.owner,
                SalesReturnFromInvoiceRequest {
                    client_request_id: "rpt-ret-from".into(),
                    invoice_id: invoice,
                },
            )
            .unwrap();
    let original = first_line(f, invoice);
    let saved =
        f.t.app
            .sales_return_save_draft(
                &f.owner,
                SalesReturnSaveDraftRequest {
                    return_id: detail.id,
                    business_date: None,
                    reason_code: Some(ReturnReasonCode::WrongPart),
                    reason_note: None,
                    refund_method: ReturnRefundMethod::Cash,
                    customer_id: None,
                    lines: vec![SalesReturnLineInput {
                        original_line_id: Some(original),
                        item_id: None,
                        qty: 1_000,
                        unit_price: None,
                        condition: ReturnCondition::Restock,
                    }],
                },
            )
            .unwrap();
    f.t.app
        .sales_return_post(
            &f.owner,
            SalesReturnPostRequest {
                return_id: saved.id,
                client_request_id: "rpt-ret-post".into(),
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();
}

fn first_line(f: &Fx, invoice: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM sales_invoice_lines WHERE invoice_id = ?1 ORDER BY line_no LIMIT 1",
            [invoice],
            |r| r.get(0),
        )
    })
}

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

fn period() -> ReportFilters {
    ReportFilters {
        from: Some(DAY.into()),
        to: Some(DAY.into()),
        ..Default::default()
    }
}

fn int(v: Option<&ReportValue>) -> i64 {
    match v {
        Some(ReportValue::Int(n)) => *n,
        other => panic!("expected an integer cell, found {other:?}"),
    }
}

fn text_of(v: Option<&ReportValue>) -> String {
    match v {
        Some(ReportValue::Text(t)) => t.clone(),
        other => panic!("expected a text cell, found {other:?}"),
    }
}

fn total(r: &ReportResult, key: &str) -> i64 {
    int(r.totals.get(key))
}

fn cell(r: &ReportResult, row: usize, key: &str) -> i64 {
    int(r.rows[row].cells.get(key))
}

fn has_column(r: &ReportResult, key: &str) -> bool {
    r.columns.iter().any(|c| c.key == key)
}

/// The row whose cell `key` holds the text `value`.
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

/// A role that can see sales reports but not item cost (F18-AC-004).
fn sales_report_viewer(f: &Fx) -> Ctx {
    f.t.app
        .roles_create(
            &f.owner,
            RolesCreateRequest {
                client_request_id: "rpt-sales-role".into(),
                code: "SALESRPT".into(),
                name: "Sales report viewer".into(),
                permissions: vec!["reports.sales".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    f.t.create_user(&f.owner, "SRP1", "SALESRPT", "5555");
    f.t.login("SRP1", "srp1-pass").unwrap()
}

/// F18-AC-001/FR-001: sales by item nets the return off the sale and takes FIFO cost
/// from the layers; the GP % follows the revenue.
#[test]
fn f18_br_001_sales_by_item_nets_returns_and_uses_fifo_cost() {
    let s = scene();
    let r = run(&s.f.owner, &s.f, ReportId::SalesByItem, period());
    // Item A: 3 sold (15,000 at 40.00 cost 12,000), 1 returned (5,000 at 40.00 cost 4,000).
    let a = row_with(&r, "description", "Returns test part A");
    assert_eq!(a.cells.get("qty"), Some(&ReportValue::Int(2_000)));
    assert_eq!(a.cells.get("revenue"), Some(&ReportValue::Int(10_000)));
    assert_eq!(a.cells.get("cost"), Some(&ReportValue::Int(8_000)));
    assert_eq!(a.cells.get("gross_profit"), Some(&ReportValue::Int(2_000)));
    assert_eq!(
        a.cells.get("gp_pct"),
        Some(&ReportValue::Int(2_000)),
        "20.00%"
    );
    // Item B: 2 sold at 30.00 each, cost 20.00 each: GP 20.00 on 60.00 is 33.33%.
    let b = row_with(&r, "description", "Returns test part B");
    assert_eq!(b.cells.get("revenue"), Some(&ReportValue::Int(6_000)));
    assert_eq!(b.cells.get("gp_pct"), Some(&ReportValue::Int(3_333)));
    // Totals are the sums of the rows; the GP % is the total profit over the total revenue.
    assert_eq!(total(&r, "qty"), 4_000);
    assert_eq!(total(&r, "revenue"), 16_000);
    assert_eq!(total(&r, "cost"), 12_000);
    assert_eq!(total(&r, "gross_profit"), 4_000);
    assert_eq!(total(&r, "gp_pct"), 2_500);
    assert_eq!(r.rows.len(), 2, "the unsold labour item is not listed");
}

/// F18-FR-001: the grouped sales reports share the item report's revenue total.
#[test]
fn f18_fr_001_sales_groups_tie_to_the_item_total() {
    let s = scene();
    let items = run(&s.f.owner, &s.f, ReportId::SalesByItem, period());
    let grand = total(&items, "revenue");

    let category = run(&s.f.owner, &s.f, ReportId::SalesByCategory, period());
    assert_eq!(total(&category, "revenue"), grand);
    assert_eq!(category.rows.len(), 1, "both items share the test category");

    let customers = run(&s.f.owner, &s.f, ReportId::SalesByCustomer, period());
    assert_eq!(total(&customers, "revenue"), grand);
    // The credit sale to the account customer (6,000); the cash sale and its return
    // are walk-in sales (10,000).
    let account = row_with(&customers, "label", &format!("Customer {}", "RPTC1"));
    assert_eq!(account.cells.get("revenue"), Some(&ReportValue::Int(6_000)));
    let walk_in = row_with(&customers, "label", "Walk-in");
    assert_eq!(
        walk_in.cells.get("revenue"),
        Some(&ReportValue::Int(10_000))
    );

    // The cashier made the cash sale and the owner the credit sale; the return belongs
    // to the cash sale's salesperson.
    let people = run(&s.f.owner, &s.f, ReportId::SalesBySalesperson, period());
    assert_eq!(total(&people, "revenue"), grand);
    let mut shares: Vec<i64> = people
        .rows
        .iter()
        .map(|r| int(r.cells.get("revenue")))
        .collect();
    shares.sort_unstable();
    assert_eq!(shares, [6_000, 10_000]);

    let makes = run(&s.f.owner, &s.f, ReportId::SalesByMake, period());
    assert_eq!(total(&makes, "revenue"), grand);
    assert_eq!(makes.rows.len(), 1, "items without a make form one row");
}

/// F18-FR-001: gross profit by invoice has a row per invoice, the return netted against
/// its invoice, and totals that tie to the item report.
#[test]
fn f18_fr_001_gross_profit_by_invoice_nets_the_return_and_ties() {
    let s = scene();
    let r = run(&s.f.owner, &s.f, ReportId::GrossProfitByInvoice, period());
    assert_eq!(r.rows.len(), 2, "one row per invoice sold in the period");
    let cash_number = s.f.t.sql(|c| {
        c.query_row(
            "SELECT number FROM sales_invoices WHERE id = ?1",
            [s.cash_invoice],
            |row| row.get::<_, String>(0),
        )
    });
    let cash = row_with(&r, "number", &cash_number);
    assert_eq!(
        cash.cells.get("net"),
        Some(&ReportValue::Int(10_000)),
        "15,000 less the 5,000 return"
    );
    assert_eq!(cash.cells.get("cost"), Some(&ReportValue::Int(8_000)));
    assert_eq!(
        cash.cells.get("gross_profit"),
        Some(&ReportValue::Int(2_000))
    );
    assert_eq!(total(&r, "net"), 16_000);
    assert_eq!(total(&r, "cost"), 12_000);
    assert_eq!(total(&r, "gross_profit"), 4_000);
    assert_eq!(total(&r, "gp_pct"), 2_500);

    let items = run(&s.f.owner, &s.f, ReportId::SalesByItem, period());
    assert_eq!(
        total(&r, "net"),
        total(&items, "revenue"),
        "the reports tie"
    );
    assert_eq!(total(&r, "cost"), total(&items, "cost"), "the reports tie");
}

/// F18-AC-004: without `items.view_cost` a sales report has no cost, profit or margin
/// columns and no totals for them.
#[test]
fn f18_ac_004_sales_reports_hide_cost_and_profit_without_items_view_cost() {
    let s = scene();
    let viewer = sales_report_viewer(&s.f);
    let items = run(&viewer, &s.f, ReportId::SalesByItem, period());
    for hidden in ["cost", "gross_profit", "gp_pct"] {
        assert!(!has_column(&items, hidden), "{hidden} is hidden");
        assert!(!items.totals.contains_key(hidden), "no {hidden} total");
    }
    assert!(has_column(&items, "revenue"), "revenue stays visible");
    assert_eq!(total(&items, "revenue"), 16_000);
    for row in &items.rows {
        assert!(!row.cells.contains_key("cost"));
    }
    let groups = run(&viewer, &s.f, ReportId::SalesByCategory, period());
    assert!(!has_column(&groups, "gross_profit"));

    // The owner, who has items.view_cost, sees the same report with the profit columns.
    let owner_items = run(&s.f.owner, &s.f, ReportId::SalesByItem, period());
    assert!(has_column(&owner_items, "gross_profit"));
}

/// F18-FR-004: the gross profit report needs the profit group; a storekeeper is refused.
#[test]
fn f18_fr_004_gross_profit_report_needs_the_profit_permission() {
    let s = scene();
    let err =
        s.f.t
            .app
            .report_run(
                &s.f.storekeeper,
                ReportRunRequest {
                    report_id: ReportId::GrossProfitByInvoice,
                    filters: period(),
                    page: None,
                    page_size: None,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Forbidden);
}

/// F18-FR-001: the sales returns register lists each return with its original invoice
/// and value, and filters by reason.
#[test]
fn f18_fr_001_sales_returns_register_filters_by_reason() {
    let s = scene();
    let all = run(&s.f.owner, &s.f, ReportId::SalesReturns, period());
    assert_eq!(all.rows.len(), 1);
    assert_eq!(cell(&all, 0, "amount"), 5_000);
    assert_eq!(total(&all, "amount"), 5_000);
    assert_eq!(
        text_of(all.rows[0].cells.get("reason")),
        "report.reason.WRONG_PART"
    );
    assert_eq!(
        all.rows[0]
            .cells
            .get("original_invoice")
            .map(|v| matches!(v, ReportValue::Text(_))),
        Some(true)
    );

    let wrong = run(
        &s.f.owner,
        &s.f,
        ReportId::SalesReturns,
        ReportFilters {
            reason: Some("WRONG_PART".into()),
            ..period()
        },
    );
    assert_eq!(wrong.rows.len(), 1);
    let defective = run(
        &s.f.owner,
        &s.f,
        ReportId::SalesReturns,
        ReportFilters {
            reason: Some("DEFECTIVE".into()),
            ..period()
        },
    );
    assert!(defective.rows.is_empty());
    assert_eq!(total(&defective, "amount"), 0);
}

/// The ledger, stock and receivables counts a read must not change.
fn posting_counts(f: &Fx) -> (i64, i64, i64, i64) {
    f.t.sql(|c| {
        let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        Ok((
            n("SELECT COUNT(*) FROM journal_entries"),
            n("SELECT COUNT(*) FROM stock_movements"),
            n("SELECT COUNT(*) FROM ar_entries"),
            n("SELECT COUNT(*) FROM sales_invoices"),
        ))
    })
}

/// A stock line of whole thousandths at a unit price (quotation and bill lines).
fn quote_line(item: i64, qty: i64, price: i64) -> DocLineInput {
    DocLineInput {
        item_id: Some(item),
        description: None,
        qty,
        unit_price: Some(price),
        discount_bp: None,
        discount_amount: None,
        price_reason: None,
    }
}

/// A typed (sundry) line of whole units.
fn sundry_line(desc: &str, units: i64, price: i64) -> DocLineInput {
    DocLineInput {
        item_id: None,
        description: Some(desc.to_string()),
        qty: units * 1_000,
        unit_price: Some(price),
        discount_bp: None,
        discount_amount: None,
        price_reason: None,
    }
}

fn quotation(f: &Fx, key: &str, lines: Vec<DocLineInput>) -> i64 {
    let d =
        f.t.app
            .quotation_new_draft(
                &f.cashier,
                QuotationNewDraftRequest {
                    client_request_id: format!("rpt-q-{key}"),
                    kind: None,
                    customer_id: None,
                },
            )
            .unwrap();
    f.t.app
        .quotation_save(
            &f.cashier,
            QuotationSaveRequest {
                quotation_id: d.id,
                header: QuotationHeaderInput {
                    business_date: Some(DAY.into()),
                    ..QuotationHeaderInput::default()
                },
                lines,
            },
        )
        .unwrap();
    f.t.app
        .quotation_issue(&f.cashier, QuotationIdRequest { quotation_id: d.id })
        .unwrap();
    d.id
}

/// F18-FR-001: quotations list each line of the current revision; insurance bills list
/// each bill. Neither posts anything, and reading them changes no counts.
#[test]
fn f18_fr_001_quotations_and_bills_list_without_side_effects() {
    let s = scene();
    let f = &s.f;
    quotation(
        f,
        "one",
        vec![
            quote_line(f.stock, 2_000, 1_500),
            sundry_line("Labour", 1, 900),
        ],
    );
    let bill =
        f.t.app
            .insurance_bill_create(
                &f.cashier,
                InsuranceBillCreateRequest {
                    client_request_id: "rpt-ins-1".into(),
                    header: InsuranceBillHeaderInput {
                        business_date: Some(DAY.into()),
                        claimant_name: Some("Nimal Perera".into()),
                        insurer_name: Some("Ceylinco".into()),
                        claim_no: Some("CL-77".into()),
                        vehicle_no: Some("WP CAB-1234".into()),
                        ..InsuranceBillHeaderInput::default()
                    },
                    lines: vec![quote_line(f.stock_b, 1_000, 2_000)],
                },
            )
            .unwrap();
    f.t.app
        .insurance_bill_issue(&f.cashier, InsuranceBillIdRequest { bill_id: bill.id })
        .unwrap();

    let before = posting_counts(f);
    let quotes = run(&f.owner, f, ReportId::Quotations, period());
    assert_eq!(quotes.rows.len(), 2, "one row per quotation line");
    assert_eq!(
        cell(&quotes, 0, "amount") + cell(&quotes, 1, "amount"),
        3_900
    );
    assert_eq!(total(&quotes, "amount"), 3_900);
    let issued = run(
        &f.owner,
        f,
        ReportId::Quotations,
        ReportFilters {
            doc_status: Some("ISSUED".into()),
            ..period()
        },
    );
    assert_eq!(issued.rows.len(), 2);
    let converted = run(
        &f.owner,
        f,
        ReportId::Quotations,
        ReportFilters {
            doc_status: Some("CONVERTED".into()),
            ..period()
        },
    );
    assert!(converted.rows.is_empty());

    let bills = run(&f.owner, f, ReportId::InsuranceBills, period());
    assert_eq!(bills.rows.len(), 1);
    assert_eq!(cell(&bills, 0, "amount"), 2_000);
    assert_eq!(total(&bills, "amount"), 2_000);
    let by_insurer = run(
        &f.owner,
        f,
        ReportId::InsuranceBills,
        ReportFilters {
            insurer: Some("Ceyl".into()),
            ..period()
        },
    );
    assert_eq!(by_insurer.rows.len(), 1);
    let other = run(
        &f.owner,
        f,
        ReportId::InsuranceBills,
        ReportFilters {
            insurer: Some("Zzz".into()),
            ..period()
        },
    );
    assert!(other.rows.is_empty());
    assert_eq!(posting_counts(f), before, "reading the lists posts nothing");
    assert_integrity(&f.t.db).expect("integrity");
}

/// F18-FR-001: the price override log lists the line sold below cost under an approval,
/// with the approver, the reason and the cost floor (which needs `items.view_cost`).
#[test]
fn f18_fr_001_price_override_log_lists_the_approved_below_cost_sale() {
    let s = scene();
    let f = &s.f;
    // Stock A's last cost is 40.00; the cashier sells one unit at 30.00 (below cost).
    let id = draft(
        f,
        &f.cashier,
        "rpt-below",
        None,
        vec![line(f.stock, 1_000, 3_000)],
        vec![cash(3_000)],
    );
    let blocked = f.t.app.sales_invoice_post(
        &f.cashier,
        SalesPostRequest {
            tax_invoice: false,
            client_request_id: "rpt-below-blocked".into(),
            invoice_id: id,
            acknowledged_warnings: vec![],
            price_approval_token: None,
            discount_approval_token: None,
            stock_approval_token: None,
        },
    );
    assert_err_code(&blocked.unwrap_err(), ErrorCode::ApprovalRequired);
    let token =
        f.t.app
            .auth_approve(
                &f.cashier,
                ApproveRequest {
                    action: "sales.invoice.price_below_cost".into(),
                    approver_code: OWNER_CODE.into(),
                    secret: OWNER_PASSWORD.into(),
                    reason: "Trade price agreed".into(),
                    entity_type: Some("SALES_INVOICE".into()),
                    entity_id: Some(id),
                },
            )
            .unwrap()
            .approval_token;
    f.t.app
        .sales_invoice_post(
            &f.cashier,
            SalesPostRequest {
                tax_invoice: false,
                client_request_id: "rpt-below-post".into(),
                invoice_id: id,
                acknowledged_warnings: vec![],
                price_approval_token: Some(token),
                discount_approval_token: None,
                stock_approval_token: None,
            },
        )
        .unwrap();

    let r = run(&f.owner, f, ReportId::PriceOverrideLog, period());
    assert_eq!(r.rows.len(), 1, "only the approved line is listed");
    let row = &r.rows[0];
    assert_eq!(row.cells.get("price"), Some(&ReportValue::Int(3_000)));
    assert_eq!(
        row.cells.get("minimum_price"),
        Some(&ReportValue::Int(4_000)),
        "the cost floor"
    );
    assert_eq!(
        row.cells.get("reason"),
        Some(&ReportValue::Text("Trade price agreed".into()))
    );
    assert!(matches!(row.cells.get("approver"), Some(ReportValue::Text(t)) if !t.is_empty()));
    assert!(r.totals.is_empty(), "the log has no totals");
}

/// The supplier the test receipts are posted to. The shared fixture's stock receipts
/// post payables under another supplier, so GRN payables do not collide with them.
fn purchase_supplier(f: &Fx) -> i64 {
    f.t.app
        .suppliers_create(
            &f.owner,
            SupplierCreateRequest {
                client_request_id: "rpt-sup".into(),
                code: "RPTS".into(),
                name: "Report test supplier".into(),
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
        .id
}

/// A posted goods receipt of one item at the given supplier price (F13).
fn receive_one(
    f: &Fx,
    item: i64,
    qty: i64,
    price: i64,
    invoice: &str,
    update: Option<(i64, bool)>,
) -> sl_contract::dto::GrnPostResponse {
    let d =
        f.t.app
            .grn_new_draft(
                &f.owner,
                GrnNewDraftRequest {
                    client_request_id: format!("rpt-grn-{invoice}"),
                    supplier_id: purchase_supplier(f),
                    business_date: Some(DAY.into()),
                },
            )
            .unwrap();
    let (selling_price, update_price) = match update {
        Some((p, u)) => (Some(p), Some(u)),
        None => (None, None),
    };
    f.t.app
        .grn_save_draft(
            &f.owner,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: purchase_supplier(f),
                business_date: Some(DAY.into()),
                supplier_invoice_no: Some(invoice.into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![GrnLineInput {
                    item_id: item,
                    qty,
                    supplier_price: Some(price),
                    discount_bp: None,
                    margin_bp: None,
                    selling_price,
                    update_price,
                    label_qty: None,
                }],
                extra_costs: vec![],
            },
        )
        .unwrap();
    f.t.app
        .grn_post(
            &f.owner,
            GrnPostRequest {
                client_request_id: format!("rpt-grn-post-{invoice}"),
                grn_id: d.id,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
}

/// F18-FR-001: the GRN register lists each posted line at the document's figures, and
/// purchases net the purchase return against the receipt.
#[test]
fn f18_fr_001_grn_register_and_purchases_net_the_return() {
    let f = fx();
    let item = new_item(&f, "RPTP", true);
    let g = receive_one(&f, item, 10_000, 12_000, "SUP-INV-1", None);
    let grn_line = g.grn.lines[0].clone();
    // The owner has items.view_cost, so the GRN line carries its cost and value.
    let grn_line_cost = grn_line.unit_cost.expect("cost is shown to the owner");
    let grn_line_value = grn_line.value.expect("value is shown to the owner");

    let register = run(&f.owner, &f, ReportId::GrnRegister, period());
    assert_eq!(register.rows.len(), 1);
    assert_eq!(cell(&register, 0, "qty"), 10_000);
    assert_eq!(cell(&register, 0, "cost"), grn_line_cost);
    assert_eq!(cell(&register, 0, "value"), grn_line_value);
    assert_eq!(total(&register, "value"), grn_line_value);
    assert_eq!(
        text_of(register.rows[0].cells.get("supplier_invoice")),
        "SUP-INV-1"
    );

    // Return 3 units to the supplier (F13-FR-020): the purchase lines are net of it.
    let prefilled =
        f.t.app
            .purchase_return_from_grn(
                &f.owner,
                PurchaseReturnFromGrnRequest {
                    client_request_id: "rpt-pr-from".into(),
                    grn_id: g.grn.id,
                    business_date: Some(DAY.into()),
                },
            )
            .unwrap();
    let saved =
        f.t.app
            .purchase_return_save_draft(
                &f.owner,
                PurchaseReturnSaveDraftRequest {
                    return_id: prefilled.id,
                    business_date: Some(DAY.into()),
                    reason: "Damaged in transit".into(),
                    refund_type: RefundType::Payable,
                    notes: None,
                    lines: vec![PurchaseReturnLineInput {
                        grn_line_id: Some(grn_line.id),
                        item_id: item,
                        qty: 3_000,
                    }],
                },
            )
            .unwrap();
    f.t.app
        .purchase_return_post(
            &f.owner,
            PurchaseReturnPostRequest {
                client_request_id: "rpt-pr-post".into(),
                return_id: saved.id,
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();
    let returned_value = 3_000 * grn_line_cost / 1_000;

    let by_supplier = run(&f.owner, &f, ReportId::PurchasesBySupplier, period());
    assert_eq!(by_supplier.rows.len(), 1);
    assert_eq!(
        cell(&by_supplier, 0, "qty"),
        7_000,
        "10 received less 3 returned"
    );
    assert_eq!(
        cell(&by_supplier, 0, "value"),
        grn_line_value - returned_value
    );
    assert_eq!(
        total(&by_supplier, "value"),
        grn_line_value - returned_value
    );

    let by_item = run(&f.owner, &f, ReportId::PurchasesByItem, period());
    assert_eq!(total(&by_item, "qty"), 7_000);
    let by_category = run(&f.owner, &f, ReportId::PurchasesByCategory, period());
    assert_eq!(
        total(&by_category, "value"),
        grn_line_value - returned_value
    );

    let returns = run(&f.owner, &f, ReportId::PurchaseReturns, period());
    assert_eq!(returns.rows.len(), 1);
    assert_eq!(cell(&returns, 0, "amount"), returned_value);
    assert_eq!(
        text_of(returns.rows[0].cells.get("reason")),
        "Damaged in transit"
    );

    // Export carries the same purchase totals (F18-AC-003).
    let csv =
        f.t.app
            .report_export(
                &f.owner,
                ReportExportRequest {
                    report_id: ReportId::PurchasesBySupplier,
                    filters: period(),
                    format: ReportExportFormat::Csv,
                },
            )
            .unwrap();
    assert!(
        csv.content
            .contains(&money(grn_line_value - returned_value)),
        "CSV has the value total"
    );
}

/// Formats cents as the shop shows money (`1,234.50` style without separators).
fn money(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, (cents % 100).abs())
}

/// F18-FR-004: a user without `items.view_cost` gets no value column on purchases.
#[test]
fn f18_fr_004_purchases_hide_value_without_items_view_cost() {
    let f = fx();
    let item = new_item(&f, "RPTH", true);
    receive_one(&f, item, 4_000, 9_000, "SUP-INV-2", None);
    f.t.app
        .roles_create(
            &f.owner,
            RolesCreateRequest {
                client_request_id: "rpt-stock-role".into(),
                code: "STOCKRPT".into(),
                name: "Stock report viewer".into(),
                permissions: vec!["stock.view".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    f.t.create_user(&f.owner, "SKR1", "STOCKRPT", "6666");
    let viewer = f.t.login("SKR1", "skr1-pass").unwrap();
    let r = run(&viewer, &f, ReportId::PurchasesBySupplier, period());
    assert_eq!(r.rows.len(), 1);
    assert!(!has_column(&r, "value"));
    assert_eq!(cell(&r, 0, "qty"), 4_000);
    let register = run(&viewer, &f, ReportId::GrnRegister, period());
    for hidden in ["supplier_price", "discount", "cost", "value"] {
        assert!(!has_column(&register, hidden), "{hidden} is hidden");
    }
    assert!(has_column(&register, "selling_price"));
}

/// F18-FR-001: the price change report lists selling price changes made on a GRN, cost
/// changes against the previous purchase, and manual edits of an item.
#[test]
fn f18_fr_001_price_change_report_lists_grn_and_manual_changes() {
    let f = fx();
    let item = new_item(&f, "RPTC", true);
    // First receipt sets the selling price to 150.00 (updated on the GRN).
    receive_one(&f, item, 1_000, 12_000, "PC-1", Some((15_000, true)));
    // Second receipt at a higher cost; the selling price is kept (update_price off).
    // Without an explicit choice a GRN line would move the selling price to its margin.
    let second = receive_one(&f, item, 1_000, 13_000, "PC-2", Some((15_000, false)));
    // A manual edit of the selling price.
    f.t.app
        .items_update(
            &f.owner,
            ItemUpdateRequest {
                id: item,
                selling_price: Some(16_000),
                ..Default::default()
            },
        )
        .unwrap();

    let r = run(&f.owner, &f, ReportId::PriceChange, period());
    assert_eq!(
        r.rows.len(),
        3,
        "GRN selling change, GRN cost change, manual edit"
    );
    let selling_on_grn = r
        .rows
        .iter()
        .find(|row| row.cells.get("new_selling") == Some(&ReportValue::Int(15_000)))
        .expect("the GRN selling change");
    assert_eq!(
        selling_on_grn.cells.get("old_selling"),
        Some(&ReportValue::Int(0))
    );
    let cost_change = r
        .rows
        .iter()
        .find(|row| row.cells.get("new_cost") == Some(&ReportValue::Int(13_000)))
        .expect("the cost change");
    assert_eq!(
        cost_change.cells.get("old_cost"),
        Some(&ReportValue::Int(12_000))
    );
    assert_eq!(
        cost_change.cells.get("reference"),
        Some(&ReportValue::Text(
            second.grn.number.clone().expect("posted GRN number")
        ))
    );
    let manual = r
        .rows
        .iter()
        .find(|row| row.cells.get("new_selling") == Some(&ReportValue::Int(16_000)))
        .expect("the manual edit");
    assert_eq!(
        manual.cells.get("old_selling"),
        Some(&ReportValue::Int(15_000))
    );
    assert_eq!(text_of(manual.cells.get("source")), "report.source.manual");
    assert!(r.totals.is_empty());

    // Without items.view_cost the cost columns are gone.
    let stock_only = {
        f.t.app
            .roles_create(
                &f.owner,
                RolesCreateRequest {
                    client_request_id: "rpt-price-role".into(),
                    code: "PRICERPT".into(),
                    name: "Price viewer".into(),
                    permissions: vec!["stock.view".into()],
                    allows_pin: None,
                    idle_minutes: None,
                    backdate_days: None,
                },
            )
            .unwrap();
        f.t.create_user(&f.owner, "PRV1", "PRICERPT", "7777");
        f.t.login("PRV1", "prv1-pass").unwrap()
    };
    let hidden = run(&stock_only, &f, ReportId::PriceChange, period());
    assert!(!has_column(&hidden, "old_cost"));
    assert!(!has_column(&hidden, "new_cost"));
    assert!(has_column(&hidden, "new_selling"));
}

/// F18-AC-003: a CSV export of a sales report carries the on-screen totals and the
/// row count.
#[test]
fn f18_ac_003_csv_export_carries_the_screen_totals() {
    let s = scene();
    let csv =
        s.f.t
            .app
            .report_export(
                &s.f.owner,
                ReportExportRequest {
                    report_id: ReportId::SalesByItem,
                    filters: period(),
                    format: ReportExportFormat::Csv,
                },
            )
            .unwrap();
    assert_eq!(csv.row_count, 2);
    assert!(
        csv.content.contains(&money(16_000)),
        "revenue total 160.00 in the file"
    );
    assert!(
        csv.content.contains(&money(4_000)),
        "gross profit total 40.00 in the file"
    );
    assert!(
        csv.content.lines().any(|l| l.starts_with("Total")),
        "a totals line"
    );
}
