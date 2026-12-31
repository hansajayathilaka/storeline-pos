//! F11 cheque lifecycle at service level: a received cheque is held, deposited, cleared or
//! returned (with recovery from the customer), with the posting and integrity checks.
//! Money is integer cents (5,000.00 = 500_000).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    BankAccountCreateRequest, BankDepositCreateRequest, BankDepositPostRequest, ChequeClearRequest,
    ChequeIdRequest, ChequeReturnReason, ChequeReturnRequest, CustomerIdRequest, PdcRegisterFilter,
    PdcRegisterRequest, ReceiptRequest, ReceiptTenderInput, ReceiptTenderKind, SalesChequeInput,
};
use sl_testkit::assert_integrity;

/// A customer owes 5,000.00 on an invoice; a cheque of 5,000.00 is received against it.
/// Returns (customer, cheque id, bank account id).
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
    let mut req = ReceiptRequest {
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
    };
    req.auto_allocate = true;
    f.t.app.receipt_post(&f.cashier, req).unwrap();
    let cheque: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM cheques WHERE cheque_no = ?1",
            [format!("{key}-000123")],
            |r| r.get(0),
        )
    });
    let account =
        f.t.app
            .bank_accounts_create(
                &f.owner,
                BankAccountCreateRequest {
                    client_request_id: format!("{key}-bank"),
                    name: "Main account".into(),
                    bank_id: None,
                    branch: None,
                    account_no: format!("ACC-{key}"),
                    next_cheque_no: Some(1001),
                },
            )
            .unwrap()
            .id;
    (cust, cheque, account)
}

fn deposit(f: &Fx, key: &str, account: i64, cheque: i64) -> i64 {
    let dep =
        f.t.app
            .bank_deposit_create(
                &f.owner,
                BankDepositCreateRequest {
                    client_request_id: format!("{key}-dep"),
                    bank_account_id: account,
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
                deposit_id: dep.deposit.id,
                approval_token: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    dep.deposit.id
}

fn status(f: &Fx, cheque: i64) -> String {
    f.t.app
        .cheque_get(&f.owner, ChequeIdRequest { cheque_id: cheque })
        .unwrap()
        .cheque
        .status
}

// ---------------------------------------------------------------------------
// F11-AC-001: a received cheque is held, then deposited, then cleared.
// ---------------------------------------------------------------------------

#[test]
fn f11_ac_001_received_cheque_is_held_deposited_and_cleared() {
    let f = fx();
    let (_cust, cheque, account) = received_cheque(&f, "ac1");
    assert_eq!(status(&f, cheque), "RECEIVED");

    let pdc =
        f.t.app
            .pdc_register(
                &f.owner,
                PdcRegisterRequest {
                    filter: PdcRegisterFilter::All,
                    customer_id: None,
                },
            )
            .unwrap();
    assert!(
        pdc.cheques.iter().any(|c| c.id == cheque),
        "the held cheque is in the register"
    );

    deposit(&f, "ac1", account, cheque);
    assert_eq!(status(&f, cheque), "DEPOSITED");

    f.t.app
        .cheque_clear(
            &f.owner,
            ChequeClearRequest {
                cheque_id: cheque,
                cleared_date: None,
            },
        )
        .unwrap();
    assert_eq!(status(&f, cheque), "CLEARED");
    assert_integrity(&f.t.db).expect("integrity after the clearance");
}

// ---------------------------------------------------------------------------
// F11-AC-003: a returned cheque debits the customer for the amount and the charges.
// ---------------------------------------------------------------------------

#[test]
fn f11_ac_003_returned_cheque_recovers_amount_and_charges_from_the_customer() {
    let f = fx();
    let (cust, cheque, account) = received_cheque(&f, "ac3");
    deposit(&f, "ac3", account, cheque);

    let ret =
        f.t.app
            .cheque_return(
                &f.owner,
                ChequeReturnRequest {
                    cheque_id: cheque,
                    reason: ChequeReturnReason::InsufficientFunds,
                    charges: 5_000,
                    recover: true,
                    business_date: None,
                    note: None,
                },
            )
            .unwrap();
    let _ = ret;
    assert_eq!(status(&f, cheque), "RETURNED");
    assert_eq!(
        balance(&f.t, cust),
        505_000,
        "the amount and the 50.00 charges are owed again"
    );
    assert_integrity(&f.t.db).expect("integrity after the return");
}

#[test]
fn f10_fr_005_deactivation_is_refused_while_a_cheque_is_held() {
    let f = fx();
    let (cust, cheque, account) = received_cheque(&f, "fr5");
    assert_eq!(balance(&f.t, cust), 0, "only the cheque stands in the way");
    let deactivate = || {
        f.t.app
            .customers_deactivate(&f.owner, CustomerIdRequest { id: cust })
    };
    let held = deactivate().unwrap_err();
    assert_err_code(&held, ErrorCode::Conflict);
    assert_eq!(held.details.unwrap()["reason"], "HELD_CHEQUE");

    deposit(&f, "fr5", account, cheque);
    assert!(!deactivate().unwrap().is_active);
}
