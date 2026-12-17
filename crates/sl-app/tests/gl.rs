//! F16 general ledger core at service level: chart of accounts, fiscal periods,
//! posting map, manual vouchers and journals, reversal and core reports.
//!
//! Money is integer cents: LKR 25,000.00 is `2_500_000`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::params;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    BalanceSheetRequest, BankAccountCreateRequest, DayBookRequest, Empty, GlAccountCreateRequest,
    GlAccountUpdateRequest, GlJournalPostRequest, GlJournalReverseRequest, GlVoucherLineInput,
    GlVoucherPostRequest, GlVoucherReverseRequest, JournalLineInput, PeriodCloseRequest,
    PeriodReopenRequest, PeriodsSetupRequest, PostingMapEntryInput, PostingMapUpdateRequest,
    StatementRequest, TrialBalanceRequest,
};
use sl_testkit::{TestApp, assert_integrity};

const RENT_CENTS: i64 = 2_500_000;

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn count(t: &TestApp, table: &str) -> i64 {
    t.sql(|c| c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)))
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

fn period_id_for(t: &TestApp, date: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= ?1 AND end_date >= ?1",
            params![date],
            |r| r.get(0),
        )
    })
}

fn counter_cash_id(t: &TestApp) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM cash_accounts WHERE name = 'Counter'",
            [],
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

fn post_journal(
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
            narration: "Test journal".into(),
            lines,
            reversal_date: None,
        },
    )
}

/// Owner with a 2026/27 fiscal year (April start) already set up.
fn setup() -> (TestApp, Ctx) {
    let t = TestApp::new();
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

fn create_bank(t: &TestApp, owner: &Ctx) -> sl_contract::dto::BankAccount {
    let _ = t;
    t.app
        .bank_accounts_create(
            owner,
            BankAccountCreateRequest {
                client_request_id: "bank-1".into(),
                name: "Commercial Bank – Main".into(),
                bank_id: Some(
                    t.sql(|c| c.query_row("SELECT MIN(id) FROM banks", [], |r| r.get(0))),
                ),
                branch: Some("Colombo".into()),
                account_no: "100-200-300".into(),
                next_cheque_no: Some(1001),
            },
        )
        .unwrap()
}

fn rent_cheque_voucher(
    t: &TestApp,
    owner: &Ctx,
    request_id: &str,
    bank_id: i64,
    date: &str,
) -> sl_app::AppResult<sl_contract::dto::GlVoucher> {
    t.app.gl_voucher_post(
        owner,
        GlVoucherPostRequest {
            client_request_id: request_id.into(),
            kind: "PAYMENT".into(),
            business_date: Some(date.into()),
            method: Some("CHEQUE".into()),
            cash_account_id: None,
            bank_account_id: Some(bank_id),
            to_cash_account_id: None,
            to_bank_account_id: None,
            payee: Some("Landlord".into()),
            narration: Some("December rent".into()),
            lines: vec![GlVoucherLineInput {
                account_id: account_id(t, "6100"),
                description: Some("Shop rent".into()),
                amount: RENT_CENTS,
            }],
            amount: None,
        },
    )
}

/// Journal entry lines as (account_id, debit, credit) for a voucher's entry.
fn voucher_entry_lines(t: &TestApp, voucher_id: i64) -> Vec<(i64, i64, i64)> {
    t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT jl.account_id, jl.debit, jl.credit FROM journal_lines jl
             WHERE jl.entry_id = (SELECT journal_entry_id FROM gl_vouchers WHERE id = ?1)
             ORDER BY jl.line_no",
        )?;
        let rows = stmt.query_map(params![voucher_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        rows.collect()
    })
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

// ---------------------------------------------------------------- chart of accounts

#[test]
fn f16_fr_001_account_code_must_be_four_to_six_digits() {
    let (t, owner) = setup();
    let req = |code: &str| GlAccountCreateRequest {
        client_request_id: format!("acc-{code}"),
        code: code.into(),
        name: "Test account".into(),
        account_type: "EXPENSE".into(),
        sub_type: "OPERATING_EXPENSE".into(),
        parent_id: None,
        allow_manual: Some(true),
    };
    assert_eq!(
        code_of(t.app.gl_accounts_create(&owner, req("12"))),
        ErrorCode::Validation
    );
    assert_eq!(
        code_of(t.app.gl_accounts_create(&owner, req("12A4"))),
        ErrorCode::Validation
    );
    assert!(t.app.gl_accounts_create(&owner, req("6150")).is_ok());
}

#[test]
fn f16_fr_004_account_with_postings_cannot_change_type_or_code() {
    let (t, owner) = setup();
    let rent = account_id(&t, "6100");
    post_journal(
        &t,
        &owner,
        "j-rent",
        "2026-12-10",
        vec![jl(rent, 1000, 0), jl(counter_cash_id_gl(&t), 0, 1000)],
    )
    .unwrap();
    let change_type = GlAccountUpdateRequest {
        id: rent,
        code: None,
        name: None,
        account_type: Some("ASSET".into()),
        sub_type: None,
        parent_id: None,
        clear_parent: None,
        allow_manual: None,
        is_active: None,
        row_version: None,
    };
    assert_eq!(
        code_of(t.app.gl_accounts_update(&owner, change_type)),
        ErrorCode::Validation
    );
}

fn counter_cash_id_gl(t: &TestApp) -> i64 {
    account_id(t, "1000")
}

// ---------------------------------------------------------------- posting rules

#[test]
fn f16_br_001_unbalanced_journal_is_refused_and_writes_nothing() {
    let (t, owner) = setup();
    let before = count(&t, "journal_entries");
    let res = post_journal(
        &t,
        &owner,
        "j-unbal",
        "2026-12-10",
        vec![
            jl(account_id(&t, "6100"), 1000, 0),
            jl(counter_cash_id_gl(&t), 0, 900),
        ],
    );
    assert_eq!(code_of(res), ErrorCode::Validation);
    assert_eq!(count(&t, "journal_entries"), before);
    assert_eq!(count(&t, "journal_lines"), 0);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_br_002_control_account_refused_on_manual_entries() {
    let (t, owner) = setup();
    let ar = account_id(&t, "1200");
    let res = post_journal(
        &t,
        &owner,
        "j-ar",
        "2026-12-10",
        vec![jl(ar, 500, 0), jl(account_id(&t, "4000"), 0, 500)],
    );
    assert_eq!(code_of(res), ErrorCode::Validation);
    assert_eq!(count(&t, "journal_entries"), 0);
}

#[test]
fn f16_br_003_posted_entry_is_immutable_and_reversal_is_a_new_entry() {
    let (t, owner) = setup();
    let cash = counter_cash_id_gl(&t);
    let rent = account_id(&t, "6100");
    let entry = post_journal(
        &t,
        &owner,
        "j-orig",
        "2026-12-10",
        vec![jl(rent, 1000, 0), jl(cash, 0, 1000)],
    )
    .unwrap();
    assert!(entry.number.starts_with("JV-"));

    // Direct SQL edits to posted history are refused by the database.
    assert!(db_refuses(
        &t,
        &format!(
            "UPDATE journal_lines SET debit = 999 WHERE entry_id = {}",
            entry.id
        )
    ));
    assert!(db_refuses(
        &t,
        &format!("DELETE FROM journal_entries WHERE id = {}", entry.id)
    ));

    let reversal = t
        .app
        .gl_journal_reverse(
            &owner,
            GlJournalReverseRequest {
                entry_id: entry.id,
                reason: "Wrong account".into(),
                business_date: Some("2026-12-11".into()),
            },
        )
        .unwrap();
    assert_eq!(reversal.reversal_of_id, Some(entry.id));
    assert_eq!(reversal.total, 1000);
    // Reversal swaps the sides.
    assert_eq!(reversal.lines[0].credit, 1000);
    assert_eq!(reversal.lines[0].account_id, rent);

    let status: String = t.sql(|c| {
        c.query_row(
            "SELECT status FROM journal_entries WHERE id = ?1",
            params![entry.id],
            |r| r.get(0),
        )
    });
    assert_eq!(status, "REVERSED");

    // A reversal cannot itself be reversed.
    assert_eq!(
        code_of(t.app.gl_journal_reverse(
            &owner,
            GlJournalReverseRequest {
                entry_id: reversal.id,
                reason: "Undo the undo".into(),
                business_date: None,
            },
        )),
        ErrorCode::Conflict
    );
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_br_005_business_date_selects_the_fiscal_period() {
    let (t, owner) = setup();
    let cash = counter_cash_id_gl(&t);
    let rent = account_id(&t, "6100");
    let entry = post_journal(
        &t,
        &owner,
        "j-dec",
        "2026-12-10",
        vec![jl(rent, 1000, 0), jl(cash, 0, 1000)],
    )
    .unwrap();
    assert_eq!(entry.period_id, period_id_for(&t, "2026-12-10"));
    assert_ne!(entry.period_id, period_id_for(&t, "2026-04-10"));
}

// ---------------------------------------------------------------- periods

#[test]
fn f16_ac_002_closed_period_refuses_posting_and_writes_nothing() {
    let (t, owner) = setup();
    let cash = counter_cash_id_gl(&t);
    let rent = account_id(&t, "6100");
    let period = period_id_for(&t, "2026-12-10");
    t.app
        .periods_close(
            &owner,
            PeriodCloseRequest {
                period_id: period,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();

    let before_entries = count(&t, "journal_entries");
    let before_lines = count(&t, "journal_lines");
    let res = post_journal(
        &t,
        &owner,
        "j-closed",
        "2026-12-10",
        vec![jl(rent, 1000, 0), jl(cash, 0, 1000)],
    );
    assert_eq!(code_of(res), ErrorCode::PeriodClosed);
    assert_eq!(count(&t, "journal_entries"), before_entries);
    assert_eq!(count(&t, "journal_lines"), before_lines);
}

#[test]
fn f16_fr_011_owner_reopens_closed_period_with_reason() {
    let (t, owner) = setup();
    let period = period_id_for(&t, "2026-12-10");
    t.app
        .periods_close(
            &owner,
            PeriodCloseRequest {
                period_id: period,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    assert_eq!(
        code_of(t.app.periods_reopen(
            &owner,
            PeriodReopenRequest {
                period_id: period,
                reason: "ab".into(),
            },
        )),
        ErrorCode::Validation
    );
    t.app
        .periods_reopen(
            &owner,
            PeriodReopenRequest {
                period_id: period,
                reason: "Late supplier bill".into(),
            },
        )
        .unwrap();
    assert!(
        post_journal(
            &t,
            &owner,
            "j-reopened",
            "2026-12-10",
            vec![
                jl(account_id(&t, "6100"), 1000, 0),
                jl(counter_cash_id_gl(&t), 0, 1000)
            ],
        )
        .is_ok()
    );
}

#[test]
fn f16_fr_012_accountant_cannot_reopen_a_period() {
    let (t, owner) = setup();
    t.create_user(&owner, "ACC1", "ACCOUNTANT", "1111");
    let accountant = t.login("ACC1", "1111").unwrap();
    let period = period_id_for(&t, "2026-12-10");
    t.app
        .periods_close(
            &owner,
            PeriodCloseRequest {
                period_id: period,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    assert_eq!(
        code_of(t.app.periods_reopen(
            &accountant,
            PeriodReopenRequest {
                period_id: period,
                reason: "Please reopen".into(),
            },
        )),
        ErrorCode::Forbidden
    );
    // Viewing the ledger is open to the accountant.
    assert!(
        t.app
            .trial_balance(
                &accountant,
                TrialBalanceRequest {
                    from_date: None,
                    to_date: "2026-12-31".into(),
                },
            )
            .is_ok()
    );
}

// ---------------------------------------------------------------- vouchers

#[test]
fn f16_ac_003_rent_paid_by_cheque_posts_dr_rent_cr_bank_with_uncleared_line() {
    let (t, owner) = setup();
    let bank = create_bank(&t, &owner);
    assert_eq!(bank.next_cheque_no, Some(1001));

    let voucher = rent_cheque_voucher(&t, &owner, "pv-rent-1", bank.id, "2026-12-10").unwrap();
    assert!(voucher.number.starts_with("PV-"));
    assert_eq!(voucher.cheque_no.as_deref(), Some("1001"));
    assert_eq!(voucher.total, RENT_CENTS);
    assert_eq!(voucher.status, "POSTED");

    // Dr Rent, Cr Bank (the bank's GL account).
    let rent = account_id(&t, "6100");
    let bank_gl = bank.gl_account_id;
    assert_eq!(
        voucher_entry_lines(&t, voucher.id),
        vec![(rent, RENT_CENTS, 0), (bank_gl, 0, RENT_CENTS)]
    );

    // The cheque is next in sequence and the bank line is not yet cleared.
    let next: Option<i64> = t.sql(|c| {
        c.query_row(
            "SELECT next_cheque_no FROM bank_accounts WHERE id = ?1",
            params![bank.id],
            |r| r.get(0),
        )
    });
    assert_eq!(next, Some(1002));
    let uncleared: i64 = t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM journal_lines
             WHERE account_id = ?1 AND credit = ?2
               AND bank_reconciliation_id IS NULL AND cleared_date IS NULL",
            params![bank_gl, RENT_CENTS],
            |r| r.get(0),
        )
    });
    assert_eq!(uncleared, 1);

    let tb = t
        .app
        .trial_balance(
            &owner,
            TrialBalanceRequest {
                from_date: None,
                to_date: "2026-12-31".into(),
            },
        )
        .unwrap();
    assert!(tb.balanced);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_020_voucher_reversal_marks_both_voucher_and_entry() {
    let (t, owner) = setup();
    let bank = create_bank(&t, &owner);
    let voucher = rent_cheque_voucher(&t, &owner, "pv-rent-2", bank.id, "2026-12-10").unwrap();
    let reversed = t
        .app
        .gl_voucher_reverse(
            &owner,
            GlVoucherReverseRequest {
                id: voucher.id,
                reason: "Cheque cancelled".into(),
                business_date: Some("2026-12-11".into()),
            },
        )
        .unwrap();
    assert_eq!(reversed.status, "REVERSED");
    // Reversing again is refused.
    assert!(
        t.app
            .gl_voucher_reverse(
                &owner,
                GlVoucherReverseRequest {
                    id: voucher.id,
                    reason: "Again".into(),
                    business_date: None,
                },
            )
            .is_err()
    );
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_003_client_request_id_replay_returns_the_same_entry() {
    let (t, owner) = setup();
    let bank = create_bank(&t, &owner);
    let first = rent_cheque_voucher(&t, &owner, "pv-replay", bank.id, "2026-12-10").unwrap();
    let again = rent_cheque_voucher(&t, &owner, "pv-replay", bank.id, "2026-12-10").unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(first.number, again.number);
    assert_eq!(count(&t, "gl_vouchers"), 1);
    assert_eq!(count(&t, "journal_entries"), 1);
}

#[test]
fn f16_fr_030_cash_receipt_posts_dr_cash_cr_income() {
    let (t, owner) = setup();
    let cash_account = counter_cash_id(&t);
    let voucher = t
        .app
        .gl_voucher_post(
            &owner,
            GlVoucherPostRequest {
                client_request_id: "rc-1".into(),
                kind: "RECEIPT".into(),
                business_date: Some("2026-12-10".into()),
                method: Some("CASH".into()),
                cash_account_id: Some(cash_account),
                bank_account_id: None,
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: None,
                narration: Some("Misc income".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: account_id(&t, "4000"),
                    description: None,
                    amount: 50_000,
                }],
                amount: None,
            },
        )
        .unwrap();
    assert!(voucher.number.starts_with("RV-"));
    // Line order is not part of the contract; compare as a set.
    let mut lines = voucher_entry_lines(&t, voucher.id);
    lines.sort();
    let mut expected = vec![
        (account_id(&t, "1000"), 50_000, 0),
        (account_id(&t, "4000"), 0, 50_000),
    ];
    expected.sort();
    assert_eq!(lines, expected);
}

// ---------------------------------------------------------------- posting map

#[test]
fn f16_fr_040_posting_map_validate_reports_unmapped_bank_keys() {
    let (t, owner) = setup();
    let res = t.app.posting_map_validate(&owner, Empty {}).unwrap();
    assert!(!res.valid);
    assert!(!res.errors.is_empty());
}

#[test]
fn f16_fr_041_posting_map_rejects_account_of_wrong_type() {
    let (t, owner) = setup();
    let res = t.app.posting_map_update(
        &owner,
        PostingMapUpdateRequest {
            entries: vec![PostingMapEntryInput {
                event_key: "SALE.REVENUE".into(),
                qualifier: None,
                // Cash is an asset; SALE.REVENUE must post to an income account.
                account_id: account_id(&t, "1000"),
            }],
        },
    );
    assert_eq!(code_of(res), ErrorCode::Validation);
}

#[test]
fn f16_fr_042_mapping_bank_keys_makes_posting_map_valid() {
    let (t, owner) = setup();
    let bank = create_bank(&t, &owner);
    t.app
        .posting_map_update(
            &owner,
            PostingMapUpdateRequest {
                entries: vec![
                    PostingMapEntryInput {
                        event_key: "SALE.TENDER.BANK".into(),
                        qualifier: None,
                        account_id: bank.gl_account_id,
                    },
                    PostingMapEntryInput {
                        event_key: "RECEIPT.BANK".into(),
                        qualifier: None,
                        account_id: bank.gl_account_id,
                    },
                ],
            },
        )
        .unwrap();
    let res = t.app.posting_map_validate(&owner, Empty {}).unwrap();
    assert!(res.valid, "errors: {:?}", res.errors);
}

#[test]
fn f16_fr_043_a_sub_ledger_key_needs_its_control_account() {
    let (t, owner) = setup();
    let map = |key: &str, account: i64| PostingMapUpdateRequest {
        entries: vec![PostingMapEntryInput {
            event_key: key.into(),
            qualifier: None,
            account_id: account,
        }],
    };
    // GRN.PAYABLE is a liability, but a plain one (2300) is not the AP control account.
    assert_eq!(
        code_of(
            t.app
                .posting_map_update(&owner, map("GRN.PAYABLE", account_id(&t, "2300")))
        ),
        ErrorCode::Validation
    );
    // SALE.INVENTORY is an asset, but not the inventory control account (1500 is a plain asset).
    assert_eq!(
        code_of(
            t.app
                .posting_map_update(&owner, map("SALE.INVENTORY", account_id(&t, "1500")))
        ),
        ErrorCode::Validation
    );
    // The control accounts themselves are accepted.
    t.app
        .posting_map_update(&owner, map("GRN.PAYABLE", account_id(&t, "2000")))
        .unwrap();
    t.app
        .posting_map_update(&owner, map("SALE.INVENTORY", account_id(&t, "1300")))
        .unwrap();
}

#[test]
fn f16_fr_043_validate_reports_a_sub_ledger_key_mapped_off_its_control_account() {
    let (t, owner) = setup();
    // The seeded mapping is right for this key (the bank keys are the only gap).
    let before = t.app.posting_map_validate(&owner, Empty {}).unwrap();
    assert!(!before.errors.iter().any(|e| e.field == "STOCK.INVENTORY"));
    // A mapping changed past the service: the go-live check still reports it.
    t.sql(|c| {
        c.execute(
            "UPDATE posting_map SET account_id = (SELECT id FROM gl_accounts WHERE code = '1500')
             WHERE event_key = 'STOCK.INVENTORY' AND qualifier IS NULL",
            [],
        )
        .map(|_| ())
    });
    let res = t.app.posting_map_validate(&owner, Empty {}).unwrap();
    assert!(!res.valid);
    assert!(
        res.errors
            .iter()
            .any(|e| e.field == "STOCK.INVENTORY" && e.code == "MAPPING_INVALID"),
        "{:?}",
        res.errors
    );
}

// ---------------------------------------------------------------- reports

#[test]
fn f16_rpt_001_profit_and_loss_and_balance_sheet_follow_the_postings() {
    let (t, owner) = setup();
    // Cash sale of 500.00 recorded as Dr Cash, Cr Sales.
    post_journal(
        &t,
        &owner,
        "j-sale",
        "2026-12-10",
        vec![
            jl(counter_cash_id_gl(&t), 50_000, 0),
            jl(account_id(&t, "4000"), 0, 50_000),
        ],
    )
    .unwrap();

    let pl = t
        .app
        .profit_and_loss(
            &owner,
            StatementRequest {
                from_date: "2026-04-01".into(),
                to_date: "2026-12-31".into(),
                compare_from_date: None,
                compare_to_date: None,
            },
        )
        .unwrap();
    assert_eq!(pl.revenue.total, 50_000);
    assert_eq!(pl.gross_profit, 50_000);

    let bs = t
        .app
        .balance_sheet(
            &owner,
            BalanceSheetRequest {
                as_of_date: "2026-12-31".into(),
            },
        )
        .unwrap();
    assert_eq!(bs.total_assets, 50_000);
    assert_eq!(bs.current_year_profit, 50_000);
}

#[test]
fn f16_rpt_002_trial_balance_is_balanced_after_mixed_postings() {
    let (t, owner) = setup();
    let bank = create_bank(&t, &owner);
    post_journal(
        &t,
        &owner,
        "j-mixed-1",
        "2026-12-01",
        vec![
            jl(counter_cash_id_gl(&t), 120_000, 0),
            jl(account_id(&t, "4000"), 0, 120_000),
        ],
    )
    .unwrap();
    rent_cheque_voucher(&t, &owner, "pv-mixed", bank.id, "2026-12-05").unwrap();
    let tb = t
        .app
        .trial_balance(
            &owner,
            TrialBalanceRequest {
                from_date: None,
                to_date: "2026-12-31".into(),
            },
        )
        .unwrap();
    assert!(tb.balanced);
    assert_eq!(tb.totals.closing_debit, tb.totals.closing_credit);
    assert!(
        t.app
            .day_book(
                &owner,
                DayBookRequest {
                    from_date: None,
                    to_date: None,
                    source_type: None,
                    limit: None,
                    offset: None,
                }
            )
            .is_ok()
    );
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_br_001_ic5_balanced_entries_pass_integrity_check() {
    let (t, owner) = setup();
    post_journal(
        &t,
        &owner,
        "j-ic5",
        "2026-12-10",
        vec![
            jl(account_id(&t, "6100"), 300, 0),
            jl(counter_cash_id_gl(&t), 0, 300),
        ],
    )
    .unwrap();
    assert_integrity(&t.db).unwrap();
}

// ── Regression tests for the slice 8–11 review (F16) ───────────────────────

/// A tiny deterministic generator (xorshift64*), so the generated set is the same on
/// every run and a failure can be reproduced.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[test]
fn f16_ac_001_generated_documents_keep_the_trial_balance_balanced() {
    // 1,000 generated journal documents of 2–3 lines over the year's open months, a
    // mix of cash receipts, cash payments and split sales. Every one balances by
    // construction; the trial balance and the integrity checks must hold after all.
    let (t, owner) = setup();
    let cash = counter_cash_id_gl(&t);
    let sales = account_id(&t, "4000");
    let expense = account_id(&t, "6100");
    let mut rng = Rng(0x05EE_DF16);
    for i in 0..1_000u32 {
        let month = 4 + rng.below(8); // April to November 2026: all before the test clock
        let day = 1 + rng.below(28);
        let date = format!("2026-{month:02}-{day:02}");
        let a = 100 + rng.below(500_000) as i64;
        let lines = match rng.below(3) {
            0 => vec![jl(cash, a, 0), jl(sales, 0, a)],
            1 => vec![jl(expense, a, 0), jl(cash, 0, a)],
            _ => {
                let b = 1 + rng.below(a as u64) as i64;
                vec![jl(cash, a - b, 0), jl(cash, b, 0), jl(sales, 0, a)]
            }
        };
        post_journal(&t, &owner, &format!("gen-{i}"), &date, lines)
            .unwrap_or_else(|e| panic!("document {i} on {date} refused: {e:?}"));
    }
    let tb = t
        .app
        .trial_balance(
            &owner,
            TrialBalanceRequest {
                from_date: None,
                to_date: "2026-12-31".into(),
            },
        )
        .unwrap();
    assert!(tb.balanced);
    assert_eq!(tb.totals.closing_debit, tb.totals.closing_credit);
    assert_eq!(count(&t, "journal_entries"), 1_000);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_ac_005_a_manual_journal_line_on_receivables_is_refused() {
    let (t, owner) = setup();
    let ar = account_id(&t, "1200");
    let res = post_journal(
        &t,
        &owner,
        "j-ar-ac5",
        "2026-12-10",
        vec![jl(ar, 500, 0), jl(account_id(&t, "4000"), 0, 500)],
    );
    assert_eq!(code_of(res), ErrorCode::Validation);
    assert_eq!(count(&t, "journal_entries"), 0, "nothing is written");
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_br_004_a_journal_party_must_exist() {
    let (t, owner) = setup();
    let cash = counter_cash_id_gl(&t);
    let sales = account_id(&t, "4000");
    let with_party = |party_id: i64| {
        let mut credit = jl(sales, 0, 700);
        credit.party_type = Some("CUSTOMER".into());
        credit.party_id = Some(party_id);
        post_journal(
            &t,
            &owner,
            &format!("party-{party_id}"),
            "2026-12-10",
            vec![jl(cash, 700, 0), credit],
        )
    };
    assert_eq!(code_of(with_party(999_999)), ErrorCode::Validation);
    assert_eq!(count(&t, "journal_entries"), 0);
}

#[test]
fn f16_rpt_003_balance_sheet_balances_across_two_fiscal_years() {
    // MAJOR 6: profit of the first fiscal year is not yet closed to equity and must
    // still appear on a balance sheet dated in the second year.
    // The test clock starts in December 2026; move it to July 2027 first so that
    // documents in both years are not future-dated.
    let t = TestApp::new();
    t.clock.advance_minutes(200 * 24 * 60);
    let (owner, _) = t.setup_owner();
    for (id, year) in [("fy-2026", 2026), ("fy-2027", 2027)] {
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
    post_journal(
        &t,
        &owner,
        "fy1-sale",
        "2026-12-10",
        vec![
            jl(counter_cash_id_gl(&t), 50_000, 0),
            jl(account_id(&t, "4000"), 0, 50_000),
        ],
    )
    .unwrap();
    post_journal(
        &t,
        &owner,
        "fy2-sale",
        "2027-06-10",
        vec![
            jl(counter_cash_id_gl(&t), 20_000, 0),
            jl(account_id(&t, "4000"), 0, 20_000),
        ],
    )
    .unwrap();
    let bs = t
        .app
        .balance_sheet(
            &owner,
            BalanceSheetRequest {
                as_of_date: "2027-06-30".into(),
            },
        )
        .unwrap();
    assert_eq!(bs.total_assets, 70_000);
    assert_eq!(
        bs.current_year_profit, 70_000,
        "both years' profit is unclosed"
    );
    assert!(bs.balanced, "assets equal liabilities, equity and profit");
    assert_eq!(bs.total_assets, bs.total_liabilities_and_equity);
}

// ---------------------------------------------------------------- dashboard (F16-FR-031)

#[test]
fn f16_fr_031_dashboard_tile_shows_cash_and_bank_with_the_uncleared_count() {
    let (t, owner) = setup();
    let bank = create_bank(&t, &owner);
    post_journal(
        &t,
        &owner,
        "tile-cash",
        "2026-12-01",
        vec![
            jl(counter_cash_id_gl(&t), 100_000, 0),
            jl(account_id(&t, "4000"), 0, 100_000),
        ],
    )
    .unwrap();
    post_journal(
        &t,
        &owner,
        "tile-bank",
        "2026-12-02",
        vec![
            jl(bank.gl_account_id, 50_000, 0),
            jl(account_id(&t, "4000"), 0, 50_000),
        ],
    )
    .unwrap();
    let dash = t
        .app
        .dashboard_get(&owner, sl_contract::common::Empty {})
        .unwrap();
    let tile = dash
        .tiles
        .iter()
        .find(|tile| tile.key == sl_contract::reports::DashboardTileKey::CashBank)
        .expect("the cash and bank tile");
    // Cash 1,000.00 and bank 500.00; only the bank line is not cleared yet.
    assert_eq!(tile.value, 150_000);
    assert_eq!(tile.secondary, Some(1));
}
