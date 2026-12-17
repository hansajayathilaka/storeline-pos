//! Shared fixture for the F07 returns and F10 receivables service tests. Mirrors the
//! F06 sales test helpers: a seeded company with an owner, a cashier and a storekeeper,
//! stock items with receipts at known costs, and account customers.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use sl_app::AppError;
use sl_app::Ctx;
use sl_app::inventory::{self, Receipt, Source, movement_lines, post_journal};
use sl_app::ports::NewApEntry;
use sl_contract::dto::{
    ApproveRequest, CustomerCreateRequest, ItemCreateRequest, PeriodCloseRequest,
    PeriodsSetupRequest, SalesInvoiceHeaderInput, SalesInvoiceIdRequest, SalesLineInput,
    SalesNewDraftRequest, SalesPostRequest, SalesPostResponse, SalesSaveDraftRequest,
    SalesTenderInput, SalesTenderKind, SettingValue, SettingsUpdateRequest, SupplierCreateRequest,
};
use sl_domain::date::DateYmd;
use sl_domain::stock::MovementKind;
use sl_testkit::app::START;
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp};

pub struct Fx {
    pub t: TestApp,
    pub owner: Ctx,
    pub cashier: Ctx,
    pub storekeeper: Ctx,
    pub owner_id: i64,
    pub cat: i64,
    /// Stock item: 10 units received at Rs 40.00, last cost Rs 40.00.
    pub stock: i64,
    /// Second stock item: 5 units received at Rs 20.00, last cost Rs 20.00.
    pub stock_b: i64,
    /// Non-stock sundry line (labour).
    pub labour: i64,
}

pub fn fx() -> Fx {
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
    t.create_user(&owner, "SKP1", "STOREKEEPER", "3333");
    let cashier = t.login("CSH1", "csh1-pass").unwrap();
    let storekeeper = t.login("SKP1", "skp1-pass").unwrap();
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
        storekeeper,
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

pub fn user_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| c.query_row("SELECT id FROM users WHERE code = ?1", [code], |r| r.get(0)))
}

pub fn new_item(f: &Fx, tag: &str, is_stock: bool) -> i64 {
    f.t.app
        .items_create(
            &f.owner,
            ItemCreateRequest {
                tax_code_id: None,
                client_request_id: format!("item-{tag}"),
                code: None,
                description: format!("Returns test part {tag}"),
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

pub fn set_last_cost(f: &Fx, item: i64, cost: i64) {
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET last_cost = ?2 WHERE id = ?1",
            (item, cost),
        )
    });
}

/// Receive stock and post its journal, as a purchase document would (F05 test pattern).
pub fn receive(f: &Fx, item: i64, qty: i64, cost: i64, date: &str) {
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

pub fn supplier(f: &Fx) -> i64 {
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
                tax_status: None,
                tax_no: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .supplier
        .id
}

/// An account customer with a credit limit and 30 credit days (F10-FR-001).
pub fn account_customer(f: &Fx, code: &str, limit: i64) -> i64 {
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
                tax_status: None,
                tax_no: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .customer
        .id
}

pub fn line(item: i64, qty: i64, price: i64) -> SalesLineInput {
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

pub fn cash(amount: i64) -> SalesTenderInput {
    SalesTenderInput {
        kind: SalesTenderKind::Cash,
        amount,
        reference: None,
        cheque: None,
    }
}

pub fn on_account(amount: i64) -> SalesTenderInput {
    SalesTenderInput {
        kind: SalesTenderKind::OnAccount,
        amount,
        reference: None,
        cheque: None,
    }
}

/// Creates a draft and saves its content, with an optional invoice discount.
pub fn draft_with(
    f: &Fx,
    ctx: &Ctx,
    key: &str,
    customer: Option<i64>,
    invoice_discount: Option<i64>,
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
                    invoice_discount,
                    ..Default::default()
                },
                lines,
                tenders,
            },
        )
        .unwrap();
    d.id
}

pub fn draft(
    f: &Fx,
    ctx: &Ctx,
    key: &str,
    customer: Option<i64>,
    lines: Vec<SalesLineInput>,
    tenders: Vec<SalesTenderInput>,
) -> i64 {
    draft_with(f, ctx, key, customer, None, lines, tenders)
}

/// Posts an invoice and returns the posted response (F06-FR-001..).
pub fn post_invoice(f: &Fx, ctx: &Ctx, id: i64, key: &str) -> SalesPostResponse {
    f.t.app
        .sales_invoice_post(
            ctx,
            SalesPostRequest {
                tax_invoice: false,
                client_request_id: format!("post-{key}"),
                invoice_id: id,
                acknowledged_warnings: vec![],
                price_approval_token: None,
                discount_approval_token: None,
                stock_approval_token: None,
            },
        )
        .unwrap()
}

/// Posts an invoice of the given lines and tenders in one step.
pub fn sell(
    f: &Fx,
    ctx: &Ctx,
    key: &str,
    customer: Option<i64>,
    lines: Vec<SalesLineInput>,
    tenders: Vec<SalesTenderInput>,
) -> SalesPostResponse {
    let id = draft(f, ctx, key, customer, lines, tenders);
    post_invoice(f, ctx, id, key)
}

/// Owner approval for an action on a return (F07-AC-004).
pub fn approve_return(f: &Fx, action: &str, return_id: i64) -> String {
    f.t.app
        .auth_approve(
            &f.cashier,
            ApproveRequest {
                action: action.into(),
                approver_code: OWNER_CODE.into(),
                secret: OWNER_PASSWORD.into(),
                reason: "test approval".into(),
                entity_type: Some("SALES_RETURN".into()),
                entity_id: Some(return_id),
            },
        )
        .unwrap()
        .approval_token
}

pub fn set_setting(f: &Fx, key: &str, value: serde_json::Value) {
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
pub fn stock_qty(t: &TestApp, item: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE((SELECT qty FROM stock_balances WHERE item_id = ?1), 0)",
            [item],
            |r| r.get(0),
        )
    })
}

/// A customer's balance: Σ of the receivables ledger (F10-BR-001).
pub fn balance(t: &TestApp, customer: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(amount), 0) FROM ar_entries WHERE customer_id = ?1",
            [customer],
            |r| r.get(0),
        )
    })
}

/// The ledger entry id of a document (`doc_type`, `doc_id`).
pub fn entry_of(t: &TestApp, doc_type: &str, doc_id: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM ar_entries WHERE doc_type = ?1 AND doc_id = ?2",
            (doc_type, doc_id),
            |r| r.get(0),
        )
    })
}

/// Closes the open period that holds today, so the next posting fails (rollback tests).
pub fn close_today(f: &Fx) {
    let period: i64 = f.t.sql(|c| {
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
                period_id: period,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
}

/// The invoice's number, for printed text checks.
pub fn invoice_number(f: &Fx, ctx: &Ctx, id: i64) -> String {
    f.t.app
        .sales_invoice_get(ctx, SalesInvoiceIdRequest { invoice_id: id })
        .unwrap()
        .number
        .unwrap()
}

pub fn assert_err_code(err: &AppError, code: sl_contract::ErrorCode) {
    assert_eq!(err.code, code, "unexpected error: {}", err.message);
}
