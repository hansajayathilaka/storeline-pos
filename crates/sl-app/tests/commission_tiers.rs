//! F15 tiered commission and month-end settlement (F15-FR-021, F15-FR-024, F15-FR-025),
//! commission payment reversal (F15-FR-030, F15-BR-003) and set-off against the mechanic's
//! customer account (F15-FR-030), at service level, with the integrity checks.
//!
//! Dates: the test clock starts on 2026-12-15. Commission posted in December is settled
//! after the clock moves into January 2027 (a month must have ended, and the 2027 year is
//! set up for the adjustment's journal).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ArApplyCreditsRequest, CommissionChequeInput, CommissionPayableRequest,
    CommissionPaymentMethod, CommissionPaymentPostRequest, CommissionPaymentReverseRequest,
    CommissionRuleInput, CommissionSchemeCreateRequest, CommissionSchemeIdRequest,
    CommissionTierInput, CommissionTierSettleRequest, CommissionTierSettlement,
    MechanicCreateRequest, PeriodsSetupRequest, ReceiptRequest, ReceiptTenderInput,
    ReceiptTenderKind, SalesInvoiceHeaderInput, SalesNewDraftRequest, SalesSaveDraftRequest,
    SalesTenderInput, SalesVoidRequest,
};
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, assert_integrity};

const JAN_05: &str = "2027-01-05T04:30:00Z";

/// The tier ladder of the tests: up to Rs 10,000 at 2 %; above it, 4 % on the rest, with a
/// Rs 50 bonus once the month is above Rs 10,000.
fn ladder() -> Vec<CommissionTierInput> {
    vec![
        CommissionTierInput {
            from_amount: 0,
            to_amount: Some(1_000_000),
            rate_bp: 200,
            fixed_amount: 0,
        },
        CommissionTierInput {
            from_amount: 1_000_000,
            to_amount: None,
            rate_bp: 400,
            fixed_amount: 5_000,
        },
    ]
}

fn scheme_with(f: &Fx, key: &str, scheme_type: &str, tiers: Vec<CommissionTierInput>) -> i64 {
    f.t.app
        .commission_schemes_create(
            &f.owner,
            CommissionSchemeCreateRequest {
                client_request_id: format!("scheme-{key}"),
                name: format!("Scheme {key}"),
                scheme_type: scheme_type.into(),
                base: "SALES".into(),
                include_non_stock: false,
                payable_on: "FULL_PAYMENT".into(),
                default_rate_bp: if scheme_type == "FLAT" { 500 } else { 0 },
                rules: Vec::<CommissionRuleInput>::new(),
                tiers,
            },
        )
        .unwrap()
        .id
}

fn tiered(f: &Fx) -> i64 {
    scheme_with(f, "tiered", "TIERED", ladder())
}

fn flat5(f: &Fx) -> i64 {
    scheme_with(f, "flat5", "FLAT", vec![])
}

fn mechanic_on(f: &Fx, code: &str, scheme_id: Option<i64>, customer: Option<i64>) -> i64 {
    f.t.app
        .mechanics_create(
            &f.owner,
            MechanicCreateRequest {
                client_request_id: format!("mech-{code}"),
                code: format!("T{code}"),
                name: format!("Mechanic {code}"),
                garage_name: None,
                area: None,
                mobile: None,
                nic: None,
                scheme_id,
                customer_id: customer,
                notes: None,
            },
        )
        .unwrap()
        .id
}

/// Posts a cash sale of one labour unit at `amount` cents, attributed to `mechanic`.
fn labour_cash(f: &Fx, key: &str, mechanic: i64, amount: i64) -> i64 {
    let id = draft(
        f,
        key,
        None,
        Some(mechanic),
        vec![line(f.labour, 1_000, amount)],
        vec![cash(amount)],
    );
    post_invoice(f, &f.cashier, id, key);
    id
}

/// Posts a credit labour sale of `amount` cents to `customer`, attributed to `mechanic`.
fn labour_credit(f: &Fx, key: &str, customer: i64, mechanic: i64, amount: i64) -> i64 {
    let id = draft(
        f,
        key,
        Some(customer),
        Some(mechanic),
        vec![line(f.labour, 1_000, amount)],
        vec![on_account(amount)],
    );
    post_invoice(f, &f.cashier, id, key);
    id
}

fn draft(
    f: &Fx,
    key: &str,
    customer: Option<i64>,
    mechanic: Option<i64>,
    lines: Vec<sl_contract::dto::SalesLineInput>,
    tenders: Vec<SalesTenderInput>,
) -> i64 {
    let d =
        f.t.app
            .sales_invoice_new_draft(
                &f.cashier,
                SalesNewDraftRequest {
                    client_request_id: format!("new-{key}"),
                    customer_id: customer,
                },
            )
            .unwrap();
    f.t.app
        .sales_invoice_save_draft(
            &f.cashier,
            SalesSaveDraftRequest {
                invoice_id: d.id,
                header: SalesInvoiceHeaderInput {
                    customer_id: customer,
                    mechanic_id: mechanic,
                    ..Default::default()
                },
                lines,
                tenders,
            },
        )
        .unwrap();
    d.id
}

/// A cash sale of `qty` thousandths of the stock item at `price` cents, attributed to `mechanic`.
fn stock_cash(f: &Fx, key: &str, mechanic: i64, qty: i64, price: i64) -> i64 {
    let total = qty * price / 1000;
    let id = draft(
        f,
        key,
        None,
        Some(mechanic),
        vec![line(f.stock, qty, price)],
        vec![cash(total)],
    );
    post_invoice(f, &f.cashier, id, key);
    id
}

fn counter(f: &Fx) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM cash_accounts WHERE name = 'Counter'",
            [],
            |r| r.get(0),
        )
    })
}

/// The commission rows of a mechanic as (kind, amount, status), in posting order.
fn rows_of(f: &Fx, mechanic: i64) -> Vec<(String, i64, String)> {
    f.t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT kind, amount, status FROM commission_entries WHERE mechanic_id = ?1 ORDER BY id",
        )?;
        let mapped = stmt.query_map([mechanic], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        mapped.collect()
    })
}

fn gl(f: &Fx, code: &str) -> i64 {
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

fn settle(f: &Fx, key: &str, mechanic: i64, month: &str) -> CommissionTierSettlement {
    f.t.app
        .commission_tier_settle(
            &f.owner,
            CommissionTierSettleRequest {
                client_request_id: key.into(),
                mechanic_id: mechanic,
                month: month.into(),
            },
        )
        .unwrap()
}

/// Moves the clock to January 2027 and opens that year, so December can be settled. The
/// sessions are opened again: a session ends after a long idle time, and the clock jump counts.
fn into_january(f: &mut Fx) {
    f.t.clock.set(JAN_05);
    f.owner = f.t.login(OWNER_CODE, OWNER_PASSWORD).unwrap();
    f.cashier = f.t.login("CSH1", "csh1-pass").unwrap();
    f.t.app
        .periods_setup(
            &f.owner,
            PeriodsSetupRequest {
                client_request_id: "fy-2027".into(),
                start_year: 2027,
            },
        )
        .unwrap();
}

fn pay_all_cash(f: &Fx, key: &str, mechanic: i64) -> sl_contract::dto::CommissionPayment {
    f.t.app
        .commission_payment_post(
            &f.owner,
            CommissionPaymentPostRequest {
                client_request_id: key.into(),
                mechanic_id: mechanic,
                entry_ids: None,
                method: CommissionPaymentMethod::Cash,
                cash_account_id: Some(counter(f)),
                bank_account_id: None,
                cheque: None,
                business_date: None,
                notes: None,
            },
        )
        .unwrap()
}

fn reverse(
    f: &Fx,
    ctx: &Ctx,
    key: &str,
    payment: i64,
    reason: &str,
) -> Result<sl_contract::dto::CommissionPayment, sl_app::AppError> {
    f.t.app.commission_payment_reverse(
        ctx,
        CommissionPaymentReverseRequest {
            client_request_id: key.into(),
            payment_id: payment,
            reason: reason.into(),
        },
    )
}

fn bank(f: &Fx) -> i64 {
    let acc =
        f.t.app
            .bank_accounts_create(
                &f.owner,
                sl_contract::dto::BankAccountCreateRequest {
                    client_request_id: "bank-rev".into(),
                    name: "Main account".into(),
                    bank_id: None,
                    branch: Some("Colombo".into()),
                    account_no: "100-400".into(),
                    next_cheque_no: Some(3001),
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

/// The amount of the set-off credit item of a payment.
fn setoff_credit(f: &Fx, payment: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT amount FROM ar_entries WHERE doc_type = 'COMMISSION_SETOFF' AND doc_id = ?1",
            [payment],
            |r| r.get(0),
        )
    })
}

// ── Schemes: tiers (F15-FR-021) ───────────────────────────────────────────────

#[test]
fn f15_fr_021_a_tiered_scheme_saves_its_bands_and_lists_them() {
    let f = fx();
    let id = tiered(&f);
    let scheme =
        f.t.app
            .commission_schemes_get(&f.owner, CommissionSchemeIdRequest { id })
            .unwrap();
    assert_eq!(scheme.scheme_type, "TIERED");
    assert_eq!(scheme.tiers.len(), 2);
    assert_eq!(scheme.tiers[0].rate_bp, 200);
    assert_eq!(scheme.tiers[1].to_amount, None);
    assert_eq!(scheme.tiers[1].fixed_amount, 5_000);
    assert!(scheme.rules.is_empty());
}

#[test]
fn f15_fr_021_a_tier_ladder_must_be_contiguous_and_open_at_the_end() {
    let f = fx();
    let mut gap = ladder();
    gap[1].from_amount = 1_000_500;
    let err =
        f.t.app
            .commission_schemes_create(
                &f.owner,
                CommissionSchemeCreateRequest {
                    client_request_id: "tier-gap".into(),
                    name: "Gap".into(),
                    scheme_type: "TIERED".into(),
                    base: "SALES".into(),
                    include_non_stock: false,
                    payable_on: "FULL_PAYMENT".into(),
                    default_rate_bp: 0,
                    rules: vec![],
                    tiers: gap,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);
    assert_eq!(err.details.unwrap()["errors"][0]["field"], "tiers");
}

#[test]
fn f15_fr_021_a_tiered_scheme_takes_sales_base_with_no_rules_or_non_stock_switch() {
    let f = fx();
    let create =
        |key: &str, base: &str, include: bool, rate: i64, rules: Vec<CommissionRuleInput>| {
            f.t.app.commission_schemes_create(
                &f.owner,
                CommissionSchemeCreateRequest {
                    client_request_id: key.into(),
                    name: key.into(),
                    scheme_type: "TIERED".into(),
                    base: base.into(),
                    include_non_stock: include,
                    payable_on: "POSTING".into(),
                    default_rate_bp: rate,
                    rules,
                    tiers: ladder(),
                },
            )
        };
    let gp = create("tier-gp", "GROSS_PROFIT", false, 0, vec![]).unwrap_err();
    assert_err_code(&gp, ErrorCode::Validation);
    let non_stock = create("tier-ns", "SALES", true, 0, vec![]).unwrap_err();
    assert_err_code(&non_stock, ErrorCode::Validation);
    let rule = create(
        "tier-rule",
        "SALES",
        false,
        0,
        vec![CommissionRuleInput {
            category_id: Some(f.cat),
            make_id: None,
            item_id: None,
            rate_bp: 300,
            fixed_amount: 0,
        }],
    )
    .unwrap_err();
    assert_err_code(&rule, ErrorCode::Validation);
}

#[test]
fn f15_fr_021_a_flat_scheme_refuses_bands() {
    let f = fx();
    let err =
        f.t.app
            .commission_schemes_create(
                &f.owner,
                CommissionSchemeCreateRequest {
                    client_request_id: "flat-tiers".into(),
                    name: "Flat with bands".into(),
                    scheme_type: "FLAT".into(),
                    base: "SALES".into(),
                    include_non_stock: false,
                    payable_on: "FULL_PAYMENT".into(),
                    default_rate_bp: 500,
                    rules: vec![],
                    tiers: ladder(),
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);
    assert_eq!(err.details.unwrap()["errors"][0]["field"], "tiers");
}

// ── Provisional amounts and month-end settlement (F15-FR-025) ────────────────

#[test]
fn f15_fr_025_provisional_entries_follow_the_running_band_and_month_end_trues_up() {
    let mut f = fx();
    let m = mechanic_on(&f, "TR-1", Some(tiered(&f)), None);
    // Rs 4,000 a sale: the first two sit in the 2 % band; the third takes the month past
    // Rs 10,000 and is provisional at 4 %.
    labour_cash(&f, "tr1-a", m, 400_000);
    labour_cash(&f, "tr1-b", m, 400_000);
    labour_cash(&f, "tr1-c", m, 400_000);
    assert_eq!(
        rows_of(&f, m).iter().map(|r| r.1).collect::<Vec<_>>(),
        vec![8_000, 8_000, 16_000],
        "provisional 2 %, 2 %, then 4 % of the third sale"
    );

    into_january(&mut f);
    let s = settle(&f, "settle-tr1", m, "2026-12");
    // 2 % of Rs 10,000 + 4 % of Rs 2,000 + the Rs 50 bonus = Rs 330.
    assert_eq!(s.sales_base, 1_200_000);
    assert_eq!(s.commission, 33_000);
    assert_eq!(s.provisional, 32_000);
    assert_eq!(s.adjustment, 1_000);
    let entry = s.entry.expect("an adjustment entry");
    assert_eq!(entry.kind, "TIER_ADJUST");
    assert_eq!(entry.source_type, "TIER_SETTLEMENT");
    assert_eq!(entry.invoice_id, None);
    assert_eq!(entry.tier_month.as_deref(), Some("2026-12"));
    assert_eq!(entry.status, "PAYABLE");

    // The ledger and the statement carry the tier total.
    assert_eq!(gl(&f, "2200"), -33_000);
    assert_eq!(gl(&f, "5300"), 33_000);
    let payable =
        f.t.app
            .commission_payable(&f.owner, CommissionPayableRequest { mechanic_id: m })
            .unwrap();
    assert_eq!(payable.payable_total, 33_000);
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_fr_025_settling_again_with_no_new_sales_posts_nothing_and_the_same_key_replays() {
    let mut f = fx();
    let m = mechanic_on(&f, "TR-2", Some(tiered(&f)), None);
    labour_cash(&f, "tr2-a", m, 400_000);
    labour_cash(&f, "tr2-b", m, 400_000);
    labour_cash(&f, "tr2-c", m, 400_000);
    into_january(&mut f);
    let first = settle(&f, "settle-tr2", m, "2026-12");
    assert_eq!(first.adjustment, 1_000);
    let again = settle(&f, "settle-tr2-again", m, "2026-12");
    assert_eq!(again.adjustment, 0);
    assert!(again.entry.is_none(), "nothing to true up, so no entry");
    let replay = settle(&f, "settle-tr2", m, "2026-12");
    assert_eq!(
        replay, first,
        "the same request id returns the stored result"
    );
    let adjustments = rows_of(&f, m)
        .iter()
        .filter(|r| r.0 == "TIER_ADJUST")
        .count();
    assert_eq!(adjustments, 1, "one adjustment in all");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_fr_025_a_voided_invoice_leaves_nothing_to_true_up() {
    let mut f = fx();
    let m = mechanic_on(&f, "TR-3", Some(tiered(&f)), None);
    labour_cash(&f, "tr3-a", m, 400_000);
    labour_cash(&f, "tr3-b", m, 400_000);
    let c = labour_cash(&f, "tr3-c", m, 400_000);
    f.t.app
        .sales_invoice_void(
            &f.owner,
            SalesVoidRequest {
                invoice_id: c,
                reason: "Entered in error".into(),
            },
        )
        .unwrap();
    into_january(&mut f);
    // Two sales of Rs 4,000 remain: 2 % of Rs 8,000 = Rs 160. The provisional entries agree:
    // 8,000 + 8,000 + 16,000 for the three sales, less the void of the third (16,000).
    let s = settle(&f, "settle-tr3", m, "2026-12");
    assert_eq!(s.sales_base, 800_000);
    assert_eq!(s.commission, 16_000);
    assert_eq!(s.provisional, 16_000);
    assert_eq!(s.adjustment, 0);
    assert!(s.entry.is_none());
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_fr_025_the_month_must_have_ended_and_the_mechanic_must_be_tiered() {
    let mut f = fx();
    let tiered_m = mechanic_on(&f, "TR-4", Some(tiered(&f)), None);
    let flat_m = mechanic_on(&f, "TR-5", Some(flat5(&f)), None);
    labour_cash(&f, "tr4-a", tiered_m, 400_000);
    // December has not ended on 15 December.
    let open = f.t.app.commission_tier_settle(
        &f.owner,
        CommissionTierSettleRequest {
            client_request_id: "open-month".into(),
            mechanic_id: tiered_m,
            month: "2026-12".into(),
        },
    );
    let err = open.unwrap_err();
    assert_err_code(&err, ErrorCode::Conflict);
    assert_eq!(err.details.unwrap()["reason"], "MONTH_OPEN");

    let bad = f.t.app.commission_tier_settle(
        &f.owner,
        CommissionTierSettleRequest {
            client_request_id: "bad-month".into(),
            mechanic_id: tiered_m,
            month: "2026-13".into(),
        },
    );
    assert_eq!(
        bad.unwrap_err().details.unwrap()["errors"][0]["code"],
        "INVALID_MONTH"
    );

    into_january(&mut f);
    let not_tiered = f.t.app.commission_tier_settle(
        &f.owner,
        CommissionTierSettleRequest {
            client_request_id: "flat-settle".into(),
            mechanic_id: flat_m,
            month: "2026-12".into(),
        },
    );
    assert_eq!(
        not_tiered.unwrap_err().details.unwrap()["reason"],
        "NOT_TIERED"
    );
}

#[test]
fn f15_fr_025_only_a_user_who_pays_commission_can_settle_a_tier() {
    let mut f = fx();
    let m = mechanic_on(&f, "TR-6", Some(tiered(&f)), None);
    labour_cash(&f, "tr6-a", m, 400_000);
    into_january(&mut f);
    let err = f.t.app.commission_tier_settle(
        &f.cashier,
        CommissionTierSettleRequest {
            client_request_id: "cashier-settle".into(),
            mechanic_id: m,
            month: "2026-12".into(),
        },
    );
    assert_err_code(&err.unwrap_err(), ErrorCode::Forbidden);
    assert!(rows_of(&f, m).iter().all(|r| r.0 != "TIER_ADJUST"));
}

#[test]
fn f15_fr_024_an_adjustment_waits_for_a_pending_sale_of_its_month_and_then_becomes_payable() {
    let mut f = fx();
    let customer = account_customer(&f, "TIER-C", 100_000_000);
    let m = mechanic_on(&f, "TR-7", Some(tiered(&f)), None);
    // One credit sale of Rs 12,000 (above the band): provisional 4 % = Rs 480 ...
    labour_credit(&f, "tr7-a", customer, m, 1_200_000);
    into_january(&mut f);
    // ... but the month's tier total is Rs 330 (2 % of 10,000, 4 % of 2,000, bonus Rs 50),
    // so the settlement takes back Rs 150 while the sale is still unpaid.
    let s = settle(&f, "settle-tr7", m, "2026-12");
    assert_eq!(s.adjustment, 33_000 - 48_000);
    let adjust = s.entry.expect("an adjustment");
    assert_eq!(adjust.status, "PENDING", "the sale is not settled yet");

    // The customer pays the sale in full: the sale's commission and the adjustment become payable.
    f.t.app
        .receipt_post(
            &f.cashier,
            ReceiptRequest {
                client_request_id: "tr7-receipt".into(),
                customer_id: customer,
                business_date: None,
                tenders: vec![ReceiptTenderInput {
                    kind: ReceiptTenderKind::Cash,
                    amount: 1_200_000,
                    reference: None,
                    cheque: None,
                }],
                allocations: vec![],
                auto_allocate: true,
                advance_amount: None,
                acknowledged_warnings: vec![],
                notes: None,
            },
        )
        .unwrap();
    let rows = rows_of(&f, m);
    assert!(rows.iter().all(|r| r.2 == "PAYABLE"), "{rows:?}");
    let payable =
        f.t.app
            .commission_payable(&f.owner, CommissionPayableRequest { mechanic_id: m })
            .unwrap();
    assert_eq!(payable.payable_total, 33_000);
    assert_integrity(&f.t.db).expect("integrity holds");
}

// ── Payment reversal (F15-FR-030, F15-BR-003) ─────────────────────────────────

#[test]
fn f15_fr_030_reversing_a_cash_payment_makes_its_entries_payable_again() {
    let f = fx();
    let m = mechanic_on(&f, "RV-1", Some(flat5(&f)), None);
    stock_cash(&f, "rv1-sale", m, 2_000, 5_000); // Rs 100 of stock, 5 % = Rs 5
    let paid = pay_all_cash(&f, "cp-rv1", m);
    assert_eq!(paid.number, "CP-000001");
    assert_eq!(gl(&f, "2200"), 0);

    let reversed = reverse(
        &f,
        &f.owner,
        "rev-rv1",
        paid.id,
        "Paid to the wrong mechanic",
    )
    .unwrap();
    let reversal = reversed.reversal.expect("the payment is reversed");
    assert_eq!(reversal.reason, "Paid to the wrong mechanic");
    assert!(reversal.journal_number.is_some());
    assert_eq!(gl(&f, "2200"), -500, "the commission is owed again");
    let statement =
        f.t.app
            .commission_statement(
                &f.owner,
                sl_contract::dto::CommissionStatementRequest {
                    mechanic_id: m,
                    from: None,
                    to: None,
                },
            )
            .unwrap();
    assert_eq!(statement.paid_total, 0);
    assert_eq!(statement.balance_due, 500);
    assert!(rows_of(&f, m).iter().all(|r| r.2 == "PAYABLE"));
    assert_integrity(&f.t.db).expect("integrity holds");

    // The mechanic can be paid again, under the next voucher number.
    let again = pay_all_cash(&f, "cp-rv1-again", m);
    assert_eq!(again.number, "CP-000002");
    assert_eq!(gl(&f, "2200"), 0);
    assert_integrity(&f.t.db).expect("integrity holds");

    // A payment is reversed once.
    let twice = reverse(&f, &f.owner, "rev-rv1-b", paid.id, "Again").unwrap_err();
    assert_eq!(twice.details.unwrap()["reason"], "ALREADY_REVERSED");
}

#[test]
fn f15_fr_030_a_released_commission_can_be_paid_and_reversed_again() {
    let f = fx();
    let m = mechanic_on(&f, "RV-4", Some(flat5(&f)), None);
    stock_cash(&f, "rv4-sale", m, 2_000, 5_000);
    let first = pay_all_cash(&f, "cp-rv4-a", m);
    reverse(&f, &f.owner, "rev-rv4-a", first.id, "Wrong mechanic").unwrap();

    // The same entries are paid again and reversed again: each reversal links them afresh.
    let second = pay_all_cash(&f, "cp-rv4-b", m);
    assert_eq!(second.number, "CP-000002");
    let again = reverse(&f, &f.owner, "rev-rv4-b", second.id, "Wrong amount").unwrap();
    assert!(again.reversal.is_some());
    assert_eq!(gl(&f, "2200"), -500, "owed again after the second reversal");
    assert!(rows_of(&f, m).iter().all(|r| r.2 == "PAYABLE"));
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_fr_030_a_reversal_needs_a_reason_and_the_pay_permission() {
    let f = fx();
    let m = mechanic_on(&f, "RV-2", Some(flat5(&f)), None);
    stock_cash(&f, "rv2-sale", m, 2_000, 5_000);
    let paid = pay_all_cash(&f, "cp-rv2", m);
    let blank = reverse(&f, &f.owner, "rev-blank", paid.id, "   ").unwrap_err();
    assert_err_code(&blank, ErrorCode::Validation);
    let denied = reverse(&f, &f.cashier, "rev-cashier", paid.id, "Mistake").unwrap_err();
    assert_err_code(&denied, ErrorCode::Forbidden);
    assert_eq!(gl(&f, "2200"), 0, "nothing reversed");
}

#[test]
fn f15_br_003_a_reversal_is_idempotent_and_a_closed_period_leaves_no_partial_rows() {
    let f = fx();
    let m = mechanic_on(&f, "RV-3", Some(flat5(&f)), None);
    stock_cash(&f, "rv3-sale", m, 2_000, 5_000);
    let paid = pay_all_cash(&f, "cp-rv3", m);

    // The same request twice gives the same answer and posts once.
    let first = reverse(&f, &f.owner, "rev-rv3", paid.id, "Keyed twice").unwrap();
    let replay = reverse(&f, &f.owner, "rev-rv3", paid.id, "Keyed twice").unwrap();
    assert_eq!(first, replay);
    let reversals: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM commission_payment_reversals",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(reversals, 1);

    // A new payment, then a reversal dated in a closed period: nothing changes.
    let second = pay_all_cash(&f, "cp-rv3-2", m);
    close_today(&f);
    let err = reverse(&f, &f.owner, "rev-rv3-closed", second.id, "Closed").unwrap_err();
    assert_err_code(&err, ErrorCode::PeriodClosed);
    let reversals_after: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM commission_payment_reversals",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(reversals_after, 1, "the failed reversal left no row");
    let paid_now = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM commission_entries WHERE status = 'PAID'",
            [],
            |r| r.get::<_, i64>(0),
        )
    });
    assert_eq!(paid_now, 1, "the second payment stays paid");
    assert_integrity(&f.t.db).expect("integrity holds");
}

#[test]
fn f15_br_003_a_cleared_cheque_refuses_the_reversal_and_an_issued_one_is_cancelled() {
    let f = fx();
    let m = mechanic_on(&f, "RV-4", Some(flat5(&f)), None);
    stock_cash(&f, "rv4-sale", m, 2_000, 5_000);
    let bank_id = bank(&f);
    let cheque_payment =
        f.t.app
            .commission_payment_post(
                &f.owner,
                CommissionPaymentPostRequest {
                    client_request_id: "cp-rv4".into(),
                    mechanic_id: m,
                    entry_ids: None,
                    method: CommissionPaymentMethod::Cheque,
                    cash_account_id: None,
                    bank_account_id: Some(bank_id),
                    cheque: Some(CommissionChequeInput {
                        cheque_no: "3001".into(),
                        cheque_date: "2026-12-16".into(),
                        branch: None,
                    }),
                    business_date: None,
                    notes: None,
                },
            )
            .unwrap();
    let cheque_id = cheque_payment.cheque_id.unwrap();
    // The bank has cleared it.
    f.t.sql(|c| {
        c.execute(
            "UPDATE cheques SET status = 'CLEARED', cleared_date = '2026-12-16' WHERE id = ?1",
            [cheque_id],
        )
    });
    let refused = reverse(
        &f,
        &f.owner,
        "rev-rv4-cleared",
        cheque_payment.id,
        "Stopped",
    )
    .unwrap_err();
    assert_eq!(refused.details.unwrap()["reason"], "CHEQUE_CLEARED");
    assert_eq!(gl(&f, "2200"), 0, "the cleared payment stands");

    // An issued cheque is cancelled by the reversal (a fresh cheque payment).
    f.t.sql(|c| {
        c.execute(
            "UPDATE cheques SET status = 'ISSUED', cleared_date = NULL WHERE id = ?1",
            [cheque_id],
        )
    });
    reverse(
        &f,
        &f.owner,
        "rev-rv4-issued",
        cheque_payment.id,
        "Cancel the cheque",
    )
    .unwrap();
    let status: String = f.t.sql(|c| {
        c.query_row(
            "SELECT status FROM cheques WHERE id = ?1",
            [cheque_id],
            |r| r.get(0),
        )
    });
    assert_eq!(status, "CANCELLED");
    assert_eq!(gl(&f, "2200"), -500);
    assert_integrity(&f.t.db).expect("integrity holds");
}

// ── Set-off against the mechanic's customer account (F15-FR-030) ─────────────

fn setoff(
    f: &Fx,
    key: &str,
    mechanic: i64,
) -> Result<sl_contract::dto::CommissionPayment, sl_app::AppError> {
    f.t.app.commission_payment_post(
        &f.owner,
        CommissionPaymentPostRequest {
            client_request_id: key.into(),
            mechanic_id: mechanic,
            entry_ids: None,
            method: CommissionPaymentMethod::Setoff,
            cash_account_id: None,
            bank_account_id: None,
            cheque: None,
            business_date: None,
            notes: None,
        },
    )
}

#[test]
fn f15_fr_030_set_off_credits_the_customer_account_and_clears_the_commission() {
    let f = fx();
    let customer = account_customer(&f, "SO-1", 100_000_000);
    let m = mechanic_on(&f, "SO-1", Some(flat5(&f)), Some(customer));
    stock_cash(&f, "so1-sale", m, 2_000, 5_000); // commission Rs 5
    // The mechanic also buys on credit: Rs 3,000 owed.
    let bought = draft(
        &f,
        "so1-buy",
        Some(customer),
        None,
        vec![line(f.labour, 1_000, 300_000)],
        vec![on_account(300_000)],
    );
    post_invoice(&f, &f.cashier, bought, "so1-buy");
    assert_eq!(balance(&f.t, customer), 300_000);

    let paid = setoff(&f, "cp-so1", m).unwrap();
    assert_eq!(paid.method, CommissionPaymentMethod::Setoff);
    assert_eq!(paid.cash_account_id, None);
    assert_eq!(paid.bank_account_id, None);
    assert_eq!(paid.cheque_id, None);
    assert_eq!(paid.amount, 500);

    assert_eq!(
        balance(&f.t, customer),
        299_500,
        "the customer owes Rs 5 less"
    );
    assert_eq!(
        gl(&f, "1200"),
        299_500,
        "the receivables control moves with the ledger"
    );
    assert_eq!(gl(&f, "2200"), 0, "the commission is cleared");
    assert_eq!(
        setoff_credit(&f, paid.id),
        -500,
        "a credit item for the set-off"
    );
    assert!(rows_of(&f, m).iter().all(|r| r.2 == "PAID"));
    assert_integrity(&f.t.db).expect("IC-3 and IC-7 hold");
}

#[test]
fn f15_fr_030_set_off_needs_a_linked_customer_account() {
    let f = fx();
    let m = mechanic_on(&f, "SO-2", Some(flat5(&f)), None);
    stock_cash(&f, "so2-sale", m, 2_000, 5_000);
    let err = setoff(&f, "cp-so2", m).unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);
    assert_eq!(err.details.unwrap()["reason"], "NO_CUSTOMER_ACCOUNT");
    assert_eq!(gl(&f, "2200"), -500, "nothing paid");
}

#[test]
fn f15_fr_030_reversing_a_set_off_gives_the_credit_back_as_a_debit() {
    let f = fx();
    let customer = account_customer(&f, "SO-3", 100_000_000);
    let m = mechanic_on(&f, "SO-3", Some(flat5(&f)), Some(customer));
    stock_cash(&f, "so3-sale", m, 2_000, 5_000);
    let bought = draft(
        &f,
        "so3-buy",
        Some(customer),
        None,
        vec![line(f.labour, 1_000, 300_000)],
        vec![on_account(300_000)],
    );
    post_invoice(&f, &f.cashier, bought, "so3-buy");
    let paid = setoff(&f, "cp-so3", m).unwrap();
    assert_eq!(balance(&f.t, customer), 299_500);

    reverse(&f, &f.owner, "rev-so3", paid.id, "Set off in error").unwrap();
    assert_eq!(
        balance(&f.t, customer),
        300_000,
        "the customer owes the Rs 5 again"
    );
    assert_eq!(gl(&f, "1200"), 300_000);
    assert_eq!(gl(&f, "2200"), -500, "the commission is payable again");
    assert!(rows_of(&f, m).iter().all(|r| r.2 == "PAYABLE"));
    assert_integrity(&f.t.db).expect("IC-3 and IC-7 hold");
}

#[test]
fn f15_fr_030_a_set_off_credit_already_applied_to_an_invoice_refuses_the_reversal() {
    let f = fx();
    let customer = account_customer(&f, "SO-4", 100_000_000);
    let m = mechanic_on(&f, "SO-4", Some(flat5(&f)), Some(customer));
    stock_cash(&f, "so4-sale", m, 2_000, 5_000);
    let bought = draft(
        &f,
        "so4-buy",
        Some(customer),
        None,
        vec![line(f.labour, 1_000, 300_000)],
        vec![on_account(300_000)],
    );
    post_invoice(&f, &f.cashier, bought, "so4-buy");
    let paid = setoff(&f, "cp-so4", m).unwrap();
    // The credit is applied to the customer's invoice (F10-FR-025).
    f.t.app
        .ar_apply_credits(
            &f.cashier,
            ArApplyCreditsRequest {
                client_request_id: "so4-apply".into(),
                customer_id: customer,
                allocations: vec![],
            },
        )
        .unwrap();
    let err = reverse(&f, &f.owner, "rev-so4", paid.id, "Too late").unwrap_err();
    assert_eq!(err.details.unwrap()["reason"], "SETOFF_APPLIED");
    assert_eq!(balance(&f.t, customer), 299_500, "nothing reversed");
    assert_integrity(&f.t.db).expect("integrity holds");
}
