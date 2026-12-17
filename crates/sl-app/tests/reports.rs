//! F18 reports, saved views and the dashboard, against real posted documents.
//! Every figure is checked against the documents the fixture posted, not against
//! the report's own arithmetic.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ArAgeingRequest, ReceiptTenderInput, ReceiptTenderKind, RolesCreateRequest, SalesVoidRequest,
    StockValuationRequest,
};
use sl_contract::reports::{
    DashboardTileKey, DashboardTone, ReportColumnType, ReportExportFormat, ReportExportRequest,
    ReportExportResult, ReportFilters, ReportId, ReportPresetSaveRequest, ReportPrintKind,
    ReportPrintRequest, ReportResult, ReportRunRequest, ReportStatusFilter, ReportValue,
};
use sl_testkit::assert_integrity;

/// Customer on account with one invoice, a receipt and a second stock sale.
struct Scene {
    f: Fx,
    customer: i64,
    /// The business date every document was posted on.
    day: String,
    /// Cashier cash sale: net 50,000 (500.00), tendered 60,000, change 10,000.
    /// Owner sale on account to the customer: net 20,000.
    credit_invoice: i64,
}

fn scene() -> Scene {
    let f = fx();
    let customer = account_customer(&f, "F18C1", 100_000_000);
    let cash = sell(
        &f,
        &f.cashier,
        "f18-cash",
        None,
        vec![line(f.stock, 1_000, 50_000)],
        vec![cash(60_000)],
    );
    let day = cash.invoice.business_date.clone();
    let credit = sell(
        &f,
        &f.owner,
        "f18-credit",
        Some(customer),
        vec![line(f.stock_b, 2_000, 10_000)],
        vec![on_account(20_000)],
    );
    assert_integrity(&f.t.db).expect("integrity");
    Scene {
        f,
        customer,
        day,
        credit_invoice: credit.invoice.id,
    }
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

fn day_filters(day: &str) -> ReportFilters {
    ReportFilters {
        date: Some(day.to_string()),
        ..Default::default()
    }
}

/// The measure amount of the daily summary by its metric key.
fn measure(r: &ReportResult, key: &str) -> i64 {
    let row = r
        .rows
        .iter()
        .find(|row| {
            row.cells.get("metric") == Some(&ReportValue::Text(format!("report.metric.{key}")))
        })
        .unwrap_or_else(|| panic!("no measure {key}"));
    match row.cells.get("amount") {
        Some(ReportValue::Int(v)) => *v,
        other => panic!("amount of {key} is {other:?}"),
    }
}

fn total(r: &ReportResult, key: &str) -> i64 {
    match r.totals.get(key) {
        Some(ReportValue::Int(v)) => *v,
        other => panic!("total {key} is {other:?}"),
    }
}

fn column_keys(r: &ReportResult) -> Vec<String> {
    r.columns.iter().map(|c| c.key.clone()).collect()
}

/// F18-FR-001 daily sales summary: the measures of the day, the identity that ties
/// them to the invoices, and the expected cash after a receipt on account.
#[test]
fn f18_fr_001_daily_summary_measures_tie_to_the_invoices() {
    let s = scene();
    let owner = run(
        &s.f.owner,
        &s.f,
        ReportId::DailySalesSummary,
        day_filters(&s.day),
    );
    assert_eq!(measure(&owner, "netSales"), 70_000);
    assert_eq!(
        measure(&owner, "cashSales"),
        50_000,
        "60,000 tendered less 10,000 change"
    );
    assert_eq!(measure(&owner, "creditSales"), 20_000);
    assert_eq!(measure(&owner, "cheques"), 0);
    assert_eq!(measure(&owner, "card"), 0);
    // Net = cash sales + cheques + card + credit (the settlement rule).
    assert_eq!(
        measure(&owner, "cashSales")
            + measure(&owner, "cheques")
            + measure(&owner, "card")
            + measure(&owner, "creditSales"),
        measure(&owner, "netSales")
    );
    assert_eq!(measure(&owner, "expectedCash"), 50_000);
    assert!(owner.totals.is_empty(), "a measure list has no totals row");

    // A cash receipt on account for the same day raises expected cash.
    s.f.t
        .app
        .receipt_post(
            &s.f.cashier,
            sl_contract::dto::ReceiptRequest {
                client_request_id: "f18-receipt".into(),
                customer_id: s.customer,
                business_date: None,
                tenders: vec![ReceiptTenderInput {
                    kind: ReceiptTenderKind::Cash,
                    amount: 10_000,
                    reference: None,
                    cheque: None,
                }],
                allocations: vec![],
                auto_allocate: true,
                advance_amount: None,
                acknowledged_warnings: vec![],
                notes: None,
            },
        )
        .unwrap();
    let owner = run(
        &s.f.owner,
        &s.f,
        ReportId::DailySalesSummary,
        day_filters(&s.day),
    );
    assert_eq!(measure(&owner, "receipts"), 10_000);
    assert_eq!(measure(&owner, "cashReceipts"), 10_000);
    assert_eq!(
        measure(&owner, "expectedCash"),
        60_000,
        "cash sales plus cash receipts"
    );
    assert_integrity(&s.f.t.db).expect("integrity");
}

/// F18-FR-004 / F18 own-day: a cashier with `reports.sales.own_day` sees only their own
/// day, whatever user id they ask for; the owner sees everyone.
#[test]
fn f18_fr_004_own_day_limits_a_cashier_to_their_own_sales() {
    let s = scene();
    let cashier_id = user_id(&s.f.t, "CSH1");
    let mine = run(
        &s.f.cashier,
        &s.f,
        ReportId::DailySalesSummary,
        day_filters(&s.day),
    );
    assert_eq!(
        measure(&mine, "netSales"),
        50_000,
        "the cashier's own cash sale only"
    );
    let asked = run(
        &s.f.cashier,
        &s.f,
        ReportId::DailySalesSummary,
        ReportFilters {
            user_id: Some(s.f.owner_id),
            date: Some(s.day.clone()),
            ..Default::default()
        },
    );
    assert_eq!(
        measure(&asked, "netSales"),
        50_000,
        "another user id is ignored"
    );
    let users = mine.options.get("users");
    assert!(users.is_none(), "a cashier gets no user list");
    let owner = run(
        &s.f.owner,
        &s.f,
        ReportId::DailySalesSummary,
        ReportFilters {
            user_id: Some(cashier_id),
            date: Some(s.day.clone()),
            ..Default::default()
        },
    );
    assert_eq!(measure(&owner, "netSales"), 50_000);
    assert!(owner.options.contains_key("users"));
}

/// F18-FR-004: a report is refused without its permission; exports need `reports.export`.
#[test]
fn f18_fr_004_reports_need_their_permission_and_exports_need_export() {
    let s = scene();
    for report in [
        ReportId::InvoiceRegister,
        ReportId::ReceivablesAgeing,
        ReportId::StockValuation,
    ] {
        let err =
            s.f.t
                .app
                .report_run(
                    &s.f.cashier,
                    ReportRunRequest {
                        report_id: report,
                        filters: ReportFilters::default(),
                        page: None,
                        page_size: None,
                    },
                )
                .unwrap_err();
        assert_eq!(err.code, ErrorCode::Forbidden, "{report:?}");
    }
    let err =
        s.f.t
            .app
            .report_export(
                &s.f.cashier,
                ReportExportRequest {
                    report_id: ReportId::DailySalesSummary,
                    filters: day_filters(&s.day),
                    format: ReportExportFormat::Csv,
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
    // The cashier's run says export is not allowed.
    let mine = run(
        &s.f.cashier,
        &s.f,
        ReportId::DailySalesSummary,
        day_filters(&s.day),
    );
    assert!(!mine.can_export);
}

/// F18-AC-004: without `items.view_cost` a stock valuation has no cost, unit cost or
/// value columns, and no value total.
#[test]
fn f18_ac_004_stock_valuation_hides_cost_without_items_view_cost() {
    let s = scene();
    s.f.t
        .app
        .roles_create(
            &s.f.owner,
            RolesCreateRequest {
                client_request_id: "f18-viewer-role".into(),
                code: "STOCKVIEW".into(),
                name: "Stock viewer".into(),
                permissions: vec!["stock.view".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    s.f.t.create_user(&s.f.owner, "SVW1", "STOCKVIEW", "4444");
    let viewer = s.f.t.login("SVW1", "svw1-pass").unwrap();

    let hidden = run(
        &viewer,
        &s.f,
        ReportId::StockValuation,
        ReportFilters::default(),
    );
    let keys = column_keys(&hidden);
    assert_eq!(keys, ["code", "description", "qty"], "no cost columns");
    assert!(!hidden.totals.contains_key("value"));
    assert!(hidden.totals.contains_key("qty"));

    let shown = run(
        &s.f.owner,
        &s.f,
        ReportId::StockValuation,
        ReportFilters::default(),
    );
    assert!(column_keys(&shown).contains(&"value".to_string()));
    assert!(column_keys(&shown).contains(&"unit_cost".to_string()));
    // The report's value total is the F05 valuation's total.
    let f05 =
        s.f.t
            .app
            .stock_valuation(
                &s.f.owner,
                StockValuationRequest {
                    as_of: None,
                    category_id: None,
                    make_id: None,
                    include_zero: false,
                },
            )
            .unwrap();
    assert_eq!(Some(total(&shown, "value")), f05.total_value);
    // Stock A: 10 units bought at 40.00, one sold at cost 40.00 → 9 left, 360.00.
    let a = shown
        .rows
        .iter()
        .find(|r| r.cells.get("code") == Some(&ReportValue::Text(item_code(&s.f, s.f.stock))))
        .unwrap();
    assert_eq!(a.cells.get("qty"), Some(&ReportValue::Int(9_000)));
    assert_eq!(a.cells.get("value"), Some(&ReportValue::Int(36_000)));
}

fn item_code(f: &Fx, item: i64) -> String {
    f.t.sql(|c| c.query_row("SELECT code FROM items WHERE id = ?1", [item], |r| r.get(0)))
}

/// F18-AC-003: the export has the screen's rows and totals; the XLSX is a zip workbook.
#[test]
fn f18_ac_003_exports_carry_the_screen_totals() {
    let s = scene();
    let filters = ReportFilters {
        from: Some(s.day.clone()),
        to: Some(s.day.clone()),
        status: Some(ReportStatusFilter::All),
        ..Default::default()
    };
    let screen = run(&s.f.owner, &s.f, ReportId::InvoiceRegister, filters.clone());
    let csv: ReportExportResult =
        s.f.t
            .app
            .report_export(
                &s.f.owner,
                ReportExportRequest {
                    report_id: ReportId::InvoiceRegister,
                    filters: filters.clone(),
                    format: ReportExportFormat::Csv,
                },
            )
            .unwrap();
    assert_eq!(csv.row_count, screen.rows.len() as i64);
    assert_eq!(csv.filename, format!("invoice_register-{}.csv", s.day));
    let last = csv.content.lines().last().unwrap();
    // The totals line carries the screen's net total in money text.
    assert!(last.starts_with("Total,"), "{last}");
    let net = total(&screen, "net");
    assert!(
        last.contains(&format!("{}.{:02}", net / 100, net % 100)),
        "{last} vs {net}"
    );
    assert!(csv.content.starts_with("Shop,"), "header lines come first");
    assert!(csv.content.contains("Report,Invoice register"));

    let xlsx =
        s.f.t
            .app
            .report_export(
                &s.f.owner,
                ReportExportRequest {
                    report_id: ReportId::InvoiceRegister,
                    filters,
                    format: ReportExportFormat::Xlsx,
                },
            )
            .unwrap();
    assert_eq!(xlsx.format, ReportExportFormat::Xlsx);
    // Base64 of a zip archive: "PK\x03\x04" then version 20 (0x14), which encodes as "UEsDBBQ".
    assert!(
        xlsx.content.starts_with("UEsDBBQ"),
        "{}",
        &xlsx.content[..12]
    );
    assert_eq!(
        xlsx.mime,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
}

/// F18-FR-003: the print shows the shop, the report title, the filters, and the run
/// time and user; the thermal layout is 48 characters wide.
#[test]
fn f18_fr_003_print_has_the_report_header() {
    let s = scene();
    let dot =
        s.f.t
            .app
            .report_print(
                &s.f.owner,
                ReportPrintRequest {
                    report_id: ReportId::DailySalesSummary,
                    filters: day_filters(&s.day),
                    kind: None,
                },
            )
            .unwrap();
    assert!(dot.content.contains("DAILY SALES SUMMARY"));
    assert!(dot.content.contains("Date:"));
    assert!(dot.content.contains("Run: "), "{}", dot.content);
    assert!(dot.content.contains("Net sales"));
    assert_eq!(dot.width, 136);
    assert_eq!(dot.format, sl_contract::print::RenderFormat::Text);

    let thermal =
        s.f.t
            .app
            .report_print(
                &s.f.owner,
                ReportPrintRequest {
                    report_id: ReportId::DailySalesSummary,
                    filters: day_filters(&s.day),
                    kind: Some(ReportPrintKind::Thermal),
                },
            )
            .unwrap();
    assert_eq!(thermal.width, 48);
    // Control codes appear as tokens in the preview (`<ESC>@`, `<ESC>E<0x01>`, `<GS>V<0x00>`);
    // remove them, then measure the printed text.
    let content = thermal
        .content
        .replace("<ESC>@", "")
        .replace("<ESC>E<0x00>", "")
        .replace("<ESC>E<0x01>", "")
        .replace("<GS>V<0x00>", "");
    let printed: Vec<String> = content
        .lines()
        .map(|l| {
            let mut out = String::new();
            let mut in_token = false;
            for ch in l.chars() {
                match ch {
                    '<' => in_token = true,
                    '>' if in_token => in_token = false,
                    c if !in_token => out.push(c),
                    _ => {}
                }
            }
            out
        })
        .collect();
    let widest = printed.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    assert!(
        widest <= 48,
        "widest printed thermal line is {widest}:\n{printed:#?}"
    );
}

/// F18-AC-002 / invoice register: status, customer, date range and default window.
#[test]
fn f18_ac_002_invoice_register_filters_and_voids() {
    let s = scene();
    // Void the credit invoice: it stays in the list at zero and leaves the totals.
    s.f.t
        .app
        .sales_invoice_void(
            &s.f.owner,
            SalesVoidRequest {
                invoice_id: s.credit_invoice,
                reason: "customer dispute".into(),
            },
        )
        .unwrap();
    let all = run(
        &s.f.owner,
        &s.f,
        ReportId::InvoiceRegister,
        ReportFilters {
            from: Some(s.day.clone()),
            to: Some(s.day.clone()),
            ..Default::default()
        },
    );
    assert_eq!(all.rows.len(), 2);
    assert_eq!(total(&all, "net"), 50_000, "the void invoice counts zero");
    assert_eq!(total(&all, "on_account"), 0);

    let posted = run(
        &s.f.owner,
        &s.f,
        ReportId::InvoiceRegister,
        ReportFilters {
            from: Some(s.day.clone()),
            to: Some(s.day.clone()),
            status: Some(ReportStatusFilter::Posted),
            ..Default::default()
        },
    );
    assert_eq!(posted.rows.len(), 1);
    assert_eq!(
        posted
            .filters
            .iter()
            .find(|f| f.label_key == "report.filter.status")
            .unwrap()
            .value,
        "Posted"
    );

    let voided = run(
        &s.f.owner,
        &s.f,
        ReportId::InvoiceRegister,
        ReportFilters {
            from: Some(s.day.clone()),
            to: Some(s.day.clone()),
            status: Some(ReportStatusFilter::Void),
            ..Default::default()
        },
    );
    assert_eq!(voided.rows.len(), 1);
    assert_eq!(
        voided.rows[0].cells.get("status"),
        Some(&ReportValue::Text("VOID".into()))
    );

    let by_customer = run(
        &s.f.owner,
        &s.f,
        ReportId::InvoiceRegister,
        ReportFilters {
            from: Some(s.day.clone()),
            to: Some(s.day.clone()),
            customer_id: Some(s.customer),
            ..Default::default()
        },
    );
    assert_eq!(by_customer.rows.len(), 1, "only the customer's invoice");
    let number = invoice_number(&s.f, &s.f.owner, s.credit_invoice);
    let by_number = run(
        &s.f.owner,
        &s.f,
        ReportId::InvoiceRegister,
        ReportFilters {
            from: Some(s.day.clone()),
            to: Some(s.day.clone()),
            query: Some(number.clone()),
            ..Default::default()
        },
    );
    assert_eq!(by_number.rows.len(), 1);
    assert_eq!(
        by_number.rows[0].cells.get("number"),
        Some(&ReportValue::Text(number))
    );

    // A range that ends before the day shows nothing.
    let empty = run(
        &s.f.owner,
        &s.f,
        ReportId::InvoiceRegister,
        ReportFilters {
            from: Some("2020-01-01".into()),
            to: Some("2020-01-31".into()),
            ..Default::default()
        },
    );
    assert!(empty.rows.is_empty());
    assert!(empty.totals.values().all(|v| *v == ReportValue::Int(0)));

    let err =
        s.f.t
            .app
            .report_run(
                &s.f.owner,
                ReportRunRequest {
                    report_id: ReportId::InvoiceRegister,
                    filters: ReportFilters {
                        from: Some("2026-12-31".into()),
                        to: Some("2026-12-01".into()),
                        ..Default::default()
                    },
                    page: None,
                    page_size: None,
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_integrity(&s.f.t.db).expect("integrity");
}

/// F18-FR-005: presets belong to their user, are unique by name and report, and a
/// repeated request returns the stored view.
#[test]
fn f18_fr_005_presets_are_per_user_and_idempotent() {
    let s = scene();
    let save = |ctx: &Ctx, key: &str, name: &str| {
        s.f.t.app.report_presets_save(
            ctx,
            ReportPresetSaveRequest {
                client_request_id: key.into(),
                report_id: ReportId::DailySalesSummary,
                name: name.into(),
                filters: day_filters(&s.day),
            },
        )
    };
    let first = save(&s.f.cashier, "preset-1", "My daily sales").unwrap();
    let replay = save(&s.f.cashier, "preset-1", "My daily sales").unwrap();
    assert_eq!(first, replay, "a repeated request returns the stored view");

    let err = save(&s.f.cashier, "preset-2", "My daily sales").unwrap_err();
    assert_eq!(
        err.code,
        ErrorCode::Conflict,
        "same name for the same report"
    );

    let blank = save(&s.f.cashier, "preset-3", "   ").unwrap_err();
    assert_eq!(blank.code, ErrorCode::Validation);

    let mine =
        s.f.t
            .app
            .report_presets_list(&s.f.cashier, sl_contract::common::Empty {})
            .unwrap();
    assert_eq!(mine.presets.len(), 1);
    assert_eq!(
        mine.presets[0].filters.date.as_deref(),
        Some(s.day.as_str())
    );

    let owners =
        s.f.t
            .app
            .report_presets_list(&s.f.owner, sl_contract::common::Empty {})
            .unwrap();
    assert!(
        owners.presets.is_empty(),
        "another user's views are not listed"
    );
}

/// F18-AC-003 receivables (IC-3): the ageing totals equal the receivables control
/// account, and every bucket plus credits adds to each row's total.
#[test]
fn f18_ac_003_receivables_ageing_ties_to_the_control_account() {
    let s = scene();
    let report = run(
        &s.f.owner,
        &s.f,
        ReportId::ReceivablesAgeing,
        ReportFilters::default(),
    );
    let ageing =
        s.f.t
            .app
            .ar_ageing(
                &s.f.owner,
                ArAgeingRequest {
                    as_of: None,
                    basis: None,
                },
            )
            .unwrap();
    assert_eq!(total(&report, "total"), ageing.control_balance, "IC-3");
    assert_eq!(
        total(&report, "total"),
        20_000,
        "the credit invoice is open"
    );
    let bucket_sum: i64 = report
        .columns
        .iter()
        .filter(|c| c.key.starts_with("bucket_"))
        .map(|c| total(&report, &c.key))
        .sum();
    assert_eq!(
        bucket_sum + total(&report, "credits"),
        total(&report, "total")
    );
    for row in &report.rows {
        let cells: i64 = report
            .columns
            .iter()
            .filter(|c| c.key.starts_with("bucket_") || c.key == "credits")
            .map(|c| match row.cells.get(&c.key) {
                Some(ReportValue::Int(v)) => *v,
                _ => 0,
            })
            .sum();
        assert_eq!(row.cells.get("total"), Some(&ReportValue::Int(cells)));
    }
    assert!(
        report
            .columns
            .iter()
            .any(|c| c.kind == ReportColumnType::Money)
    );
    assert!(
        report
            .filters
            .iter()
            .any(|f| f.label_key == "report.filter.control")
    );
}

/// F18-FR-007 owner dashboard: today's sales, gross profit, receipts, the low-stock
/// rule (F18-AC-002) and the receivables balance, all tied to the posted documents.
#[test]
fn f18_fr_007_dashboard_figures_match_the_documents() {
    let s = scene();
    s.f.t
        .app
        .receipt_post(
            &s.f.cashier,
            sl_contract::dto::ReceiptRequest {
                client_request_id: "f18-dash-receipt".into(),
                customer_id: s.customer,
                business_date: None,
                tenders: vec![ReceiptTenderInput {
                    kind: ReceiptTenderKind::Cash,
                    amount: 10_000,
                    reference: None,
                    cheque: None,
                }],
                allocations: vec![],
                auto_allocate: true,
                advance_amount: None,
                acknowledged_warnings: vec![],
                notes: None,
            },
        )
        .unwrap();
    // Stock A has 9 on hand after the sale; a reorder level of 12 lists it (F18-AC-002).
    s.f.t.sql(|c| {
        c.execute(
            "UPDATE items SET reorder_level = 12000 WHERE id = ?1",
            [s.f.stock],
        )
    });
    let owner =
        s.f.t
            .app
            .dashboard_get(&s.f.owner, sl_contract::common::Empty {})
            .unwrap();
    let tile = |key: DashboardTileKey| owner.tiles.iter().find(|t| t.key == key).unwrap();

    let sales = tile(DashboardTileKey::SalesToday);
    assert_eq!(sales.value, 70_000);
    assert_eq!(sales.secondary, Some(20_000), "the credit part");
    // Cost of the goods sold: 40.00 (one unit of A) + 40.00 (two units of B at 20.00).
    assert_eq!(tile(DashboardTileKey::GrossProfit).value, 70_000 - 8_000);
    assert_eq!(tile(DashboardTileKey::ReceiptsToday).value, 10_000);
    assert_eq!(
        tile(DashboardTileKey::ReceivablesTotal).value,
        10_000,
        "20,000 less 10,000 receipt"
    );
    assert_eq!(
        tile(DashboardTileKey::OverdueReceivables).value,
        0,
        "nothing past due yet"
    );
    assert_eq!(tile(DashboardTileKey::NegativeStock).value, 0);
    let low = tile(DashboardTileKey::LowStock);
    assert!(low.value >= 1, "stock A is at or below its reorder level");
    assert_eq!(low.tone, DashboardTone::Warning);
    let integrity = tile(DashboardTileKey::Integrity);
    assert_eq!(integrity.text.as_deref(), Some("OK"));
    assert_eq!(owner.business_date, s.day);
}

/// F18-FR-004 for the dashboard: a cashier sees their own sales and no profit,
/// stock or receivables tiles.
#[test]
fn f18_fr_004_dashboard_shows_a_cashier_only_their_tiles() {
    let s = scene();
    let cashier =
        s.f.t
            .app
            .dashboard_get(&s.f.cashier, sl_contract::common::Empty {})
            .unwrap();
    let keys: Vec<DashboardTileKey> = cashier.tiles.iter().map(|t| t.key).collect();
    assert!(keys.contains(&DashboardTileKey::SalesToday));
    assert!(keys.contains(&DashboardTileKey::ParkedDrafts));
    assert!(!keys.contains(&DashboardTileKey::GrossProfit));
    assert!(!keys.contains(&DashboardTileKey::LowStock));
    assert!(!keys.contains(&DashboardTileKey::Integrity));
    let sales = cashier
        .tiles
        .iter()
        .find(|t| t.key == DashboardTileKey::SalesToday)
        .unwrap();
    assert_eq!(sales.value, 50_000, "the cashier's own cash sale");
}

/// Every served report round-trips its wire name; names outside the catalogue are not parsed.
#[test]
fn f18_report_ids_round_trip_and_unknown_reports_are_not_parsed() {
    for id in ReportId::ALL {
        assert_eq!(ReportId::parse(id.as_str()), Some(id));
    }
    assert_eq!(ReportId::ALL.len(), 65);
    assert_eq!(
        ReportId::parse("stock_balance"),
        Some(ReportId::StockBalance)
    );
    assert_eq!(
        ReportId::parse("trial_balance"),
        Some(ReportId::TrialBalance)
    );
    assert_eq!(ReportId::parse("not_a_report"), None);
}
