//! F16 year-end close at service level (F16-FR-042, F16-AC-004): the closing entry,
//! retained earnings, the locked year, the next year, permissions, idempotency,
//! the bank-warning acknowledgement and the statements after a close.
//!
//! Money is integer cents: LKR 1,000.00 is `100_000`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::params;
use serde_json::json;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    BalanceSheetRequest, BankAccountCreateRequest, GlJournalPostRequest, GlVoucherLineInput,
    GlVoucherPostRequest, JournalLineInput, PeriodCloseRequest, PeriodReopenRequest,
    PeriodsSetupRequest, SettingValue, SettingsUpdateRequest, StatementRequest,
    TrialBalanceRequest, YearClosePreviewRequest, YearCloseRequest,
};
use sl_testkit::{TestApp, assert_integrity};

const SALE: i64 = 100_000; // LKR 1,000.00
const RENT: i64 = 40_000; // LKR 400.00
const DRAWINGS: i64 = 50_000; // LKR 500.00

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn reason_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> String {
    let err = r.expect_err("expected an error");
    err.details
        .as_ref()
        .and_then(|d| d.get("reason"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn account_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_accounts WHERE code = ?1",
            params![code],
            |r| r.get(0),
        )
    })
}

fn year_id(t: &TestApp, name: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM fiscal_years WHERE name = ?1",
            params![name],
            |r| r.get(0),
        )
    })
}

fn year_status(t: &TestApp, name: &str) -> String {
    t.sql(|c| {
        c.query_row(
            "SELECT status FROM fiscal_years WHERE name = ?1",
            params![name],
            |r| r.get(0),
        )
    })
}

fn count_closing_entries(t: &TestApp) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM journal_entries WHERE source_type = 'YEAR_CLOSE'",
            [],
            |r| r.get(0),
        )
    })
}

fn audit_count(t: &TestApp, action: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = ?1",
            params![action],
            |r| r.get(0),
        )
    })
}

fn jl(account_id: i64, debit: i64, credit: i64) -> JournalLineInput {
    JournalLineInput {
        account_id,
        debit,
        credit,
        description: None,
        party_type: None,
        party_id: None,
    }
}

fn post(
    t: &TestApp,
    ctx: &Ctx,
    request_id: &str,
    date: &str,
    lines: Vec<JournalLineInput>,
) -> sl_app::AppResult<sl_contract::dto::JournalEntry> {
    t.app.gl_journal_post(
        ctx,
        GlJournalPostRequest {
            client_request_id: request_id.into(),
            business_date: date.into(),
            narration: "Year-close test".into(),
            lines,
            reversal_date: None,
        },
    )
}

/// Cash sale of `SALE` into the counter (4000), then rent of `RENT` paid in cash.
fn sales_and_rent(t: &TestApp, owner: &Ctx) {
    let cash = account_id(t, "1000");
    post(
        t,
        owner,
        "sale-1",
        "2026-06-10",
        vec![jl(cash, SALE, 0), jl(account_id(t, "4000"), 0, SALE)],
    )
    .unwrap();
    post(
        t,
        owner,
        "rent-1",
        "2026-07-01",
        vec![jl(account_id(t, "6100"), RENT, 0), jl(cash, 0, RENT)],
    )
    .unwrap();
}

/// Owner with the 2026/27 fiscal year set up. The clock moves to mid 2027 so that
/// both 2026/27 and the next year can be posted without future dates.
fn setup() -> (TestApp, Ctx) {
    let t = TestApp::new();
    t.clock.advance_minutes(200 * 24 * 60);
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
    (t, owner)
}

/// Close every period of a fiscal year (no bank warnings are acknowledged here).
fn close_all_periods(t: &TestApp, owner: &Ctx, name: &str, acknowledged: Vec<String>) {
    let ids: Vec<i64> = t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT p.id FROM gl_periods p JOIN fiscal_years f ON f.id = p.fiscal_year_id
             WHERE f.name = ?1 ORDER BY p.period_no",
        )?;
        let rows = stmt.query_map(params![name], |r| r.get(0))?;
        rows.collect()
    });
    for id in ids {
        t.app
            .periods_close(
                owner,
                PeriodCloseRequest {
                    period_id: id,
                    acknowledged_warnings: acknowledged.clone(),
                },
            )
            .unwrap();
    }
}

fn close_request(id: &str, fiscal_year_id: i64) -> YearCloseRequest {
    YearCloseRequest {
        client_request_id: id.into(),
        fiscal_year_id,
        acknowledged_warnings: vec![],
    }
}

fn trial_row(
    tb: &sl_contract::dto::TrialBalance,
    code: &str,
) -> Option<sl_contract::dto::TrialBalanceRow> {
    tb.rows.iter().find(|r| r.code == code).cloned()
}

// ---------------------------------------------------------------- the close

#[test]
fn f16_fr_042_year_close_refused_while_a_period_is_open_and_writes_nothing() {
    let (t, owner) = setup();
    sales_and_rent(&t, &owner);
    let fy = year_id(&t, "2026/27");
    assert_eq!(
        code_of(t.app.year_close(&owner, close_request("yc-open", fy))),
        ErrorCode::Conflict
    );
    assert_eq!(
        reason_of(t.app.year_close(&owner, close_request("yc-open-2", fy))),
        "PERIODS_OPEN"
    );
    assert_eq!(year_status(&t, "2026/27"), "OPEN");
    assert_eq!(count_closing_entries(&t), 0);
    assert_eq!(audit_count(&t, "fiscal_year.locked"), 0);
    let preview = t
        .app
        .year_close_preview(&owner, YearClosePreviewRequest { fiscal_year_id: fy })
        .unwrap();
    assert!(!preview.can_close);
    assert!(
        preview
            .checks
            .iter()
            .any(|c| c.key == "PERIODS_OPEN" && !c.passed)
    );
}

#[test]
fn f16_ac_004_year_close_moves_net_profit_to_retained_earnings_and_new_year_starts_at_zero() {
    let (t, owner) = setup();
    sales_and_rent(&t, &owner);
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy = year_id(&t, "2026/27");

    let preview = t
        .app
        .year_close_preview(&owner, YearClosePreviewRequest { fiscal_year_id: fy })
        .unwrap();
    assert!(preview.can_close, "{:?}", preview.checks);
    assert_eq!(preview.net_profit, SALE - RENT);
    assert_eq!(preview.drawings_to_capital, 0);

    let closed = t
        .app
        .year_close(&owner, close_request("yc-2026", fy))
        .unwrap();
    assert_eq!(closed.fiscal_year.status, "LOCKED");
    assert_eq!(closed.net_profit, SALE - RENT);
    assert!(closed.closing_entry_number.is_some());
    assert_eq!(count_closing_entries(&t), 1);
    assert_eq!(audit_count(&t, "fiscal_year.locked"), 1);
    // The next year is created with its periods.
    assert_eq!(year_status(&t, "2027/28"), "OPEN");

    // Profit and loss of the closed year is unchanged by its own closing entry.
    let pl = t
        .app
        .profit_and_loss(
            &owner,
            StatementRequest {
                from_date: "2026-04-01".into(),
                to_date: "2027-03-31".into(),
                compare_from_date: None,
                compare_to_date: None,
            },
        )
        .unwrap();
    assert_eq!(pl.net_profit, SALE - RENT);

    // Trial balance at year end: income and expense are zero, retained earnings holds the profit.
    let tb = t
        .app
        .trial_balance(
            &owner,
            TrialBalanceRequest {
                from_date: None,
                to_date: "2027-03-31".into(),
            },
        )
        .unwrap();
    assert!(tb.balanced);
    assert_eq!(trial_row(&tb, "4000").map_or(0, |r| r.closing_credit), 0);
    assert_eq!(trial_row(&tb, "6100").map_or(0, |r| r.closing_debit), 0);
    let re = trial_row(&tb, "3200").expect("retained earnings row");
    assert_eq!(re.closing_credit, SALE - RENT);

    // Balance sheet at year end balances, with no profit left unclosed.
    let bs = t
        .app
        .balance_sheet(
            &owner,
            BalanceSheetRequest {
                as_of_date: "2027-03-31".into(),
            },
        )
        .unwrap();
    assert!(bs.balanced);
    assert_eq!(bs.current_year_profit, 0);

    // The new year starts at zero, and its own profit is the only profit it shows.
    post(
        &t,
        &owner,
        "sale-2027",
        "2027-05-10",
        vec![
            jl(account_id(&t, "1000"), 20_000, 0),
            jl(account_id(&t, "4000"), 0, 20_000),
        ],
    )
    .unwrap();
    let tb_new = t
        .app
        .trial_balance(
            &owner,
            TrialBalanceRequest {
                from_date: Some("2027-04-01".into()),
                to_date: "2027-05-31".into(),
            },
        )
        .unwrap();
    assert!(tb_new.balanced);
    assert_eq!(
        trial_row(&tb_new, "4000").map_or(0, |r| r.opening_credit),
        0
    );
    let pl_new = t
        .app
        .profit_and_loss(
            &owner,
            StatementRequest {
                from_date: "2027-04-01".into(),
                to_date: "2027-05-31".into(),
                compare_from_date: None,
                compare_to_date: None,
            },
        )
        .unwrap();
    assert_eq!(pl_new.net_profit, 20_000);
    let bs_new = t
        .app
        .balance_sheet(
            &owner,
            BalanceSheetRequest {
                as_of_date: "2027-05-31".into(),
            },
        )
        .unwrap();
    assert!(bs_new.balanced);
    assert_eq!(bs_new.current_year_profit, 20_000);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_042_drawings_move_to_capital_when_the_setting_is_on() {
    let (t, owner) = setup();
    sales_and_rent(&t, &owner);
    post(
        &t,
        &owner,
        "drawings-1",
        "2026-08-01",
        vec![
            jl(account_id(&t, "3100"), DRAWINGS, 0),
            jl(account_id(&t, "1000"), 0, DRAWINGS),
        ],
    )
    .unwrap();
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy = year_id(&t, "2026/27");
    let closed = t
        .app
        .year_close(&owner, close_request("yc-drawings", fy))
        .unwrap();
    assert_eq!(closed.drawings_to_capital, DRAWINGS);
    let tb = t
        .app
        .trial_balance(
            &owner,
            TrialBalanceRequest {
                from_date: None,
                to_date: "2027-03-31".into(),
            },
        )
        .unwrap();
    assert!(tb.balanced);
    assert_eq!(trial_row(&tb, "3100").map_or(0, |r| r.closing_debit), 0);
    // Capital had no balance of its own, so drawings leave it with a debit balance.
    assert_eq!(
        trial_row(&tb, "3000").map_or(0, |r| r.closing_debit),
        DRAWINGS
    );
}

#[test]
fn f16_fr_042_drawings_stay_on_their_account_when_the_setting_is_off() {
    let (t, owner) = setup();
    sales_and_rent(&t, &owner);
    post(
        &t,
        &owner,
        "drawings-1",
        "2026-08-01",
        vec![
            jl(account_id(&t, "3100"), DRAWINGS, 0),
            jl(account_id(&t, "1000"), 0, DRAWINGS),
        ],
    )
    .unwrap();
    t.app
        .settings_update(
            &owner,
            SettingsUpdateRequest {
                values: vec![SettingValue {
                    key: "gl.year_close.drawings_to_capital".into(),
                    value: json!(false),
                }],
            },
        )
        .unwrap();
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy = year_id(&t, "2026/27");
    let closed = t
        .app
        .year_close(&owner, close_request("yc-no-drawings", fy))
        .unwrap();
    assert_eq!(closed.drawings_to_capital, 0);
    let tb = t
        .app
        .trial_balance(
            &owner,
            TrialBalanceRequest {
                from_date: None,
                to_date: "2027-03-31".into(),
            },
        )
        .unwrap();
    assert!(tb.balanced);
    assert_eq!(
        trial_row(&tb, "3100").map_or(0, |r| r.closing_debit),
        DRAWINGS
    );
}

// ---------------------------------------------------------------- the locked year

#[test]
fn f16_fr_041_a_locked_year_refuses_postings_reopen_and_direct_writes() {
    let (t, owner) = setup();
    sales_and_rent(&t, &owner);
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy = year_id(&t, "2026/27");
    t.app
        .year_close(&owner, close_request("yc-lock", fy))
        .unwrap();

    // Backdated posting into the locked year is refused with PERIOD_CLOSED.
    assert_eq!(
        code_of(post(
            &t,
            &owner,
            "late-sale",
            "2026-09-01",
            vec![
                jl(account_id(&t, "1000"), SALE, 0),
                jl(account_id(&t, "4000"), 0, SALE),
            ],
        )),
        ErrorCode::PeriodClosed
    );
    // Reopening a period of the locked year is refused.
    let period_id: i64 = t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE fiscal_year_id = ?1 AND period_no = 3",
            params![fy],
            |r| r.get(0),
        )
    });
    assert_eq!(
        reason_of(t.app.periods_reopen(
            &owner,
            PeriodReopenRequest {
                period_id,
                reason: "Need to correct September".into(),
            },
        )),
        "YEAR_LOCKED"
    );
    // The database refuses the same changes even when the service is bypassed.
    assert!(db_refuses(
        &t,
        &format!("UPDATE gl_periods SET status = 'OPEN' WHERE id = {period_id}")
    ));
    assert!(db_refuses(
        &t,
        &format!("UPDATE fiscal_years SET status = 'OPEN' WHERE id = {fy}")
    ));
    assert_eq!(year_status(&t, "2026/27"), "LOCKED");
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_042_year_close_is_idempotent_per_client_request_id() {
    let (t, owner) = setup();
    sales_and_rent(&t, &owner);
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy = year_id(&t, "2026/27");
    let first = t
        .app
        .year_close(&owner, close_request("yc-same", fy))
        .unwrap();
    let replay = t
        .app
        .year_close(&owner, close_request("yc-same", fy))
        .unwrap();
    assert_eq!(first.closing_entry_number, replay.closing_entry_number);
    assert_eq!(count_closing_entries(&t), 1);
    // A new request on the locked year is refused.
    assert_eq!(
        reason_of(t.app.year_close(&owner, close_request("yc-again", fy))),
        "YEAR_LOCKED"
    );
    assert_eq!(count_closing_entries(&t), 1);
}

#[test]
fn f16_fr_042_year_close_needs_the_owner() {
    let (t, owner) = setup();
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy = year_id(&t, "2026/27");
    t.create_user(&owner, "ACC1", "ACCOUNTANT", "1111");
    let accountant = t.login("ACC1", "1111").unwrap();
    t.create_user(&owner, "MGR1", "MANAGER", "2222");
    let manager = t.login("MGR1", "2222").unwrap();
    for ctx in [&accountant, &manager] {
        assert_eq!(
            code_of(
                t.app
                    .year_close_preview(ctx, YearClosePreviewRequest { fiscal_year_id: fy })
            ),
            ErrorCode::Forbidden
        );
        assert_eq!(
            code_of(t.app.year_close(ctx, close_request("yc-denied", fy))),
            ErrorCode::Forbidden
        );
    }
    assert_eq!(year_status(&t, "2026/27"), "OPEN");
    assert_eq!(count_closing_entries(&t), 0);
}

#[test]
fn f16_fr_042_earlier_year_must_be_locked_first() {
    let t = TestApp::new();
    t.clock.advance_minutes(200 * 24 * 60);
    let (owner, _) = t.setup_owner();
    for (id, year) in [("fy-2025", 2025), ("fy-2026", 2026)] {
        t.app
            .periods_setup(
                &owner,
                PeriodsSetupRequest {
                    client_request_id: id.into(),
                    start_year: year,
                },
            )
            .unwrap();
    }
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy_2026 = year_id(&t, "2026/27");
    assert_eq!(
        reason_of(t.app.year_close(&owner, close_request("yc-order", fy_2026))),
        "PRIOR_YEAR_OPEN"
    );
    assert_eq!(year_status(&t, "2026/27"), "OPEN");
}

#[test]
fn f16_fr_042_unacknowledged_bank_warning_blocks_the_close_until_acknowledged() {
    let (t, owner) = setup();
    let bank = t
        .app
        .bank_accounts_create(
            &owner,
            BankAccountCreateRequest {
                client_request_id: "bank-yc".into(),
                name: "Commercial Bank – Main".into(),
                bank_id: Some(
                    t.sql(|c| c.query_row("SELECT MIN(id) FROM banks", [], |r| r.get(0))),
                ),
                branch: Some("Colombo".into()),
                account_no: "100-200-300".into(),
                next_cheque_no: Some(1001),
            },
        )
        .unwrap();
    t.app
        .gl_voucher_post(
            &owner,
            GlVoucherPostRequest {
                client_request_id: "rent-cheque".into(),
                kind: "PAYMENT".into(),
                business_date: Some("2026-08-05".into()),
                method: Some("CHEQUE".into()),
                cash_account_id: None,
                bank_account_id: Some(bank.id),
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: Some("Landlord".into()),
                narration: Some("August rent".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: account_id(&t, "6100"),
                    description: Some("Shop rent".into()),
                    amount: RENT,
                }],
                amount: None,
            },
        )
        .unwrap();
    let bank_code: String = t.sql(|c| {
        c.query_row(
            "SELECT code FROM gl_accounts WHERE is_bank = 1 ORDER BY code LIMIT 1",
            [],
            |r| r.get(0),
        )
    });
    let key = format!("BANK_NOT_RECONCILED:{bank_code}");
    close_all_periods(&t, &owner, "2026/27", vec![key.clone()]);
    let fy = year_id(&t, "2026/27");

    let preview = t
        .app
        .year_close_preview(&owner, YearClosePreviewRequest { fiscal_year_id: fy })
        .unwrap();
    assert!(preview.can_close);
    assert_eq!(preview.warnings.len(), 1);
    assert_eq!(preview.warnings[0].key, key);

    assert_eq!(
        code_of(t.app.year_close(&owner, close_request("yc-bank-1", fy))),
        ErrorCode::Validation
    );
    assert_eq!(year_status(&t, "2026/27"), "OPEN");
    assert_eq!(count_closing_entries(&t), 0);

    let closed = t
        .app
        .year_close(
            &owner,
            YearCloseRequest {
                client_request_id: "yc-bank-2".into(),
                fiscal_year_id: fy,
                acknowledged_warnings: vec![key],
            },
        )
        .unwrap();
    assert_eq!(closed.fiscal_year.status, "LOCKED");
    assert_eq!(closed.net_profit, -RENT);
    assert_eq!(audit_count(&t, "fiscal_year.locked"), 1);
}

#[test]
fn f16_fr_042_year_close_without_activity_locks_the_year_with_no_closing_entry() {
    let (t, owner) = setup();
    close_all_periods(&t, &owner, "2026/27", vec![]);
    let fy = year_id(&t, "2026/27");
    let closed = t
        .app
        .year_close(&owner, close_request("yc-empty", fy))
        .unwrap();
    assert_eq!(closed.closing_entry_number, None);
    assert_eq!(closed.net_profit, 0);
    assert_eq!(count_closing_entries(&t), 0);
    assert_eq!(year_status(&t, "2026/27"), "LOCKED");
}

/// Sets a DB-level change directly and reports whether SQLite refused it.
fn db_refuses(t: &TestApp, sql: &str) -> bool {
    t.db.write(|c| {
        c.execute(sql, [])
            .map(|_| ())
            .map_err(sl_infra_sqlite::Error::from)
    })
    .is_err()
}
