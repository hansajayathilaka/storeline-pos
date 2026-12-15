//! F07 sales returns at service level: acceptance criteria F07-AC-001..004, business
//! rules F07-BR-001..004, the return functions F07-FR-001..009 that the rules touch,
//! posting effects (restock and write-off stock, the GL, the receivable), rollback,
//! idempotency and permissions. Every posting test ends with the integrity checks.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ApproveRequest, ReturnCondition, ReturnReasonCode, ReturnRefundMethod,
    SalesReturnApplyExchangeRequest, SalesReturnFromInvoiceRequest, SalesReturnIdRequest,
    SalesReturnLineInput, SalesReturnNewDraftRequest, SalesReturnPostRequest,
    SalesReturnSaveDraftRequest,
};
use sl_contract::dto::{ArItemStatus, ArOpenItemsRequest};
use sl_testkit::assert_integrity;

/// A return from an invoice: the draft id of a return started on the invoice.
fn from_invoice(f: &Fx, ctx: &Ctx, key: &str, invoice: i64) -> sl_contract::dto::SalesReturnDetail {
    f.t.app
        .sales_return_from_invoice(
            ctx,
            SalesReturnFromInvoiceRequest {
                client_request_id: format!("ret-{key}"),
                invoice_id: invoice,
            },
        )
        .unwrap()
}

fn line_for(original: i64, qty: i64, condition: ReturnCondition) -> SalesReturnLineInput {
    SalesReturnLineInput {
        original_line_id: Some(original),
        item_id: None,
        qty,
        unit_price: None,
        condition,
    }
}

fn save(
    f: &Fx,
    ctx: &Ctx,
    return_id: i64,
    reason: Option<ReturnReasonCode>,
    note: Option<&str>,
    refund: ReturnRefundMethod,
    lines: Vec<SalesReturnLineInput>,
) -> Result<sl_contract::dto::SalesReturnDetail, sl_app::AppError> {
    f.t.app.sales_return_save_draft(
        ctx,
        SalesReturnSaveDraftRequest {
            return_id,
            business_date: None,
            reason_code: reason,
            reason_note: note.map(str::to_string),
            refund_method: refund,
            customer_id: None,
            lines,
        },
    )
}

fn post_return(
    f: &Fx,
    ctx: &Ctx,
    return_id: i64,
    key: &str,
    approval_token: Option<String>,
) -> Result<sl_contract::dto::SalesReturnPostResponse, sl_app::AppError> {
    f.t.app.sales_return_post(
        ctx,
        SalesReturnPostRequest {
            return_id,
            client_request_id: format!("rpost-{key}"),
            acknowledged_warnings: vec![],
            approval_token,
        },
    )
}

/// The invoice line id of the first line of a posted invoice.
fn first_line(f: &Fx, invoice: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM sales_invoice_lines WHERE invoice_id = ?1 ORDER BY line_no LIMIT 1",
            [invoice],
            |r| r.get(0),
        )
    })
}

fn return_line_cost(f: &Fx, return_id: i64) -> (i64, i64) {
    f.t.sql(|c| {
        c.query_row(
            "SELECT unit_cost, cost_amount FROM sales_return_lines WHERE return_id = ?1 ORDER BY line_no LIMIT 1",
            [return_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
}

// ---------------------------------------------------------------------------
// F07-AC-001 / F07-FR-002
// ---------------------------------------------------------------------------

#[test]
fn f07_ac_001_returns_are_capped_by_qty_sold_across_partial_returns() {
    let f = fx();
    // Sell 4 units of the stock item for Rs 500.00 each.
    let sale = sell(
        &f,
        &f.cashier,
        "ac1-sale",
        None,
        vec![line(f.stock, 4_000, 50_000)],
        vec![cash(200_000)],
    );
    let orig = first_line(&f, sale.invoice.id);
    assert_eq!(stock_qty(&f.t, f.stock), 6_000);

    // Return 3 units (F07-AC-001 accepted).
    let r1 = from_invoice(&f, &f.cashier, "ac1-a", sale.invoice.id);
    assert_eq!(r1.lines[0].sold_qty, Some(4_000));
    assert_eq!(r1.lines[0].returnable_qty, Some(4_000));
    save(
        &f,
        &f.cashier,
        r1.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 3_000, ReturnCondition::Restock)],
    )
    .unwrap();
    post_return(&f, &f.cashier, r1.id, "ac1-a", None).unwrap();

    // A later return of 2 is refused: only 1 is left (F07-AC-001).
    let r2 = from_invoice(&f, &f.cashier, "ac1-b", sale.invoice.id);
    assert_eq!(r2.lines[0].returned_before, Some(3_000));
    assert_eq!(r2.lines[0].returnable_qty, Some(1_000));
    let refused = save(
        &f,
        &f.cashier,
        r2.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 2_000, ReturnCondition::Restock)],
    );
    assert_err_code(&refused.unwrap_err(), ErrorCode::Validation);

    // One unit is accepted, and then nothing more is left.
    save(
        &f,
        &f.cashier,
        r2.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    post_return(&f, &f.cashier, r2.id, "ac1-b", None).unwrap();
    let r3 = from_invoice(&f, &f.cashier, "ac1-c", sale.invoice.id);
    assert!(
        save(
            &f,
            &f.cashier,
            r3.id,
            Some(ReturnReasonCode::Defective),
            None,
            ReturnRefundMethod::Cash,
            vec![line_for(orig, 1, ReturnCondition::Restock)]
        )
        .is_err()
    );

    // The restocked quantity is back on the shelf, and the numbers are contiguous.
    assert_eq!(stock_qty(&f.t, f.stock), 10_000);
    assert_integrity(&f.t.db).expect("IC-1, IC-3, IC-5, IC-6, IC-8 after partial returns");
}

// ---------------------------------------------------------------------------
// F07-AC-002 / F07-BR-002
// ---------------------------------------------------------------------------

#[test]
fn f07_ac_002_restock_uses_the_original_fifo_cost_not_the_last_cost() {
    let f = fx();
    // Rs 329.00 per unit received; the last cost later moves to Rs 350.00.
    let part = new_item(&f, "F07AC2", true);
    receive(&f, part, 10_000, 32_900, "2026-12-01");
    set_last_cost(&f, part, 35_000);

    let sale = sell(
        &f,
        &f.cashier,
        "ac2-sale",
        None,
        vec![line(part, 2_000, 50_000)],
        vec![cash(100_000)],
    );
    let orig = first_line(&f, sale.invoice.id);
    let r = from_invoice(&f, &f.cashier, "ac2", sale.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::WrongPart),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 2_000, ReturnCondition::Restock)],
    )
    .unwrap();
    let posted = post_return(&f, &f.cashier, r.id, "ac2", None).unwrap();

    let (unit_cost, cost) = return_line_cost(&f, posted.sales_return.id);
    assert_eq!(
        unit_cost, 32_900,
        "restocked at the original FIFO cost, not 35 000"
    );
    assert_eq!(cost, 65_800);
    assert_eq!(
        stock_qty(&f.t, part),
        10_000,
        "the two units are back on the shelf"
    );
    assert_integrity(&f.t.db).expect("IC-2, IC-5, IC-6, IC-9 after a restock");
}

#[test]
fn f07_br_002_unlinked_return_restocks_at_the_items_last_cost() {
    let f = fx();
    // Owner: the return needs no approval (sales.return.without_invoice, F07-FR-003).
    let d =
        f.t.app
            .sales_return_new_draft(
                &f.owner,
                SalesReturnNewDraftRequest {
                    client_request_id: "br2-new".into(),
                    customer_id: None,
                },
            )
            .unwrap();
    let saved = f.t.app.sales_return_save_draft(
        &f.owner,
        SalesReturnSaveDraftRequest {
            return_id: d.id,
            business_date: None,
            reason_code: Some(ReturnReasonCode::WrongPart),
            reason_note: None,
            refund_method: ReturnRefundMethod::Cash,
            customer_id: None,
            lines: vec![SalesReturnLineInput {
                original_line_id: None,
                item_id: Some(f.stock),
                qty: 1_000,
                unit_price: Some(50_000),
                condition: ReturnCondition::Restock,
            }],
        },
    );
    saved.unwrap();
    let posted = post_return(&f, &f.owner, d.id, "br2", None).unwrap();
    let (unit_cost, _) = return_line_cost(&f, posted.sales_return.id);
    assert_eq!(unit_cost, 4_000, "last cost of the item (Rs 40.00)");
    assert_eq!(stock_qty(&f.t, f.stock), 11_000);
    assert_integrity(&f.t.db).expect("integrity after an unlinked return");
}

// ---------------------------------------------------------------------------
// F07-AC-003 / F07-BR-004
// ---------------------------------------------------------------------------

#[test]
fn f07_ac_003_returning_goods_from_a_credit_invoice_lowers_the_customer_balance() {
    let f = fx();
    let cust = account_customer(&f, "C-AC3", 10000000);
    let sale = sell(
        &f,
        &f.cashier,
        "ac3-sale",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![on_account(5_000)],
    );
    assert_eq!(balance(&f.t, cust), 5_000);
    let orig = first_line(&f, sale.invoice.id);

    let r = from_invoice(&f, &f.cashier, "ac3", sale.invoice.id);
    assert_eq!(
        r.refund_method,
        ReturnRefundMethod::Account,
        "a credit sale refunds to account by default (F07-FR-005)"
    );
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Account,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    let posted = post_return(&f, &f.cashier, r.id, "ac3", None).unwrap();
    assert_eq!(posted.sales_return.net_total, 5_000);

    assert_eq!(
        balance(&f.t, cust),
        0,
        "the credit item lowers the balance to zero"
    );
    let credit = entry_of(&f.t, "SALE_RETURN", r.id);
    let amount: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT amount FROM ar_entries WHERE id = ?1",
            [credit],
            |row| row.get(0),
        )
    });
    assert_eq!(amount, -5_000);
    assert_integrity(&f.t.db).expect("IC-3 after a credit to account");
}

#[test]
fn f07_br_004_credit_to_account_is_a_credit_item_that_can_be_allocated() {
    let f = fx();
    let cust = account_customer(&f, "C-BR4", 10000000);
    let sale = sell(
        &f,
        &f.cashier,
        "br4-sale",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![on_account(5_000)],
    );
    let orig = first_line(&f, sale.invoice.id);
    let r = from_invoice(&f, &f.cashier, "br4", sale.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Account,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    post_return(&f, &f.cashier, r.id, "br4", None).unwrap();

    // A later sale on account opens an item the return's credit can settle.
    let next = sell(
        &f,
        &f.cashier,
        "br4-next",
        Some(cust),
        vec![line(f.stock_b, 1_000, 3_000)],
        vec![on_account(3_000)],
    );
    let open =
        f.t.app
            .ar_open_items(
                &f.cashier,
                ArOpenItemsRequest {
                    customer_id: cust,
                    as_of: None,
                },
            )
            .unwrap();
    let credit = open
        .items
        .iter()
        .find(|i| i.doc_type == "SALE_RETURN")
        .expect("credit item open");
    assert_eq!(credit.open_amount, -5_000);
    let debit = open
        .items
        .iter()
        .find(|i| i.doc_id == next.invoice.id)
        .expect("new invoice open");
    f.t.app
        .ar_apply_credits(
            &f.cashier,
            sl_contract::dto::ArApplyCreditsRequest {
                client_request_id: "br4-apply".into(),
                customer_id: cust,
                allocations: vec![sl_contract::dto::ArCreditAllocationInput {
                    debit_entry_id: debit.entry_id,
                    credit_entry_id: credit.entry_id,
                    amount: 3_000,
                }],
            },
        )
        .unwrap();
    // Sale 5 000, return credit −5 000, new sale 3 000: allocating moves no balance.
    assert_eq!(balance(&f.t, cust), 3_000, "allocation moves no balance");
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after allocating a return credit");
}

// ---------------------------------------------------------------------------
// F07-AC-004 / F07-FR-003
// ---------------------------------------------------------------------------

#[test]
fn f07_ac_004_cashier_needs_approval_for_a_return_without_an_invoice() {
    let f = fx();
    let d =
        f.t.app
            .sales_return_new_draft(
                &f.cashier,
                SalesReturnNewDraftRequest {
                    client_request_id: "ac4-new".into(),
                    customer_id: None,
                },
            )
            .unwrap();
    save(
        &f,
        &f.cashier,
        d.id,
        Some(ReturnReasonCode::Other),
        Some("no slip"),
        ReturnRefundMethod::Cash,
        vec![SalesReturnLineInput {
            original_line_id: None,
            item_id: Some(f.stock),
            qty: 1_000,
            unit_price: Some(5_000),
            condition: ReturnCondition::Restock,
        }],
    )
    .unwrap();

    let blocked = post_return(&f, &f.cashier, d.id, "ac4-a", None).unwrap_err();
    assert_err_code(&blocked, ErrorCode::ApprovalRequired);
    assert_eq!(
        stock_qty(&f.t, f.stock),
        10_000,
        "nothing posted without approval"
    );

    let token =
        f.t.app
            .auth_approve(
                &f.cashier,
                ApproveRequest {
                    action: "sales.return.without_invoice".into(),
                    approver_code: sl_testkit::OWNER_CODE.into(),
                    secret: sl_testkit::OWNER_PASSWORD.into(),
                    reason: "customer without slip".into(),
                    entity_type: Some("SALES_RETURN".into()),
                    entity_id: Some(d.id),
                },
            )
            .unwrap()
            .approval_token;
    post_return(&f, &f.cashier, d.id, "ac4-b", Some(token))
        .expect("posts with the owner's approval");
    let approval: Option<i64> = f.t.sql(|c| {
        c.query_row(
            "SELECT approval_id FROM sales_returns WHERE id = ?1",
            [d.id],
            |r| r.get(0),
        )
    });
    assert!(approval.is_some(), "the approval is recorded on the return");
    assert_integrity(&f.t.db).expect("integrity after an approved return");
}

#[test]
fn f07_fr_006_reason_is_mandatory_and_other_needs_a_note() {
    let f = fx();
    let d =
        f.t.app
            .sales_return_new_draft(
                &f.owner,
                SalesReturnNewDraftRequest {
                    client_request_id: "fr6-new".into(),
                    customer_id: None,
                },
            )
            .unwrap();
    let line = SalesReturnLineInput {
        original_line_id: None,
        item_id: Some(f.stock),
        qty: 1_000,
        unit_price: Some(5_000),
        condition: ReturnCondition::Restock,
    };
    save(
        &f,
        &f.owner,
        d.id,
        None,
        None,
        ReturnRefundMethod::Cash,
        vec![line.clone()],
    )
    .unwrap();
    let v =
        f.t.app
            .sales_return_validate(&f.owner, SalesReturnIdRequest { return_id: d.id })
            .unwrap();
    assert!(
        v.errors
            .iter()
            .any(|e| e.field == "reason_code" && e.code == "REQUIRED"),
        "a reason is required"
    );

    save(
        &f,
        &f.owner,
        d.id,
        Some(ReturnReasonCode::Other),
        None,
        ReturnRefundMethod::Cash,
        vec![line],
    )
    .unwrap();
    let v =
        f.t.app
            .sales_return_validate(&f.owner, SalesReturnIdRequest { return_id: d.id })
            .unwrap();
    assert!(
        v.errors
            .iter()
            .any(|e| e.field == "reason_note" && e.code == "REQUIRED"),
        "other needs a note"
    );
    assert!(post_return(&f, &f.owner, d.id, "fr6", None).is_err());
}

// ---------------------------------------------------------------------------
// F07-BR-001 / F07-BR-003
// ---------------------------------------------------------------------------

#[test]
fn f07_br_001_and_br_003_value_is_the_net_price_including_the_invoice_discount_share() {
    let f = fx();
    // Two lines of Rs 100.00 each with a Rs 20.00 invoice discount: each line nets Rs 90.00.
    let id = draft_with(
        &f,
        &f.cashier,
        "br3-sale",
        None,
        Some(2_000),
        vec![line(f.stock, 1_000, 10_000), line(f.stock_b, 1_000, 10_000)],
        vec![cash(18_000)],
    );
    let sale = post_invoice(&f, &f.cashier, id, "br3-sale");
    assert_eq!(sale.invoice.net_total, 18_000);
    let orig = first_line(&f, sale.invoice.id);

    // Return 1 unit of the first line: the value is its Rs 90.00 share, not its list price.
    let r = from_invoice(&f, &f.cashier, "br3", sale.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    let v =
        f.t.app
            .sales_return_validate(&f.cashier, SalesReturnIdRequest { return_id: r.id })
            .unwrap();
    assert_eq!(v.net_total, 9_000);
    let posted = post_return(&f, &f.cashier, r.id, "br3", None).unwrap();
    assert_eq!(posted.sales_return.net_total, 9_000);
    assert_integrity(&f.t.db).expect("IC-5 after a discounted return");
}

#[test]
fn f07_br_001_partial_return_values_add_up_exactly_to_the_line() {
    let f = fx();
    let sale = sell(
        &f,
        &f.cashier,
        "br1p-sale",
        None,
        vec![line(f.stock, 3_000, 10_001)],
        vec![cash(30_003)],
    );
    let orig = first_line(&f, sale.invoice.id);
    let mut total = 0;
    for (i, qty) in [1_000, 1_000, 1_000].iter().enumerate() {
        let r = from_invoice(&f, &f.cashier, &format!("br1p-{i}"), sale.invoice.id);
        save(
            &f,
            &f.cashier,
            r.id,
            Some(ReturnReasonCode::NotNeeded),
            None,
            ReturnRefundMethod::Cash,
            vec![line_for(orig, *qty, ReturnCondition::Restock)],
        )
        .unwrap();
        total += post_return(&f, &f.cashier, r.id, &format!("br1p-{i}"), None)
            .unwrap()
            .sales_return
            .net_total;
    }
    assert_eq!(
        total, 30_003,
        "three partial returns add up to the invoice line exactly"
    );
    assert_integrity(&f.t.db).expect("integrity after partial returns of one line");
}

// ---------------------------------------------------------------------------
// F07-FR-004 damaged, F07-FR-005 exchange
// ---------------------------------------------------------------------------

#[test]
fn f07_fr_004_damaged_goods_are_restocked_and_written_off_at_once() {
    let f = fx();
    let sale = sell(
        &f,
        &f.cashier,
        "fr4-sale",
        None,
        vec![line(f.stock, 2_000, 5_000)],
        vec![cash(10_000)],
    );
    let orig = first_line(&f, sale.invoice.id);
    assert_eq!(stock_qty(&f.t, f.stock), 8_000);
    let r = from_invoice(&f, &f.cashier, "fr4", sale.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 1_000, ReturnCondition::Damaged)],
    )
    .unwrap();
    let posted = post_return(&f, &f.cashier, r.id, "fr4", None).unwrap();
    assert_eq!(
        stock_qty(&f.t, f.stock),
        8_000,
        "in and out again: nothing stays on the shelf"
    );
    let (movement, write_off): (Option<i64>, Option<i64>) = f.t.sql(|c| {
        c.query_row(
            "SELECT stock_movement_id, write_off_movement_id FROM sales_return_lines WHERE return_id = ?1",
            [posted.sales_return.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    });
    assert!(
        movement.is_some() && write_off.is_some(),
        "a restock and a write-off movement"
    );
    assert_integrity(&f.t.db).expect("IC-1, IC-2, IC-6, IC-9 after a write-off");
}

#[test]
fn f07_fr_005_exchange_return_value_is_applied_to_the_new_invoice() {
    let f = fx();
    let cust = account_customer(&f, "C-FR5", 10000000);
    let first = sell(
        &f,
        &f.cashier,
        "fr5-first",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![on_account(5_000)],
    );
    let orig = first_line(&f, first.invoice.id);
    let r = from_invoice(&f, &f.cashier, "fr5", first.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::WrongPart),
        None,
        ReturnRefundMethod::Exchange,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    post_return(&f, &f.cashier, r.id, "fr5", None).unwrap();
    assert_eq!(balance(&f.t, cust), 0);

    let second = sell(
        &f,
        &f.cashier,
        "fr5-second",
        Some(cust),
        vec![line(f.stock_b, 1_000, 3_000)],
        vec![on_account(3_000)],
    );
    let applied =
        f.t.app
            .sales_return_apply_exchange(
                &f.cashier,
                SalesReturnApplyExchangeRequest {
                    return_id: r.id,
                    invoice_id: second.invoice.id,
                },
            )
            .unwrap();
    assert_eq!(applied.exchange_invoice_id, Some(second.invoice.id));
    let open =
        f.t.app
            .ar_open_items(
                &f.cashier,
                ArOpenItemsRequest {
                    customer_id: cust,
                    as_of: None,
                },
            )
            .unwrap();
    // The exchange applies the smaller of the two open amounts: the Rs 30.00 invoice is
    // settled and Rs 20.00 of the Rs 50.00 return credit stays open on the account.
    let settled = open
        .items
        .iter()
        .all(|i| !(i.doc_type == "SALE" && i.doc_id == second.invoice.id));
    assert!(settled, "the new invoice is settled by the exchange credit");
    let credit = open
        .items
        .iter()
        .find(|i| i.doc_type == "SALE_RETURN")
        .expect("return credit open");
    assert_eq!(credit.open_amount, -2_000, "Rs 20.00 of the credit remains");
    assert_eq!(credit.status, ArItemStatus::PartlyPaid);

    let again = f.t.app.sales_return_apply_exchange(
        &f.cashier,
        SalesReturnApplyExchangeRequest {
            return_id: r.id,
            invoice_id: second.invoice.id,
        },
    );
    assert!(again.is_err(), "the exchange link is set once");
    assert_integrity(&f.t.db).expect("IC-3 and IC-12 after an exchange");
}

// ---------------------------------------------------------------------------
// Print, rollback, idempotency, permissions
// ---------------------------------------------------------------------------

#[test]
fn f07_fr_008_print_shows_the_credit_note_and_the_original_invoice() {
    let f = fx();
    let sale = sell(
        &f,
        &f.cashier,
        "fr8-sale",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let orig = first_line(&f, sale.invoice.id);
    let r = from_invoice(&f, &f.cashier, "fr8", sale.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::Warranty),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    let posted = post_return(&f, &f.cashier, r.id, "fr8", None).unwrap();
    let printed =
        f.t.app
            .sales_return_print(&f.cashier, SalesReturnIdRequest { return_id: r.id })
            .unwrap();
    assert!(printed.content.contains("SALES RETURN / CREDIT NOTE"));
    assert!(printed.content.contains(&format!(
        "Original invoice: {}",
        invoice_number(&f, &f.cashier, sale.invoice.id)
    )));
    assert_eq!(printed.copy_no, 1);
    assert_eq!(
        posted
            .sales_return
            .number
            .as_deref()
            .map(|n| n.starts_with("SR-")),
        Some(true)
    );
}

#[test]
fn f07_rollback_failed_return_post_leaves_stock_number_and_status_unchanged() {
    let f = fx();
    let sale = sell(
        &f,
        &f.cashier,
        "rb-sale",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let orig = first_line(&f, sale.invoice.id);
    let r = from_invoice(&f, &f.cashier, "rb", sale.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    close_today(&f);
    assert!(
        post_return(&f, &f.cashier, r.id, "rb", None).is_err(),
        "a closed period refuses the posting"
    );
    assert_eq!(stock_qty(&f.t, f.stock), 9_000, "no restock after rollback");
    let status: String = f.t.sql(|c| {
        c.query_row(
            "SELECT status FROM sales_returns WHERE id = ?1",
            [r.id],
            |row| row.get(0),
        )
    });
    assert_eq!(status, "DRAFT");
    let numbered: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM sales_returns WHERE number IS NOT NULL",
            [],
            |row| row.get(0),
        )
    });
    assert_eq!(numbered, 0, "no SR number consumed");
    assert_integrity(&f.t.db).expect("integrity after rollback");
}

#[test]
fn f07_idempotent_return_post_creates_one_return_and_one_number() {
    let f = fx();
    let sale = sell(
        &f,
        &f.cashier,
        "id-sale",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let orig = first_line(&f, sale.invoice.id);
    let r = from_invoice(&f, &f.cashier, "id", sale.invoice.id);
    save(
        &f,
        &f.cashier,
        r.id,
        Some(ReturnReasonCode::Defective),
        None,
        ReturnRefundMethod::Cash,
        vec![line_for(orig, 1_000, ReturnCondition::Restock)],
    )
    .unwrap();
    let first = post_return(&f, &f.cashier, r.id, "idem", None).unwrap();
    let second = post_return(&f, &f.cashier, r.id, "idem", None).unwrap();
    assert_eq!(first.sales_return.number, second.sales_return.number);
    let count: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM sales_returns WHERE status = 'POSTED'",
            [],
            |row| row.get(0),
        )
    });
    assert_eq!(count, 1);
    assert_integrity(&f.t.db).expect("integrity after a repeated post");
}

#[test]
fn f07_permissions_storekeeper_cannot_create_a_return() {
    let f = fx();
    let sale = sell(
        &f,
        &f.cashier,
        "perm-sale",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let err =
        f.t.app
            .sales_return_from_invoice(
                &f.storekeeper,
                SalesReturnFromInvoiceRequest {
                    client_request_id: "perm".into(),
                    invoice_id: sale.invoice.id,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Forbidden);
}
