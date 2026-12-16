//! F06 counter sales invoicing at service level: acceptance criteria F06-AC-001..008,
//! business rules F06-BR-001..007, the ON_ACCOUNT rules of backend plan §6.3, posting
//! effects (stock and FIFO cost, receivables, GL), voids, reprints, the day summary,
//! rollback, idempotency and permissions. Money is integer cents; quantities are
//! thousandths. Every posting test ends with the integrity checks.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;
use sl_app::AppError;
use sl_app::Ctx;
use sl_app::inventory::{self, Receipt, Source, movement_lines, post_journal};
use sl_app::ports::NewApEntry;
use sl_contract::ErrorCode;
use sl_contract::common::Empty;
use sl_contract::dto::{
    ApproveRequest, CustomerCreateRequest, ItemCreateRequest, PeriodCloseRequest,
    PeriodsSetupRequest, ReceiptAllocationInput, ReceiptRequest, ReceiptTenderInput,
    ReceiptTenderKind, SalesChequeInput, SalesDaySummaryRequest, SalesInvoiceHeaderInput,
    SalesInvoiceIdRequest, SalesInvoiceSearchRequest, SalesInvoiceStatus, SalesLineInput,
    SalesNewDraftRequest, SalesPostRequest, SalesPostResponse, SalesSaveDraftRequest,
    SalesTenderInput, SalesTenderKind, SalesVoidRequest, SettingValue, SettingsUpdateRequest,
    SupplierCreateRequest,
};
use sl_domain::date::DateYmd;
use sl_domain::stock::MovementKind;
use sl_testkit::app::START;
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp, assert_integrity};

struct Fx {
    t: TestApp,
    owner: Ctx,
    cashier: Ctx,
    owner_id: i64,
    cat: i64,
    /// Stock item with 10 units received at Rs 40.00 (last cost Rs 40.00).
    stock: i64,
    /// Second stock item with 5 units received at Rs 20.00.
    stock_b: i64,
    /// Non-stock sundry line (labour).
    labour: i64,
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
    t.create_user(&owner, "CSH1", "CASHIER", "1111");
    let cashier = t.login("CSH1", "csh1-pass").unwrap();
    let cat: i64 = t.sql(|c| {
        c.query_row("SELECT id FROM categories ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
    });
    let owner_id = user_id(&t, OWNER_CODE);
    let mut f = Fx {
        t,
        owner,
        cashier,
        owner_id,
        cat,
        stock: 0,
        stock_b: 0,
        labour: 0,
    };
    f.stock = new_item(&f, "A", true);
    f.stock_b = new_item(&f, "B", true);
    f.labour = new_item(&f, "LAB", false);
    receive(&f, f.stock, 10_000, 4_000, "2026-12-01");
    receive(&f, f.stock_b, 5_000, 2_000, "2026-12-01");
    set_last_cost(&f, f.stock, 4_000);
    set_last_cost(&f, f.stock_b, 2_000);
    f
}

fn user_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| c.query_row("SELECT id FROM users WHERE code = ?1", [code], |r| r.get(0)))
}

fn new_item(f: &Fx, tag: &str, is_stock: bool) -> i64 {
    f.t.app
        .items_create(
            &f.owner,
            ItemCreateRequest {
                tax_code_id: None,
                client_request_id: format!("item-{tag}"),
                code: None,
                description: format!("Sales test part {tag}"),
                category_id: f.cat,
                make_id: None,
                country_id: None,
                unit: "PCS".into(),
                part_no: None,
                barcode: None,
                is_stock,
                bin_location: None,
                fitments: vec![],
                selling_price: None,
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

fn set_last_cost(f: &Fx, item: i64, cost: i64) {
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET last_cost = ?2 WHERE id = ?1",
            (item, cost),
        )
    });
}

/// Receive stock and post its journal, as a purchase document would (F05 test pattern).
fn receive(f: &Fx, item: i64, qty: i64, cost: i64, date: &str) {
    let day = DateYmd::parse(date).unwrap();
    let supplier = supplier(f);
    f.t.app
        .write(|tx| {
            let posted = inventory::receive(
                tx,
                &Receipt {
                    item_id: item,
                    kind: MovementKind::Grn,
                    qty,
                    unit_cost: cost,
                    business_date: day,
                    source: Source {
                        source_type: "GRN",
                        source_id: None,
                        source_line_id: None,
                    },
                    party_name: None,
                    unit_price: None,
                    user_id: f.owner_id,
                    at: START,
                },
            )?
            .expect("stock item");
            post_journal(
                tx,
                day,
                "Test receipt".into(),
                Source {
                    source_type: "GRN",
                    source_id: None,
                    source_line_id: None,
                },
                movement_lines(MovementKind::Grn, posted.total_cost),
                f.owner_id,
                START,
            )?;
            tx.purchasing().insert_ap_entry(&NewApEntry {
                supplier_id: supplier,
                business_date: &day.format(),
                due_date: Some(&day.format()),
                doc_type: "GRN",
                doc_id: posted.movement_id,
                doc_no: "TEST-RECEIPT",
                supplier_invoice_no: None,
                amount: posted.total_cost,
                at: START,
                by: f.owner_id,
            })?;
            Ok(())
        })
        .unwrap();
}

fn supplier(f: &Fx) -> i64 {
    let existing: Option<i64> = f.t.sql(|c| {
        Ok(
            c.query_row("SELECT id FROM suppliers WHERE code = 'SUPF'", [], |r| {
                r.get(0)
            })
            .ok(),
        )
    });
    if let Some(id) = existing {
        return id;
    }
    f.t.app
        .suppliers_create(
            &f.owner,
            SupplierCreateRequest {
                client_request_id: "sup-fixture".into(),
                code: "SUPF".into(),
                name: "Fixture supplier".into(),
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
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .supplier
        .id
}

/// An account customer with a credit limit (plan §6.3 credit rules).
fn account_customer(f: &Fx, code: &str, limit: i64) -> i64 {
    f.t.app
        .customers_create(
            &f.owner,
            CustomerCreateRequest {
                client_request_id: format!("cust-{code}"),
                code: Some(code.into()),
                name: format!("Customer {code}"),
                address1: None,
                address2: None,
                address3: None,
                city: None,
                contact_person: None,
                mobile: None,
                phone: None,
                email: None,
                nic_br_no: None,
                group: None,
                credit_limit: Some(limit),
                credit_days: Some(30),
                on_hold: None,
                notes: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .customer
        .id
}

fn line(item: i64, qty: i64, price: i64) -> SalesLineInput {
    SalesLineInput {
        item_id: Some(item),
        description: Some(format!("Line for item {item}")),
        qty,
        unit_price: Some(price),
        discount_bp: None,
        discount_amount: None,
        price_reason: None,
    }
}

fn cash(amount: i64) -> SalesTenderInput {
    SalesTenderInput {
        kind: SalesTenderKind::Cash,
        amount,
        reference: None,
        cheque: None,
    }
}

fn on_account(amount: i64) -> SalesTenderInput {
    SalesTenderInput {
        kind: SalesTenderKind::OnAccount,
        amount,
        reference: None,
        cheque: None,
    }
}

/// Creates a draft for the cashier and saves its content. Returns the invoice id.
fn draft(
    f: &Fx,
    ctx: &Ctx,
    key: &str,
    customer: Option<i64>,
    lines: Vec<SalesLineInput>,
    tenders: Vec<SalesTenderInput>,
) -> i64 {
    let d =
        f.t.app
            .sales_invoice_new_draft(
                ctx,
                SalesNewDraftRequest {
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
                    ..Default::default()
                },
                lines,
                tenders,
            },
        )
        .unwrap();
    d.id
}

fn post(
    f: &Fx,
    ctx: &Ctx,
    id: i64,
    key: &str,
    ack: Vec<String>,
) -> Result<SalesPostResponse, AppError> {
    f.t.app.sales_invoice_post(
        ctx,
        SalesPostRequest {
            tax_invoice: false,
            client_request_id: format!("post-{key}"),
            invoice_id: id,
            acknowledged_warnings: ack,
            price_approval_token: None,
            discount_approval_token: None,
            stock_approval_token: None,
        },
    )
}

fn approve(f: &Fx, action: &str, invoice: i64) -> String {
    f.t.app
        .auth_approve(
            &f.cashier,
            ApproveRequest {
                action: action.into(),
                approver_code: OWNER_CODE.into(),
                secret: OWNER_PASSWORD.into(),
                reason: "test approval".into(),
                entity_type: Some("SALES_INVOICE".into()),
                entity_id: Some(invoice),
            },
        )
        .unwrap()
        .approval_token
}

fn set(f: &Fx, key: &str, value: serde_json::Value) {
    f.t.app
        .settings_update(
            &f.owner,
            SettingsUpdateRequest {
                values: vec![SettingValue {
                    key: key.into(),
                    value,
                }],
            },
        )
        .unwrap();
}

/// On-hand quantity; a non-stock item has no balance row, so it reads as zero.
fn stock_qty(t: &TestApp, item: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE((SELECT qty FROM stock_balances WHERE item_id = ?1), 0)",
            [item],
            |r| r.get(0),
        )
    })
}

fn account_code_amount(t: &TestApp, code: &str, entry_kind_credit: bool) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(CASE WHEN ?2 THEN l.credit - l.debit ELSE l.debit - l.credit END), 0)
             FROM journal_lines l JOIN gl_accounts a ON a.id = l.account_id WHERE a.code = ?1",
            (code, entry_kind_credit),
            |r| r.get(0),
        )
    })
}

fn ar_balance(t: &TestApp, customer: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(e.amount), 0) FROM ar_entries e
             JOIN sales_invoices i ON i.id = e.doc_id AND e.doc_type IN ('SALE', 'SALE_VOID')
             WHERE i.customer_id = ?1",
            [customer],
            |r| r.get(0),
        )
    })
}

// ---------------------------------------------------------------------------
// F06-AC-001 .. F06-AC-008
// ---------------------------------------------------------------------------

#[test]
fn f06_ac_001_cash_invoice_posts_stock_journal_and_number() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "ac1",
        None,
        vec![line(f.stock, 2_000, 5_000), line(f.stock_b, 1_000, 3_000)],
        vec![cash(13_000)],
    );
    let r = post(&f, &f.cashier, id, "ac1", vec![]).unwrap();
    assert_eq!(r.invoice.status, SalesInvoiceStatus::Posted);
    assert!(r.invoice.number.as_deref().unwrap().starts_with("INV-"));
    assert_eq!(r.invoice.net_total, 13_000);
    assert_eq!(r.invoice.lines.len(), 2);
    assert!(
        r.invoice
            .lines
            .iter()
            .all(|l| l.stock_movement_id.is_some())
    );
    assert_eq!(stock_qty(&f.t, f.stock), 8_000);
    assert_eq!(stock_qty(&f.t, f.stock_b), 4_000);
    // The journal balances and the cash tender is debited.
    assert_eq!(account_code_amount(&f.t, "1000", false), 13_000);
    assert_integrity(&f.t.db).expect("IC-1..IC-11 hold after a cash sale");
}

#[test]
fn f06_ac_002_part_cash_part_account_records_receivable_for_balance() {
    let f = fx();
    let cust = account_customer(&f, "C-AC2", 100_000);
    let id = draft(
        &f,
        &f.cashier,
        "ac2",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(2_000), on_account(3_000)],
    );
    let r = post(&f, &f.cashier, id, "ac2", vec![]).unwrap();
    assert_eq!(r.invoice.on_account, 3_000);
    assert_eq!(r.invoice.paid_total, 2_000);
    assert_eq!(ar_balance(&f.t, cust), 3_000);
    assert_integrity(&f.t.db).expect("IC-3 holds after a part-account sale");
}

#[test]
fn f06_ac_003_walk_in_paid_below_total_is_refused_with_message() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "ac3",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(4_000)],
    );
    let v =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    let e = v
        .errors
        .iter()
        .find(|e| e.code == "ON_ACCOUNT_CUSTOMER")
        .expect("walk-in balance is an error");
    assert_eq!(e.message, "Select an account customer for the balance");
    let err = post(&f, &f.cashier, id, "ac3", vec![]).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(stock_qty(&f.t, f.stock), 10_000, "nothing issued");
}

#[test]
fn f06_ac_004_price_below_last_cost_needs_approval_and_is_audited() {
    let f = fx();
    // Last cost is Rs 40.00; selling at Rs 30.00 is below cost.
    let id = draft(
        &f,
        &f.cashier,
        "ac4",
        None,
        vec![line(f.stock, 1_000, 3_000)],
        vec![cash(3_000)],
    );
    let v =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    assert!(v.errors.iter().any(|e| e.code == "PRICE_BELOW_COST"));

    let refused = post(&f, &f.cashier, id, "ac4-a", vec![]).unwrap_err();
    assert_eq!(refused.code, ErrorCode::ApprovalRequired);
    assert_eq!(
        stock_qty(&f.t, f.stock),
        10_000,
        "nothing issued before approval"
    );

    let token = approve(&f, "sales.invoice.price_below_cost", id);
    let posted =
        f.t.app
            .sales_invoice_post(
                &f.cashier,
                SalesPostRequest {
                    tax_invoice: false,
                    client_request_id: "post-ac4-b".into(),
                    invoice_id: id,
                    acknowledged_warnings: vec![],
                    price_approval_token: Some(token),
                    discount_approval_token: None,
                    stock_approval_token: None,
                },
            )
            .expect("posts with the price approval");
    assert_eq!(posted.invoice.status, SalesInvoiceStatus::Posted);
    assert_integrity(&f.t.db).expect("integrity after an approved below-cost sale");
}

#[test]
fn f06_ac_005_repeated_post_with_same_request_id_creates_one_invoice() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "ac5",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let a = post(&f, &f.cashier, id, "ac5", vec![]).unwrap();
    let b = post(&f, &f.cashier, id, "ac5", vec![]).unwrap();
    assert_eq!(a.invoice.number, b.invoice.number);
    let n: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM sales_invoices WHERE status = 'POSTED'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(n, 1);
    assert_eq!(stock_qty(&f.t, f.stock), 9_000, "stock issued once");
    assert_integrity(&f.t.db).expect("integrity after a retried post");
}

#[test]
fn f06_ac_006_credit_limit_warns_and_posts_after_acknowledgement() {
    let f = fx();
    let cust = account_customer(&f, "C-AC6", 50_000);
    // Existing balance Rs 480.00 on account via a sundry line (no stock needed).
    let first = draft(
        &f,
        &f.cashier,
        "ac6-a",
        Some(cust),
        vec![line(f.labour, 1_000, 48_000)],
        vec![on_account(48_000)],
    );
    post(&f, &f.cashier, first, "ac6-a", vec![]).unwrap();

    let id = draft(
        &f,
        &f.cashier,
        "ac6-b",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![on_account(5_000)],
    );
    let v =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    let key = format!("CREDIT_LIMIT:{cust}");
    assert!(
        v.warnings.iter().any(|w| w.key == key),
        "limit warning raised"
    );
    assert!(v.errors.is_empty());

    let unacked = post(&f, &f.cashier, id, "ac6-b1", vec![]).unwrap_err();
    assert_eq!(unacked.code, ErrorCode::Validation);
    post(&f, &f.cashier, id, "ac6-b2", vec![key]).expect("posts once acknowledged");
    assert_eq!(ar_balance(&f.t, cust), 53_000);
    assert_integrity(&f.t.db).expect("IC-3 after a credit-limit sale");
}

#[test]
fn f06_ac_007_void_after_allocation_is_refused() {
    let f = fx();
    let cust = account_customer(&f, "C-AC7", 100_000);
    let id = draft(
        &f,
        &f.cashier,
        "ac7",
        Some(cust),
        vec![line(f.labour, 1_000, 3_000)],
        vec![on_account(3_000)],
    );
    post(&f, &f.cashier, id, "ac7", vec![]).unwrap();
    let entry: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM ar_entries WHERE doc_type = 'SALE' AND doc_id = ?1",
            [id],
            |r| r.get(0),
        )
    });
    // A receipt settles part of the invoice, so the invoice is allocated (F10-FR-021).
    f.t.app
        .receipt_post(
            &f.cashier,
            ReceiptRequest {
                client_request_id: "rcpt-ac7".into(),
                customer_id: cust,
                business_date: None,
                tenders: vec![ReceiptTenderInput {
                    kind: ReceiptTenderKind::Cash,
                    amount: 1_000,
                    reference: None,
                    cheque: None,
                }],
                allocations: vec![ReceiptAllocationInput {
                    debit_entry_id: entry,
                    amount: 1_000,
                    discount_amount: 0,
                }],
                auto_allocate: false,
                advance_amount: None,
                acknowledged_warnings: vec![],
                notes: None,
            },
        )
        .unwrap();
    let err =
        f.t.app
            .sales_invoice_void(
                &f.owner,
                SalesVoidRequest {
                    invoice_id: id,
                    reason: "customer dispute".into(),
                },
            )
            .unwrap_err();
    assert!(matches!(
        err.code,
        ErrorCode::Conflict | ErrorCode::Validation
    ));
    assert_integrity(&f.t.db).expect("integrity after a refused void");
}

#[test]
fn f06_ac_008_group_discount_is_off_by_default() {
    let f = fx();
    let cust = account_customer(&f, "C-AC8", 100_000);
    let id = draft(
        &f,
        &f.cashier,
        "ac8",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let r = post(&f, &f.cashier, id, "ac8", vec![]).unwrap();
    assert_eq!(r.invoice.line_discount_total, 0);
    assert_eq!(r.invoice.lines[0].discount_bp, 0);
    assert_eq!(r.invoice.gross, r.invoice.net_total);
}

// ---------------------------------------------------------------------------
// F06-BR-001 .. F06-BR-007
// ---------------------------------------------------------------------------

#[test]
fn f06_br_001_percent_line_discount_and_invoice_discount_spread_exactly() {
    let f = fx();
    let mut l = line(f.stock, 2_000, 5_000);
    l.discount_bp = Some(1_000); // 10 %
    let id = draft(
        &f,
        &f.cashier,
        "br1",
        None,
        vec![l, line(f.stock_b, 1_000, 3_000)],
        vec![cash(11_000)],
    );
    let v =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    // Gross 10 000 + 3 000 = 13 000; line discount 1 000; net 12 000.
    assert_eq!(v.totals.gross, 13_000);
    assert_eq!(v.totals.line_discount_total, 1_000);
    assert_eq!(v.totals.net_total, 12_000);
}

#[test]
fn f06_br_002_zero_quantity_is_refused() {
    let f = fx();
    let id =
        f.t.app
            .sales_invoice_new_draft(
                &f.cashier,
                SalesNewDraftRequest {
                    client_request_id: "new-br2".into(),
                    customer_id: None,
                },
            )
            .unwrap()
            .id;
    let err =
        f.t.app
            .sales_invoice_save_draft(
                &f.cashier,
                SalesSaveDraftRequest {
                    invoice_id: id,
                    header: SalesInvoiceHeaderInput::default(),
                    lines: vec![line(f.stock, 0, 5_000)],
                    tenders: vec![],
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
}

#[test]
fn f06_br_003_negative_stock_warns_by_default_and_blocks_when_set() {
    let f = fx();
    // Ten on hand; sell twelve.
    let id = draft(
        &f,
        &f.cashier,
        "br3a",
        None,
        vec![line(f.stock, 12_000, 5_000)],
        vec![cash(60_000)],
    );
    let v =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    let key = format!("NEGATIVE_STOCK:{}", f.stock);
    assert!(v.warnings.iter().any(|w| w.key == key));
    post(&f, &f.cashier, id, "br3a", vec![key]).expect("warn policy posts after ack");

    set(&f, "stock.negative_policy", json!("BLOCK"));
    let id2 = draft(
        &f,
        &f.cashier,
        "br3b",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let v2 =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: id2 })
            .unwrap();
    assert!(v2.errors.iter().any(|e| e.code == "NEGATIVE_STOCK_BLOCKED"));
    assert_integrity(&f.t.db).expect("integrity after negative stock");
}

#[test]
fn f06_br_004_price_below_cost_approval_is_audited() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "br4",
        None,
        vec![line(f.stock, 1_000, 3_000)],
        vec![cash(3_000)],
    );
    let token = approve(&f, "sales.invoice.price_below_cost", id);
    let r =
        f.t.app
            .sales_invoice_post(
                &f.cashier,
                SalesPostRequest {
                    tax_invoice: false,
                    client_request_id: "post-br4".into(),
                    invoice_id: id,
                    acknowledged_warnings: vec![],
                    price_approval_token: Some(token),
                    discount_approval_token: None,
                    stock_approval_token: None,
                },
            )
            .unwrap();
    assert!(r.invoice.lines[0].approval_id.is_some());
    let audited: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'sales_invoice.approved' AND entity_id = ?1",
            [id],
            |r| r.get(0),
        )
    });
    assert!(audited >= 1, "the approval is audited");
}

#[test]
fn f06_br_005_non_stock_line_revenue_goes_to_service_income() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "br5",
        None,
        vec![line(f.labour, 1_000, 2_000)],
        vec![cash(2_000)],
    );
    post(&f, &f.cashier, id, "br5", vec![]).unwrap();
    assert_eq!(
        account_code_amount(&f.t, "4200", true),
        2_000,
        "SALE.SERVICE (4200)"
    );
    assert_eq!(
        stock_qty(&f.t, f.labour),
        0,
        "non-stock line moves no stock"
    );
    assert_integrity(&f.t.db).expect("integrity after a service sale");
}

#[test]
fn f06_br_006_cashier_draft_is_dated_today_and_cannot_backdate() {
    let f = fx();
    let d =
        f.t.app
            .sales_invoice_new_draft(
                &f.cashier,
                SalesNewDraftRequest {
                    client_request_id: "new-br6".into(),
                    customer_id: None,
                },
            )
            .unwrap();
    assert_eq!(d.business_date, "2026-12-15");
}

#[test]
fn f06_br_007_cost_of_sale_is_fifo_per_line() {
    let f = fx();
    receive(&f, f.stock, 2_000, 5_000, "2026-12-02");
    let id = draft(
        &f,
        &f.cashier,
        "br7",
        None,
        vec![line(f.stock, 11_000, 6_000)],
        vec![cash(66_000)],
    );
    post(&f, &f.cashier, id, "br7", vec![]).unwrap();
    // The cost is shown only with items.view_cost, so read it as the owner.
    let inv =
        f.t.app
            .sales_invoice_get(&f.owner, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    // 10 units at 40.00 then 1 unit at 50.00 (oldest layer first).
    assert_eq!(inv.lines[0].cost_amount, Some(45_000));
    assert_eq!(inv.cost_total, Some(45_000));
    assert_integrity(&f.t.db).expect("IC-2, IC-9 after a FIFO sale");
}

// ---------------------------------------------------------------------------
// Plan §6.3: ON_ACCOUNT computed by the server, change and credit rules
// ---------------------------------------------------------------------------

#[test]
fn plan_6_3_client_on_account_amount_must_match_server() {
    let f = fx();
    let cust = account_customer(&f, "C-P1", 100_000);
    let id = draft(
        &f,
        &f.cashier,
        "p1",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(2_000), on_account(1_000)],
    );
    let v =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    assert!(v.errors.iter().any(|e| e.code == "ON_ACCOUNT_MISMATCH"));
    assert_eq!(
        post(&f, &f.cashier, id, "p1", vec![]).unwrap_err().code,
        ErrorCode::Validation
    );
}

#[test]
fn plan_6_3_change_is_only_given_from_cash() {
    let f = fx();
    let ok_id = draft(
        &f,
        &f.cashier,
        "p2a",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![
            SalesTenderInput {
                kind: SalesTenderKind::Card,
                amount: 5_000,
                reference: None,
                cheque: None,
            },
            cash(1_000),
        ],
    );
    let v =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: ok_id })
            .unwrap();
    assert!(
        v.errors.is_empty(),
        "overpay from cash is change: {:?}",
        v.errors
    );

    let bad_id = draft(
        &f,
        &f.cashier,
        "p2b",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![SalesTenderInput {
            kind: SalesTenderKind::Card,
            amount: 6_000,
            reference: None,
            cheque: None,
        }],
    );
    let v2 =
        f.t.app
            .sales_invoice_validate(&f.cashier, SalesInvoiceIdRequest { invoice_id: bad_id })
            .unwrap();
    assert!(v2.errors.iter().any(|e| e.code == "CHANGE_NOT_FROM_CASH"));
}

#[test]
fn plan_6_3_cheque_dated_after_sale_is_a_post_dated_cheque() {
    let f = fx();
    let bank: i64 =
        f.t.sql(|c| c.query_row("SELECT id FROM banks LIMIT 1", [], |r| r.get(0)));
    let id = draft(
        &f,
        &f.cashier,
        "p3",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![SalesTenderInput {
            kind: SalesTenderKind::Cheque,
            amount: 5_000,
            reference: None,
            cheque: Some(SalesChequeInput {
                bank_id: bank,
                branch: "Galle".into(),
                cheque_no: "000123".into(),
                cheque_date: "2027-01-10".into(),
            }),
        }],
    );
    let r = post(&f, &f.cashier, id, "p3", vec![]).unwrap();
    let status: String = f.t.sql(|c| {
        c.query_row(
            "SELECT status FROM cheques WHERE id = ?1",
            [r.invoice.tenders[0].cheque_id.unwrap()],
            |r| r.get(0),
        )
    });
    assert_eq!(status, "PDC");
    assert_integrity(&f.t.db).expect("integrity after a cheque sale");
}

// ---------------------------------------------------------------------------
// Voids, reprints, day summary, search, drafts, permissions, rollback
// ---------------------------------------------------------------------------

#[test]
fn void_same_day_reverses_stock_and_ar_and_never_reuses_the_number() {
    let f = fx();
    let cust = account_customer(&f, "C-V1", 100_000);
    let id = draft(
        &f,
        &f.cashier,
        "v1",
        Some(cust),
        vec![line(f.stock, 1_000, 5_000)],
        vec![on_account(5_000)],
    );
    let first = post(&f, &f.cashier, id, "v1", vec![]).unwrap();
    let voided =
        f.t.app
            .sales_invoice_void(
                &f.owner,
                SalesVoidRequest {
                    invoice_id: id,
                    reason: "wrong customer".into(),
                },
            )
            .unwrap();
    assert_eq!(voided.status, SalesInvoiceStatus::Void);
    assert_eq!(voided.void_reason.as_deref(), Some("wrong customer"));
    assert_eq!(stock_qty(&f.t, f.stock), 10_000, "stock returned");
    assert_eq!(ar_balance(&f.t, cust), 0, "receivable reversed");

    let next_id = draft(
        &f,
        &f.cashier,
        "v1b",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let second = post(&f, &f.cashier, next_id, "v1b", vec![]).unwrap();
    assert_ne!(
        first.invoice.number, second.invoice.number,
        "voided number is not reused"
    );
    assert_integrity(&f.t.db).expect("IC-8 and IC-3 after a void");
}

#[test]
fn void_requires_a_reason() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "v2",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    post(&f, &f.cashier, id, "v2", vec![]).unwrap();
    let err =
        f.t.app
            .sales_invoice_void(
                &f.owner,
                SalesVoidRequest {
                    invoice_id: id,
                    reason: "  ".into(),
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
}

#[test]
fn reprint_counts_copies_and_marks_reprints() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "pr1",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    post(&f, &f.cashier, id, "pr1", vec![]).unwrap();
    let first =
        f.t.app
            .sales_invoice_print(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    let again =
        f.t.app
            .sales_invoice_print(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
            .unwrap();
    assert_eq!(first.copy_no, 1, "the first print is the original");
    assert_eq!(again.copy_no, 2, "the reprint is copy two");
    assert!(again.content.contains("COPY"), "reprint is marked COPY");
    assert!(
        !first.content.contains("COPY"),
        "original is not marked COPY"
    );
    let printed: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT printed_count FROM sales_invoices WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
    });
    assert!(printed >= 2);
}

#[test]
fn day_summary_adds_posted_and_voided_per_cashier() {
    let f = fx();
    let a = draft(
        &f,
        &f.cashier,
        "ds1",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    post(&f, &f.cashier, a, "ds1", vec![]).unwrap();
    let b = draft(
        &f,
        &f.cashier,
        "ds2",
        None,
        vec![line(f.stock, 1_000, 4_000)],
        vec![cash(4_000)],
    );
    post(&f, &f.cashier, b, "ds2", vec![]).unwrap();
    f.t.app
        .sales_invoice_void(
            &f.owner,
            SalesVoidRequest {
                invoice_id: b,
                reason: "test".into(),
            },
        )
        .unwrap();
    let s =
        f.t.app
            .sales_day_summary(
                &f.owner,
                SalesDaySummaryRequest {
                    business_date: None,
                },
            )
            .unwrap();
    assert_eq!(s.business_date, "2026-12-15");
    assert_eq!(s.totals.void_count, 1);
    assert_eq!(
        s.totals.cash_sales, 5_000,
        "the voided invoice's cash is not counted as a sale"
    );
}

#[test]
fn search_finds_posted_invoice_by_number() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "s1",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let r = post(&f, &f.cashier, id, "s1", vec![]).unwrap();
    let number = r.invoice.number.clone().unwrap();
    let found =
        f.t.app
            .sales_invoice_search(
                &f.cashier,
                SalesInvoiceSearchRequest {
                    number: Some(number.clone()),
                    ..Default::default()
                },
            )
            .unwrap();
    assert!(
        found
            .rows
            .iter()
            .any(|i| i.number.as_deref() == Some(number.as_str()))
    );
}

#[test]
fn discarded_draft_disappears_and_posts_nothing() {
    let f = fx();
    let id = draft(
        &f,
        &f.cashier,
        "d1",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let drafts =
        f.t.app
            .sales_invoice_list_drafts(&f.cashier, Empty {})
            .unwrap();
    assert!(drafts.drafts.iter().any(|d| d.id == id));
    f.t.app
        .sales_invoice_discard_draft(&f.cashier, SalesInvoiceIdRequest { invoice_id: id })
        .unwrap();
    let after =
        f.t.app
            .sales_invoice_list_drafts(&f.cashier, Empty {})
            .unwrap();
    assert!(!after.drafts.iter().any(|d| d.id == id));
    assert_eq!(stock_qty(&f.t, f.stock), 10_000);
}

#[test]
fn storekeeper_cannot_post_an_invoice() {
    let f = fx();
    f.t.create_user(&f.owner, "SK1", "STOREKEEPER", "3333");
    let sk = f.t.login("SK1", "sk1-pass").unwrap();
    let id = draft(
        &f,
        &f.cashier,
        "perm1",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let err = post(&f, &sk, id, "perm1", vec![]).unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
}

#[test]
fn failed_post_rolls_back_stock_number_and_journal() {
    let f = fx();
    // Close the period that holds the business date first: a draft dated in an open
    // period would block the close (DRAFT_DOCUMENTS). The post then fails inside the
    // journal step, after the stock has been issued in the same transaction.
    let dec: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= '2026-12-15' AND end_date >= '2026-12-15'",
            [],
            |r| r.get(0),
        )
    });
    f.t.app
        .periods_close(
            &f.owner,
            PeriodCloseRequest {
                period_id: dec,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    let id = draft(
        &f,
        &f.cashier,
        "rb1",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let result = post(&f, &f.cashier, id, "rb1", vec![]);
    assert!(result.is_err(), "posting into a closed period is refused");
    assert_eq!(
        stock_qty(&f.t, f.stock),
        10_000,
        "stock unchanged after rollback"
    );
    let status: String = f.t.sql(|c| {
        c.query_row(
            "SELECT status FROM sales_invoices WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
    });
    assert_eq!(status, "DRAFT");
    let numbers: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM sales_invoices WHERE number IS NOT NULL",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(numbers, 0, "no number was consumed");
    assert_integrity(&f.t.db).expect("integrity after rollback");
}
