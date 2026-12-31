//! F10 customer credit and debit notes (F10-FR-030), the bulk write-off of small balances
//! (F10-FR-031) and the customer card (F10-FR-004), at service level. Every posting test
//! ends with the integrity checks (IC-3 per customer, IC-12 for open items).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ArWriteOffRequest, CustomerIdRequest, CustomerNoteKind, CustomerNoteLineInput,
    CustomerNotePostRequest, PeriodCloseRequest, ReceiptRequest, ReceiptTenderInput,
    ReceiptTenderKind, SalesChequeInput,
};
use sl_testkit::assert_integrity;

/// The GL account a posting key maps to (F16 posting map).
fn posting_account(f: &Fx, key: &str) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT account_id FROM posting_map WHERE event_key = ?1",
            [key],
            |r| r.get(0),
        )
    })
}

fn note(
    key: &str,
    kind: CustomerNoteKind,
    customer: i64,
    lines: Vec<CustomerNoteLineInput>,
) -> CustomerNotePostRequest {
    CustomerNotePostRequest {
        client_request_id: key.into(),
        kind,
        customer_id: customer,
        business_date: None,
        reason: "Test note".into(),
        lines,
    }
}

fn note_line(
    description: &str,
    amount: i64,
    gl: Option<i64>,
    debit: Option<i64>,
) -> CustomerNoteLineInput {
    CustomerNoteLineInput {
        description: description.into(),
        amount,
        gl_account_id: gl,
        debit_entry_id: debit,
    }
}

fn write_off(key: &str, threshold: i64, customers: Vec<i64>, dry_run: bool) -> ArWriteOffRequest {
    ArWriteOffRequest {
        client_request_id: key.into(),
        threshold,
        reason: "Small balances written off".into(),
        customer_ids: customers,
        business_date: None,
        dry_run,
    }
}

fn count(f: &Fx, sql: &str) -> i64 {
    f.t.sql(|c| c.query_row(sql, [], |r| r.get(0)))
}

/// Σ (debit − credit) of one note's journal on one account.
fn journal_net(f: &Fx, note_number: &str, account: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(l.debit - l.credit), 0) FROM journal_lines l
             JOIN journal_entries e ON e.id = l.entry_id
             WHERE e.source_type = 'CUSTOMER_NOTE' AND l.account_id = ?1
               AND e.source_id = (SELECT id FROM customer_notes WHERE number = ?2)",
            rusqlite::params![account, note_number],
            |r| r.get(0),
        )
    })
}

/// Open amount of one invoice of a customer.
fn open_of(f: &Fx, customer: i64, invoice: i64) -> i64 {
    f.t.app
        .ar_open_items(
            &f.owner,
            sl_contract::dto::ArOpenItemsRequest {
                customer_id: customer,
                as_of: None,
            },
        )
        .unwrap()
        .items
        .iter()
        .find(|i| i.doc_type == "SALE" && i.doc_id == invoice)
        .map_or(0, |i| i.open_amount)
}

fn card(f: &Fx, customer: i64) -> sl_contract::dto::CustomerCard {
    f.t.app
        .customers_card(&f.owner, CustomerIdRequest { id: customer })
        .unwrap()
}

// ---------------------------------------------------------------------------
// F10-FR-030 customer credit and debit notes
// ---------------------------------------------------------------------------

#[test]
fn f10_fr_030_credit_note_settles_an_invoice_and_books_discount_allowed_against_receivables() {
    let f = fx();
    let cust = account_customer(&f, "CN-A", 10_000_000);
    let inv = sell(
        &f,
        &f.cashier,
        "cn-a-inv",
        Some(cust),
        vec![line_item(&f, 1_000, 600_000)],
        vec![on_account(600_000)],
    );
    let entry = entry_of(&f.t, "SALE", inv.invoice.id);

    let res = f.t.app.customer_note_post(
        &f.owner,
        note(
            "cn-a",
            CustomerNoteKind::Credit,
            cust,
            vec![note_line("Discount given", 100_000, None, Some(entry))],
        ),
    );
    let posted = res.unwrap().note;
    assert!(posted.number.starts_with("CN-"), "number {}", posted.number);
    assert_eq!(posted.kind, "CREDIT");
    assert_eq!(posted.source, "MANUAL");
    assert_eq!(posted.total, 100_000);
    assert_eq!(posted.allocated_total, 100_000, "allocated to the invoice");
    assert_eq!(
        posted.lines[0].gl_account_id,
        posting_account(&f, "DISCOUNT.ALLOWED")
    );
    assert_eq!(
        posted.lines[0].doc_no.as_deref(),
        inv.invoice.number.as_deref()
    );

    assert_eq!(
        balance(&f.t, cust),
        500_000,
        "the balance falls by the note"
    );
    assert_eq!(
        open_of(&f, cust, inv.invoice.id),
        500_000,
        "the invoice is 5 000 open"
    );
    let discount = posting_account(&f, "DISCOUNT.ALLOWED");
    let ar = posting_account(&f, "CUSTOMER_NOTE.AR");
    assert_eq!(
        journal_net(&f, &posted.number, discount),
        100_000,
        "Dr discount allowed"
    );
    assert_eq!(
        journal_net(&f, &posted.number, ar),
        -100_000,
        "Cr receivables"
    );
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after a credit note");
}

#[test]
fn f10_fr_030_credit_note_without_an_invoice_stays_on_account_as_a_credit() {
    let f = fx();
    let cust = account_customer(&f, "CN-B", 10_000_000);
    let discount = posting_account(&f, "DISCOUNT.ALLOWED");
    let res = f.t.app.customer_note_post(
        &f.owner,
        note(
            "cn-b",
            CustomerNoteKind::Credit,
            cust,
            vec![note_line("Goodwill", 25_000, Some(discount), None)],
        ),
    );
    let posted = res.unwrap().note;
    assert_eq!(posted.allocated_total, 0);
    assert_eq!(
        balance(&f.t, cust),
        -25_000,
        "an advance-like credit on account"
    );
    let ledger_type: String = f.t.sql(|c| {
        c.query_row(
            "SELECT doc_type FROM ar_entries WHERE doc_id = (SELECT id FROM customer_notes WHERE number = ?1) AND doc_type LIKE 'CUSTOMER%'",
            [&posted.number],
            |r| r.get(0),
        )
    });
    assert_eq!(ledger_type, "CUSTOMER_CREDIT_NOTE");
    assert_integrity(&f.t.db).expect("IC-3 after an unallocated credit note");
}

#[test]
fn f10_fr_030_debit_note_raises_the_balance_with_a_due_date_and_credits_the_chosen_account() {
    let f = fx();
    let cust = account_customer(&f, "DN-A", 10_000_000);
    let other = posting_account(&f, "DISCOUNT.RECEIVED");
    let res = f.t.app.customer_note_post(
        &f.owner,
        note(
            "dn-a",
            CustomerNoteKind::Debit,
            cust,
            vec![note_line("Late fee", 20_000, Some(other), None)],
        ),
    );
    let posted = res.unwrap().note;
    assert!(posted.number.starts_with("DN-"), "number {}", posted.number);
    assert_eq!(posted.kind, "DEBIT");
    assert_eq!(
        posted.allocated_total, 0,
        "a debit note takes no allocation"
    );
    assert_eq!(balance(&f.t, cust), 20_000);

    // F10-BR-002: due = document date + the customer's credit days (30 here).
    let due: String = f.t.sql(|c| {
        c.query_row(
            "SELECT due_date FROM ar_entries WHERE doc_type = 'CUSTOMER_DEBIT_NOTE' AND doc_no = ?1",
            [&posted.number],
            |r| r.get(0),
        )
    });
    assert_eq!(due, "2027-01-14", "2026-12-15 + 30 days");

    let ar = posting_account(&f, "CUSTOMER_NOTE.AR");
    assert_eq!(
        journal_net(&f, &posted.number, ar),
        20_000,
        "Dr receivables"
    );
    assert_eq!(
        journal_net(&f, &posted.number, other),
        -20_000,
        "Cr the chosen account"
    );
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after a debit note");
}

#[test]
fn f10_fr_030_a_control_or_inactive_account_on_a_line_is_refused() {
    let f = fx();
    let cust = account_customer(&f, "CN-C", 10_000_000);
    let ar = posting_account(&f, "CUSTOMER_NOTE.AR");
    let err =
        f.t.app
            .customer_note_post(
                &f.owner,
                note(
                    "cn-c-ctl",
                    CustomerNoteKind::Credit,
                    cust,
                    vec![note_line("On the control account", 1_000, Some(ar), None)],
                ),
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(
        err.details.as_ref().unwrap()["errors"][0]["code"],
        "ACCOUNT"
    );
    assert_eq!(
        count(&f, "SELECT COUNT(*) FROM customer_notes"),
        0,
        "nothing written"
    );
    assert_eq!(balance(&f.t, cust), 0);
}

#[test]
fn f10_fr_030_a_debit_note_line_needs_an_account_and_a_credit_note_cannot_exceed_the_invoice() {
    let f = fx();
    let cust = account_customer(&f, "CN-D", 10_000_000);
    let inv = sell(
        &f,
        &f.cashier,
        "cn-d-inv",
        Some(cust),
        vec![line_item(&f, 1_000, 300_000)],
        vec![on_account(300_000)],
    );
    let entry = entry_of(&f.t, "SALE", inv.invoice.id);
    let no_account =
        f.t.app
            .customer_note_post(
                &f.owner,
                note(
                    "dn-d-none",
                    CustomerNoteKind::Debit,
                    cust,
                    vec![note_line("Charge", 1_000, None, None)],
                ),
            )
            .unwrap_err();
    assert_eq!(no_account.code, ErrorCode::Validation);

    let over =
        f.t.app
            .customer_note_post(
                &f.owner,
                note(
                    "cn-d-over",
                    CustomerNoteKind::Credit,
                    cust,
                    vec![note_line("Too much", 300_001, None, Some(entry))],
                ),
            )
            .unwrap_err();
    assert_eq!(over.code, ErrorCode::Validation);
    assert_eq!(
        over.details.as_ref().unwrap()["errors"][0]["code"],
        "EXCEEDS_OPEN"
    );
    assert_eq!(
        open_of(&f, cust, inv.invoice.id),
        300_000,
        "the invoice is untouched"
    );
    assert_integrity(&f.t.db).expect("IC-3 after refusals");
}

#[test]
fn f10_fr_030_a_cashier_cannot_post_a_note() {
    let f = fx();
    let cust = account_customer(&f, "CN-E", 10_000_000);
    let discount = posting_account(&f, "DISCOUNT.ALLOWED");
    let err =
        f.t.app
            .customer_note_post(
                &f.cashier,
                note(
                    "cn-e",
                    CustomerNoteKind::Credit,
                    cust,
                    vec![note_line("Denied", 1_000, Some(discount), None)],
                ),
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
    assert_eq!(count(&f, "SELECT COUNT(*) FROM customer_notes"), 0);
}

#[test]
fn f10_br_customer_note_with_the_same_key_posts_once() {
    let f = fx();
    let cust = account_customer(&f, "CN-F", 10_000_000);
    let discount = posting_account(&f, "DISCOUNT.ALLOWED");
    let req = note(
        "cn-f-once",
        CustomerNoteKind::Credit,
        cust,
        vec![note_line("Once", 4_000, Some(discount), None)],
    );
    let first =
        f.t.app
            .customer_note_post(&f.owner, req.clone())
            .unwrap()
            .note;
    let second = f.t.app.customer_note_post(&f.owner, req).unwrap().note;
    assert_eq!(
        first.number, second.number,
        "the retry returns the same note"
    );
    assert_eq!(count(&f, "SELECT COUNT(*) FROM customer_notes"), 1);
    assert_eq!(balance(&f.t, cust), -4_000, "posted once");
    assert_integrity(&f.t.db).expect("IC-3 after an idempotent retry");
}

#[test]
fn f10_fr_030_a_note_in_a_closed_period_is_refused_and_writes_nothing() {
    let f = fx();
    let cust = account_customer(&f, "CN-G", 10_000_000);
    let discount = posting_account(&f, "DISCOUNT.ALLOWED");
    let december = december_period(&f);
    f.t.app
        .periods_close(
            &f.owner,
            PeriodCloseRequest {
                period_id: december,
                acknowledged_warnings: vec![],
            },
        )
        .expect("December closes");
    let mut req = note(
        "cn-g-closed",
        CustomerNoteKind::Credit,
        cust,
        vec![note_line("Closed", 1_000, Some(discount), None)],
    );
    req.business_date = Some("2026-12-05".into());
    let before = count(&f, "SELECT COUNT(*) FROM journal_entries");
    let err = f.t.app.customer_note_post(&f.owner, req).unwrap_err();
    assert_eq!(err.code, ErrorCode::PeriodClosed);
    assert_eq!(
        count(&f, "SELECT COUNT(*) FROM customer_notes"),
        0,
        "no note number used"
    );
    assert_eq!(count(&f, "SELECT COUNT(*) FROM journal_entries"), before);
    assert_integrity(&f.t.db).expect("IC after a refused closed-period note");
}

// ---------------------------------------------------------------------------
// F10-FR-031 bulk write-off of small balances
// ---------------------------------------------------------------------------

#[test]
fn f10_fr_031_dry_run_lists_only_small_positive_balances_and_posts_nothing() {
    let f = fx();
    let small = account_customer(&f, "WO-S", 10_000_000);
    let big = account_customer(&f, "WO-B", 10_000_000);
    let credit = account_customer(&f, "WO-C", 10_000_000);
    sell(
        &f,
        &f.cashier,
        "wo-s",
        Some(small),
        vec![line_item(&f, 1_000, 80_000)],
        vec![on_account(80_000)],
    );
    sell(
        &f,
        &f.cashier,
        "wo-b",
        Some(big),
        vec![line_item(&f, 1_000, 500_000)],
        vec![on_account(500_000)],
    );
    let discount = posting_account(&f, "DISCOUNT.ALLOWED");
    f.t.app
        .customer_note_post(
            &f.owner,
            note(
                "wo-c-adv",
                CustomerNoteKind::Credit,
                credit,
                vec![note_line("Advance", 3_000, Some(discount), None)],
            ),
        )
        .unwrap();

    let notes_before = count(&f, "SELECT COUNT(*) FROM customer_notes");
    let preview =
        f.t.app
            .ar_write_off(&f.owner, write_off("wo-dry", 100_000, vec![], true))
            .unwrap();
    assert!(!preview.posted);
    assert_eq!(preview.rows.len(), 1, "only the small balance is eligible");
    assert_eq!(preview.rows[0].customer_id, small);
    assert_eq!(preview.rows[0].balance, 80_000);
    assert_eq!(preview.rows[0].amount, 80_000);
    assert!(preview.rows[0].note_number.is_none());
    assert_eq!(preview.total, 80_000);
    assert_eq!(
        count(&f, "SELECT COUNT(*) FROM customer_notes"),
        notes_before,
        "a dry run posts nothing"
    );
    assert_eq!(balance(&f.t, small), 80_000);
    assert_integrity(&f.t.db).expect("IC-3 after a dry run");
}

#[test]
fn f10_fr_031_write_off_posts_a_credit_note_to_bad_debts_and_settles_the_oldest_invoices() {
    let f = fx();
    let cust = account_customer(&f, "WO-A", 10_000_000);
    let old = sell(
        &f,
        &f.cashier,
        "wo-a-1",
        Some(cust),
        vec![line_item(&f, 1_000, 50_000)],
        vec![on_account(50_000)],
    );
    let new = sell(
        &f,
        &f.cashier,
        "wo-a-2",
        Some(cust),
        vec![line_item(&f, 1_000, 30_000)],
        vec![on_account(30_000)],
    );

    let done =
        f.t.app
            .ar_write_off(&f.owner, write_off("wo-a", 100_000, vec![cust], false))
            .unwrap();
    assert!(done.posted);
    assert_eq!(done.rows.len(), 1);
    assert_eq!(done.total, 80_000);
    let number = done.rows[0].note_number.clone().expect("a note number");
    assert!(number.starts_with("CN-"), "{number}");

    assert_eq!(balance(&f.t, cust), 0, "the balance is written off");
    assert_eq!(
        open_of(&f, cust, old.invoice.id),
        0,
        "the oldest invoice is settled first"
    );
    assert_eq!(open_of(&f, cust, new.invoice.id), 0, "then the next");

    let bad_debts = posting_account(&f, "BAD_DEBT");
    let ar = posting_account(&f, "CUSTOMER_NOTE.AR");
    assert_eq!(journal_net(&f, &number, bad_debts), 80_000, "Dr Bad debts");
    assert_eq!(journal_net(&f, &number, ar), -80_000, "Cr receivables");
    let source: String = f.t.sql(|c| {
        c.query_row(
            "SELECT source FROM customer_notes WHERE number = ?1",
            [&number],
            |r| r.get(0),
        )
    });
    assert_eq!(source, "WRITE_OFF");
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after a write-off");
}

#[test]
fn f10_fr_031_write_off_nets_an_advance_and_leaves_it_on_account() {
    let f = fx();
    let cust = account_customer(&f, "WO-N", 10_000_000);
    let inv = sell(
        &f,
        &f.cashier,
        "wo-n",
        Some(cust),
        vec![line_item(&f, 1_000, 80_000)],
        vec![on_account(80_000)],
    );
    let discount = posting_account(&f, "DISCOUNT.ALLOWED");
    f.t.app
        .customer_note_post(
            &f.owner,
            note(
                "wo-n-adv",
                CustomerNoteKind::Credit,
                cust,
                vec![note_line("Advance", 30_000, Some(discount), None)],
            ),
        )
        .unwrap();
    assert_eq!(balance(&f.t, cust), 50_000, "80 000 less the 30 000 credit");

    let done =
        f.t.app
            .ar_write_off(&f.owner, write_off("wo-n-w", 100_000, vec![cust], false))
            .unwrap();
    assert_eq!(done.total, 50_000, "the net balance is written off");
    assert_eq!(balance(&f.t, cust), 0);
    assert_eq!(
        open_of(&f, cust, inv.invoice.id),
        30_000,
        "the rest of the invoice stays open"
    );
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after a netted write-off");
}

#[test]
fn f10_fr_031_write_off_needs_its_own_permission_and_a_sane_threshold() {
    let f = fx();
    let cust = account_customer(&f, "WO-P", 10_000_000);
    sell(
        &f,
        &f.cashier,
        "wo-p",
        Some(cust),
        vec![line_item(&f, 1_000, 10_000)],
        vec![on_account(10_000)],
    );
    // The Accountant may post notes (receivables.adjust) but not write off (receivables.write_off).
    f.t.create_user(&f.owner, "ACC1", "ACCOUNTANT", "3333");
    let accountant = f.t.login("ACC1", "3333").unwrap();
    let denied =
        f.t.app
            .ar_write_off(&accountant, write_off("wo-p-acc", 100_000, vec![], false))
            .unwrap_err();
    assert_eq!(denied.code, ErrorCode::Forbidden);
    let cashier =
        f.t.app
            .ar_write_off(&f.cashier, write_off("wo-p-cash", 100_000, vec![], true))
            .unwrap_err();
    assert_eq!(cashier.code, ErrorCode::Forbidden);

    let negative =
        f.t.app
            .ar_write_off(&f.owner, write_off("wo-p-neg", -1, vec![], true))
            .unwrap_err();
    assert_eq!(negative.code, ErrorCode::Validation);
    assert_eq!(balance(&f.t, cust), 10_000, "nothing written off");
    assert_eq!(count(&f, "SELECT COUNT(*) FROM customer_notes"), 0);
}

#[test]
fn f10_fr_031_write_off_with_the_same_key_posts_once() {
    let f = fx();
    let cust = account_customer(&f, "WO-I", 10_000_000);
    sell(
        &f,
        &f.cashier,
        "wo-i",
        Some(cust),
        vec![line_item(&f, 1_000, 20_000)],
        vec![on_account(20_000)],
    );
    let req = write_off("wo-i-key", 100_000, vec![cust], false);
    let first = f.t.app.ar_write_off(&f.owner, req.clone()).unwrap();
    let second = f.t.app.ar_write_off(&f.owner, req).unwrap();
    assert_eq!(first.rows[0].note_number, second.rows[0].note_number);
    assert_eq!(count(&f, "SELECT COUNT(*) FROM customer_notes"), 1);
    assert_integrity(&f.t.db).expect("IC-3 after an idempotent write-off");
}

// ---------------------------------------------------------------------------
// F10-FR-004 customer card
// ---------------------------------------------------------------------------

#[test]
fn f10_fr_004_card_shows_balance_credit_available_open_items_ledger_and_items_bought() {
    let f = fx();
    let cust = account_customer(&f, "CARD-A", 1_000_000);
    let inv = sell(
        &f,
        &f.cashier,
        "card-a",
        Some(cust),
        vec![line_item(&f, 1_000, 250_000)],
        vec![on_account(250_000)],
    );
    let c = card(&f, cust);
    assert_eq!(c.balance, 250_000);
    assert_eq!(c.overdue, 0, "not yet due");
    assert_eq!(c.credit_available, 750_000, "limit less the balance");
    assert_eq!(c.as_of, "2026-12-15");
    assert_eq!(c.open_items.len(), 1);
    assert_eq!(c.open_items[0].open_amount, 250_000);
    assert_eq!(c.open_items[0].status, "OPEN");
    assert_eq!(c.ledger.len(), 1);
    assert_eq!(c.ledger[0].balance, 250_000);
    assert_eq!(
        c.last_invoice.as_ref().map(|d| d.number.clone()),
        inv.invoice.number.clone()
    );
    assert!(c.last_receipt.is_none());
    assert_eq!(c.items_bought.len(), 1);
    assert_eq!(c.items_bought[0].qty, 1_000);
    assert_eq!(c.items_bought[0].last_unit_price, 250_000);
    assert_eq!(c.items_bought[0].times, 1);
    assert!(c.cheques_held.is_empty());
    assert_eq!(c.cheques_held_total, 0);
    assert_integrity(&f.t.db).expect("IC-3 after reading a card");
}

#[test]
fn f10_fr_004_card_reports_overdue_debits_and_the_cheques_held() {
    let f = fx();
    let cust = account_customer(&f, "CARD-B", 0);
    // A debit note dated long ago is past its due date (credit days 30).
    let mut old = note(
        "card-b-dn",
        CustomerNoteKind::Debit,
        cust,
        vec![note_line(
            "Old charge",
            40_000,
            Some(posting_account(&f, "DISCOUNT.RECEIVED")),
            None,
        )],
    );
    old.business_date = Some("2026-10-01".into());
    f.t.app.customer_note_post(&f.owner, old).unwrap();
    // A cheque from the customer, received on the day (F10-FR-020).
    let bank: i64 =
        f.t.sql(|c| c.query_row("SELECT id FROM banks ORDER BY id LIMIT 1", [], |r| r.get(0)));
    f.t.app
        .receipt_post(
            &f.cashier,
            ReceiptRequest {
                client_request_id: "card-b-rc".into(),
                customer_id: cust,
                business_date: None,
                tenders: vec![ReceiptTenderInput {
                    kind: ReceiptTenderKind::Cheque,
                    amount: 15_000,
                    reference: None,
                    cheque: Some(SalesChequeInput {
                        bank_id: bank,
                        branch: "Main".into(),
                        cheque_no: "CARD-1".into(),
                        cheque_date: "2026-12-10".into(),
                    }),
                }],
                allocations: vec![],
                auto_allocate: false,
                advance_amount: None,
                acknowledged_warnings: vec![],
                notes: None,
            },
        )
        .unwrap();

    let c = card(&f, cust);
    assert_eq!(
        c.overdue, 40_000,
        "the old debit note is overdue; the cheque is an advance"
    );
    assert_eq!(c.cheques_held.len(), 1);
    assert_eq!(c.cheques_held[0].cheque_no, "CARD-1");
    assert_eq!(c.cheques_held[0].amount, 15_000);
    assert_eq!(c.cheques_held_total, 15_000);
    assert_eq!(c.balance, 40_000 - 15_000);
    assert_eq!(c.ledger.last().map(|l| l.balance), Some(25_000));
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after a card with overdue items");
}

#[test]
fn f10_fr_004_card_needs_a_receivables_permission() {
    let f = fx();
    let cust = account_customer(&f, "CARD-C", 0);
    f.t.create_user(&f.owner, "STORE2", "STOREKEEPER", "4444");
    let storekeeper = f.t.login("STORE2", "4444").unwrap();
    let err =
        f.t.app
            .customers_card(&storekeeper, CustomerIdRequest { id: cust })
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

/// A sale line: `qty` thousandths of the labour item at `price` cents.
fn line_item(f: &Fx, qty: i64, price: i64) -> sl_contract::dto::SalesLineInput {
    line_for(f.labour, qty, price)
}

fn line_for(item: i64, qty: i64, price: i64) -> sl_contract::dto::SalesLineInput {
    common::line(item, qty, price)
}

/// The December 2026 period of the seeded fiscal year.
fn december_period(f: &Fx) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= '2026-12-01' AND end_date >= '2026-12-01'",
            [],
            |r| r.get(0),
        )
    })
}

#[test]
fn f10_ac_006_opening_balance_as_a_debit_note_to_account_3900() {
    let f = fx();
    let cust = account_customer(&f, "DN-OPEN", 0);
    let equity: i64 = f.t.sql(|c| {
        c.query_row("SELECT id FROM gl_accounts WHERE code = '3900'", [], |r| {
            r.get(0)
        })
    });
    let posted =
        f.t.app
            .customer_note_post(
                &f.owner,
                note(
                    "dn-open",
                    CustomerNoteKind::Debit,
                    cust,
                    vec![note_line("Opening balance", 500_000, Some(equity), None)],
                ),
            )
            .unwrap()
            .note;
    assert_eq!(balance(&f.t, cust), 500_000);
    let ar = posting_account(&f, "CUSTOMER_NOTE.AR");
    assert_eq!(
        journal_net(&f, &posted.number, ar),
        500_000,
        "Dr receivables control"
    );
    assert_eq!(
        journal_net(&f, &posted.number, equity),
        -500_000,
        "Cr 3900 Opening balance equity"
    );
    assert_integrity(&f.t.db).expect("IC-3 after an opening balance");
}
