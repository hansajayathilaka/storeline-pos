//! F10 receivables at service level: acceptance criteria F10-AC-001..005, business rules
//! F10-BR-001..005, receipts (F10-FR-020..026), credits, the ledger, statements and
//! ageing (F10-FR-040..042), rollback, idempotency and permissions. Every posting test
//! ends with the integrity checks (IC-3 per customer, IC-12 for open items).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    AgeingBasis, ArAgeingRequest, ArApplyCreditsRequest, ArBalancesRequest,
    ArCreditAllocationInput, ArItemStatus, ArLedgerRequest, ArOpenItemsRequest, ArStatementRequest,
    CustomerIdRequest, CustomerUpdateRequest, ReceiptAllocationInput, ReceiptIdRequest,
    ReceiptRequest, ReceiptReverseRequest, ReceiptTenderInput, ReceiptTenderKind, SalesChequeInput,
};
use sl_testkit::app::START;
use sl_testkit::assert_integrity;

fn tender(kind: ReceiptTenderKind, amount: i64) -> ReceiptTenderInput {
    ReceiptTenderInput {
        kind,
        amount,
        reference: None,
        cheque: None,
    }
}

fn receipt(customer: i64, key: &str, tenders: Vec<ReceiptTenderInput>) -> ReceiptRequest {
    ReceiptRequest {
        client_request_id: key.into(),
        customer_id: customer,
        business_date: None,
        tenders,
        allocations: vec![],
        auto_allocate: false,
        advance_amount: None,
        acknowledged_warnings: vec![],
        notes: None,
    }
}

fn auto(customer: i64, key: &str, amount: i64) -> ReceiptRequest {
    let mut r = receipt(customer, key, vec![tender(ReceiptTenderKind::Cash, amount)]);
    r.auto_allocate = true;
    r
}

fn open_items(f: &Fx, customer: i64) -> sl_contract::dto::ArOpenItemsResponse {
    f.t.app
        .ar_open_items(
            &f.cashier,
            ArOpenItemsRequest {
                customer_id: customer,
                as_of: None,
            },
        )
        .unwrap()
}

fn open_of(f: &Fx, customer: i64, invoice: i64) -> i64 {
    open_items(f, customer)
        .items
        .iter()
        .find(|i| i.doc_type == "SALE" && i.doc_id == invoice)
        .map_or(0, |i| i.open_amount)
}

// ---------------------------------------------------------------------------
// F10-AC-001 / F10-AC-002 / F10-FR-021 / F10-FR-022
// ---------------------------------------------------------------------------

#[test]
fn f10_ac_001_receipt_of_10000_auto_allocates_oldest_first_and_leaves_3000_open() {
    let f = fx();
    let cust = account_customer(&f, "C-AC1", 10000000);
    let first = sell(
        &f,
        &f.cashier,
        "ac1-a",
        Some(cust),
        vec![line(f.labour, 1_000, 600000)],
        vec![on_account(600000)],
    );
    let second = sell(
        &f,
        &f.cashier,
        "ac1-b",
        Some(cust),
        vec![line(f.labour, 1_000, 700000)],
        vec![on_account(700000)],
    );
    assert_eq!(balance(&f.t, cust), 1300000);

    let v =
        f.t.app
            .receipt_validate(&f.cashier, auto(cust, "ac1-v", 1000000))
            .unwrap();
    assert!(v.errors.is_empty(), "no errors: {:?}", v.errors);
    assert_eq!(v.allocations.len(), 2);
    assert_eq!(
        v.allocations[0].doc_no,
        first.invoice.number.clone().unwrap(),
        "oldest first"
    );
    assert_eq!(v.allocations[0].amount, 600000);
    assert_eq!(v.allocations[1].amount, 400000);

    let posted =
        f.t.app
            .receipt_post(&f.cashier, auto(cust, "ac1", 1000000))
            .unwrap();
    assert_eq!(posted.receipt.advance_amount, 0);
    assert_eq!(posted.receipt.allocated_total, 1000000);
    let items = open_items(&f, cust);
    assert_eq!(
        open_of(&f, cust, first.invoice.id),
        0,
        "the first invoice is settled"
    );
    assert_eq!(
        open_of(&f, cust, second.invoice.id),
        300000,
        "the second has Rs 3 000 open"
    );
    let second_item = items
        .items
        .iter()
        .find(|i| i.doc_id == second.invoice.id)
        .unwrap();
    assert_eq!(second_item.status, ArItemStatus::PartlyPaid);
    assert_eq!(balance(&f.t, cust), 300000);
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after an auto-allocated receipt");
}

#[test]
fn f10_ac_002_receipt_above_the_open_amount_leaves_an_advance_and_a_negative_balance() {
    let f = fx();
    let cust = account_customer(&f, "C-AC2", 10000000);
    sell(
        &f,
        &f.cashier,
        "ac2-a",
        Some(cust),
        vec![line(f.labour, 1_000, 400000)],
        vec![on_account(400000)],
    );
    let posted =
        f.t.app
            .receipt_post(&f.cashier, auto(cust, "ac2", 1000000))
            .unwrap();
    assert_eq!(posted.receipt.allocated_total, 400000);
    assert_eq!(
        posted.receipt.advance_amount, 600000,
        "the rest is an advance (F10-FR-021)"
    );
    let balances =
        f.t.app
            .ar_balances(&f.cashier, ArBalancesRequest { as_of: None })
            .unwrap();
    let row = balances
        .rows
        .iter()
        .find(|r| r.customer_id == cust)
        .unwrap();
    assert_eq!(row.balance, -600000, "balance −6 000");
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after an advance");
}

#[test]
fn f10_fr_022_allocations_and_advance_must_equal_the_tender_exactly() {
    let f = fx();
    let cust = account_customer(&f, "C-FR22", 10000000);
    let inv = sell(
        &f,
        &f.cashier,
        "fr22-a",
        Some(cust),
        vec![line(f.labour, 1_000, 400000)],
        vec![on_account(400000)],
    );
    let entry = entry_of(&f.t, "SALE", inv.invoice.id);
    let mut req = receipt(
        cust,
        "fr22-v",
        vec![tender(ReceiptTenderKind::Cash, 1000000)],
    );
    req.allocations = vec![ReceiptAllocationInput {
        debit_entry_id: entry,
        amount: 400000,
        discount_amount: 0,
    }];
    req.advance_amount = Some(500000);
    let v = f.t.app.receipt_validate(&f.cashier, req.clone()).unwrap();
    assert!(
        v.errors.iter().any(|e| e.code == "SPLIT_MISMATCH"),
        "a typed advance that does not match is refused"
    );

    req.advance_amount = Some(600000);
    let ok = f.t.app.receipt_validate(&f.cashier, req).unwrap();
    assert!(ok.errors.is_empty());
    assert_eq!(ok.advance_amount, 600000);
}

// ---------------------------------------------------------------------------
// F10-AC-003 / F10-FR-040 statements; F10-BR-001 balance
// ---------------------------------------------------------------------------

#[test]
fn f10_ac_003_statement_opening_plus_debits_minus_credits_is_the_closing_balance() {
    let f = fx();
    let cust = account_customer(&f, "C-AC3", 10000000);
    sell(
        &f,
        &f.cashier,
        "ac3-a",
        Some(cust),
        vec![line(f.labour, 1_000, 500000)],
        vec![on_account(500000)],
    );
    f.t.app
        .receipt_post(
            &f.cashier,
            receipt(cust, "ac3-r", vec![tender(ReceiptTenderKind::Cash, 200000)]),
        )
        .unwrap();

    // The period is after today: the opening balance carries the whole ledger.
    let later =
        f.t.app
            .ar_statement(
                &f.cashier,
                ArStatementRequest {
                    customer_id: cust,
                    from: "2026-12-16".into(),
                    to: "2026-12-31".into(),
                },
            )
            .unwrap();
    assert_eq!(later.opening_balance, 300000);
    assert_eq!(later.total_debits, 0);
    assert_eq!(later.closing_balance, 300000);

    let today =
        f.t.app
            .ar_statement(
                &f.cashier,
                ArStatementRequest {
                    customer_id: cust,
                    from: "2026-12-01".into(),
                    to: "2026-12-15".into(),
                },
            )
            .unwrap();
    assert_eq!(today.opening_balance, 0);
    assert_eq!(today.total_debits, 500000);
    assert_eq!(today.total_credits, 200000);
    assert_eq!(
        today.closing_balance,
        today.opening_balance + today.total_debits - today.total_credits
    );
    let ledger =
        f.t.app
            .ar_ledger(
                &f.cashier,
                ArLedgerRequest {
                    customer_id: cust,
                    from: None,
                    to: None,
                },
            )
            .unwrap();
    assert_eq!(
        ledger.closing_balance, today.closing_balance,
        "statement matches the ledger"
    );
    assert_integrity(&f.t.db).expect("IC-3 after statements");
}

#[test]
fn f10_br_001_balance_is_the_sum_of_open_amounts_and_of_the_ledger() {
    let f = fx();
    let cust = account_customer(&f, "C-BR1", 10000000);
    let a = sell(
        &f,
        &f.cashier,
        "br1-a",
        Some(cust),
        vec![line(f.labour, 1_000, 300000)],
        vec![on_account(300000)],
    );
    sell(
        &f,
        &f.cashier,
        "br1-b",
        Some(cust),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    f.t.app
        .receipt_post(&f.cashier, auto(cust, "br1-r", 400000))
        .unwrap();
    let items = open_items(&f, cust);
    let open_sum: i64 = items.items.iter().map(|i| i.open_amount).sum();
    assert_eq!(open_sum, items.balance, "Σ open amounts = balance");
    assert_eq!(items.balance, balance(&f.t, cust));
    assert_eq!(
        open_of(&f, cust, a.invoice.id),
        0,
        "the first invoice is paid in full"
    );
    assert_integrity(&f.t.db).expect("IC-3 and IC-12");
}

#[test]
fn f10_br_002_due_date_is_the_document_date_plus_the_credit_days() {
    let f = fx();
    let cust = account_customer(&f, "C-BR2", 10000000);
    sell(
        &f,
        &f.cashier,
        "br2-a",
        Some(cust),
        vec![line(f.labour, 1_000, 100000)],
        vec![on_account(100000)],
    );
    let items = open_items(&f, cust);
    let due = items.items[0].due_date.clone();
    assert_eq!(due.as_deref(), Some("2027-01-14"), "2026-12-15 + 30 days");
}

// ---------------------------------------------------------------------------
// F10-AC-004 ageing = balances = control account
// ---------------------------------------------------------------------------

#[test]
fn f10_ac_004_ageing_total_equals_the_balances_and_the_control_account() {
    let f = fx();
    let a = account_customer(&f, "C-AC4A", 10000000);
    let b = account_customer(&f, "C-AC4B", 10000000);
    sell(
        &f,
        &f.cashier,
        "ac4-a",
        Some(a),
        vec![line(f.labour, 1_000, 600000)],
        vec![on_account(600000)],
    );
    sell(
        &f,
        &f.cashier,
        "ac4-b",
        Some(b),
        vec![line(f.labour, 1_000, 250000)],
        vec![on_account(250000)],
    );
    f.t.app
        .receipt_post(
            &f.cashier,
            receipt(a, "ac4-r", vec![tender(ReceiptTenderKind::Cash, 100000)]),
        )
        .unwrap();

    let ageing =
        f.t.app
            .ar_ageing(
                &f.cashier,
                ArAgeingRequest {
                    as_of: Some("2027-03-01".into()),
                    basis: Some(AgeingBasis::Due),
                },
            )
            .unwrap();
    let balances =
        f.t.app
            .ar_balances(&f.cashier, ArBalancesRequest { as_of: None })
            .unwrap();
    assert_eq!(
        ageing.totals.total, balances.total,
        "ageing total = Σ balances"
    );
    assert_eq!(
        balances.total, ageing.control_balance,
        "= receivables control account"
    );
    assert_eq!(
        ageing.totals.columns.iter().sum::<i64>() + ageing.totals.credits,
        ageing.totals.total
    );
    // As at 2027-03-01 both invoices (due 2027-01-14) are past 30 days: nothing in "not due".
    assert_eq!(ageing.totals.columns[0], 0);
    assert_integrity(&f.t.db).expect("IC-3 after ageing");
}

// ---------------------------------------------------------------------------
// F10-AC-005 / F10-FR-026 reversal, F11 cheques
// ---------------------------------------------------------------------------

#[test]
fn f10_ac_005_reversing_a_receipt_is_refused_once_its_cheque_is_deposited() {
    let f = fx();
    let cust = account_customer(&f, "C-AC5", 10000000);
    let inv = sell(
        &f,
        &f.cashier,
        "ac5-a",
        Some(cust),
        vec![line(f.labour, 1_000, 500000)],
        vec![on_account(500000)],
    );
    let bank: i64 =
        f.t.sql(|c| c.query_row("SELECT id FROM banks ORDER BY id LIMIT 1", [], |r| r.get(0)));
    let mut req = receipt(
        cust,
        "ac5-r",
        vec![ReceiptTenderInput {
            kind: ReceiptTenderKind::Cheque,
            amount: 500000,
            reference: None,
            cheque: Some(SalesChequeInput {
                bank_id: bank,
                branch: "Main".into(),
                cheque_no: "000123".into(),
                cheque_date: "2026-12-10".into(),
            }),
        }],
    );
    req.auto_allocate = true;
    let posted = f.t.app.receipt_post(&f.cashier, req).unwrap();
    assert_eq!(open_of(&f, cust, inv.invoice.id), 0);

    // The cheque is deposited (F11 deposit; set directly here because F11 is not built yet).
    f.t.sql(|c| {
        c.execute(
            "UPDATE cheques SET status = 'DEPOSITED' WHERE source_type = 'RECEIPT'",
            [],
        )
    });
    let refused = f.t.app.receipt_reverse(
        &f.owner,
        ReceiptReverseRequest {
            receipt_id: posted.receipt.id,
            reason: "customer stopped payment".into(),
        },
    );
    assert_err_code(&refused.unwrap_err(), ErrorCode::Conflict);
    assert_integrity(&f.t.db).expect("integrity after the refused reversal");
}

#[test]
fn f10_fr_026_reversal_reopens_the_invoice_and_undoes_the_balance() {
    let f = fx();
    let cust = account_customer(&f, "C-FR26", 10000000);
    let inv = sell(
        &f,
        &f.cashier,
        "fr26-a",
        Some(cust),
        vec![line(f.labour, 1_000, 500000)],
        vec![on_account(500000)],
    );
    let posted =
        f.t.app
            .receipt_post(&f.cashier, auto(cust, "fr26-r", 500000))
            .unwrap();
    assert_eq!(balance(&f.t, cust), 0);

    // Only a manager or owner may reverse (receivables.receipt.reverse): a cashier may not.
    let denied = f.t.app.receipt_reverse(
        &f.cashier,
        ReceiptReverseRequest {
            receipt_id: posted.receipt.id,
            reason: "wrong customer".into(),
        },
    );
    assert_err_code(&denied.unwrap_err(), ErrorCode::Forbidden);

    let reversed =
        f.t.app
            .receipt_reverse(
                &f.owner,
                ReceiptReverseRequest {
                    receipt_id: posted.receipt.id,
                    reason: "wrong customer".into(),
                },
            )
            .unwrap();
    assert_eq!(reversed.status, "REVERSED");
    assert_eq!(
        open_of(&f, cust, inv.invoice.id),
        500000,
        "the invoice is open again"
    );
    assert_eq!(balance(&f.t, cust), 500000);
    let again = f.t.app.receipt_reverse(
        &f.owner,
        ReceiptReverseRequest {
            receipt_id: posted.receipt.id,
            reason: "again".into(),
        },
    );
    assert!(
        again.is_err(),
        "a reversed receipt cannot be reversed twice"
    );
    assert_integrity(&f.t.db).expect("IC-3, IC-5 and IC-12 after a reversal");
}

// ---------------------------------------------------------------------------
// F10-BR-003 allocation rules
// ---------------------------------------------------------------------------

#[test]
fn f10_br_003_over_allocation_and_another_customers_item_are_refused() {
    let f = fx();
    let a = account_customer(&f, "C-BR3A", 10000000);
    let b = account_customer(&f, "C-BR3B", 10000000);
    let a_inv = sell(
        &f,
        &f.cashier,
        "br3-a",
        Some(a),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    let b_inv = sell(
        &f,
        &f.cashier,
        "br3-b",
        Some(b),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    let a_entry = entry_of(&f.t, "SALE", a_inv.invoice.id);
    let b_entry = entry_of(&f.t, "SALE", b_inv.invoice.id);

    let mut over = receipt(a, "br3-over", vec![tender(ReceiptTenderKind::Cash, 500000)]);
    over.allocations = vec![ReceiptAllocationInput {
        debit_entry_id: a_entry,
        amount: 300000,
        discount_amount: 0,
    }];
    let v = f.t.app.receipt_validate(&f.cashier, over.clone()).unwrap();
    assert!(
        v.errors.iter().any(|e| e.code == "EXCEEDS_OPEN"),
        "more than the open amount is refused"
    );
    assert_err_code(
        &f.t.app.receipt_post(&f.cashier, over).unwrap_err(),
        ErrorCode::Validation,
    );

    let mut cross = receipt(
        a,
        "br3-cross",
        vec![tender(ReceiptTenderKind::Cash, 100000)],
    );
    cross.allocations = vec![ReceiptAllocationInput {
        debit_entry_id: b_entry,
        amount: 100000,
        discount_amount: 0,
    }];
    let v = f.t.app.receipt_validate(&f.cashier, cross.clone()).unwrap();
    assert!(
        v.errors.iter().any(|e| e.code == "OTHER_CUSTOMER"),
        "another customer's item is refused"
    );
    assert_err_code(
        &f.t.app.receipt_post(&f.cashier, cross).unwrap_err(),
        ErrorCode::Validation,
    );
    assert_eq!(
        open_of(&f, a, a_inv.invoice.id),
        200000,
        "nothing was allocated"
    );
    assert_integrity(&f.t.db).expect("integrity after refused allocations");
}

#[test]
fn f10_fr_023_settlement_discount_needs_permission_and_posts_discount_allowed() {
    let f = fx();
    let cust = account_customer(&f, "C-FR23", 10000000);
    let inv = sell(
        &f,
        &f.cashier,
        "fr23-a",
        Some(cust),
        vec![line(f.labour, 1_000, 550000)],
        vec![on_account(550000)],
    );
    let entry = entry_of(&f.t, "SALE", inv.invoice.id);
    let mut req = receipt(cust, "fr23", vec![tender(ReceiptTenderKind::Cash, 500000)]);
    req.allocations = vec![ReceiptAllocationInput {
        debit_entry_id: entry,
        amount: 500000,
        discount_amount: 50000,
    }];

    // The cashier has no receipt discount permission.
    let v = f.t.app.receipt_validate(&f.cashier, req.clone()).unwrap();
    assert!(v.errors.iter().any(|e| e.code == "DISCOUNT_NOT_ALLOWED"));

    let posted = f.t.app.receipt_post(&f.owner, req).unwrap();
    assert_eq!(posted.receipt.settlement_discount, 50000);
    assert_eq!(posted.receipt.advance_amount, 0);
    assert_eq!(
        open_of(&f, cust, inv.invoice.id),
        0,
        "the invoice is settled by cash and discount"
    );
    assert_integrity(&f.t.db).expect("IC-3, IC-5 and IC-12 after a settlement discount");
}

// ---------------------------------------------------------------------------
// F10-FR-025 apply credits; F10-BR-004 credit check; F10-BR-005 walk-in
// ---------------------------------------------------------------------------

#[test]
fn f10_fr_025_apply_credits_allocates_an_advance_to_a_later_invoice() {
    let f = fx();
    let cust = account_customer(&f, "C-FR25", 10000000);
    f.t.app
        .receipt_post(
            &f.cashier,
            receipt(
                cust,
                "fr25-r",
                vec![tender(ReceiptTenderKind::Cash, 300000)],
            ),
        )
        .unwrap();
    assert_eq!(
        balance(&f.t, cust),
        -300000,
        "an advance with nothing to pay"
    );

    let inv = sell(
        &f,
        &f.cashier,
        "fr25-a",
        Some(cust),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    let applied =
        f.t.app
            .ar_apply_credits(
                &f.cashier,
                ArApplyCreditsRequest {
                    client_request_id: "fr25-apply".into(),
                    customer_id: cust,
                    allocations: vec![],
                },
            )
            .unwrap();
    assert_eq!(applied.applied_total, 200000);
    assert_eq!(open_of(&f, cust, inv.invoice.id), 0);
    assert_eq!(balance(&f.t, cust), -100000, "one thousand advance is left");
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after applying credits");
}

#[test]
fn f10_fr_025_apply_credits_refuses_an_allocation_over_an_open_amount() {
    let f = fx();
    let cust = account_customer(&f, "C-FR25B", 10000000);
    f.t.app
        .receipt_post(
            &f.cashier,
            receipt(
                cust,
                "fr25b-r",
                vec![tender(ReceiptTenderKind::Cash, 100000)],
            ),
        )
        .unwrap();
    let inv = sell(
        &f,
        &f.cashier,
        "fr25b-a",
        Some(cust),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    let debit = entry_of(&f.t, "SALE", inv.invoice.id);
    let credit = entry_of(
        &f.t,
        "RECEIPT",
        f.t.sql(|c| {
            c.query_row(
                "SELECT id FROM receipts ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get::<_, i64>(0),
            )
        }),
    );
    let err =
        f.t.app
            .ar_apply_credits(
                &f.cashier,
                ArApplyCreditsRequest {
                    client_request_id: "fr25b".into(),
                    customer_id: cust,
                    allocations: vec![ArCreditAllocationInput {
                        debit_entry_id: debit,
                        credit_entry_id: credit,
                        amount: 150000,
                    }],
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Conflict);
    assert_integrity(&f.t.db).expect("integrity after a refused credit allocation");
}

#[test]
fn f10_br_004_credit_check_reads_the_balance_after_receipts() {
    let f = fx();
    let cust = account_customer(&f, "C-BR4", 500000);
    sell(
        &f,
        &f.cashier,
        "br4-a",
        Some(cust),
        vec![line(f.labour, 1_000, 400000)],
        vec![on_account(400000)],
    );

    let before =
        f.t.app
            .sales_invoice_validate(
                &f.cashier,
                sl_contract::dto::SalesInvoiceIdRequest {
                    invoice_id: draft(
                        &f,
                        &f.cashier,
                        "br4-b",
                        Some(cust),
                        vec![line(f.labour, 1_000, 200000)],
                        vec![on_account(200000)],
                    ),
                },
            )
            .unwrap();
    assert!(
        before
            .warnings
            .iter()
            .any(|w| w.key == format!("CREDIT_LIMIT:{cust}")),
        "over the limit before the receipt"
    );

    f.t.app
        .receipt_post(
            &f.cashier,
            receipt(cust, "br4-r", vec![tender(ReceiptTenderKind::Cash, 300000)]),
        )
        .unwrap();
    let id = draft(
        &f,
        &f.cashier,
        "br4-c",
        Some(cust),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    let after =
        f.t.app
            .sales_invoice_validate(
                &f.cashier,
                sl_contract::dto::SalesInvoiceIdRequest { invoice_id: id },
            )
            .unwrap();
    assert!(
        after.warnings.is_empty(),
        "balance 1 000 + 2 000 is within the limit"
    );
    assert_integrity(&f.t.db).expect("integrity after the credit check");
}

#[test]
fn f10_br_005_walk_in_sales_never_create_receivables() {
    let f = fx();
    sell(
        &f,
        &f.cashier,
        "br5-walk",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let entries: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM ar_entries", [], |r| r.get(0)));
    assert_eq!(entries, 0);
    assert_integrity(&f.t.db).expect("integrity after a walk-in sale");
}

// ---------------------------------------------------------------------------
// F10-FR-024 print, rollback, idempotency, permissions
// ---------------------------------------------------------------------------

#[test]
fn f10_fr_024_receipt_print_lists_the_allocations() {
    let f = fx();
    let cust = account_customer(&f, "C-FR24", 10000000);
    let inv = sell(
        &f,
        &f.cashier,
        "fr24-a",
        Some(cust),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    let posted =
        f.t.app
            .receipt_post(&f.cashier, auto(cust, "fr24-r", 200000))
            .unwrap();
    let printed =
        f.t.app
            .receipt_print(
                &f.cashier,
                ReceiptIdRequest {
                    receipt_id: posted.receipt.id,
                },
            )
            .unwrap();
    assert!(printed.content.contains(&posted.receipt.number));
    assert!(printed.content.contains("Applied to:"));
    assert!(
        printed
            .content
            .contains(&invoice_number(&f, &f.cashier, inv.invoice.id))
    );
    assert_eq!(printed.copy_no, 1);
}

#[test]
fn f10_fr_020_receipt_post_is_idempotent_and_numbers_once() {
    let f = fx();
    let cust = account_customer(&f, "C-IDEM", 10000000);
    let first =
        f.t.app
            .receipt_post(
                &f.cashier,
                receipt(cust, "idem-r", vec![tender(ReceiptTenderKind::Cash, 50000)]),
            )
            .unwrap();
    let second =
        f.t.app
            .receipt_post(
                &f.cashier,
                receipt(cust, "idem-r", vec![tender(ReceiptTenderKind::Cash, 50000)]),
            )
            .unwrap();
    assert_eq!(first.receipt.number, second.receipt.number);
    let count: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM receipts", [], |r| r.get(0)));
    assert_eq!(count, 1);
    assert_integrity(&f.t.db).expect("integrity after a repeated receipt");
}

#[test]
fn f10_rollback_failed_receipt_post_leaves_no_receipt_number_or_allocation() {
    let f = fx();
    let cust = account_customer(&f, "C-RB", 10000000);
    let inv = sell(
        &f,
        &f.cashier,
        "rb-a",
        Some(cust),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    close_today(&f);
    let before = balance(&f.t, cust);
    assert!(
        f.t.app
            .receipt_post(&f.cashier, auto(cust, "rb-r", 200000))
            .is_err()
    );
    assert_eq!(balance(&f.t, cust), before, "nothing booked");
    assert_eq!(
        open_of(&f, cust, inv.invoice.id),
        200000,
        "the invoice is still open"
    );
    let receipts: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM receipts", [], |r| r.get(0)));
    assert_eq!(receipts, 0);
    assert_integrity(&f.t.db).expect("integrity after rollback");
}

#[test]
fn f10_permissions_storekeeper_cannot_take_a_receipt() {
    let f = fx();
    let cust = account_customer(&f, "C-PERM", 10000000);
    let err =
        f.t.app
            .receipt_post(
                &f.storekeeper,
                receipt(cust, "perm-r", vec![tender(ReceiptTenderKind::Cash, 10000)]),
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Forbidden);
}

// ---------------------------------------------------------------------------
// The checks catch what the guards would refuse (IC-3, IC-12)
// ---------------------------------------------------------------------------

#[test]
fn ic3_detects_a_ledger_entry_with_no_journal_behind_it() {
    let f = fx();
    let cust = account_customer(&f, "C-IC3", 10000000);
    // An item written straight into the ledger (no invoice, no journal) breaks IC-3.
    f.t.sql(|c| {
        c.execute(
            "INSERT INTO ar_entries (customer_id, business_date, due_date, doc_type, doc_id, doc_no, amount, created_at, created_by)
             VALUES (?1, '2026-12-15', '2027-01-14', 'SALE', 999, 'FAKE', 100000, ?2, ?3)",
            (cust, START, f.owner_id),
        )
    });
    let err = assert_integrity(&f.t.db).unwrap_err();
    assert!(
        err.0.contains("IC-3"),
        "IC-3 reports the customer: {}",
        err.0
    );
}

#[test]
fn ic12_detects_an_over_allocation_that_bypasses_the_trigger() {
    let f = fx();
    let cust = account_customer(&f, "C-IC12", 10000000);
    let inv = sell(
        &f,
        &f.cashier,
        "ic12-a",
        Some(cust),
        vec![line(f.labour, 1_000, 200000)],
        vec![on_account(200000)],
    );
    let debit = entry_of(&f.t, "SALE", inv.invoice.id);
    f.t.app
        .receipt_post(
            &f.cashier,
            receipt(
                cust,
                "ic12-r",
                vec![tender(ReceiptTenderKind::Cash, 500000)],
            ),
        )
        .unwrap();
    let credit = entry_of(
        &f.t,
        "RECEIPT",
        f.t.sql(|c| {
            c.query_row(
                "SELECT id FROM receipts ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get::<_, i64>(0),
            )
        }),
    );
    // Rs 3 000 applied to a Rs 2 000 invoice. The guard that stops it is removed for this test only.
    f.t.sql(|c| c.execute("DROP TRIGGER ar_allocations_within_open", []));
    f.t.sql(|c| {
        c.execute(
            "INSERT INTO ar_allocations (debit_entry_id, credit_entry_id, amount, discount_amount, source_type, source_id, business_date, allocated_at, allocated_by)
             VALUES (?1, ?2, 300000, 0, 'APPLY_CREDIT', ?2, '2026-12-15', ?3, ?4)",
            (debit, credit, START, f.owner_id),
        )
    });
    let err = assert_integrity(&f.t.db).unwrap_err();
    assert!(err.0.contains("IC-12"), "IC-12 reports the item: {}", err.0);
}

// ---------------------------------------------------------------------------
// F10-FR-005 deactivation (the held-cheque case is in tests/cheques.rs)
// ---------------------------------------------------------------------------

#[test]
fn f10_fr_005_deactivation_is_refused_with_a_balance_and_allowed_at_zero() {
    let f = fx();
    let cust = account_customer(&f, "C-FR5", 10_000_000);
    sell(
        &f,
        &f.cashier,
        "fr5-a",
        Some(cust),
        vec![line(f.labour, 1_000, 400_000)],
        vec![on_account(400_000)],
    );
    let deactivate = || {
        f.t.app
            .customers_deactivate(&f.owner, CustomerIdRequest { id: cust })
    };
    let update_inactive = || {
        f.t.app.customers_update(
            &f.owner,
            CustomerUpdateRequest {
                id: cust,
                is_active: Some(false),
                ..Default::default()
            },
        )
    };
    let owed = deactivate().unwrap_err();
    assert_err_code(&owed, ErrorCode::Conflict);
    assert!(owed.message.contains("4000.00"), "{}", owed.message);
    assert_eq!(owed.details.unwrap()["reason"], "HAS_BALANCE");
    assert_err_code(&update_inactive().unwrap_err(), ErrorCode::Conflict);

    // An advance is a balance too.
    f.t.app
        .receipt_post(&f.cashier, auto(cust, "fr5-r1", 500_000))
        .unwrap();
    assert_eq!(balance(&f.t, cust), -100_000);
    assert_err_code(&deactivate().unwrap_err(), ErrorCode::Conflict);

    sell(
        &f,
        &f.cashier,
        "fr5-b",
        Some(cust),
        vec![line(f.labour, 1_000, 100_000)],
        vec![on_account(100_000)],
    );
    assert_eq!(balance(&f.t, cust), 0);
    assert!(!deactivate().unwrap().is_active);
}

#[test]
fn f10_fr_005_update_can_deactivate_a_customer_at_zero() {
    let f = fx();
    let cust = account_customer(&f, "C-FR5U", 0);
    let res =
        f.t.app
            .customers_update(
                &f.owner,
                CustomerUpdateRequest {
                    id: cust,
                    is_active: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
    assert!(!res.customer.is_active);
}
