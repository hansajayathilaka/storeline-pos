//! F16 voucher and journal printing (F16-FR-020, F16-FR-023) through the F19 pipeline:
//! the printed text carries the number, lines and totals; a copy is counted in the
//! print log, not on the posted row; reading a print needs GL view rights.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    BankAccountCreateRequest, GlJournalIdRequest, GlJournalPostRequest, GlVoucherIdRequest,
    GlVoucherLineInput, GlVoucherPostRequest, JournalLineInput,
};
use sl_testkit::assert_integrity;

fn account_id(f: &Fx, code: &str) -> i64 {
    f.t.sql(|c| {
        c.query_row("SELECT id FROM gl_accounts WHERE code = ?1", [code], |r| {
            r.get(0)
        })
    })
}

fn bank_gl_account(f: &Fx, bank_id: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT gl_account_id FROM bank_accounts WHERE id = ?1",
            [bank_id],
            |r| r.get(0),
        )
    })
}

fn new_bank(f: &Fx) -> i64 {
    f.t.app
        .bank_accounts_create(
            &f.owner,
            BankAccountCreateRequest {
                client_request_id: "print-bank".into(),
                name: "Print bank".into(),
                bank_id: None,
                branch: None,
                account_no: "PRN-001".into(),
                next_cheque_no: Some(1),
            },
        )
        .unwrap()
        .id
}

/// A posted bank-transfer payment of 12,345.00 to a landlord, with one line.
fn rent_voucher(f: &Fx) -> sl_contract::dto::GlVoucher {
    let bank = new_bank(f);
    let rent = account_id(f, "6100");
    f.t.app
        .gl_voucher_post(
            &f.owner,
            GlVoucherPostRequest {
                client_request_id: "print-voucher".into(),
                kind: "PAYMENT".into(),
                business_date: Some("2026-12-10".into()),
                method: Some("BANK_TRANSFER".into()),
                cash_account_id: None,
                bank_account_id: Some(bank),
                to_cash_account_id: None,
                to_bank_account_id: None,
                payee: Some("Landlord".into()),
                narration: Some("December rent".into()),
                lines: vec![GlVoucherLineInput {
                    account_id: rent,
                    description: Some("Shop rent".into()),
                    amount: 1_234_500,
                }],
                amount: None,
            },
        )
        .unwrap()
}

fn journal(f: &Fx) -> sl_contract::dto::JournalEntry {
    let rent = account_id(f, "6100");
    let bank_gl = bank_gl_account(f, new_bank(f));
    f.t.app
        .gl_journal_post(
            &f.owner,
            GlJournalPostRequest {
                client_request_id: "print-journal".into(),
                business_date: "2026-12-11".into(),
                narration: "Accrued rent".into(),
                lines: vec![
                    JournalLineInput {
                        account_id: rent,
                        debit: 50_000,
                        credit: 0,
                        description: Some("Rent accrual".into()),
                        party_type: None,
                        party_id: None,
                    },
                    JournalLineInput {
                        account_id: bank_gl,
                        debit: 0,
                        credit: 50_000,
                        description: None,
                        party_type: None,
                        party_id: None,
                    },
                ],
                reversal_date: None,
            },
        )
        .unwrap()
}

fn copies_logged(f: &Fx, doc_type: &str, doc_id: i64) -> Vec<i64> {
    f.t.sql(|c| {
        let mut s = c.prepare(
            "SELECT copy_no FROM print_log WHERE doc_type = ?1 AND doc_id = ?2 AND status = 'OK' ORDER BY id",
        )?;
        s.query_map(rusqlite::params![doc_type, doc_id], |r| r.get(0))?
            .collect()
    })
}

#[test]
fn f16_fr_020_voucher_prints_number_payee_lines_and_total() {
    let f = fx();
    let v = rent_voucher(&f);
    let out =
        f.t.app
            .gl_voucher_print(&f.owner, GlVoucherIdRequest { voucher_id: v.id })
            .unwrap();
    assert!(
        out.content.contains(&v.number),
        "number missing:\n{}",
        out.content
    );
    assert!(
        out.content.contains("Landlord"),
        "payee missing:\n{}",
        out.content
    );
    assert!(
        out.content.contains("Shop rent"),
        "line missing:\n{}",
        out.content
    );
    assert!(
        out.content.contains("12,345.00"),
        "total missing:\n{}",
        out.content
    );
    assert_eq!(out.copy_no, 1);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_020_voucher_prints_count_copies_in_the_print_log_only() {
    let f = fx();
    let v = rent_voucher(&f);
    let req = || GlVoucherIdRequest { voucher_id: v.id };
    let first = f.t.app.gl_voucher_print(&f.owner, req()).unwrap();
    let second = f.t.app.gl_voucher_print(&f.owner, req()).unwrap();
    assert_eq!(first.copy_no, 1);
    assert_eq!(second.copy_no, 2, "second print continues the copy count");
    assert_eq!(copies_logged(&f, "GL_VOUCHER", v.id), vec![1, 2]);
    // The posted voucher row is never updated by a print.
    let after = f.t.app.gl_voucher_print(&f.owner, req()).unwrap();
    assert_eq!(after.copy_no, 3);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f16_fr_020_voucher_print_needs_gl_view_and_a_real_voucher() {
    let f = fx();
    let v = rent_voucher(&f);
    let err =
        f.t.app
            .gl_voucher_print(&f.storekeeper, GlVoucherIdRequest { voucher_id: v.id })
            .expect_err("storekeeper must not read vouchers");
    assert_eq!(err.code, ErrorCode::Forbidden);
    let missing =
        f.t.app
            .gl_voucher_print(
                &f.owner,
                GlVoucherIdRequest {
                    voucher_id: 999_999,
                },
            )
            .expect_err("unknown voucher");
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[test]
fn f16_fr_023_journal_prints_entry_number_both_sides_and_totals() {
    let f = fx();
    let e = journal(&f);
    let out =
        f.t.app
            .gl_journal_print(&f.owner, GlJournalIdRequest { entry_id: e.id })
            .unwrap();
    assert!(
        out.content.contains(&e.number),
        "number missing:\n{}",
        out.content
    );
    assert!(
        out.content.contains("Rent accrual"),
        "line missing:\n{}",
        out.content
    );
    assert!(
        out.content.contains("500.00"),
        "amount missing:\n{}",
        out.content
    );
    assert!(
        out.content.contains("Debit total"),
        "totals missing:\n{}",
        out.content
    );
    assert!(
        out.content.contains("Credit total"),
        "totals missing:\n{}",
        out.content
    );
    assert_eq!(copies_logged(&f, "GL_JOURNAL", e.id), vec![1]);
    assert_integrity(&f.t.db).unwrap();
}
