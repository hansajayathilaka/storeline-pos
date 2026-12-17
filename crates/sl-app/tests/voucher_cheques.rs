//! F16-FR-020 / F16-FR-023 backend gaps for the manual voucher screens: a payment voucher paid
//! by cheque writes an F11 issued cheque and reversing it cancels that cheque; the voucher list
//! and get commands; the day book's source filter (the journal register).
//!
//! Money is integer cents: LKR 25,000.00 is `2_500_000`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::params;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    BankAccount, BankAccountCreateRequest, DayBookRequest, GlJournalPostRequest, GlVoucher,
    GlVoucherGetRequest, GlVoucherLineInput, GlVoucherPostRequest, GlVoucherReverseRequest,
    GlVouchersListRequest, JournalLineInput, PeriodsSetupRequest,
};
use sl_testkit::{TestApp, assert_integrity};

const RENT: i64 = 2_500_000;

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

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

fn seeded_bank_id(t: &TestApp) -> i64 {
    t.sql(|c| c.query_row("SELECT MIN(id) FROM banks", [], |r| r.get(0)))
}

/// A bank account with a bank master, the given branch and a cheque sequence from 1001.
fn bank(t: &TestApp, owner: &Ctx, branch: Option<&str>) -> BankAccount {
    t.app
        .bank_accounts_create(
            owner,
            BankAccountCreateRequest {
                client_request_id: format!("bank-{}", branch.unwrap_or("none")),
                name: "Commercial Bank – Main".into(),
                bank_id: Some(seeded_bank_id(t)),
                branch: branch.map(str::to_string),
                account_no: "100-200-300".into(),
                next_cheque_no: Some(1001),
            },
        )
        .unwrap()
}

fn rent_by_cheque(
    t: &TestApp,
    owner: &Ctx,
    key: &str,
    bank_id: i64,
    date: &str,
) -> sl_app::AppResult<GlVoucher> {
    t.app.gl_voucher_post(
        owner,
        GlVoucherPostRequest {
            client_request_id: key.into(),
            kind: "PAYMENT".into(),
            business_date: Some(date.into()),
            method: Some("CHEQUE".into()),
            cash_account_id: None,
            bank_account_id: Some(bank_id),
            to_cash_account_id: None,
            to_bank_account_id: None,
            payee: Some("Landlord".into()),
            narration: None,
            lines: vec![GlVoucherLineInput {
                account_id: account_id(t, "6100"),
                description: Some("December rent".into()),
                amount: RENT,
            }],
            amount: None,
        },
    )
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

fn journal_line(account: i64, debit: i64, credit: i64) -> JournalLineInput {
    JournalLineInput {
        account_id: account,
        debit,
        credit,
        description: None,
        party_type: None,
        party_id: None,
    }
}

/// `(status, source_type, source_id, direction, cheque_no, amount)` of the cheques written for a voucher.
fn cheques_for(t: &TestApp, voucher_id: i64) -> Vec<(String, String, i64, String, String, i64)> {
    t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT status, source_type, source_id, direction, cheque_no, amount FROM cheques
             WHERE source_type = 'VOUCHER_PAYMENT' AND source_id = ?1 ORDER BY id",
        )?;
        stmt.query_map([voucher_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
    })
}

#[test]
fn f16_fr_020_cheque_payment_writes_an_issued_cheque_in_the_f11_register() {
    let (t, owner) = setup();
    let bank = bank(&t, &owner, Some("Colombo"));
    let voucher = rent_by_cheque(&t, &owner, "pv-cheque", bank.id, "2026-12-10").unwrap();

    let cheques = cheques_for(&t, voucher.id);
    assert_eq!(cheques.len(), 1, "one issued cheque per cheque voucher");
    let (status, source, source_id, direction, no, amount) = cheques[0].clone();
    assert_eq!(status, "ISSUED");
    assert_eq!(source, "VOUCHER_PAYMENT");
    assert_eq!(source_id, voucher.id);
    assert_eq!(direction, "OUT");
    assert_eq!(no, "1001");
    assert_eq!(amount, RENT);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_020_reversing_a_cheque_voucher_cancels_its_cheque() {
    let (t, owner) = setup();
    let bank = bank(&t, &owner, Some("Colombo"));
    let voucher = rent_by_cheque(&t, &owner, "pv-cancel", bank.id, "2026-12-10").unwrap();

    let reversed = t
        .app
        .gl_voucher_reverse(
            &owner,
            GlVoucherReverseRequest {
                id: voucher.id,
                reason: "Cheque written in error".into(),
                business_date: Some("2026-12-11".into()),
            },
        )
        .unwrap();
    assert_eq!(reversed.status, "REVERSED");
    let cheques = cheques_for(&t, voucher.id);
    assert_eq!(cheques[0].0, "CANCELLED");
    let cancel_events: i64 = t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM cheque_events e JOIN cheques c ON c.id = e.cheque_id
             WHERE c.source_id = ?1 AND e.event = 'CANCELLED' AND e.reason = 'Cheque written in error'",
            [voucher.id],
            |r| r.get(0),
        )
    });
    assert_eq!(cancel_events, 1);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_020_cheque_voucher_without_a_branch_is_refused_and_writes_nothing() {
    let (t, owner) = setup();
    let bank = bank(&t, &owner, None);
    let code = code_of(rent_by_cheque(
        &t,
        &owner,
        "pv-no-branch",
        bank.id,
        "2026-12-10",
    ));
    assert_eq!(code, ErrorCode::Validation);
    assert_eq!(cheques_for(&t, 0).len(), 0);
    let next: Option<i64> = t.sql(|c| {
        c.query_row(
            "SELECT next_cheque_no FROM bank_accounts WHERE id = ?1",
            params![bank.id],
            |r| r.get(0),
        )
    });
    assert_eq!(next, Some(1001), "the cheque number did not move");
    let vouchers: i64 =
        t.sql(|c| c.query_row("SELECT COUNT(*) FROM gl_vouchers", [], |r| r.get(0)));
    assert_eq!(vouchers, 0);
}

#[test]
fn f16_fr_020_a_cleared_cheque_cannot_be_reversed_from_the_voucher() {
    let (t, owner) = setup();
    let bank = bank(&t, &owner, Some("Colombo"));
    let voucher = rent_by_cheque(&t, &owner, "pv-cleared", bank.id, "2026-12-10").unwrap();
    // The cheque cleared at the bank: the register owns it now (F11 cheque_clear).
    t.sql(|c| {
        c.execute(
            "UPDATE cheques SET status = 'CLEARED', cleared_date = '2026-12-12' WHERE source_id = ?1",
            [voucher.id],
        )
    });
    let code = code_of(t.app.gl_voucher_reverse(
        &owner,
        GlVoucherReverseRequest {
            id: voucher.id,
            reason: "Too late".into(),
            business_date: Some("2026-12-13".into()),
        },
    ));
    assert_eq!(code, ErrorCode::Conflict);
    let status: String = t.sql(|c| {
        c.query_row(
            "SELECT status FROM gl_vouchers WHERE id = ?1",
            [voucher.id],
            |r| r.get(0),
        )
    });
    assert_eq!(status, "POSTED", "the voucher is untouched");
}

#[test]
fn f16_fr_020_vouchers_list_filters_by_kind_and_get_returns_the_lines() {
    let (t, owner) = setup();
    let bank = bank(&t, &owner, Some("Colombo"));
    let pv = rent_by_cheque(&t, &owner, "pv-list", bank.id, "2026-12-10").unwrap();
    let rv = t
        .app
        .gl_voucher_post(
            &owner,
            GlVoucherPostRequest {
                client_request_id: "rv-list".into(),
                kind: "RECEIPT".into(),
                business_date: Some("2026-12-11".into()),
                method: Some("CASH".into()),
                cash_account_id: Some(t.sql(|c| {
                    c.query_row(
                        "SELECT id FROM cash_accounts WHERE name = 'Counter'",
                        [],
                        |r| r.get(0),
                    )
                })),
                bank_account_id: None,
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: None,
                narration: Some("Owner capital".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: account_id(&t, "3000"),
                    description: None,
                    amount: 100_000,
                }],
                amount: None,
            },
        )
        .unwrap();

    let all = t
        .app
        .gl_vouchers_list(&owner, GlVouchersListRequest::default())
        .unwrap();
    assert_eq!(all.total_count, 2);
    assert_eq!(all.vouchers[0].id, rv.id, "newest first");

    let payments = t
        .app
        .gl_vouchers_list(
            &owner,
            GlVouchersListRequest {
                kind: Some("payment".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(payments.total_count, 1);
    assert_eq!(payments.vouchers[0].id, pv.id);

    let got = t
        .app
        .gl_voucher_get(&owner, GlVoucherGetRequest { voucher_id: pv.id })
        .unwrap();
    assert_eq!(got.lines.len(), 1);
    assert_eq!(got.lines[0].amount, RENT);
    assert!(got.journal_entry_number.is_some());

    let bad_kind = code_of(t.app.gl_vouchers_list(
        &owner,
        GlVouchersListRequest {
            kind: Some("JOURNAL".into()),
            ..Default::default()
        },
    ));
    assert_eq!(bad_kind, ErrorCode::Validation);
}

#[test]
fn f16_fr_023_day_book_filters_the_journal_register_by_source() {
    let (t, owner) = setup();
    let bank = bank(&t, &owner, Some("Colombo"));
    rent_by_cheque(&t, &owner, "pv-day", bank.id, "2026-12-10").unwrap();
    t.app
        .gl_journal_post(
            &owner,
            GlJournalPostRequest {
                client_request_id: "jv-day".into(),
                business_date: "2026-12-10".into(),
                narration: "Accrued electricity".into(),
                lines: vec![
                    journal_line(account_id(&t, "6200"), 40_000, 0),
                    journal_line(account_id(&t, "2400"), 0, 40_000),
                ],
                reversal_date: None,
            },
        )
        .unwrap();

    let all = t
        .app
        .day_book(
            &owner,
            DayBookRequest {
                from_date: None,
                to_date: None,
                source_type: None,
                limit: None,
                offset: None,
            },
        )
        .unwrap();
    assert_eq!(all.total_count, 2);

    let journals = t
        .app
        .day_book(
            &owner,
            DayBookRequest {
                from_date: None,
                to_date: None,
                source_type: Some("journal".into()),
                limit: None,
                offset: None,
            },
        )
        .unwrap();
    assert_eq!(journals.total_count, 1);
    assert_eq!(journals.entries[0].source_type, "JOURNAL");
    assert!(journals.entries[0].number.starts_with("JV-"));
}
