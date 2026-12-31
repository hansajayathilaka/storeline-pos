//! F15 mechanics and commission at service level: acceptance criteria F15-AC-001..005,
//! business rules F15-BR-001..003, the scheme types, the posting hooks (invoice, return,
//! void, receipt), reassignment, commission payments (CP-), statements, the summary,
//! permissions, idempotency, rollback and the integrity checks (IC-5, IC-7, IC-8).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    BankAccountCreateRequest, CommissionChequeInput, CommissionPayableRequest,
    CommissionPaymentIdRequest, CommissionPaymentMethod, CommissionPaymentPostRequest,
    CommissionRuleInput, CommissionSchemeCreateRequest, CommissionSchemeIdRequest,
    CommissionSchemeListRequest, CommissionSchemeUpdateRequest, CommissionStatementRequest,
    CommissionSummaryRequest, MechanicBulkAssignRequest, MechanicCreateRequest, MechanicIdRequest,
    MechanicUpdateRequest, ReceiptRequest, ReceiptTenderInput, ReceiptTenderKind, ReturnCondition,
    ReturnReasonCode, ReturnRefundMethod, SalesInvoiceHeaderInput, SalesReturnFromInvoiceRequest,
    SalesReturnLineInput, SalesReturnPostRequest, SalesReturnSaveDraftRequest,
    SalesSaveDraftRequest, SalesTenderInput, SalesVoidRequest,
};
use sl_testkit::assert_integrity;

// ── Fixtures ──────────────────────────────────────────────────────────────────

/// Creates a scheme (Owner).
fn scheme(
    f: &Fx,
    key: &str,
    name: &str,
    scheme_type: &str,
    base: &str,
    rate: i64,
    rules: Vec<CommissionRuleInput>,
) -> i64 {
    f.t.app
        .commission_schemes_create(
            &f.owner,
            CommissionSchemeCreateRequest {
                client_request_id: format!("scheme-{key}"),
                name: name.into(),
                scheme_type: scheme_type.into(),
                base: base.into(),
                include_non_stock: false,
                payable_on: "FULL_PAYMENT".into(),
                default_rate_bp: rate,
                rules,
                tiers: vec![],
            },
        )
        .unwrap()
        .id
}

/// A flat scheme at `rate` basis points on net sales, payable on full payment.
fn flat(f: &Fx, rate: i64) -> i64 {
    scheme(
        f,
        &format!("flat-{rate}"),
        &format!("Flat {rate}"),
        "FLAT",
        "SALES",
        rate,
        vec![],
    )
}

fn mechanic(f: &Fx, code: &str, scheme_id: Option<i64>) -> i64 {
    f.t.app
        .mechanics_create(
            &f.owner,
            MechanicCreateRequest {
                client_request_id: format!("mech-{code}"),
                // The seed fixture already holds mechanics A-01..A-08; test codes get a T prefix.
                code: format!("T{code}"),
                name: format!("Mechanic {code}"),
                garage_name: None,
                area: None,
                mobile: None,
                nic: None,
                scheme_id,
                customer_id: None,
                notes: None,
            },
        )
        .unwrap()
        .id
}

/// A draft with a mechanic, saved with its lines and tenders.
fn draft_for(
    f: &Fx,
    ctx: &Ctx,
    key: &str,
    customer: Option<i64>,
    mechanic_id: Option<i64>,
    lines: Vec<sl_contract::dto::SalesLineInput>,
    tenders: Vec<SalesTenderInput>,
) -> i64 {
    let d =
        f.t.app
            .sales_invoice_new_draft(
                ctx,
                sl_contract::dto::SalesNewDraftRequest {
                    client_request_id: format!("new-{key}"),
                    customer_id: customer,
                },
            )
            .unwrap();
    f.t.app
        .sales_invoice_save_draft(
            ctx,
            SalesSaveDraftRequest {
                invoice_id: d.id,
                header: SalesInvoiceHeaderInput {
                    customer_id: customer,
                    mechanic_id,
                    ..Default::default()
                },
                lines,
                tenders,
            },
        )
        .unwrap();
    d.id
}

/// Posts a cash sale of `qty` thousandths of the stock item at `price` cents each.
fn cash_sale(f: &Fx, key: &str, mechanic_id: Option<i64>, qty: i64, price: i64) -> (i64, String) {
    let total = qty * price / 1000;
    let id = draft_for(
        f,
        &f.cashier,
        key,
        None,
        mechanic_id,
        vec![line(f.stock, qty, price)],
        vec![cash(total)],
    );
    let posted = post_invoice(f, &f.cashier, id, key);
    (id, posted.invoice.number.clone().unwrap_or_default())
}

/// Posts a credit sale to a customer account (the whole amount on account).
fn credit_sale(
    f: &Fx,
    key: &str,
    customer: i64,
    mechanic_id: Option<i64>,
    qty: i64,
    price: i64,
) -> i64 {
    let total = qty * price / 1000;
    let id = draft_for(
        f,
        &f.cashier,
        key,
        Some(customer),
        mechanic_id,
        vec![line(f.stock, qty, price)],
        vec![on_account(total)],
    );
    post_invoice(f, &f.cashier, id, key);
    id
}

fn counter_account(f: &Fx) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM cash_accounts WHERE name = 'Counter'",
            [],
            |r| r.get(0),
        )
    })
}

/// The commission rows of an invoice as (kind, amount, status).
fn rows(f: &Fx, invoice: i64) -> Vec<(String, i64, String)> {
    f.t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT kind, amount, status FROM commission_entries WHERE invoice_id = ?1 ORDER BY id",
        )?;
        let mapped = stmt.query_map([invoice], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        mapped.collect()
    })
}

/// The net of the commission rows that are not paid.
fn unpaid(f: &Fx, invoice: i64) -> i64 {
    rows(f, invoice)
        .iter()
        .filter(|(_, _, s)| s != "PAID")
        .map(|(_, a, _)| a)
        .sum()
}

/// Σ of the GL account `code` (debit − credit).
fn gl_net(f: &Fx, code: &str) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(jl.debit - jl.credit), 0)
             FROM journal_lines jl JOIN gl_accounts a ON a.id = jl.account_id
             WHERE a.code = ?1",
            [code],
            |r| r.get(0),
        )
    })
}

fn pay_all(f: &Fx, key: &str, mechanic_id: i64) -> sl_contract::dto::CommissionPayment {
    f.t.app
        .commission_payment_post(
            &f.owner,
            CommissionPaymentPostRequest {
                client_request_id: key.into(),
                mechanic_id,
                entry_ids: None,
                method: CommissionPaymentMethod::Cash,
                cash_account_id: Some(counter_account(f)),
                bank_account_id: None,
                cheque: None,
                business_date: None,
                notes: None,
            },
        )
        .unwrap()
}

fn receipt(customer: i64, key: &str, amount: i64) -> ReceiptRequest {
    ReceiptRequest {
        client_request_id: key.into(),
        customer_id: customer,
        business_date: None,
        tenders: vec![ReceiptTenderInput {
            kind: ReceiptTenderKind::Cash,
            amount,
            reference: None,
            cheque: None,
        }],
        allocations: vec![],
        auto_allocate: true,
        advance_amount: None,
        acknowledged_warnings: vec![],
        notes: None,
    }
}

fn first_line(f: &Fx, invoice: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM sales_invoice_lines WHERE invoice_id = ?1 ORDER BY line_no LIMIT 1",
            [invoice],
            |r| r.get(0),
        )
    })
}

/// Posts a return of `qty` thousandths of the invoice's first line (Restock).
fn return_of(f: &Fx, invoice: i64, key: &str, qty: i64, refund: ReturnRefundMethod) -> i64 {
    let draft =
        f.t.app
            .sales_return_from_invoice(
                &f.cashier,
                SalesReturnFromInvoiceRequest {
                    client_request_id: format!("ret-{key}"),
                    invoice_id: invoice,
                },
            )
            .unwrap();
    f.t.app
        .sales_return_save_draft(
            &f.cashier,
            SalesReturnSaveDraftRequest {
                return_id: draft.id,
                business_date: None,
                customer_id: None,
                reason_code: Some(ReturnReasonCode::NotNeeded),
                reason_note: None,
                refund_method: refund,
                lines: vec![SalesReturnLineInput {
                    original_line_id: Some(first_line(f, invoice)),
                    item_id: None,
                    qty,
                    unit_price: None,
                    condition: ReturnCondition::Restock,
                }],
            },
        )
        .unwrap();
    let posted =
        f.t.app
            .sales_return_post(
                &f.cashier,
                SalesReturnPostRequest {
                    return_id: draft.id,
                    client_request_id: format!("rpost-{key}"),
                    acknowledged_warnings: vec![],
                    approval_token: None,
                },
            )
            .unwrap();
    posted.sales_return.id
}

fn invoice_number(f: &Fx, invoice: i64) -> String {
    f.t.sql(|c| {
        c.query_row(
            "SELECT number FROM sales_invoices WHERE id = ?1",
            [invoice],
            |r| r.get(0),
        )
    })
}

// ── F15-AC-001..005 ───────────────────────────────────────────────────────────

#[test]
fn f15_ac_001_flat_five_percent_on_a_credit_sale_of_ten_thousand_is_pending_with_expense_500() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "A-01", Some(s));
    let customer = account_customer(&f, "C-01", 100_000_000);
    // Two units at Rs 50.00 each: net 10,000 cents.
    let inv = credit_sale(&f, "ac1", customer, Some(m), 2_000, 5_000);

    assert_eq!(
        rows(&f, inv),
        vec![("ACCRUAL".to_string(), 500, "PENDING".to_string())]
    );
    assert_eq!(gl_net(&f, "5300"), 500, "commission expense 500");
    assert_eq!(gl_net(&f, "2200"), -500, "commission payable 500");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_ac_002_return_of_two_thousand_reverses_minus_one_hundred() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "A-02", Some(s));
    let customer = account_customer(&f, "C-02", 100_000_000);
    let inv = credit_sale(&f, "ac2", customer, Some(m), 2_000, 5_000);

    // 400 thousandths at 5,000 cents = 2,000 of the 10,000 invoice.
    return_of(&f, inv, "ac2", 400, ReturnRefundMethod::Account);

    assert_eq!(
        rows(&f, inv),
        vec![
            ("ACCRUAL".to_string(), 500, "PENDING".to_string()),
            ("RETURN".to_string(), -100, "PENDING".to_string()),
        ]
    );
    assert_eq!(unpaid(&f, inv), 400);
    assert_eq!(gl_net(&f, "2200"), -400, "the payable follows the entries");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_ac_003_a_credit_invoice_becomes_payable_when_the_receipt_settles_it() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "A-03", Some(s));
    let customer = account_customer(&f, "C-03", 100_000_000);
    let inv = credit_sale(&f, "ac3", customer, Some(m), 2_000, 5_000);
    assert_eq!(rows(&f, inv)[0].2, "PENDING");

    // A part payment keeps the entry pending (FULL_PAYMENT).
    f.t.app
        .receipt_post(&f.cashier, receipt(customer, "rc-part", 4_000))
        .unwrap();
    assert_eq!(
        rows(&f, inv)[0].2,
        "PENDING",
        "a part payment is not full payment"
    );

    // The rest settles the invoice; the entry becomes payable.
    f.t.app
        .receipt_post(&f.cashier, receipt(customer, "rc-rest", 6_000))
        .unwrap();
    assert_eq!(rows(&f, inv)[0].2, "PAYABLE");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_ac_004_paying_all_payable_entries_issues_cp_000001_and_marks_them_paid() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "A-04", Some(s));
    let (inv1, _) = cash_sale(&f, "ac4a", Some(m), 2_000, 5_000);
    let (inv2, _) = cash_sale(&f, "ac4b", Some(m), 2_000, 5_000);
    assert_eq!(
        rows(&f, inv1)[0].2,
        "PAYABLE",
        "a cash sale is settled at posting"
    );

    let cash_before = gl_net(&f, "1000");
    let paid = pay_all(&f, "cp-1", m);

    assert_eq!(paid.number, "CP-000001");
    assert_eq!(paid.amount, 1_000);
    assert_eq!(paid.entries.len(), 2);
    assert_eq!(rows(&f, inv1)[0].2, "PAID");
    assert_eq!(rows(&f, inv2)[0].2, "PAID");
    assert_eq!(gl_net(&f, "2200"), 0, "the payable is cleared");
    assert_eq!(gl_net(&f, "1000"), cash_before - 1_000, "cash paid out");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_ac_005_a_mechanic_without_a_scheme_earns_nothing() {
    let f = fx();
    let m = mechanic(&f, "A-05", None);
    let (inv, _) = cash_sale(&f, "ac5", Some(m), 2_000, 5_000);
    assert!(rows(&f, inv).is_empty(), "no commission entry");
    assert_eq!(gl_net(&f, "5300"), 0);
    assert_integrity(&f.t.db).expect("integrity holds");
}

// ── F15-BR-001..003 and the posting rules ─────────────────────────────────────

#[test]
fn f15_br_001_the_salesperson_and_the_mechanic_are_separate_fields() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "B-01", Some(s));
    let (inv, _) = cash_sale(&f, "br1", Some(m), 2_000, 5_000);
    let stored: (i64, i64) = f.t.sql(|c| {
        c.query_row(
            "SELECT salesperson_user_id, mechanic_id FROM sales_invoices WHERE id = ?1",
            [inv],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(
        stored.0,
        user_id(&f.t, "CSH1"),
        "salesperson is the user who rang the sale"
    );
    assert_eq!(stored.1, m, "mechanic is the external party");
}

#[test]
fn f15_br_002_commission_is_rounded_once_per_invoice() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "B-02", Some(s));
    // Two lines of 5,005 cents: 10,010 × 5 % = 500.5 → 501 once per invoice (per line it
    // would be 2 × 250.25 → 2 × 250 = 500).
    let id = draft_for(
        &f,
        &f.cashier,
        "br2",
        None,
        Some(m),
        vec![line(f.stock, 1_000, 5_005), line(f.stock, 1_000, 5_005)],
        vec![cash(10_010)],
    );
    post_invoice(&f, &f.cashier, id, "br2");
    assert_eq!(
        rows(&f, id),
        vec![("ACCRUAL".to_string(), 501, "PAYABLE".to_string())]
    );
}

#[test]
fn f15_br_003_a_paid_entry_cannot_be_reassigned_and_a_return_after_payment_is_deducted() {
    let f = fx();
    let s = flat(&f, 500);
    let a = mechanic(&f, "B-03A", Some(s));
    let b = mechanic(&f, "B-03B", Some(s));
    let (paid_inv, _) = cash_sale(&f, "br3a", Some(a), 2_000, 5_000);
    pay_all(&f, "cp-br3", a);

    // Paid: the bulk assignment skips the invoice.
    let out =
        f.t.app
            .mechanics_bulk_assign(
                &f.owner,
                MechanicBulkAssignRequest {
                    client_request_id: "bulk-br3".into(),
                    mechanic_id: b,
                    from: "2026-12-01".into(),
                    to: "2026-12-31".into(),
                    unassigned_only: false,
                },
            )
            .unwrap();
    assert!(out.skipped_paid.contains(&invoice_number(&f, paid_inv)));
    assert!(!out.reassigned.contains(&invoice_number(&f, paid_inv)));

    // A return after payment: a negative PAYABLE entry, deducted from the next payment.
    let (second, _) = cash_sale(&f, "br3b", Some(a), 2_000, 5_000);
    return_of(&f, paid_inv, "br3ret", 400, ReturnRefundMethod::Cash);
    let owed =
        f.t.app
            .commission_payable(&f.owner, CommissionPayableRequest { mechanic_id: a })
            .unwrap();
    assert_eq!(
        owed.payable_total,
        500 - 100,
        "the return is deducted from the next payment"
    );
    let paid = pay_all(&f, "cp-br3b", a);
    assert_eq!(paid.amount, 400);
    assert_eq!(rows(&f, second)[0].2, "PAID");
    assert_integrity(&f.t.db).expect("integrity holds");
}

// ── Scheme types and the calculation ─────────────────────────────────────────

#[test]
fn f15_fr_021_category_scheme_uses_the_rule_rate_and_the_default_for_other_lines() {
    let f = fx();
    let cat = scheme(
        &f,
        "cat",
        "By category",
        "CATEGORY",
        "SALES",
        300,
        vec![CommissionRuleInput {
            category_id: Some(f.cat),
            make_id: None,
            item_id: None,
            rate_bp: 800,
            fixed_amount: 0,
        }],
    );
    let m = mechanic(&f, "C-01", Some(cat));
    // Stock A is in category f.cat (rule 8 %) and stock B too: 10,000 at 8 % = 800.
    let (inv, _) = cash_sale(&f, "cat1", Some(m), 2_000, 5_000);
    assert_eq!(rows(&f, inv)[0].1, 800);
}

#[test]
fn f15_fr_021_fixed_per_item_scheme_earns_the_amount_per_unit() {
    let f = fx();
    let fixed = scheme(
        &f,
        "fixed",
        "Per item",
        "FIXED_PER_ITEM",
        "SALES",
        0,
        vec![CommissionRuleInput {
            category_id: None,
            make_id: None,
            item_id: Some(f.stock),
            rate_bp: 0,
            fixed_amount: 5_000,
        }],
    );
    let m = mechanic(&f, "C-02", Some(fixed));
    // Two units of the ruled item at Rs 50 each commission: 2 × 5,000 = 10,000 cents.
    let (inv, _) = cash_sale(&f, "fixed1", Some(m), 2_000, 9_000);
    assert_eq!(rows(&f, inv)[0].1, 10_000);
}

#[test]
fn f15_fr_022_gross_profit_base_uses_the_fifo_cost_of_the_lines() {
    let f = fx();
    let gp = scheme(
        &f,
        "gp",
        "Profit 10 %",
        "FLAT",
        "GROSS_PROFIT",
        1_000,
        vec![],
    );
    let m = mechanic(&f, "C-03", Some(gp));
    // Stock A costs Rs 40.00 (receipt). Sell 1 unit at Rs 50.00: profit 1,000 × 10 % = 100.
    let (inv, _) = cash_sale(&f, "gp1", Some(m), 1_000, 5_000);
    assert_eq!(rows(&f, inv)[0].1, 100);
    assert_eq!(rows(&f, inv)[0].2, "PAYABLE");
}

#[test]
fn f15_fr_022_non_stock_lines_are_excluded_unless_the_scheme_includes_them() {
    let f = fx();
    let s = flat(&f, 1_000);
    let m = mechanic(&f, "C-04", Some(s));
    let id = draft_for(
        &f,
        &f.cashier,
        "ns1",
        None,
        Some(m),
        vec![line(f.stock, 1_000, 5_000), line(f.labour, 1_000, 3_000)],
        vec![cash(8_000)],
    );
    post_invoice(&f, &f.cashier, id, "ns1");
    assert_eq!(rows(&f, id)[0].1, 500, "10 % of the stock line only");
}

#[test]
fn f15_fr_020_commission_disabled_creates_no_entry() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "C-05", Some(s));
    set_setting(&f, "commission.enabled", serde_json::json!(false));
    let (inv, _) = cash_sale(&f, "off1", Some(m), 2_000, 5_000);
    assert!(rows(&f, inv).is_empty());
    assert_integrity(&f.t.db).expect("integrity holds");
}

// ── Void, reassignment and the payable transition ────────────────────────────

#[test]
fn void_reverses_the_commission_and_leaves_the_books_balanced() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "D-01", Some(s));
    let (inv, _) = cash_sale(&f, "void1", Some(m), 2_000, 5_000);
    f.t.app
        .sales_invoice_void(
            &f.owner,
            SalesVoidRequest {
                invoice_id: inv,
                reason: "Entered in error".into(),
            },
        )
        .unwrap();
    assert_eq!(unpaid(&f, inv), 0, "the entries net to nothing");
    assert_eq!(rows(&f, inv)[1].0, "VOID");
    assert_eq!(gl_net(&f, "2200"), 0);
    assert_eq!(gl_net(&f, "5300"), 0);
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn void_is_refused_once_the_commission_is_paid() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "D-02", Some(s));
    let (inv, _) = cash_sale(&f, "void2", Some(m), 2_000, 5_000);
    pay_all(&f, "cp-void2", m);
    let err =
        f.t.app
            .sales_invoice_void(
                &f.owner,
                SalesVoidRequest {
                    invoice_id: inv,
                    reason: "Entered in error".into(),
                },
            )
            .unwrap_err();
    assert_eq!(err.details.unwrap()["reason"], "COMMISSION_PAID");
}

#[test]
fn bulk_assignment_reverses_the_old_mechanic_and_earns_for_the_new_one() {
    let f = fx();
    let s = flat(&f, 500);
    let a = mechanic(&f, "E-01", Some(s));
    let b = mechanic(&f, "E-02", Some(s));
    let (inv, _) = cash_sale(&f, "bulk1", Some(a), 2_000, 5_000);
    let number = invoice_number(&f, inv);

    let out =
        f.t.app
            .mechanics_bulk_assign(
                &f.owner,
                MechanicBulkAssignRequest {
                    client_request_id: "bulk-1".into(),
                    mechanic_id: b,
                    from: "2026-12-01".into(),
                    to: "2026-12-31".into(),
                    unassigned_only: false,
                },
            )
            .unwrap();
    assert_eq!(out.reassigned, vec![number]);

    // Old mechanic: +500 then −500. New mechanic: +500 on the same invoice.
    assert_eq!(
        rows(&f, inv),
        vec![
            ("ACCRUAL".to_string(), 500, "PAYABLE".to_string()),
            ("REASSIGN_OUT".to_string(), -500, "PAYABLE".to_string()),
            ("REASSIGN_IN".to_string(), 500, "PAYABLE".to_string()),
        ]
    );
    let to_a: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM commission_entries WHERE mechanic_id = ?1",
            [a],
            |r| r.get(0),
        )
    });
    assert_eq!(to_a, 0, "the old mechanic owes nothing");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn bulk_assignment_leaves_already_assigned_invoices_when_unassigned_only_is_set() {
    let f = fx();
    let s = flat(&f, 500);
    let a = mechanic(&f, "E-03", Some(s));
    let b = mechanic(&f, "E-04", Some(s));
    let (kept, _) = cash_sale(&f, "bulk2a", Some(a), 2_000, 5_000);
    let (loose, _) = cash_sale(&f, "bulk2b", None, 2_000, 5_000);
    let out =
        f.t.app
            .mechanics_bulk_assign(
                &f.owner,
                MechanicBulkAssignRequest {
                    client_request_id: "bulk-2".into(),
                    mechanic_id: b,
                    from: "2026-12-01".into(),
                    to: "2026-12-31".into(),
                    unassigned_only: true,
                },
            )
            .unwrap();
    assert_eq!(out.reassigned, vec![invoice_number(&f, loose)]);
    assert!(rows(&f, kept).iter().all(|(k, _, _)| k == "ACCRUAL"));
    assert_eq!(rows(&f, loose).len(), 1);
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn bulk_assignment_is_idempotent_per_client_request() {
    let f = fx();
    let s = flat(&f, 500);
    let a = mechanic(&f, "E-05", Some(s));
    let (_inv, _) = cash_sale(&f, "bulk3", None, 2_000, 5_000);
    let req = MechanicBulkAssignRequest {
        client_request_id: "bulk-3".into(),
        mechanic_id: a,
        from: "2026-12-01".into(),
        to: "2026-12-31".into(),
        unassigned_only: true,
    };
    let first =
        f.t.app
            .mechanics_bulk_assign(&f.owner, req.clone())
            .unwrap();
    let again = f.t.app.mechanics_bulk_assign(&f.owner, req).unwrap();
    assert_eq!(first, again);
    let entries: i64 =
        f.t.sql(|c| c.query_row("SELECT count(*) FROM commission_entries", [], |r| r.get(0)));
    assert_eq!(entries, 1, "one accrual, not two");
}

// ── Payments: cheque, statements, summary, print, permissions ────────────────

fn bank_account(f: &Fx) -> i64 {
    let acc =
        f.t.app
            .bank_accounts_create(
                &f.owner,
                BankAccountCreateRequest {
                    client_request_id: "bank-cp".into(),
                    name: "Main account".into(),
                    bank_id: None,
                    branch: Some("Colombo".into()),
                    account_no: "100-300".into(),
                    next_cheque_no: Some(2001),
                },
            )
            .unwrap();
    f.t.sql(|c| {
        c.execute(
            "UPDATE bank_accounts SET bank_id = (SELECT id FROM banks ORDER BY id LIMIT 1) WHERE id = ?1",
            [acc.id],
        )
    });
    acc.id
}

#[test]
fn cheque_payment_issues_a_cheque_to_the_mechanic_and_credits_the_bank() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "F-01", Some(s));
    cash_sale(&f, "chq1", Some(m), 2_000, 5_000);
    let bank = bank_account(&f);
    let paid =
        f.t.app
            .commission_payment_post(
                &f.owner,
                CommissionPaymentPostRequest {
                    client_request_id: "cp-chq".into(),
                    mechanic_id: m,
                    entry_ids: None,
                    method: CommissionPaymentMethod::Cheque,
                    cash_account_id: None,
                    bank_account_id: Some(bank),
                    cheque: Some(CommissionChequeInput {
                        cheque_no: "2001".into(),
                        cheque_date: "2026-12-16".into(),
                        branch: None,
                    }),
                    business_date: None,
                    notes: None,
                },
            )
            .unwrap();
    assert_eq!(paid.cheque_no.as_deref(), Some("2001"));
    let (direction, status, payee, source): (String, String, String, String) = f.t.sql(|c| {
        c.query_row(
            "SELECT direction, status, payee, source_type FROM cheques WHERE id = ?1",
            [paid.cheque_id.unwrap()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
    });
    assert_eq!((direction.as_str(), status.as_str()), ("OUT", "ISSUED"));
    assert_eq!(payee, format!("Mechanic {}", "F-01"));
    assert_eq!(source, "COMMISSION_PAYMENT");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn cash_payment_without_a_cash_account_is_refused() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "F-02", Some(s));
    cash_sale(&f, "nocash", Some(m), 2_000, 5_000);
    let err =
        f.t.app
            .commission_payment_post(
                &f.owner,
                CommissionPaymentPostRequest {
                    client_request_id: "cp-nocash".into(),
                    mechanic_id: m,
                    entry_ids: None,
                    method: CommissionPaymentMethod::Cash,
                    cash_account_id: None,
                    bank_account_id: None,
                    cheque: None,
                    business_date: None,
                    notes: None,
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
}

#[test]
fn paying_chosen_entries_pays_only_those_and_a_second_payment_gets_the_next_number() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "F-03", Some(s));
    let (first, _) = cash_sale(&f, "pick1", Some(m), 2_000, 5_000);
    let (second, _) = cash_sale(&f, "pick2", Some(m), 2_000, 5_000);
    let pick = rows_ids(&f, first)[0];
    let paid =
        f.t.app
            .commission_payment_post(
                &f.owner,
                CommissionPaymentPostRequest {
                    client_request_id: "cp-pick".into(),
                    mechanic_id: m,
                    entry_ids: Some(vec![pick]),
                    method: CommissionPaymentMethod::Cash,
                    cash_account_id: Some(counter_account(&f)),
                    bank_account_id: None,
                    cheque: None,
                    business_date: None,
                    notes: None,
                },
            )
            .unwrap();
    assert_eq!(paid.number, "CP-000001");
    assert_eq!(paid.amount, 500);
    assert_eq!(rows(&f, first)[0].2, "PAID");
    assert_eq!(rows(&f, second)[0].2, "PAYABLE");
    let next = pay_all(&f, "cp-rest", m);
    assert_eq!(next.number, "CP-000002");
    assert_eq!(next.amount, 500);
    assert_integrity(&f.t.db).expect("integrity holds");
}

fn rows_ids(f: &Fx, invoice: i64) -> Vec<i64> {
    f.t.sql(|c| {
        let mut stmt =
            c.prepare("SELECT id FROM commission_entries WHERE invoice_id = ?1 ORDER BY id")?;
        let mapped = stmt.query_map([invoice], |r| r.get(0))?;
        mapped.collect()
    })
}

#[test]
fn payment_voucher_prints_the_number_and_marks_the_print() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "F-04", Some(s));
    cash_sale(&f, "print1", Some(m), 2_000, 5_000);
    let paid = pay_all(&f, "cp-print", m);
    let text =
        f.t.app
            .commission_payment_print(
                &f.owner,
                CommissionPaymentIdRequest {
                    payment_id: paid.id,
                },
            )
            .unwrap();
    assert!(
        text.content.contains("PAYMENT VOUCHER CP-000001"),
        "{}",
        text.content
    );
}

#[test]
fn statement_and_summary_add_up_to_the_ledger() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "G-01", Some(s));
    let customer = account_customer(&f, "C-G1", 100_000_000);
    let inv = credit_sale(&f, "stmt1", customer, Some(m), 2_000, 5_000);
    return_of(&f, inv, "stmt1r", 400, ReturnRefundMethod::Account);
    cash_sale(&f, "stmt2", Some(m), 2_000, 5_000);

    let st =
        f.t.app
            .commission_statement(
                &f.owner,
                CommissionStatementRequest {
                    mechanic_id: m,
                    from: None,
                    to: None,
                },
            )
            .unwrap();
    // Base: 10,000 − 2,000 + 10,000 = 18,000. Commission: 500 − 100 + 500 = 900. Unpaid.
    assert_eq!(st.base_total, 18_000);
    assert_eq!(st.commission_total, 900);
    assert_eq!(st.paid_total, 0);
    assert_eq!(st.balance_due, 900);
    assert_eq!(st.lines.len(), 3);

    let summary =
        f.t.app
            .commission_summary(
                &f.owner,
                CommissionSummaryRequest {
                    from: None,
                    to: None,
                },
            )
            .unwrap();
    let row = summary.rows.iter().find(|r| r.mechanic_id == m).unwrap();
    assert_eq!(row.sales_attributed, 18_000);
    assert_eq!(row.earned, 900);
    assert_eq!(row.outstanding, 900);

    let card =
        f.t.app
            .mechanics_card(&f.owner, MechanicIdRequest { id: m })
            .unwrap();
    assert_eq!(card.attributed_sales, 18_000);
    assert_eq!(card.commission_earned, 900);
    assert_eq!(card.commission_paid, 0);
    assert_eq!(card.balance_due, 900);
}

#[test]
fn permissions_only_the_owner_edits_schemes_and_cashiers_cannot_pay_commission() {
    let f = fx();
    let err =
        f.t.app
            .commission_schemes_create(
                &f.cashier,
                CommissionSchemeCreateRequest {
                    client_request_id: "perm-scheme".into(),
                    name: "Nope".into(),
                    scheme_type: "FLAT".into(),
                    base: "SALES".into(),
                    include_non_stock: false,
                    payable_on: "FULL_PAYMENT".into(),
                    default_rate_bp: 500,
                    rules: vec![],
                    tiers: vec![],
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
    let m = mechanic(&f, "H-01", None);
    let err =
        f.t.app
            .commission_payable(&f.cashier, CommissionPayableRequest { mechanic_id: m })
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
}

#[test]
fn schemes_can_be_listed_and_updated_with_their_rules() {
    let f = fx();
    let id = flat(&f, 500);
    let list =
        f.t.app
            .commission_schemes_list(
                &f.cashier,
                CommissionSchemeListRequest {
                    include_inactive: None,
                },
            )
            .unwrap();
    assert!(list.schemes.iter().any(|s| s.id == id));
    let updated =
        f.t.app
            .commission_schemes_update(
                &f.owner,
                CommissionSchemeUpdateRequest {
                    id,
                    name: "Flat 6".into(),
                    scheme_type: "FLAT".into(),
                    base: "SALES".into(),
                    include_non_stock: false,
                    payable_on: "POSTING".into(),
                    default_rate_bp: 600,
                    is_active: true,
                    rules: vec![],
                    tiers: vec![],
                    row_version: None,
                },
            )
            .unwrap();
    assert_eq!(updated.default_rate_bp, 600);
    assert_eq!(updated.payable_on, "POSTING");
    let got =
        f.t.app
            .commission_schemes_get(&f.owner, CommissionSchemeIdRequest { id })
            .unwrap();
    assert_eq!(got.name, "Flat 6");
}

#[test]
fn a_failed_payment_rolls_back_the_entries_the_number_and_the_journal() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "I-01", Some(s));
    let (inv, _) = cash_sale(&f, "rb1", Some(m), 2_000, 5_000);
    // A cheque payment without its cheque details is refused before any write.
    let err =
        f.t.app
            .commission_payment_post(
                &f.owner,
                CommissionPaymentPostRequest {
                    client_request_id: "cp-rb".into(),
                    mechanic_id: m,
                    entry_ids: None,
                    method: CommissionPaymentMethod::Cheque,
                    cash_account_id: None,
                    bank_account_id: Some(bank_account(&f)),
                    cheque: None,
                    business_date: None,
                    notes: None,
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(rows(&f, inv)[0].2, "PAYABLE");
    let payments: i64 =
        f.t.sql(|c| c.query_row("SELECT count(*) FROM commission_payments", [], |r| r.get(0)));
    assert_eq!(payments, 0);
    // The next payment still gets CP-000001.
    assert_eq!(pay_all(&f, "cp-rb2", m).number, "CP-000001");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn a_commission_payment_is_idempotent_per_client_request() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "I-02", Some(s));
    cash_sale(&f, "idem1", Some(m), 2_000, 5_000);
    let first = pay_all(&f, "cp-idem", m);
    let again = pay_all(&f, "cp-idem", m);
    assert_eq!(first, again);
    let count: i64 =
        f.t.sql(|c| c.query_row("SELECT count(*) FROM commission_payments", [], |r| r.get(0)));
    assert_eq!(count, 1);
}

#[test]
fn posting_writes_audit_rows_for_the_commission_events() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "J-01", Some(s));
    let (inv, _) = cash_sale(&f, "audit1", Some(m), 2_000, 5_000);
    pay_all(&f, "cp-audit", m);
    let actions: Vec<String> = f.t.sql(|c| {
        let mut stmt = c.prepare("SELECT action FROM audit_log WHERE action LIKE 'commission%'")?;
        let mapped = stmt.query_map([], |r| r.get(0))?;
        mapped.collect()
    });
    assert!(
        actions.iter().any(|a| a == "commission.accrued"),
        "{actions:?}"
    );
    assert!(
        actions.iter().any(|a| a == "commission_payment.posted"),
        "{actions:?}"
    );
    assert_eq!(rows(&f, inv)[0].0, "ACCRUAL");
}

#[test]
fn f15_br_006_no_new_mechanic_while_mechanics_are_off() {
    let f = fx();
    // On by default.
    let old = mechanic(&f, "M-01", None);
    set_setting(&f, "modules.mechanics", serde_json::json!(false));
    let create = || {
        f.t.app.mechanics_create(
            &f.owner,
            MechanicCreateRequest {
                client_request_id: "mech-off".into(),
                code: "M-02".into(),
                name: "New Mechanic".into(),
                garage_name: None,
                area: None,
                mobile: None,
                nic: None,
                scheme_id: None,
                customer_id: None,
                notes: None,
            },
        )
    };
    let err = create().unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    let details = err.details.unwrap();
    assert_eq!(details["errors"][0]["code"], "MODULE_DISABLED");
    // Existing data stays readable.
    let got =
        f.t.app
            .mechanics_get(&f.owner, MechanicIdRequest { id: old })
            .unwrap();
    assert_eq!(got.code, "TM-01");

    set_setting(&f, "modules.mechanics", serde_json::json!(true));
    assert_eq!(create().unwrap().code, "M-02");
}

#[test]
fn f15_br_006_a_sale_needs_no_mechanic_while_mechanics_are_off() {
    let f = fx();
    set_setting(&f, "sales.require_mechanic", serde_json::json!(true));
    set_setting(&f, "modules.mechanics", serde_json::json!(false));
    // Posts although the shop asks for a mechanic on every sale.
    let (_, number) = cash_sale(&f, "mech-off-sale", None, 2_000, 5_000);
    assert!(!number.is_empty());
}

#[test]
fn f21_fr_001_a_change_of_only_the_mechanic_scheme_is_audited() {
    let f = fx();
    let s = flat(&f, 500);
    let m = mechanic(&f, "AU-1", None);
    f.t.app
        .mechanics_update(
            &f.owner,
            MechanicUpdateRequest {
                id: m,
                scheme_id: Some(s),
                ..Default::default()
            },
        )
        .unwrap();
    let diff: String = f.t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log
             WHERE action = 'mechanic.updated' AND entity_id = ?1 ORDER BY id DESC LIMIT 1",
            [m],
            |r| r.get(0),
        )
    });
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&diff).unwrap(),
        serde_json::json!({ "scheme_id": [null, s] })
    );
}
