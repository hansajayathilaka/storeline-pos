//! F18 batch C: the accounts reports (trial balance, profit and loss, balance sheet, account
//! ledger, day book, cash and bank books, bank reconciliation, monthly comparison, tax reports)
//! and the system reports (audit log, backup history, import report, integrity check report).
//! Each figure is checked against the F16, F17, F20, F21 or F22 source it comes from, and the
//! permissions and the cost gate are checked for each group.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::admin::RolesCreateRequest;

use sl_contract::dto::{
    AccountHistoryRequest, BalanceSheetRequest, BankAccountCreateRequest, CompanyUpdateRequest,
    GlVoucherLineInput, GlVoucherPostRequest, StatementRequest, TaxEnableRequest,
    TaxRateAddRequest, TrialBalanceRequest,
};
use sl_contract::reports::{
    ReportExportFormat, ReportExportRequest, ReportFilters, ReportId, ReportPrintRequest,
    ReportResult, ReportRunRequest, ReportValue,
};
use sl_testkit::{TestApp, assert_integrity};

/// The period that covers every document the tests post (the clock is 2026-12-15).
const FROM: &str = "2026-12-01";
const TO: &str = "2026-12-15";

/// The rent expense account of the seeded chart, and the counter cash account.
const RENT: &str = "6100";
const CASH: &str = "1000";
const INVENTORY_CONTROL: &str = "1300";

/// Money as the report text shows it: two decimals, no thousands separator.
fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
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

fn run_err(ctx: &Ctx, f: &Fx, report: ReportId, filters: ReportFilters) -> sl_app::AppError {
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

fn text_cell(v: Option<&ReportValue>) -> String {
    match v {
        Some(ReportValue::Text(t)) => t.clone(),
        other => panic!("expected a text cell, found {other:?}"),
    }
}

fn total(r: &ReportResult, key: &str) -> i64 {
    int(r.totals.get(key))
}

/// The amount of a summary line, by its row key (`summary:net_profit`).
fn summary(r: &ReportResult, key: &str) -> i64 {
    let row = r
        .rows
        .iter()
        .find(|row| row.key == key)
        .unwrap_or_else(|| panic!("no summary line {key}"));
    int(row.cells.get("amount"))
}

fn has_summary(r: &ReportResult, key: &str) -> bool {
    r.rows.iter().any(|row| row.key == key)
}

/// The amount of a tax summary measure, by the last part of its row key (`outputTax`).
fn measure(r: &ReportResult, name: &str) -> i64 {
    let row = r
        .rows
        .iter()
        .find(|row| row.key.ends_with(name))
        .unwrap_or_else(|| panic!("no measure {name}"));
    int(row.cells.get("amount"))
}

/// The value of a filter line, by its label key.
fn filter(r: &ReportResult, label_key: &str) -> Option<String> {
    r.filters
        .iter()
        .find(|f| f.label_key == label_key)
        .map(|f| f.value.clone())
}

fn account(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row("SELECT id FROM gl_accounts WHERE code = ?1", [code], |r| {
            r.get(0)
        })
    })
}

/// Cost account codes: cost of sales and the inventory control account (F18-BR-003).
fn cost_codes(t: &TestApp) -> Vec<String> {
    t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT code FROM gl_accounts WHERE sub_type = 'COST_OF_SALES' OR control_kind = 'INVENTORY'",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

/// The ledger of one account from the F16 command, for the tie-out checks.
fn f16_history(f: &Fx, account_id: i64, from: &str, to: &str) -> sl_contract::dto::AccountHistory {
    f.t.app
        .gl_account_history(
            &f.owner,
            AccountHistoryRequest {
                account_id,
                from_date: Some(from.into()),
                to_date: Some(to.into()),
            },
        )
        .unwrap()
}

/// Cash sale, account sale, rent paid in cash and by cheque, all in the test period.
/// Returns the fixture, the bank account (GL id and bank id) and the invoice of the cash sale.
struct Books {
    f: Fx,
    bank_gl: i64,
    cash_invoice: i64,
}

fn books() -> Books {
    let f = fx();
    let cash_invoice = draft(
        &f,
        &f.cashier,
        "cash-1",
        None,
        vec![line(f.stock, 2_000, 50_000)],
        vec![cash(100_000)],
    );
    post_invoice(&f, &f.cashier, cash_invoice, "cash-1");
    let customer = account_customer(&f, "C1", 500_000);
    sell(
        &f,
        &f.owner,
        "acc-1",
        Some(customer),
        vec![line(f.stock_b, 1_000, 30_000)],
        vec![on_account(30_000)],
    );
    let cash_account: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM cash_accounts WHERE name = 'Counter'",
            [],
            |r| r.get(0),
        )
    });
    f.t.app
        .gl_voucher_post(
            &f.owner,
            GlVoucherPostRequest {
                client_request_id: "rent-cash".into(),
                kind: "PAYMENT".into(),
                business_date: Some("2026-12-10".into()),
                method: Some("CASH".into()),
                cash_account_id: Some(cash_account),
                bank_account_id: None,
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: Some("Landlord".into()),
                narration: Some("Rent in cash".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: account(&f.t, RENT),
                    description: None,
                    amount: 25_000,
                }],
                amount: None,
            },
        )
        .unwrap();
    let bank =
        f.t.app
            .bank_accounts_create(
                &f.owner,
                BankAccountCreateRequest {
                    client_request_id: "bank-1".into(),
                    name: "Commercial Bank – Main".into(),
                    bank_id: Some(
                        f.t.sql(|c| c.query_row("SELECT MIN(id) FROM banks", [], |r| r.get(0))),
                    ),
                    branch: Some("Colombo".into()),
                    account_no: "100-200-300".into(),
                    next_cheque_no: Some(1001),
                },
            )
            .unwrap();
    f.t.app
        .gl_voucher_post(
            &f.owner,
            GlVoucherPostRequest {
                client_request_id: "rent-cheque".into(),
                kind: "PAYMENT".into(),
                business_date: Some("2026-12-12".into()),
                method: Some("CHEQUE".into()),
                cash_account_id: None,
                bank_account_id: Some(bank.id),
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: Some("Landlord".into()),
                narration: Some("Rent by cheque".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: account(&f.t, RENT),
                    description: Some("Shop rent".into()),
                    amount: 50_000,
                }],
                amount: None,
            },
        )
        .unwrap();
    Books {
        bank_gl: bank.gl_account_id,
        cash_invoice,
        f,
    }
}

// ── Accounts: tie-outs to F16 ────────────────────────────────────────────────

/// F18-AC-007: the trial balance report shows the F16 rows and totals, and balances.
#[test]
fn f18_ac_007_trial_balance_report_ties_to_f16_and_balances() {
    let b = books();
    let f = &b.f;
    let r = run(&f.owner, f, ReportId::TrialBalance, period());
    let tb =
        f.t.app
            .trial_balance(
                &f.owner,
                TrialBalanceRequest {
                    from_date: Some(FROM.into()),
                    to_date: TO.into(),
                },
            )
            .unwrap();
    assert!(tb.balanced, "F16 trial balance balances");
    assert_eq!(r.rows.len(), tb.rows.len(), "one row per F16 account");
    assert_eq!(total(&r, "closing_debit"), tb.totals.closing_debit);
    assert_eq!(total(&r, "closing_credit"), tb.totals.closing_credit);
    assert_eq!(total(&r, "movement_debit"), total(&r, "movement_credit"));
    assert_eq!(filter(&r, "report.filter.balanced").as_deref(), Some("Yes"));
    assert_integrity(&f.t.db).expect("integrity");
}

/// F18-AC-008: the balance sheet balances and the profit and loss matches the F16 statements.
#[test]
fn f18_ac_008_balance_sheet_balances_and_profit_matches_f16() {
    let b = books();
    let f = &b.f;
    let bs = run(
        &f.owner,
        f,
        ReportId::BalanceSheet,
        ReportFilters {
            as_of: Some(TO.into()),
            ..ReportFilters::default()
        },
    );
    let total_assets = summary(&bs, "summary:total_assets");
    assert_eq!(
        total_assets,
        summary(&bs, "summary:total_liabilities_and_equity"),
        "the sheet balances"
    );
    assert_eq!(
        filter(&bs, "report.filter.balanced").as_deref(),
        Some("Yes")
    );
    let f16 =
        f.t.app
            .balance_sheet(
                &f.owner,
                BalanceSheetRequest {
                    as_of_date: TO.into(),
                },
            )
            .unwrap();
    assert_eq!(total_assets, f16.total_assets);

    let pl = run(&f.owner, f, ReportId::ProfitAndLoss, period());
    let f16_pl =
        f.t.app
            .profit_and_loss(
                &f.owner,
                StatementRequest {
                    from_date: FROM.into(),
                    to_date: TO.into(),
                    compare_from_date: None,
                    compare_to_date: None,
                },
            )
            .unwrap();
    assert_eq!(summary(&pl, "summary:net_profit"), f16_pl.net_profit);
    assert_eq!(summary(&pl, "summary:revenue"), f16_pl.revenue.total);
    // Sales of 1,000.00 and 300.00; FIFO cost of 2 × 40.00 and 1 × 20.00 is 100.00.
    assert_eq!(summary(&pl, "summary:revenue"), 130_000);
    assert_eq!(summary(&pl, "summary:cost_of_sales"), 10_000);
    assert_eq!(summary(&pl, "summary:gross_profit"), 120_000);
}

/// F18-AC-009: the account ledger ends at the F16 closing balance and its lines add up.
#[test]
fn f18_ac_009_account_ledger_ends_at_the_f16_closing_balance() {
    let b = books();
    let f = &b.f;
    let cash = account(&f.t, CASH);
    let r = run(
        &f.owner,
        f,
        ReportId::AccountLedger,
        ReportFilters {
            account_id: Some(cash),
            ..period()
        },
    );
    let history = f16_history(f, cash, FROM, TO);
    let closing = r.rows.iter().find(|row| row.key == "closing").unwrap();
    assert_eq!(int(closing.cells.get("balance")), history.closing_balance);
    // Cash in: the sale of 1,000.00 less the 250.00 rent paid in cash.
    assert_eq!(history.closing_balance, 75_000);
    let lines = r.rows.iter().filter(|row| row.key.contains(':')).count();
    assert_eq!(lines, history.rows.len());
    assert_eq!(
        total(&r, "debit"),
        history.rows.iter().map(|l| l.debit).sum::<i64>()
    );
    assert_eq!(
        total(&r, "credit"),
        history.rows.iter().map(|l| l.credit).sum::<i64>()
    );
    // The cash sale line drills to its invoice (F18 drill-down).
    let sale = r
        .rows
        .iter()
        .find(|row| {
            row.cells.get("source") == Some(&ReportValue::Text("report.source.SALE".into()))
        })
        .expect("the cash sale is a ledger line");
    let drill = sale
        .drill
        .as_ref()
        .expect("a sale line drills to its invoice");
    assert_eq!(drill.screen, "sales.invoice.view");
    assert_eq!(
        drill.params.get("id"),
        Some(&ReportValue::Int(b.cash_invoice))
    );
    assert_eq!(
        text_cell(sale.cells.get("status")),
        "POSTED",
        "the screen shows the posted status code"
    );
}

/// F18-BR-004: the day book lists every journal line, and its debits equal its credits.
#[test]
fn f18_br_004_day_book_lines_add_up_to_balanced_entries() {
    let b = books();
    let f = &b.f;
    let r = run(&f.owner, f, ReportId::DayBook, period());
    let debit = total(&r, "debit");
    let credit = total(&r, "credit");
    assert_eq!(debit, credit, "every entry balances");
    assert_eq!(filter(&r, "report.filter.balanced").as_deref(), Some("Yes"));
    let lines: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM journal_lines l JOIN journal_entries e ON e.id = l.entry_id
             WHERE e.business_date BETWEEN ?1 AND ?2",
            [FROM, TO],
            |r| r.get(0),
        )
    });
    assert_eq!(i64::try_from(r.rows.len()).unwrap(), lines);
}

/// F16-FR-030: the cash book opens at zero, lists receipts and payments, and closes at the
/// cash account's balance. The bank book shows the cheque and the bank balance.
#[test]
fn f16_fr_030_cash_and_bank_books_follow_the_account_balances() {
    let b = books();
    let f = &b.f;
    let cash_gl = account(&f.t, CASH);
    let cash_books = f.t.sql(|c| {
        c.query_row(
            "SELECT gl_account_id FROM cash_accounts WHERE name = 'Counter'",
            [],
            |r| r.get::<_, i64>(0),
        )
    });
    assert_eq!(cash_books, cash_gl);
    let cash = run(
        &f.owner,
        f,
        ReportId::CashBook,
        ReportFilters {
            account_id: Some(cash_gl),
            ..period()
        },
    );
    let closing = cash.rows.iter().find(|r| r.key == "closing").unwrap();
    assert_eq!(int(closing.cells.get("balance")), 75_000);
    assert_eq!(total(&cash, "debit"), 100_000, "receipts: the cash sale");
    assert_eq!(total(&cash, "credit"), 25_000, "payments: the rent in cash");
    let opening = cash.rows.iter().find(|r| r.key == "opening").unwrap();
    assert_eq!(int(opening.cells.get("balance")), 0);

    let bank = run(
        &f.owner,
        f,
        ReportId::BankBook,
        ReportFilters {
            account_id: Some(b.bank_gl),
            ..period()
        },
    );
    assert_eq!(total(&bank, "credit"), 50_000, "the cheque is a payment");
    let closing = bank.rows.iter().find(|r| r.key == "closing").unwrap();
    assert_eq!(int(closing.cells.get("balance")), -50_000);
    assert!(
        filter(&bank, "report.filter.account").is_some(),
        "the account the book shows is named"
    );
    assert_integrity(&b.f.t.db).expect("integrity");
}

/// F18-BR-001 / F18-AC-010: the bank reconciliation lists the uncleared cheque, expects the
/// bank to show zero (the cheque is not presented yet), and shows the difference.
#[test]
fn f18_br_001_bank_reconciliation_expects_the_bank_balance_less_uncleared_lines() {
    let b = books();
    let f = &b.f;
    let r = run(
        &f.owner,
        f,
        ReportId::BankReconciliationReport,
        ReportFilters {
            account_id: Some(b.bank_gl),
            as_of: Some(TO.into()),
            statement_balance: Some(0),
            ..ReportFilters::default()
        },
    );
    assert_eq!(r.rows.len(), 1, "the one uncleared cheque");
    assert!(
        r.options.contains_key("bank_accounts"),
        "the account picker keeps its choices after a choice is made"
    );
    assert_eq!(total(&r, "payments"), 50_000);
    assert_eq!(total(&r, "deposits"), 0);
    assert_eq!(
        filter(&r, "report.filter.bookBalance").as_deref(),
        Some("-500.00")
    );
    assert_eq!(
        filter(&r, "report.filter.expectedBalance").as_deref(),
        Some("0.00")
    );
    assert_eq!(
        filter(&r, "report.filter.difference").as_deref(),
        Some("0.00")
    );
    assert_eq!(
        filter(&r, "report.filter.savedReconciliations").as_deref(),
        Some("None saved")
    );
    // A statement that shows the cheque already taken differs by the cheque.
    let off = run(
        &f.owner,
        f,
        ReportId::BankReconciliationReport,
        ReportFilters {
            account_id: Some(b.bank_gl),
            as_of: Some(TO.into()),
            statement_balance: Some(-50_000),
            ..ReportFilters::default()
        },
    );
    assert_eq!(
        filter(&off, "report.filter.difference").as_deref(),
        Some("-500.00")
    );
}

/// F18-BR-002: each account's twelve months add up to its movement over the year, in its
/// natural sign.
#[test]
fn f18_br_002_monthly_comparison_months_add_up_to_the_period_movement() {
    let b = books();
    let f = &b.f;
    let r = run(
        &f.owner,
        f,
        ReportId::MonthlyComparison,
        ReportFilters {
            from: Some("2026-12-01".into()),
            ..ReportFilters::default()
        },
    );
    let labels: Vec<String> = r
        .columns
        .iter()
        .filter(|c| c.key.starts_with('m') && c.key != "m")
        .map(|c| c.label.clone())
        .collect();
    assert_eq!(labels.len(), 12);
    assert_eq!(labels[0], "Dec 2026");
    assert_eq!(labels[11], "Nov 2027");
    let cash = account(&f.t, CASH);
    let cash_row = r
        .rows
        .iter()
        .find(|row| row.key == cash.to_string())
        .unwrap();
    // Assets grow on the debit side: 1,000.00 in and 250.00 out in December.
    assert_eq!(int(cash_row.cells.get("m0")), 75_000);
    for row in &r.rows {
        let months: i64 = (0..12).map(|i| int(row.cells.get(&format!("m{i}")))).sum();
        assert_eq!(int(row.cells.get("total")), months, "row {}", row.key);
    }
    // The 12 months of cash equal the account's movement over the same window.
    let movement: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(l.debit), 0) - COALESCE(SUM(l.credit), 0)
             FROM journal_lines l JOIN journal_entries e ON e.id = l.entry_id
             WHERE l.account_id = ?1 AND e.business_date BETWEEN '2026-12-01' AND '2027-11-30'",
            [cash],
            |r| r.get(0),
        )
    });
    assert_eq!(int(cash_row.cells.get("total")), movement);
}

/// F18-BR-003 (F18-FR-004): cost accounts are left out, with every total that includes them,
/// for a user without `items.view_cost`; their ledger is refused.
#[test]
fn f18_br_003_cost_accounts_are_hidden_without_items_view_cost() {
    let b = books();
    let f = &b.f;
    let viewer = cost_blind_viewer(f);
    let codes = cost_codes(&f.t);
    assert!(codes.contains(&INVENTORY_CONTROL.to_string()));

    let tb = run(&viewer, f, ReportId::TrialBalance, period());
    let shown: Vec<String> = tb
        .rows
        .iter()
        .map(|r| text_cell(r.cells.get("code")))
        .collect();
    assert!(
        shown.iter().all(|c| !codes.contains(c)),
        "no cost row shows: {shown:?}"
    );
    assert!(tb.totals.is_empty(), "no total that includes cost lines");
    assert_eq!(
        filter(&tb, "report.filter.costHidden").as_deref(),
        Some("Hidden: no items.view_cost")
    );
    let owner_rows = run(&f.owner, f, ReportId::TrialBalance, period())
        .rows
        .len();
    assert!(
        owner_rows > tb.rows.len(),
        "the owner sees the cost rows too"
    );

    let pl = run(&viewer, f, ReportId::ProfitAndLoss, period());
    assert!(!has_summary(&pl, "summary:gross_profit"));
    assert!(!has_summary(&pl, "summary:net_profit"));
    assert_eq!(
        summary(&pl, "summary:revenue"),
        130_000,
        "revenue still shows"
    );

    let bs = run(
        &viewer,
        f,
        ReportId::BalanceSheet,
        ReportFilters {
            as_of: Some(TO.into()),
            ..ReportFilters::default()
        },
    );
    assert!(!has_summary(&bs, "summary:total_assets"));

    let err = run_err(
        &viewer,
        f,
        ReportId::AccountLedger,
        ReportFilters {
            account_id: Some(account(&f.t, INVENTORY_CONTROL)),
            ..period()
        },
    );
    assert_err_code(&err, ErrorCode::Forbidden);
}

/// A role with the ledger and profit reports but without `items.view_cost`.
fn cost_blind_viewer(f: &Fx) -> Ctx {
    f.t.app
        .roles_create(
            &f.owner,
            RolesCreateRequest {
                client_request_id: "role-gl-viewer".into(),
                code: "GLVIEW".into(),
                name: "Ledger viewer".into(),
                permissions: vec![
                    "gl.view".into(),
                    "reports.profit".into(),
                    "reports.export".into(),
                ],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    f.t.create_user(&f.owner, "GLV1", "GLVIEW", "4444");
    f.t.login("GLV1", "glv1-pass").unwrap()
}

/// F18-FR-004: each accounts and system report refuses a user outside its group.
#[test]
fn f18_fr_004_accounts_and_system_reports_refuse_users_outside_their_group() {
    let b = books();
    let f = &b.f;
    for report in [
        ReportId::TrialBalance,
        ReportId::ProfitAndLoss,
        ReportId::BalanceSheet,
        ReportId::DayBook,
        ReportId::MonthlyComparison,
        ReportId::TaxOutput,
        ReportId::TaxSummary,
        ReportId::AuditLog,
        ReportId::ImportReport,
        ReportId::IntegrityCheckReport,
    ] {
        let err = run_err(&f.cashier, f, report, period());
        assert_err_code(&err, ErrorCode::Forbidden);
    }
    // The cashier may run a backup history: the backup right is a till right too (F20).
    let history = run(
        &f.cashier,
        f,
        ReportId::BackupHistory,
        ReportFilters::default(),
    );
    assert!(history.rows.is_empty());
}

// ── Tax reports (F17) ────────────────────────────────────────────────────────

fn enable_tax(f: &Fx) {
    f.t.app
        .company_update(
            &f.owner,
            CompanyUpdateRequest {
                business_name: "Storeline Test Shop".into(),
                tax_registration_no: "TIN-100-200-300".into(),
                row_version: Some(f.t.sql(|c| {
                    c.query_row(
                        "SELECT row_version FROM company_profile WHERE id = 1",
                        [],
                        |r| r.get(0),
                    )
                })),
                ..Default::default()
            },
        )
        .unwrap();
    let vat: i64 = f.t.sql(|c| {
        c.query_row("SELECT id FROM tax_codes WHERE code = 'VAT'", [], |r| {
            r.get(0)
        })
    });
    f.t.app
        .tax_rates_add(
            &f.owner,
            TaxRateAddRequest {
                client_request_id: "vat-rate-2026".into(),
                tax_code_id: vat,
                effective_from: "2026-01-01".into(),
                rate_bp: 1800,
            },
        )
        .unwrap();
    let resp =
        f.t.app
            .tax_enable(
                &f.owner,
                TaxEnableRequest {
                    effective_from: "2026-12-01".into(),
                    validate_only: false,
                },
            )
            .unwrap();
    assert!(resp.enabled, "tax should be on: {:?}", resp.errors);
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET tax_code_id = ?1 WHERE is_stock = 1",
            [vat],
        )
    });
}

/// F17-AC-002 (F18 tax reports): output tax by code and rate ties to the document tax lines,
/// and the summary nets the recoverable input tax (none here).
#[test]
fn f17_ac_002_tax_reports_tie_to_document_tax_lines() {
    let f = fx();
    enable_tax(&f);
    sell(
        &f,
        &f.cashier,
        "tax-1",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let out = run(&f.owner, &f, ReportId::TaxOutput, period());
    assert_eq!(total(&out, "tax"), 18_000);
    assert_eq!(total(&out, "taxable"), 100_000);
    assert_eq!(out.rows.len(), 1);
    assert_eq!(int(out.rows[0].cells.get("rate")), 1_800);
    let from_rows: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(tax_amount), 0) FROM document_tax_lines WHERE direction = 'OUTPUT'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(from_rows, total(&out, "tax"));

    let input = run(&f.owner, &f, ReportId::TaxInput, period());
    assert!(input.rows.is_empty());
    assert_eq!(total(&input, "tax"), 0);

    let summary_report = run(&f.owner, &f, ReportId::TaxSummary, period());
    assert_eq!(measure(&summary_report, "outputTax"), 18_000);
    assert_eq!(measure(&summary_report, "recoverableInput"), 0);
    assert_eq!(measure(&summary_report, "netPayable"), 18_000);
    assert_integrity(&f.t.db).expect("integrity");
}

// ── System reports (F20, F21, F22) ───────────────────────────────────────────

/// F21-FR-004: the audit log shows the newest rows that match, and says how many matched.
#[test]
fn f21_fr_004_audit_log_shows_matching_rows_and_the_total() {
    let f = fx();
    cash_sale_for_audit(&f);
    let all = run(&f.owner, &f, ReportId::AuditLog, ReportFilters::default());
    let total_rows: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0)));
    assert_eq!(
        filter(&all, "report.filter.rowsShown").unwrap(),
        format!("{} of {total_rows}", all.rows.len())
    );
    assert_eq!(
        i64::try_from(all.rows.len()).unwrap(),
        total_rows.min(1_000)
    );

    let sales = run(
        &f.owner,
        &f,
        ReportId::AuditLog,
        ReportFilters {
            action: Some("sales_invoice.".into()),
            ..ReportFilters::default()
        },
    );
    assert!(!sales.rows.is_empty(), "the sale wrote audit rows");
    assert!(
        sales
            .rows
            .iter()
            .all(|r| text_cell(r.cells.get("action")).starts_with("sales_invoice.")),
        "the prefix filter keeps sales actions only"
    );
    // Newest first: the row keys are audit ids, so they fall from one row to the next.
    let ids: Vec<i64> = all.rows.iter().map(|r| r.key.parse().unwrap()).collect();
    assert!(
        ids.windows(2).all(|w| w[0] > w[1]),
        "newest rows come first"
    );
}

fn cash_sale_for_audit(f: &Fx) {
    sell(
        f,
        &f.cashier,
        "audit-1",
        None,
        vec![line(f.stock, 1_000, 50_000)],
        vec![cash(50_000)],
    );
}

/// F20 backup history: every backup run with its size; the size total is the storage held.
#[test]
fn f20_backup_history_lists_runs_and_the_size_total() {
    let f = fx();
    for id in ["bk-history-1", "bk-history-2"] {
        f.t.app
            .backup_run(
                &f.owner,
                sl_contract::backup::BackupRunRequest {
                    client_request_id: id.into(),
                },
            )
            .unwrap();
    }
    let r = run(
        &f.owner,
        &f,
        ReportId::BackupHistory,
        ReportFilters::default(),
    );
    let db_runs: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM backup_runs", [], |r| r.get(0)));
    assert_eq!(i64::try_from(r.rows.len()).unwrap(), db_runs);
    let db_size: i64 = f.t.sql(|c| {
        c.query_row("SELECT COALESCE(SUM(size), 0) FROM backup_runs", [], |r| {
            r.get(0)
        })
    });
    assert_eq!(total(&r, "size"), db_size);
    assert!(db_size > 0);
    assert!(
        r.rows
            .iter()
            .all(|row| text_cell(row.cells.get("file")).ends_with(".bmbak"))
    );
    assert_eq!(text_cell(r.rows[0].cells.get("result")), "OK");
}

/// F22 import report: every import run with its mode, counts and issue total.
#[test]
fn f22_import_report_lists_every_import_run() {
    let f = fx();
    let r = run(
        &f.owner,
        &f,
        ReportId::ImportReport,
        ReportFilters::default(),
    );
    let db_runs: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM import_runs", [], |r| r.get(0)));
    assert_eq!(i64::try_from(r.rows.len()).unwrap(), db_runs);
    assert!(db_runs >= 1, "the seeded database records its import run");
    let seed_mode = text_cell(r.rows[0].cells.get("mode"));
    assert!(["SEED", "TRIAL", "FINAL"].contains(&seed_mode.as_str()));
}

/// F20-FR-008: the integrity report is OK on a clean database and lists a violation when one
/// is found, with its check code.
#[test]
fn f20_fr_008_integrity_report_is_ok_then_lists_a_violation() {
    let f = fx();
    let clean = run(
        &f.owner,
        &f,
        ReportId::IntegrityCheckReport,
        ReportFilters::default(),
    );
    assert!(clean.rows.is_empty());
    assert_eq!(
        filter(&clean, "report.filter.result").as_deref(),
        Some("OK: every check holds")
    );
    // Break the stock balance without a movement: IC-1 must report it.
    f.t.sql(|c| {
        c.execute(
            "UPDATE stock_balances SET qty = qty + 1000 WHERE item_id = ?1",
            [f.stock],
        )
    });
    let broken = run(
        &f.owner,
        &f,
        ReportId::IntegrityCheckReport,
        ReportFilters::default(),
    );
    assert!(!broken.rows.is_empty());
    assert_eq!(text_cell(broken.rows[0].cells.get("check")), "IC-1");
    assert!(
        filter(&broken, "report.filter.result")
            .unwrap()
            .ends_with("violation(s) found")
    );
}

// ── Export, print and every report ──────────────────────────────────────────

/// F18-AC-003: the trial balance CSV carries the screen's totals.
#[test]
fn f18_ac_003_trial_balance_csv_carries_the_screen_totals() {
    let b = books();
    let f = &b.f;
    let screen = run(&f.owner, f, ReportId::TrialBalance, period());
    let export =
        f.t.app
            .report_export(
                &f.owner,
                ReportExportRequest {
                    report_id: ReportId::TrialBalance,
                    filters: period(),
                    format: ReportExportFormat::Csv,
                },
            )
            .unwrap();
    assert_eq!(export.row_count, i64::try_from(screen.rows.len()).unwrap());
    let last = export.content.lines().last().unwrap();
    for key in ["closing_debit", "closing_credit"] {
        assert!(
            last.contains(&money(total(&screen, key))),
            "totals row shows {key}: {last}"
        );
    }
}

/// Every accounts and system report runs for the owner with its default filters, exports to
/// CSV and XLSX and prints; the choice reports return their choice list and no rows.
#[test]
fn f18_fr_002_every_accounts_and_system_report_runs_exports_and_prints() {
    let b = books();
    let f = &b.f;
    let reports = [
        ReportId::TrialBalance,
        ReportId::ProfitAndLoss,
        ReportId::BalanceSheet,
        ReportId::AccountLedger,
        ReportId::DayBook,
        ReportId::VoucherRegister,
        ReportId::CashBook,
        ReportId::BankBook,
        ReportId::BankReconciliationReport,
        ReportId::MonthlyComparison,
        ReportId::TaxOutput,
        ReportId::TaxInput,
        ReportId::TaxSummary,
        ReportId::AuditLog,
        ReportId::BackupHistory,
        ReportId::ImportReport,
        ReportId::IntegrityCheckReport,
    ];
    for report in reports {
        let r = run(&f.owner, f, report, period());
        assert_eq!(r.report_id, report);
        assert!(r.can_export, "the owner may export {}", report.as_str());
        let csv =
            f.t.app
                .report_export(
                    &f.owner,
                    ReportExportRequest {
                        report_id: report,
                        filters: period(),
                        format: ReportExportFormat::Csv,
                    },
                )
                .unwrap();
        assert_eq!(
            csv.row_count,
            i64::try_from(r.rows.len()).unwrap(),
            "{}",
            report.as_str()
        );
        let xlsx =
            f.t.app
                .report_export(
                    &f.owner,
                    ReportExportRequest {
                        report_id: report,
                        filters: period(),
                        format: ReportExportFormat::Xlsx,
                    },
                )
                .unwrap();
        assert!(!xlsx.content.is_empty(), "{}", report.as_str());
        let printed =
            f.t.app
                .report_print(
                    &f.owner,
                    ReportPrintRequest {
                        report_id: report,
                        filters: period(),
                        kind: None,
                    },
                )
                .unwrap();
        assert!(printed.pages >= 1, "{}", report.as_str());
    }
    // Choice reports: no account picked, so no rows and the choice list.
    for (report, key) in [
        (ReportId::AccountLedger, "accounts"),
        (ReportId::CashBook, "cash_accounts"),
        (ReportId::BankBook, "bank_accounts"),
        (ReportId::BankReconciliationReport, "bank_accounts"),
    ] {
        let r = run(&f.owner, f, report, period());
        assert!(
            r.rows.is_empty(),
            "{} needs a choice first",
            report.as_str()
        );
        assert!(
            r.options.get(key).is_some_and(|o| !o.is_empty()),
            "{} offers its {key} choices",
            report.as_str()
        );
    }
}

/// The new reports are served by their wire names, and the catalogue is complete.
#[test]
fn f18_report_ids_for_accounts_and_system_round_trip() {
    for name in [
        "trial_balance",
        "profit_and_loss",
        "balance_sheet",
        "account_ledger",
        "day_book",
        "cash_book",
        "bank_book",
        "bank_reconciliation_report",
        "monthly_comparison",
        "tax_output",
        "tax_input",
        "turnover_levy",
        "tax_summary",
        "audit_log",
        "backup_history",
        "import_report",
        "integrity_check_report",
        "voucher_register",
    ] {
        let id = ReportId::parse(name).unwrap_or_else(|| panic!("{name} is not served"));
        assert_eq!(id.as_str(), name);
    }
    assert_eq!(ReportId::ALL.len(), 66);
}

/// F16-FR-056: the voucher register is a report, so it exports to CSV and XLSX with the screen
/// totals. The fixture posts two payments: 250.00 in cash and 500.00 by cheque.
#[test]
fn f16_fr_056_voucher_register_lists_vouchers_and_exports_the_screen_total() {
    let b = books();
    let f = &b.f;
    let r = run(&f.owner, f, ReportId::VoucherRegister, period());
    assert_eq!(r.rows.len(), 2);
    assert_eq!(total(&r, "total"), 75_000);
    let csv =
        f.t.app
            .report_export(
                &f.owner,
                ReportExportRequest {
                    report_id: ReportId::VoucherRegister,
                    filters: period(),
                    format: ReportExportFormat::Csv,
                },
            )
            .unwrap();
    assert_eq!(csv.row_count, 2);
}
