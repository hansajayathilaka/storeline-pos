//! F12 supplier payables at service level: acceptance criteria F12-AC-001..003, the
//! payment reversal, idempotency and the integrity checks after each posting.
//! Money is integer cents (30,000.00 = 3_000_000).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::SupplierIdRequest;
use sl_contract::dto::{
    ApBalancesRequest, ApOpenItemsRequest, BankAccountCreateRequest, BankAccountsListRequest,
    CashAccountsListRequest, GlAccountsListRequest, GrnLineInput, GrnNewDraftRequest,
    GrnPaymentType, GrnPostRequest, GrnPostResponse, GrnSaveDraftRequest, IssuedChequeInput,
    ItemCreateRequest, PaymentAllocationInput, PeriodsSetupRequest, SupplierBillPostRequest,
    SupplierCreateRequest, SupplierLineInput, SupplierNoteKind, SupplierNoteLineInput,
    SupplierNotePostRequest, SupplierPaymentMethod, SupplierPaymentRequest,
    SupplierPaymentReverseRequest,
};
use sl_testkit::{TestApp, assert_integrity};

struct Fx {
    t: TestApp,
    owner: Ctx,
    sk: Ctx,
    mgr: Ctx,
    cat: i64,
    supplier: i64,
}

fn fx() -> Fx {
    let t = TestApp::seeded();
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
    t.create_user(&owner, "SK1", "STOREKEEPER", "1111");
    t.create_user(&owner, "MGR1", "MANAGER", "2222");
    let sk = t.login("SK1", "sk1-pass").unwrap();
    let mgr = t.login("MGR1", "mgr1-pass").unwrap();
    let cat: i64 = t.sql(|c| {
        c.query_row("SELECT id FROM categories ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
    });
    let supplier = t
        .app
        .suppliers_create(
            &owner,
            SupplierCreateRequest {
                client_request_id: "sup-1".into(),
                code: "SUP1".into(),
                name: "Lanka Parts Supply".into(),
                short_name: None,
                address1: None,
                address2: None,
                address3: None,
                city: None,
                contact_person: None,
                mobile: None,
                phone: None,
                email: None,
                terms_days: None,
                bank_name: None,
                bank_account_no: None,
                notes: None,
                tax_status: None,
                tax_no: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .supplier
        .id;
    Fx {
        t,
        owner,
        sk,
        mgr,
        cat,
        supplier,
    }
}

fn new_item(f: &Fx, tag: &str) -> i64 {
    f.t.app
        .items_create(
            &f.owner,
            ItemCreateRequest {
                tax_code_id: None,
                client_request_id: format!("item-{tag}"),
                code: None,
                description: format!("Test part {tag}"),
                category_id: f.cat,
                make_id: None,
                country_id: None,
                unit: "PCS".into(),
                part_no: None,
                barcode: None,
                is_stock: true,
                bin_location: None,
                fitments: vec![],
                selling_price: Some(6_000_000),
                min_price: None,
                margin_bp: None,
                reorder_level: None,
                reorder_qty: None,
                preferred_supplier_id: None,
                notes: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .item
        .id
}

/// A credit GRN for one unit at `cost` cents, dated 2026-12-15, posted.
fn credit_grn(f: &Fx, tag: &str, invoice: &str, cost: i64) -> GrnPostResponse {
    let item = new_item(f, tag);
    let d =
        f.t.app
            .grn_new_draft(
                &f.sk,
                GrnNewDraftRequest {
                    client_request_id: format!("draft-{tag}"),
                    supplier_id: f.supplier,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    f.t.app
        .grn_save_draft(
            &f.sk,
            GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: f.supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some(invoice.into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![GrnLineInput {
                    item_id: item,
                    qty: 1_000,
                    supplier_price: Some(cost),
                    discount_bp: None,
                    margin_bp: None,
                    selling_price: None,
                    update_price: None,
                    label_qty: None,
                }],
                extra_costs: vec![],
            },
        )
        .unwrap();
    f.t.app
        .grn_post(
            &f.mgr,
            GrnPostRequest {
                client_request_id: format!("post-{tag}"),
                grn_id: d.id,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
}

/// A bank account with a bank and cheque numbers from 1001.
fn bank(f: &Fx) -> i64 {
    let acc =
        f.t.app
            .bank_accounts_create(
                &f.owner,
                BankAccountCreateRequest {
                    client_request_id: "bank-1".into(),
                    name: "Main account".into(),
                    bank_id: None,
                    branch: Some("Colombo".into()),
                    account_no: "100-200".into(),
                    next_cheque_no: Some(1001),
                },
            )
            .unwrap();
    // Banks are seeded; the account needs one to issue cheques.
    f.t.sql(|c| {
        c.execute(
            "UPDATE bank_accounts SET bank_id = (SELECT id FROM banks ORDER BY id LIMIT 1) WHERE id = ?1",
            [acc.id],
        )
    });
    acc.id
}

fn cheque_payment(f: &Fx, key: &str, bank_account: i64, amount: i64) -> SupplierPaymentRequest {
    SupplierPaymentRequest {
        client_request_id: key.into(),
        supplier_id: f.supplier,
        business_date: Some("2026-12-15".into()),
        method: SupplierPaymentMethod::Cheque,
        amount,
        cash_account_id: None,
        bank_account_id: Some(bank_account),
        cheque: Some(IssuedChequeInput {
            cheque_no: None,
            cheque_date: "2026-12-15".into(),
            branch: None,
        }),
        allocations: vec![],
        auto_allocate: true,
        confirm_advance: false,
        notes: None,
        acknowledged_warnings: vec![],
    }
}

/// Open amount of the supplier's item for a document number.
fn open_of(f: &Fx, doc_no: &str) -> i64 {
    f.t.app
        .ap_open_items(
            &f.owner,
            ApOpenItemsRequest {
                supplier_id: Some(f.supplier),
                as_of: None,
            },
        )
        .unwrap()
        .items
        .iter()
        .find(|i| i.doc_no == doc_no)
        .map_or(0, |i| i.open_amount)
}

fn payable_balance(f: &Fx) -> i64 {
    f.t.app
        .ap_balances(
            &f.owner,
            ApBalancesRequest {
                include_zero: false,
            },
        )
        .unwrap()
        .rows
        .iter()
        .find(|r| r.supplier_id == f.supplier)
        .map_or(0, |r| r.balance)
}

fn gl_net(f: &Fx, account: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(credit - debit), 0) FROM journal_lines WHERE account_id = ?1",
            [account],
            |r| r.get(0),
        )
    })
}

fn grn_number(f: &Fx, grn: &GrnPostResponse) -> String {
    let _ = f;
    grn.grn.number.clone().expect("posted GRN has a number")
}

// ---------------------------------------------------------------------------
// F12-AC-001: a GRN on 30-day terms is due 30 days after its date and owes 50,000.
// ---------------------------------------------------------------------------

#[test]
fn f12_ac_001_grn_on_30_day_terms_is_due_in_30_days_and_owes_50000() {
    let f = fx();
    let grn = credit_grn(&f, "ac1", "INV-AC1", 5_000_000);
    let number = grn_number(&f, &grn);
    let items =
        f.t.app
            .ap_open_items(
                &f.owner,
                ApOpenItemsRequest {
                    supplier_id: Some(f.supplier),
                    as_of: None,
                },
            )
            .unwrap();
    let item = items
        .items
        .iter()
        .find(|i| i.doc_no == number)
        .expect("GRN item");
    assert_eq!(item.business_date, "2026-12-15");
    assert_eq!(
        item.due_date.as_deref(),
        Some("2027-01-14"),
        "30 days after the GRN date"
    );
    assert_eq!(item.amount, 5_000_000);
    assert_eq!(item.open_amount, 5_000_000);
    assert_eq!(payable_balance(&f), 5_000_000);
    assert_integrity(&f.t.db).expect("integrity after the GRN");
}

// ---------------------------------------------------------------------------
// F12-AC-002: a cheque payment of 30,000 leaves 20,000 open, issues a cheque and credits the bank.
// ---------------------------------------------------------------------------

#[test]
fn f12_ac_002_cheque_payment_of_30000_leaves_20000_open_with_issued_cheque_and_bank_credited() {
    let f = fx();
    let grn = credit_grn(&f, "ac2", "INV-AC2", 5_000_000);
    let number = grn_number(&f, &grn);
    let account = bank(&f);

    let validated =
        f.t.app
            .supplier_payment_validate(&f.owner, cheque_payment(&f, "sp-ac2-v", account, 3_000_000))
            .unwrap();
    assert!(
        validated.errors.is_empty(),
        "no errors: {:?}",
        validated.errors
    );
    assert_eq!(validated.allocated_total, 3_000_000);

    let posted =
        f.t.app
            .supplier_payment_post(&f.owner, cheque_payment(&f, "sp-ac2", account, 3_000_000))
            .unwrap();
    assert!(
        posted.payment.number.starts_with("SP-"),
        "number {}",
        posted.payment.number
    );
    assert_eq!(posted.payment.allocated_total, 3_000_000);
    assert_eq!(posted.payment.advance_amount, 0);
    assert_eq!(posted.payment.cheque_no.as_deref(), Some("1001"));

    assert_eq!(open_of(&f, &number), 2_000_000, "20,000 still open");
    assert_eq!(payable_balance(&f), 2_000_000);

    let cheque =
        f.t.app
            .cheque_get(
                &f.owner,
                sl_contract::dto::ChequeIdRequest {
                    cheque_id: posted.payment.cheque_id.expect("cheque id"),
                },
            )
            .unwrap();
    assert_eq!(cheque.cheque.status, "ISSUED");
    assert_eq!(cheque.cheque.direction, "OUT");
    assert_eq!(cheque.cheque.amount, 3_000_000);

    // The bank's GL account is credited by the payment (Cr bank, Dr payables).
    let bank_gl: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT gl_account_id FROM bank_accounts WHERE id = ?1",
            [account],
            |r| r.get(0),
        )
    });
    assert_eq!(
        gl_net(&f, bank_gl),
        3_000_000,
        "credit-positive: the bank is credited 30,000"
    );
    assert_integrity(&f.t.db).expect("integrity after the cheque payment");
}

// ---------------------------------------------------------------------------
// F12-AC-003: a 5% credit note on the 20,000 open balance allocates 1,000 and books the discount.
// ---------------------------------------------------------------------------

#[test]
fn f12_ac_003_five_percent_credit_note_on_20000_allocates_1000_and_books_discount() {
    let f = fx();
    let grn = credit_grn(&f, "ac3", "INV-AC3", 5_000_000);
    let number = grn_number(&f, &grn);
    let account = bank(&f);
    f.t.app
        .supplier_payment_post(&f.owner, cheque_payment(&f, "sp-ac3", account, 3_000_000))
        .unwrap();
    assert_eq!(open_of(&f, &number), 2_000_000);

    let grn_item =
        f.t.app
            .ap_open_items(
                &f.owner,
                ApOpenItemsRequest {
                    supplier_id: Some(f.supplier),
                    as_of: None,
                },
            )
            .unwrap()
            .items
            .iter()
            .find(|i| i.doc_no == number)
            .map(|i| i.entry_id)
            .expect("GRN item");

    let note =
        f.t.app
            .supplier_note_post(
                &f.owner,
                SupplierNotePostRequest {
                    client_request_id: "scn-ac3".into(),
                    kind: SupplierNoteKind::Credit,
                    supplier_id: f.supplier,
                    business_date: Some("2026-12-15".into()),
                    reason: "Trade discount 5%".into(),
                    lines: vec![SupplierNoteLineInput {
                        description: "5% trade discount".into(),
                        gl_account_id: None,
                        owed_entry_id: Some(grn_item),
                        amount: None,
                        percent_bp: Some(500),
                    }],
                    acknowledged_warnings: vec![],
                },
            )
            .unwrap()
            .note;
    assert!(note.number.starts_with("SCN-"), "number {}", note.number);
    assert_eq!(note.total, 100_000, "5% of 20,000 is 1,000");
    assert_eq!(open_of(&f, &number), 1_900_000, "19,000 still open");
    assert_eq!(payable_balance(&f), 1_900_000);

    // The discount account is credited with 1,000 (Dr payables, Cr discount received).
    let discount = note.lines[0].gl_account_id;
    assert_eq!(gl_net(&f, discount), 100_000);
    assert_integrity(&f.t.db).expect("integrity after the credit note");
}

// ---------------------------------------------------------------------------
// F12-FR-023: reversing a cheque payment restores the invoice and cancels the cheque.
// ---------------------------------------------------------------------------

#[test]
fn f12_fr_023_reversing_a_cheque_payment_restores_the_invoice_and_cancels_the_cheque() {
    let f = fx();
    let grn = credit_grn(&f, "fr23", "INV-FR23", 5_000_000);
    let number = grn_number(&f, &grn);
    let account = bank(&f);
    let paid =
        f.t.app
            .supplier_payment_post(&f.owner, cheque_payment(&f, "sp-fr23", account, 3_000_000))
            .unwrap();
    assert_eq!(open_of(&f, &number), 2_000_000);

    let reversed =
        f.t.app
            .supplier_payment_reverse(
                &f.owner,
                SupplierPaymentReverseRequest {
                    payment_id: paid.payment.id,
                    reason: "Cheque stopped".into(),
                },
            )
            .unwrap();
    assert_eq!(reversed.status, "REVERSED");
    assert_eq!(
        open_of(&f, &number),
        5_000_000,
        "the invoice is owed again in full"
    );
    assert_eq!(payable_balance(&f), 5_000_000);
    let cheque =
        f.t.app
            .cheque_get(
                &f.owner,
                sl_contract::dto::ChequeIdRequest {
                    cheque_id: paid.payment.cheque_id.expect("cheque id"),
                },
            )
            .unwrap();
    assert_eq!(cheque.cheque.status, "CANCELLED");
    assert_integrity(&f.t.db).expect("integrity after the reversal");

    // A second reversal of the same payment is refused.
    let again = f.t.app.supplier_payment_reverse(
        &f.owner,
        SupplierPaymentReverseRequest {
            payment_id: paid.payment.id,
            reason: "Again".into(),
        },
    );
    assert!(
        again.is_err(),
        "a reversed payment cannot be reversed twice"
    );
}

// ---------------------------------------------------------------------------
// Idempotency: the same client_request_id returns the same payment, once.
// ---------------------------------------------------------------------------

#[test]
fn f12_br_idempotent_payment_post_posts_once() {
    let f = fx();
    let _ = credit_grn(&f, "idem", "INV-IDEM", 5_000_000);
    let account = bank(&f);
    let first =
        f.t.app
            .supplier_payment_post(&f.owner, cheque_payment(&f, "sp-idem", account, 1_000_000))
            .unwrap();
    let replay =
        f.t.app
            .supplier_payment_post(&f.owner, cheque_payment(&f, "sp-idem", account, 1_000_000))
            .unwrap();
    assert_eq!(first.payment.id, replay.payment.id);
    let count: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM supplier_payments", [], |r| r.get(0)));
    assert_eq!(count, 1);
    assert_integrity(&f.t.db).expect("integrity after the replay");
}

#[test]
fn f12_fr_020_allocation_over_the_open_amount_is_refused() {
    let f = fx();
    let grn = credit_grn(&f, "over", "INV-OVER", 5_000_000);
    let _ = grn_number(&f, &grn);
    let account = bank(&f);
    let item =
        f.t.app
            .ap_open_items(
                &f.owner,
                ApOpenItemsRequest {
                    supplier_id: Some(f.supplier),
                    as_of: None,
                },
            )
            .unwrap()
            .items[0]
            .entry_id;
    let mut req = cheque_payment(&f, "sp-over", account, 6_000_000);
    req.auto_allocate = false;
    req.allocations = vec![PaymentAllocationInput {
        entry_id: item,
        amount: 6_000_000,
    }];
    let v = f.t.app.supplier_payment_validate(&f.owner, req).unwrap();
    assert!(
        v.errors.iter().any(|e| e.code == "EXCEEDS_OPEN"),
        "errors: {:?}",
        v.errors
    );
}

// ---------------------------------------------------------------------------
// F12-FR-030/031 supplier credit and debit notes, F12-FR-002 supplier card.
// ---------------------------------------------------------------------------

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

/// The open-item id of a GRN, as `ap_open_items` lists it.
fn open_item_id(f: &Fx, doc_no: &str) -> i64 {
    f.t.app
        .ap_open_items(
            &f.owner,
            ApOpenItemsRequest {
                supplier_id: Some(f.supplier),
                as_of: None,
            },
        )
        .unwrap()
        .items
        .iter()
        .find(|i| i.doc_no == doc_no)
        .map(|i| i.entry_id)
        .expect("open item")
}

fn note_line(
    description: &str,
    amount: Option<i64>,
    gl: Option<i64>,
    owed: Option<i64>,
    percent: Option<i64>,
) -> SupplierNoteLineInput {
    SupplierNoteLineInput {
        description: description.into(),
        gl_account_id: gl,
        owed_entry_id: owed,
        amount,
        percent_bp: percent,
    }
}

fn sup_note(
    key: &str,
    kind: SupplierNoteKind,
    supplier: i64,
    date: &str,
    lines: Vec<SupplierNoteLineInput>,
) -> SupplierNotePostRequest {
    SupplierNotePostRequest {
        client_request_id: key.into(),
        kind,
        supplier_id: supplier,
        business_date: Some(date.into()),
        reason: "Supplier note".into(),
        lines,
        acknowledged_warnings: vec![],
    }
}

#[test]
fn f12_fr_030_credit_note_refuses_more_than_the_invoice_and_defaults_to_discount_received() {
    let f = fx();
    let grn = credit_grn(&f, "scn-over", "INV-OVER", 2_000_000);
    let number = grn_number(&f, &grn);
    let item = open_item_id(&f, &number);
    let over =
        f.t.app
            .supplier_note_post(
                &f.owner,
                sup_note(
                    "scn-over",
                    SupplierNoteKind::Credit,
                    f.supplier,
                    "2026-12-15",
                    vec![note_line(
                        "Too much",
                        Some(2_000_001),
                        None,
                        Some(item),
                        None,
                    )],
                ),
            )
            .unwrap_err();
    assert_eq!(over.code, ErrorCode::Validation);
    assert_eq!(open_of(&f, &number), 2_000_000, "the invoice is untouched");

    // Without an invoice the credit is on account, and books Discount received by default.
    let note =
        f.t.app
            .supplier_note_post(
                &f.owner,
                sup_note(
                    "scn-acct",
                    SupplierNoteKind::Credit,
                    f.supplier,
                    "2026-12-15",
                    vec![note_line("Goodwill", Some(50_000), None, None, None)],
                ),
            )
            .unwrap()
            .note;
    assert!(note.number.starts_with("SCN-"));
    assert_eq!(
        note.lines[0].gl_account_id,
        posting_account(&f, "DISCOUNT.RECEIVED")
    );
    assert_eq!(
        payable_balance(&f),
        1_950_000,
        "the credit reduces what is owed"
    );
    assert_integrity(&f.t.db).expect("IC-4 after credit notes");
}

#[test]
fn f12_fr_031_debit_note_raises_the_payable_and_debits_the_chosen_account() {
    let f = fx();
    let charges = posting_account(&f, "BANK.CHARGES");
    let note =
        f.t.app
            .supplier_note_post(
                &f.owner,
                sup_note(
                    "sdn-1",
                    SupplierNoteKind::Debit,
                    f.supplier,
                    "2026-12-15",
                    vec![note_line(
                        "Freight recharge",
                        Some(70_000),
                        Some(charges),
                        None,
                        None,
                    )],
                ),
            )
            .unwrap()
            .note;
    assert!(note.number.starts_with("SDN-"), "number {}", note.number);
    assert_eq!(payable_balance(&f), 70_000);
    assert_eq!(gl_net(&f, charges), -70_000, "Dr the chosen account");
    assert_eq!(
        gl_net(&f, posting_account(&f, "SUPPLIER.PAYABLE")),
        70_000,
        "Cr payables"
    );
    assert_integrity(&f.t.db).expect("IC-4 after a debit note");
}

#[test]
fn f12_fr_002_supplier_card_shows_balance_overdue_open_items_last_documents_and_items() {
    let f = fx();
    let grn = credit_grn(&f, "card", "INV-CARD", 3_000_000);
    let number = grn_number(&f, &grn);
    let card = |ctx: &Ctx| {
        f.t.app
            .suppliers_card(ctx, SupplierIdRequest { id: f.supplier })
    };
    let first = card(&f.owner).unwrap();
    assert_eq!(first.balance, 3_000_000);
    assert_eq!(first.overdue, 0, "the GRN is not yet due");
    assert_eq!(first.open_items.len(), 1);
    assert_eq!(first.open_items[0].doc_no, number);
    assert_eq!(first.open_items[0].open_amount, 3_000_000);
    assert_eq!(
        first.last_grn.as_ref().map(|d| d.number.clone()),
        Some(number.clone())
    );
    assert_eq!(first.items_supplied.len(), 1);
    assert_eq!(first.items_supplied[0].times, 1);
    assert!(first.last_payment.is_none());

    // A debit note dated long ago is past its due date (the supplier terms are shorter).
    f.t.app
        .supplier_note_post(
            &f.owner,
            sup_note(
                "card-sdn",
                SupplierNoteKind::Debit,
                f.supplier,
                "2026-08-01",
                vec![note_line(
                    "Old charge",
                    Some(40_000),
                    Some(posting_account(&f, "BANK.CHARGES")),
                    None,
                    None,
                )],
            ),
        )
        .unwrap();
    assert_eq!(card(&f.owner).unwrap().overdue, 40_000);

    f.t.app
        .supplier_payment_post(&f.owner, cheque_payment(&f, "sp-card", bank(&f), 1_000_000))
        .unwrap();
    let after = card(&f.owner).unwrap();
    assert_eq!(after.balance, 3_000_000 + 40_000 - 1_000_000);
    assert!(
        after
            .last_payment
            .as_ref()
            .is_some_and(|d| d.number.starts_with("SP-")),
        "the last payment is shown"
    );
    assert_eq!(
        after.ledger.len(),
        3,
        "the GRN, the debit note and the payment"
    );
    assert_eq!(after.ledger.last().map(|l| l.balance), Some(2_040_000));
    assert_integrity(&f.t.db).expect("IC-4 after reading the supplier card");

    let denied = card(&f.sk).unwrap_err();
    assert_eq!(
        denied.code,
        ErrorCode::Forbidden,
        "a storekeeper sees no supplier balances"
    );
}

#[test]
fn f12_ac_004_opening_balance_as_a_supplier_bill_to_account_3900() {
    let f = fx();
    // The Manager posts it (payables.adjust, no gl.view), choosing the account from the list.
    let equity =
        f.t.app
            .gl_accounts_list(&f.mgr, GlAccountsListRequest::default())
            .unwrap()
            .accounts
            .iter()
            .find(|a| a.code == "3900")
            .map(|a| a.id)
            .expect("account 3900");
    let bill =
        f.t.app
            .supplier_bill_post(
                &f.mgr,
                SupplierBillPostRequest {
                    client_request_id: "bill-open".into(),
                    supplier_id: f.supplier,
                    supplier_invoice_no: "OPENING".into(),
                    business_date: None,
                    due_date: None,
                    lines: vec![SupplierLineInput {
                        description: "Opening balance".into(),
                        gl_account_id: equity,
                        amount: 800_000,
                    }],
                    notes: None,
                    acknowledged_warnings: vec![],
                },
            )
            .unwrap()
            .bill;
    assert_eq!(bill.total, 800_000);
    assert_eq!(payable_balance(&f), 800_000);
    assert_eq!(
        gl_net(&f, posting_account(&f, "SUPPLIER.PAYABLE")),
        800_000,
        "Cr payables control"
    );
    assert_eq!(gl_net(&f, equity), -800_000, "Dr 3900");
    assert_integrity(&f.t.db).expect("IC-4 after an opening balance");
}

#[test]
fn f16_br_015_account_lists_open_for_the_posting_roles_and_not_for_a_cashier() {
    let f = fx();
    let account = bank(&f);
    // The Manager has payables, receivables and commission rights, but no gl.view.
    let banks =
        f.t.app
            .bank_accounts_list(&f.mgr, BankAccountsListRequest::default())
            .unwrap()
            .bank_accounts;
    assert!(banks.iter().any(|b| b.id == account));
    let cash =
        f.t.app
            .cash_accounts_list(&f.mgr, CashAccountsListRequest::default())
            .unwrap()
            .cash_accounts;
    assert!(!cash.is_empty());

    // A Cashier takes receipts, which choose no account; a Storekeeper has none of the rights.
    f.t.create_user(&f.owner, "CSH1", "CASHIER", "3333");
    let cashier = f.t.login("CSH1", "csh1-pass").unwrap();
    for ctx in [&cashier, &f.sk] {
        let chart =
            f.t.app
                .gl_accounts_list(ctx, GlAccountsListRequest::default());
        assert_eq!(chart.unwrap_err().code, ErrorCode::Forbidden);
        let banks =
            f.t.app
                .bank_accounts_list(ctx, BankAccountsListRequest::default());
        assert_eq!(banks.unwrap_err().code, ErrorCode::Forbidden);
        let cash =
            f.t.app
                .cash_accounts_list(ctx, CashAccountsListRequest::default());
        assert_eq!(cash.unwrap_err().code, ErrorCode::Forbidden);
    }
}
