//! F16 cash and bank books and the bank reconciliation workflow (F16-FR-030, F16-FR-032) at
//! service level: opening and running balances, ticks, finish with a zero or documented
//! difference, charges and interest from the reconciliation, cheque clearing, cancel,
//! permissions, idempotency and the append-only guards.
//! Money is integer cents: LKR 1,000.00 is `100_000`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use rusqlite::params;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    AccountBookRequest, BankAccount, BankAccountCreateRequest, BankDepositCreateRequest,
    BankDepositPostRequest, BankRecAdjustmentRequest, BankRecFinishRequest, BankRecIdRequest,
    BankRecListRequest, BankRecStartRequest, BankRecToggleRequest, BankReconciliationDetail,
    ChequeIdRequest, GlVoucher, GlVoucherLineInput, GlVoucherPostRequest, PeriodCloseRequest,
    ReceiptRequest, ReceiptTenderInput, ReceiptTenderKind, SalesChequeInput,
};
use sl_testkit::{TestApp, assert_integrity};

const RENT: i64 = 250_000;
const CHEQUE_RENT: i64 = 300_000;
const CAPITAL: i64 = 1_000_000;

fn account_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_accounts WHERE code = ?1",
            params![code],
            |r| r.get(0),
        )
    })
}

fn gl_balance(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(l.debit), 0) - COALESCE(SUM(l.credit), 0)
             FROM journal_lines l JOIN gl_accounts a ON a.id = l.account_id
             WHERE a.code = ?1",
            params![code],
            |r| r.get(0),
        )
    })
}

fn counter_cash(t: &TestApp) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM cash_accounts WHERE name = 'Counter'",
            [],
            |r| r.get(0),
        )
    })
}

fn new_bank(f: &Fx, key: &str) -> BankAccount {
    f.t.app
        .bank_accounts_create(
            &f.owner,
            BankAccountCreateRequest {
                client_request_id: format!("bank-{key}"),
                name: format!("Bank {key}"),
                bank_id: Some(
                    f.t.sql(|c| c.query_row("SELECT MIN(id) FROM banks", [], |r| r.get(0))),
                ),
                branch: Some("Colombo".into()),
                account_no: format!("ACC-{key}"),
                next_cheque_no: Some(1001),
            },
        )
        .unwrap()
}

#[allow(clippy::too_many_arguments)]
fn voucher(
    f: &Fx,
    ctx: &sl_app::Ctx,
    key: &str,
    kind: &str,
    method: &str,
    bank: i64,
    date: &str,
    payee: Option<&str>,
    lines: &[(i64, i64)],
) -> sl_app::AppResult<GlVoucher> {
    f.t.app.gl_voucher_post(
        ctx,
        GlVoucherPostRequest {
            client_request_id: key.into(),
            kind: kind.into(),
            business_date: Some(date.into()),
            method: Some(method.into()),
            cash_account_id: None,
            bank_account_id: Some(bank),
            to_cash_account_id: None,
            to_bank_account_id: None,
            payee: payee.map(str::to_string),
            narration: Some(format!("{key} voucher")),
            lines: lines
                .iter()
                .map(|(account_id, amount)| GlVoucherLineInput {
                    account_id: *account_id,
                    description: None,
                    amount: *amount,
                })
                .collect(),
            amount: None,
        },
    )
}

/// A capital receipt into a bank account on `date` (opening money for the tests).
fn capital_into(f: &Fx, key: &str, bank: i64, date: &str, amount: i64) {
    let capital = account_id(&f.t, "3000");
    voucher(
        f,
        &f.owner,
        key,
        "RECEIPT",
        "BANK_TRANSFER",
        bank,
        date,
        None,
        &[(capital, amount)],
    )
    .unwrap();
}

fn start(
    f: &Fx,
    key: &str,
    bank: i64,
    date: &str,
    statement: i64,
) -> sl_app::AppResult<BankReconciliationDetail> {
    f.t.app.bank_rec_start(
        &f.owner,
        BankRecStartRequest {
            client_request_id: key.into(),
            bank_account_id: bank,
            statement_date: date.into(),
            statement_balance: statement,
        },
    )
}

fn toggle(f: &Fx, rec: i64, line: i64, cleared: bool) -> BankReconciliationDetail {
    f.t.app
        .bank_rec_toggle(
            &f.owner,
            BankRecToggleRequest {
                reconciliation_id: rec,
                journal_line_id: line,
                cleared,
            },
        )
        .unwrap()
}

fn finish(
    f: &Fx,
    key: &str,
    rec: i64,
    reason: Option<&str>,
) -> sl_app::AppResult<BankReconciliationDetail> {
    f.t.app.bank_rec_finish(
        &f.owner,
        BankRecFinishRequest {
            client_request_id: key.into(),
            reconciliation_id: rec,
            difference_reason: reason.map(str::to_string),
        },
    )
}

fn code_of<T: std::fmt::Debug>(r: sl_app::AppResult<T>) -> ErrorCode {
    r.expect_err("expected an error").code
}

/// The line ids of a detail, in the order the detail lists them.
fn line_ids(d: &BankReconciliationDetail) -> Vec<i64> {
    d.lines.iter().map(|l| l.line_id).collect()
}

// ---------------------------------------------------------------------------
// F16-FR-030: cash book and bank book
// ---------------------------------------------------------------------------

#[test]
fn f16_fr_030_bank_book_opening_running_and_totals_by_range() {
    let f = fx();
    let bank = new_bank(&f, "book");
    capital_into(&f, "cap", bank.id, "2026-12-01", CAPITAL);
    voucher(
        &f,
        &f.owner,
        "rent",
        "PAYMENT",
        "BANK_TRANSFER",
        bank.id,
        "2026-12-05",
        Some("Landlord"),
        &[(account_id(&f.t, "6100"), RENT)],
    )
    .unwrap();

    let all =
        f.t.app
            .bank_book(
                &f.owner,
                AccountBookRequest {
                    account_id: bank.id,
                    from_date: None,
                    to_date: None,
                },
            )
            .unwrap();
    assert_eq!(all.kind, "BANK");
    assert_eq!(all.gl_account_code, bank.gl_account_code);
    assert_eq!(all.opening_balance, 0);
    assert_eq!(all.receipts, CAPITAL);
    assert_eq!(all.payments, RENT);
    assert_eq!(all.closing_balance, CAPITAL - RENT);
    assert_eq!(
        all.lines
            .iter()
            .map(|l| l.running_balance)
            .collect::<Vec<_>>(),
        vec![CAPITAL, CAPITAL - RENT]
    );
    assert_eq!(all.lines[1].source_type, "VOUCHER");
    assert!(all.lines[1].entry_number.starts_with("JE-"));

    // From 3 December: the first receipt is the opening balance; only the rent is a line.
    let range =
        f.t.app
            .bank_book(
                &f.owner,
                AccountBookRequest {
                    account_id: bank.id,
                    from_date: Some("2026-12-03".into()),
                    to_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    assert_eq!(range.opening_balance, CAPITAL);
    assert_eq!(range.receipts, 0);
    assert_eq!(range.payments, RENT);
    assert_eq!(range.closing_balance, CAPITAL - RENT);
    assert_eq!(range.lines.len(), 1);
    assert_eq!(range.from_date.as_deref(), Some("2026-12-03"));

    // An inverted range is refused.
    assert_eq!(
        code_of(f.t.app.bank_book(
            &f.owner,
            AccountBookRequest {
                account_id: bank.id,
                from_date: Some("2026-12-10".into()),
                to_date: Some("2026-12-01".into()),
            },
        )),
        ErrorCode::Validation
    );
}

#[test]
fn f16_fr_030_cash_book_totals_and_running_balance() {
    let f = fx();
    let counter = counter_cash(&f.t);
    let capital = account_id(&f.t, "3000");
    f.t.app
        .gl_voucher_post(
            &f.owner,
            GlVoucherPostRequest {
                client_request_id: "cash-in".into(),
                kind: "RECEIPT".into(),
                business_date: Some("2026-12-02".into()),
                method: Some("CASH".into()),
                cash_account_id: Some(counter),
                bank_account_id: None,
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: None,
                narration: Some("Float".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: capital,
                    description: None,
                    amount: 200_000,
                }],
                amount: None,
            },
        )
        .unwrap();
    f.t.app
        .gl_voucher_post(
            &f.owner,
            GlVoucherPostRequest {
                client_request_id: "cash-out".into(),
                kind: "PAYMENT".into(),
                business_date: Some("2026-12-03".into()),
                method: Some("CASH".into()),
                cash_account_id: Some(counter),
                bank_account_id: None,
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: Some("Tea boy".into()),
                narration: Some("Petty".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: account_id(&f.t, "6990"),
                    description: None,
                    amount: 50_000,
                }],
                amount: None,
            },
        )
        .unwrap();

    let book =
        f.t.app
            .cash_book(
                &f.owner,
                AccountBookRequest {
                    account_id: counter,
                    from_date: None,
                    to_date: None,
                },
            )
            .unwrap();
    assert_eq!(book.kind, "CASH");
    assert_eq!(book.receipts, 200_000);
    assert_eq!(book.payments, 50_000);
    assert_eq!(book.closing_balance, 150_000);
    assert_eq!(
        book.lines
            .iter()
            .map(|l| l.running_balance)
            .collect::<Vec<_>>(),
        vec![200_000, 150_000]
    );
    assert!(book.lines.iter().all(|l| l.cleared_date.is_none()));
    assert_eq!(gl_balance(&f.t, "1000"), 150_000, "the book ties to the GL");

    // An id that is not a cash account (or bank account) is not found.
    let bank = new_bank(&f, "cash-check");
    let missing = 9_999;
    assert_eq!(
        code_of(f.t.app.cash_book(
            &f.owner,
            AccountBookRequest {
                account_id: missing,
                from_date: None,
                to_date: None,
            },
        )),
        ErrorCode::NotFound
    );
    assert_eq!(
        code_of(f.t.app.bank_book(
            &f.owner,
            AccountBookRequest {
                account_id: missing,
                from_date: None,
                to_date: None,
            },
        )),
        ErrorCode::NotFound
    );
    assert!(bank.id > 0);
    assert_integrity(&f.t.db).unwrap();
}

// ---------------------------------------------------------------------------
// F16-FR-032: the reconciliation lifecycle
// ---------------------------------------------------------------------------

#[test]
fn f16_fr_032_reconciliation_lifecycle_clears_lines_and_saves_report() {
    let f = fx();
    let bank = new_bank(&f, "rec");
    capital_into(&f, "cap", bank.id, "2026-12-01", CAPITAL);
    voucher(
        &f,
        &f.owner,
        "rent",
        "PAYMENT",
        "BANK_TRANSFER",
        bank.id,
        "2026-12-05",
        Some("Landlord"),
        &[(account_id(&f.t, "6100"), RENT)],
    )
    .unwrap();
    // Rent by cheque: the cheque has not reached the bank yet.
    voucher(
        &f,
        &f.owner,
        "rent-cheque",
        "PAYMENT",
        "CHEQUE",
        bank.id,
        "2026-12-10",
        Some("Landlord"),
        &[(account_id(&f.t, "6100"), CHEQUE_RENT)],
    )
    .unwrap();

    // The book at 12 December is 1,000.00 − 250.00 − 3,000.00 = 4,500.00 and the statement
    // shows 7,500.00: the cheque is outstanding, so the expected balance is 7,500.00.
    let started = start(&f, "start-rec", bank.id, "2026-12-12", 750_000).unwrap();
    let r = &started.reconciliation;
    assert_eq!(r.status, "DRAFT");
    assert_eq!(r.book_balance, 450_000);
    // Nothing ticked yet: the receipt and the rent are outstanding as well.
    assert_eq!(started.outstanding_payments, RENT + CHEQUE_RENT);
    assert_eq!(started.outstanding_deposits, CAPITAL);
    assert_eq!(r.expected_balance, 450_000 - CAPITAL + RENT + CHEQUE_RENT);
    assert_eq!(r.difference, 750_000 - r.expected_balance);
    assert_eq!(
        started.lines.len(),
        3,
        "receipt, rent and cheque are listed"
    );
    assert!(started.lines.iter().all(|l| !l.cleared));

    let ids = line_ids(&started);
    toggle(&f, r.id, ids[0], true);
    let after = toggle(&f, r.id, ids[1], true);
    assert_eq!(after.reconciliation.cleared_count, 2);
    assert_eq!(after.outstanding_payments, CHEQUE_RENT);
    assert_eq!(after.reconciliation.difference, 0);

    let done = finish(&f, "finish-rec", r.id, None).unwrap();
    assert_eq!(done.reconciliation.status, "FINISHED");
    assert_eq!(done.reconciliation.difference, 0);
    assert_eq!(done.reconciliation.cleared_count, 2);
    assert!(done.reconciliation.finished_at.is_some());
    assert_eq!(done.reconciliation.expected_balance, 750_000);

    // Ticked lines carry the statement date; the cheque stays uncleared.
    let flags: Vec<(bool, Option<String>)> = done
        .lines
        .iter()
        .map(|l| (l.cleared, l.cleared_date.clone()))
        .collect();
    assert_eq!(
        flags,
        vec![
            (true, Some("2026-12-12".to_string())),
            (true, Some("2026-12-12".to_string())),
            (false, None),
        ]
    );
    let stored: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM journal_lines WHERE bank_reconciliation_id = ?1
               AND cleared_date = '2026-12-12'",
            params![r.id],
            |row| row.get(0),
        )
    });
    assert_eq!(stored, 2);

    // The saved report is the finished state; a draft has none.
    let report =
        f.t.app
            .bank_rec_report(
                &f.owner,
                BankRecIdRequest {
                    reconciliation_id: r.id,
                },
            )
            .unwrap();
    assert_eq!(report, done);
    let list =
        f.t.app
            .bank_rec_list(
                &f.owner,
                BankRecListRequest {
                    bank_account_id: Some(bank.id),
                    status: Some("FINISHED".into()),
                },
            )
            .unwrap();
    assert_eq!(list.reconciliations.len(), 1);
    assert_eq!(list.reconciliations[0].id, r.id);

    // The bank book shows the cleared date on the lines it cleared.
    let book =
        f.t.app
            .bank_book(
                &f.owner,
                AccountBookRequest {
                    account_id: bank.id,
                    from_date: None,
                    to_date: None,
                },
            )
            .unwrap();
    let cleared: Vec<Option<String>> = book.lines.iter().map(|l| l.cleared_date.clone()).collect();
    assert_eq!(
        cleared,
        vec![
            Some("2026-12-12".to_string()),
            Some("2026-12-12".to_string()),
            None
        ]
    );

    // The audit trail names the finish.
    let audited: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'bank_reconciliation.finished'",
            [],
            |row| row.get(0),
        )
    });
    assert_eq!(audited, 1);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_br_007_finish_needs_a_documented_reason_when_the_difference_is_not_zero() {
    let f = fx();
    let bank = new_bank(&f, "diff");
    capital_into(&f, "cap", bank.id, "2026-12-01", CAPITAL);
    let started = start(&f, "start-diff", bank.id, "2026-12-12", 950_000).unwrap();
    let rec = started.reconciliation.id;
    toggle(&f, rec, line_ids(&started)[0], true);

    // The statement is 500.00 short of the book (1,000.00 with the receipt ticked).
    let refused = finish(&f, "finish-no-reason", rec, None).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Validation);
    assert!(
        refused
            .details
            .as_ref()
            .unwrap()
            .to_string()
            .contains("DIFFERENCE_NOT_ZERO"),
        "{refused:?}"
    );
    // Still a draft after the refusal: nothing was written.
    let still =
        f.t.app
            .bank_rec_get(
                &f.owner,
                BankRecIdRequest {
                    reconciliation_id: rec,
                },
            )
            .unwrap();
    assert_eq!(still.reconciliation.status, "DRAFT");
    let cleared_lines: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM journal_lines WHERE bank_reconciliation_id IS NOT NULL",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(cleared_lines, 0);

    // A short reason finishes nothing; a reason of three or more characters saves the report.
    assert_eq!(
        code_of(finish(&f, "finish-short", rec, Some("ab"))),
        ErrorCode::Validation
    );
    let done = finish(&f, "finish-reason", rec, Some("Bank error on the slip")).unwrap();
    assert_eq!(done.reconciliation.status, "FINISHED");
    assert_eq!(done.reconciliation.difference, -50_000);
    assert_eq!(
        done.reconciliation.difference_reason.as_deref(),
        Some("Bank error on the slip")
    );
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_bank_charge_from_the_reconciliation_is_posted_and_ticked() {
    let f = fx();
    let bank = new_bank(&f, "charge");
    capital_into(&f, "cap", bank.id, "2026-12-01", CAPITAL);
    let started = start(&f, "start-charge", bank.id, "2026-12-12", 950_000).unwrap();
    let rec = started.reconciliation.id;
    toggle(&f, rec, line_ids(&started)[0], true);

    // The bank debited a 500.00 fee that the book does not have yet.
    let with_charge =
        f.t.app
            .bank_rec_add_adjustment(
                &f.owner,
                BankRecAdjustmentRequest {
                    client_request_id: "charge-1".into(),
                    reconciliation_id: rec,
                    kind: "CHARGE".into(),
                    amount: 50_000,
                    business_date: Some("2026-12-12".into()),
                    description: Some("Monthly bank fee".into()),
                },
            )
            .unwrap();
    assert_eq!(with_charge.reconciliation.book_balance, 950_000);
    assert_eq!(with_charge.reconciliation.difference, 0);
    assert_eq!(with_charge.lines.len(), 2);
    let charge_line = with_charge
        .lines
        .iter()
        .find(|l| l.source_type == "VOUCHER" && l.credit > 0)
        .unwrap();
    assert!(charge_line.cleared, "the charge is on the statement");
    assert_eq!(charge_line.credit, 50_000);

    // The charge is posted to Bank charges (6500) against the bank.
    assert_eq!(gl_balance(&f.t, "6500"), 50_000);
    assert_eq!(gl_balance(&f.t, &bank.gl_account_code), 950_000);

    // Same request id: the stored response, no second voucher.
    let again =
        f.t.app
            .bank_rec_add_adjustment(
                &f.owner,
                BankRecAdjustmentRequest {
                    client_request_id: "charge-1".into(),
                    reconciliation_id: rec,
                    kind: "CHARGE".into(),
                    amount: 50_000,
                    business_date: Some("2026-12-12".into()),
                    description: Some("Monthly bank fee".into()),
                },
            )
            .unwrap();
    assert_eq!(again, with_charge);
    assert_eq!(gl_balance(&f.t, "6500"), 50_000);

    let done = finish(&f, "finish-charge", rec, None).unwrap();
    assert_eq!(done.reconciliation.difference, 0);
    assert_eq!(done.reconciliation.cleared_count, 2);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_interest_from_the_reconciliation_is_income_and_refused_after_the_statement() {
    let f = fx();
    let bank = new_bank(&f, "interest");
    capital_into(&f, "cap", bank.id, "2026-12-01", 500_000);
    let started = start(&f, "start-int", bank.id, "2026-12-12", 520_000).unwrap();
    let rec = started.reconciliation.id;
    toggle(&f, rec, line_ids(&started)[0], true);

    // Interest dated after the statement date is refused, and nothing is written.
    let late =
        f.t.app
            .bank_rec_add_adjustment(
                &f.owner,
                BankRecAdjustmentRequest {
                    client_request_id: "int-late".into(),
                    reconciliation_id: rec,
                    kind: "INTEREST".into(),
                    amount: 20_000,
                    business_date: Some("2026-12-14".into()),
                    description: None,
                },
            )
            .unwrap_err();
    assert_eq!(late.code, ErrorCode::Validation);
    assert_eq!(gl_balance(&f.t, "4900"), 0);

    let with_int =
        f.t.app
            .bank_rec_add_adjustment(
                &f.owner,
                BankRecAdjustmentRequest {
                    client_request_id: "int-ok".into(),
                    reconciliation_id: rec,
                    kind: "INTEREST".into(),
                    amount: 20_000,
                    business_date: Some("2026-12-12".into()),
                    description: None,
                },
            )
            .unwrap();
    assert_eq!(with_int.reconciliation.difference, 0);
    assert_eq!(gl_balance(&f.t, "4900"), -20_000, "income is a credit");
    assert_eq!(gl_balance(&f.t, &bank.gl_account_code), 520_000);

    // A zero or negative amount is refused.
    assert_eq!(
        code_of(f.t.app.bank_rec_add_adjustment(
            &f.owner,
            BankRecAdjustmentRequest {
                client_request_id: "int-zero".into(),
                reconciliation_id: rec,
                kind: "INTEREST".into(),
                amount: 0,
                business_date: None,
                description: None,
            },
        )),
        ErrorCode::Validation
    );
    finish(&f, "finish-int", rec, None).unwrap();
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_cancel_discards_the_draft_and_its_lines_are_listed_again() {
    let f = fx();
    let bank = new_bank(&f, "cancel");
    capital_into(&f, "cap", bank.id, "2026-12-01", CAPITAL);
    let first = start(&f, "start-a", bank.id, "2026-12-12", CAPITAL).unwrap();
    let rec = first.reconciliation.id;
    toggle(&f, rec, line_ids(&first)[0], true);

    let cancelled =
        f.t.app
            .bank_rec_cancel(
                &f.owner,
                BankRecIdRequest {
                    reconciliation_id: rec,
                },
            )
            .unwrap();
    assert_eq!(cancelled.reconciliation.status, "CANCELLED");
    assert!(cancelled.reconciliation.cancelled_at.is_some());
    let cleared: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM journal_lines WHERE cleared_date IS NOT NULL",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(cleared, 0, "a cancelled draft clears nothing");

    // A cancelled draft cannot be ticked or finished.
    assert_eq!(
        code_of(f.t.app.bank_rec_toggle(
            &f.owner,
            BankRecToggleRequest {
                reconciliation_id: rec,
                journal_line_id: line_ids(&first)[0],
                cleared: false,
            },
        )),
        ErrorCode::Conflict
    );
    assert_eq!(
        code_of(finish(&f, "fin-cancelled", rec, None)),
        ErrorCode::Conflict
    );

    // A new draft lists the receipt again and the account can be started.
    let second = start(&f, "start-b", bank.id, "2026-12-12", CAPITAL).unwrap();
    assert_eq!(second.lines.len(), 1);
    assert!(!second.lines[0].cleared);
    assert_ne!(second.reconciliation.id, rec);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_br_008_one_draft_per_account_and_statements_move_forward() {
    let f = fx();
    let bank = new_bank(&f, "order");
    capital_into(&f, "cap", bank.id, "2026-12-01", 100_000);

    let draft = start(&f, "order-a", bank.id, "2026-12-05", 100_000).unwrap();
    let conflict = start(&f, "order-b", bank.id, "2026-12-06", 100_000).unwrap_err();
    assert_eq!(conflict.code, ErrorCode::Conflict);
    assert!(
        conflict
            .details
            .as_ref()
            .unwrap()
            .to_string()
            .contains("RECONCILIATION_IN_PROGRESS"),
        "{conflict:?}"
    );
    f.t.app
        .bank_rec_cancel(
            &f.owner,
            BankRecIdRequest {
                reconciliation_id: draft.reconciliation.id,
            },
        )
        .unwrap();

    // Finish a statement at 10 December, then the next one must be later.
    let d = start(&f, "order-c", bank.id, "2026-12-10", 100_000).unwrap();
    toggle(&f, d.reconciliation.id, line_ids(&d)[0], true);
    finish(&f, "order-fin", d.reconciliation.id, None).unwrap();
    let same = start(&f, "order-d", bank.id, "2026-12-10", 100_000).unwrap_err();
    assert_eq!(same.code, ErrorCode::Validation);
    assert!(
        same.details
            .as_ref()
            .unwrap()
            .to_string()
            .contains("STATEMENT_ORDER"),
        "{same:?}"
    );
    let future = start(&f, "order-e", bank.id, "2026-12-20", 100_000).unwrap_err();
    assert_eq!(future.code, ErrorCode::Validation);
    start(&f, "order-f", bank.id, "2026-12-11", 100_000).unwrap();
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_tick_refuses_another_account_a_cleared_line_and_a_line_after_the_statement() {
    let f = fx();
    let bank = new_bank(&f, "tick-a");
    let other = new_bank(&f, "tick-b");
    capital_into(&f, "cap-a", bank.id, "2026-12-01", 100_000);
    capital_into(&f, "cap-b", other.id, "2026-12-01", 100_000);
    capital_into(&f, "late-a", bank.id, "2026-12-14", 25_000);
    let started = start(&f, "tick-start", bank.id, "2026-12-12", 100_000).unwrap();
    let rec = started.reconciliation.id;
    assert_eq!(started.lines.len(), 1, "the 14 December line is not listed");

    let other_line: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT l.id FROM journal_lines l JOIN gl_accounts a ON a.id = l.account_id
             WHERE a.id = ?1 AND l.debit > 0",
            params![other.gl_account_id],
            |r| r.get(0),
        )
    });
    assert_eq!(
        code_of(f.t.app.bank_rec_toggle(
            &f.owner,
            BankRecToggleRequest {
                reconciliation_id: rec,
                journal_line_id: other_line,
                cleared: true,
            },
        )),
        ErrorCode::Validation
    );
    let late_line: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT l.id FROM journal_lines l JOIN journal_entries e ON e.id = l.entry_id
             WHERE e.business_date = '2026-12-14' AND l.account_id = ?1 AND l.debit > 0",
            params![bank.gl_account_id],
            |r| r.get(0),
        )
    });
    assert_eq!(
        code_of(f.t.app.bank_rec_toggle(
            &f.owner,
            BankRecToggleRequest {
                reconciliation_id: rec,
                journal_line_id: late_line,
                cleared: true,
            },
        )),
        ErrorCode::Validation
    );

    // A cleared line cannot be listed or ticked by a later draft.
    toggle(&f, rec, line_ids(&started)[0], true);
    finish(&f, "tick-fin", rec, None).unwrap();
    let next = start(&f, "tick-next", bank.id, "2026-12-13", 100_000).unwrap();
    assert!(
        next.lines
            .iter()
            .all(|l| l.line_id != line_ids(&started)[0]),
        "a cleared line is not listed again"
    );
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_a_cleared_cheque_deposit_is_cleared_on_finish() {
    let f = fx();
    let (_, cheque, bank_id) = received_cheque(&f, "dep");
    let deposit =
        f.t.app
            .bank_deposit_create(
                &f.owner,
                BankDepositCreateRequest {
                    client_request_id: "dep-rec-dep".into(),
                    bank_account_id: bank_id,
                    business_date: None,
                    cheque_ids: vec![cheque],
                    cash_total: 0,
                    cash_account_id: None,
                    notes: None,
                },
            )
            .unwrap();
    f.t.app
        .bank_deposit_post(
            &f.owner,
            BankDepositPostRequest {
                deposit_id: deposit.deposit.id,
                approval_token: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    assert_eq!(status(&f, cheque), "DEPOSITED");

    // The deposit is dated today (15 December); the statement is that day and shows it.
    let started = start(&f, "dep-rec", bank_id, "2026-12-15", 500_000).unwrap();
    assert_eq!(
        started.reconciliation.difference, 500_000,
        "not yet on the statement"
    );
    let deposit_line = started
        .lines
        .iter()
        .find(|l| l.source_type == "BANK_DEPOSIT")
        .unwrap();
    toggle(&f, started.reconciliation.id, deposit_line.line_id, true);
    let done = finish(&f, "dep-fin", started.reconciliation.id, None).unwrap();
    assert_eq!(done.reconciliation.difference, 0);

    assert_eq!(status(&f, cheque), "CLEARED");
    let cleared: (Option<String>, Option<i64>) = f.t.sql(|c| {
        c.query_row(
            "SELECT cleared_date, bank_reconciliation_id FROM cheques WHERE id = ?1",
            params![cheque],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(
        cleared,
        (
            Some("2026-12-15".to_string()),
            Some(started.reconciliation.id)
        )
    );
    let events: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM cheque_events WHERE cheque_id = ?1 AND event = 'CLEARED'",
            params![cheque],
            |r| r.get(0),
        )
    });
    assert_eq!(events, 1);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_permissions_cashier_refused_accountant_and_manager_allowed() {
    let f = fx();
    let bank = new_bank(&f, "perm");
    capital_into(&f, "cap", bank.id, "2026-12-01", 100_000);
    f.t.create_user(&f.owner, "ACC9", "ACCOUNTANT", "9999");
    f.t.create_user(&f.owner, "MGR9", "MANAGER", "8888");
    let accountant = f.t.login("ACC9", "acc9-pass").unwrap();
    let manager = f.t.login("MGR9", "mgr9-pass").unwrap();

    // A cashier holds no GL permission: no start, no list, no book.
    assert_eq!(
        code_of(f.t.app.bank_rec_start(
            &f.cashier,
            BankRecStartRequest {
                client_request_id: "cashier-start".into(),
                bank_account_id: bank.id,
                statement_date: "2026-12-12".into(),
                statement_balance: 100_000,
            },
        )),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(
            f.t.app
                .bank_rec_list(&f.cashier, BankRecListRequest::default())
        ),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(f.t.app.bank_book(
            &f.cashier,
            AccountBookRequest {
                account_id: bank.id,
                from_date: None,
                to_date: None,
            },
        )),
        ErrorCode::Forbidden
    );

    // The accountant and the manager reconcile.
    let started =
        f.t.app
            .bank_rec_start(
                &accountant,
                BankRecStartRequest {
                    client_request_id: "acc-start".into(),
                    bank_account_id: bank.id,
                    statement_date: "2026-12-12".into(),
                    statement_balance: 100_000,
                },
            )
            .unwrap();
    toggle_as(
        &f,
        &manager,
        started.reconciliation.id,
        line_ids(&started)[0],
    );
    let done =
        f.t.app
            .bank_rec_finish(
                &manager,
                BankRecFinishRequest {
                    client_request_id: "mgr-finish".into(),
                    reconciliation_id: started.reconciliation.id,
                    difference_reason: None,
                },
            )
            .unwrap();
    assert_eq!(done.reconciliation.status, "FINISHED");

    // Only the owner sets up a bank account (gl.accounts.manage) and the accountant cannot.
    assert_eq!(
        code_of(f.t.app.bank_accounts_create(
            &accountant,
            BankAccountCreateRequest {
                client_request_id: "acc-bank".into(),
                name: "Not allowed".into(),
                bank_id: None,
                branch: None,
                account_no: "NOPE".into(),
                next_cheque_no: None,
            },
        )),
        ErrorCode::Forbidden
    );
    assert_integrity(&f.t.db).unwrap();
}

fn toggle_as(f: &Fx, ctx: &sl_app::Ctx, rec: i64, line: i64) {
    f.t.app
        .bank_rec_toggle(
            ctx,
            BankRecToggleRequest {
                reconciliation_id: rec,
                journal_line_id: line,
                cleared: true,
            },
        )
        .unwrap();
}

#[test]
fn f16_fr_032_reconciliation_writes_are_idempotent_per_request_id() {
    let f = fx();
    let bank = new_bank(&f, "idem");
    capital_into(&f, "cap", bank.id, "2026-12-01", 100_000);
    let request = BankRecStartRequest {
        client_request_id: "idem-start".into(),
        bank_account_id: bank.id,
        statement_date: "2026-12-12".into(),
        statement_balance: 100_000,
    };
    let first = f.t.app.bank_rec_start(&f.owner, request.clone()).unwrap();
    let retry = f.t.app.bank_rec_start(&f.owner, request).unwrap();
    assert_eq!(first, retry, "a retry returns the stored draft");
    let drafts: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM bank_reconciliations WHERE status = 'DRAFT'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(drafts, 1);

    // The same key used for another command is refused.
    assert_eq!(
        code_of(finish(&f, "idem-start", first.reconciliation.id, None)),
        ErrorCode::Conflict
    );

    toggle(&f, first.reconciliation.id, line_ids(&first)[0], true);
    let done = finish(&f, "idem-finish", first.reconciliation.id, None).unwrap();
    let finish_retry = finish(&f, "idem-finish", first.reconciliation.id, None).unwrap();
    assert_eq!(done, finish_retry);
    // A new finish with another key on a finished draft is refused, nothing changes.
    assert_eq!(
        code_of(finish(&f, "idem-finish-2", first.reconciliation.id, None)),
        ErrorCode::Conflict
    );
    let audited: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'bank_reconciliation.finished'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(audited, 1, "the retry writes no second audit row");
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_finished_reconciliations_and_cleared_lines_are_append_only() {
    let f = fx();
    let bank = new_bank(&f, "append");
    capital_into(&f, "cap", bank.id, "2026-12-01", 100_000);
    let started = start(&f, "append-start", bank.id, "2026-12-12", 100_000).unwrap();
    toggle(&f, started.reconciliation.id, line_ids(&started)[0], true);
    finish(&f, "append-fin", started.reconciliation.id, None).unwrap();

    // Every direct change is refused by the database.
    let refused = |sql: &str| -> bool { f.t.sql(|c| Ok(c.execute(sql, []).is_err())) };
    assert!(refused(
        "UPDATE journal_lines SET cleared_date = NULL, bank_reconciliation_id = NULL
         WHERE bank_reconciliation_id IS NOT NULL"
    ));
    assert!(refused("DELETE FROM bank_reconciliations"));
    assert!(refused(
        "UPDATE bank_reconciliations SET status = 'DRAFT' WHERE status = 'FINISHED'"
    ));
    assert!(refused(
        "UPDATE bank_reconciliations SET statement_balance = 1 WHERE status = 'FINISHED'"
    ));
    assert!(refused(
        "INSERT INTO bank_reconciliation_items (reconciliation_id, journal_line_id, cleared)
         SELECT 1, id, 1 FROM journal_lines LIMIT 1"
    ));
    assert!(
        refused("UPDATE bank_reconciliations SET finished_at = NULL WHERE status = 'FINISHED'"),
        "a finished reconciliation keeps its finish fields"
    );
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_032_a_period_closed_before_the_statement_refuses_a_charge() {
    let f = fx();
    let bank = new_bank(&f, "closed");
    capital_into(&f, "cap", bank.id, "2026-12-01", 100_000);
    let started = start(&f, "closed-start", bank.id, "2026-12-12", 100_000).unwrap();
    let rec = started.reconciliation.id;
    let december: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= '2026-12-01' AND end_date >= '2026-12-01'",
            [],
            |r| r.get(0),
        )
    });
    // Closing December needs the bank acknowledgement (a warning, not a block).
    let closed = f.t.app.periods_close(
        &f.owner,
        PeriodCloseRequest {
            period_id: december,
            acknowledged_warnings: vec![format!("BANK_NOT_RECONCILED:{}", bank.gl_account_code)],
        },
    );
    assert!(closed.is_ok(), "{closed:?}");

    let entries_before: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0)));
    // Dated in the closed period: refused before anything is written.
    let refused =
        f.t.app
            .bank_rec_add_adjustment(
                &f.owner,
                BankRecAdjustmentRequest {
                    client_request_id: "closed-charge".into(),
                    reconciliation_id: rec,
                    kind: "CHARGE".into(),
                    amount: 5_000,
                    business_date: Some("2026-12-05".into()),
                    description: None,
                },
            )
            .unwrap_err();
    assert_eq!(refused.code, ErrorCode::PeriodClosed);
    let entries_after: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0)));
    assert_eq!(entries_after, entries_before, "nothing is written");
    assert_integrity(&f.t.db).unwrap();
}

fn status(f: &Fx, cheque: i64) -> String {
    f.t.app
        .cheque_get(&f.owner, ChequeIdRequest { cheque_id: cheque })
        .unwrap()
        .cheque
        .status
}

/// A customer's 5,000.00 cheque received and held (F11): returns (customer, cheque, bank account).
fn received_cheque(f: &Fx, key: &str) -> (i64, i64, i64) {
    let cust = account_customer(f, &format!("C-{key}"), 10_000_000);
    sell(
        f,
        &f.cashier,
        &format!("{key}-inv"),
        Some(cust),
        vec![line(f.labour, 1_000, 500_000)],
        vec![on_account(500_000)],
    );
    let bank: i64 =
        f.t.sql(|c| c.query_row("SELECT id FROM banks ORDER BY id LIMIT 1", [], |r| r.get(0)));
    f.t.app
        .receipt_post(
            &f.cashier,
            ReceiptRequest {
                client_request_id: format!("{key}-rcpt"),
                customer_id: cust,
                business_date: None,
                tenders: vec![ReceiptTenderInput {
                    kind: ReceiptTenderKind::Cheque,
                    amount: 500_000,
                    reference: None,
                    cheque: Some(SalesChequeInput {
                        bank_id: bank,
                        branch: "Main".into(),
                        cheque_no: format!("{key}-000123"),
                        cheque_date: "2026-12-10".into(),
                    }),
                }],
                allocations: vec![],
                auto_allocate: true,
                advance_amount: None,
                acknowledged_warnings: vec![],
                notes: None,
            },
        )
        .unwrap();
    let cheque: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM cheques WHERE cheque_no = ?1",
            [format!("{key}-000123")],
            |r| r.get(0),
        )
    });
    let account = new_bank(f, key).id;
    (cust, cheque, account)
}
