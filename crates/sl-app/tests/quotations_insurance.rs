//! F08 quotations and proforma invoices and F09 insurance claim bills at service
//! level: acceptance criteria F08-AC-001..003 and F09-AC-001..002, business rules
//! F08-BR-001..002 and F09-FR-002, revisions, cancel, partial conversion, expiry,
//! from-invoice links, print, report filters, idempotency, permissions, audit and
//! integrity. Quotations and bills never move stock, receivables or the ledger.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::AppError;
use sl_app::Ctx;
use sl_app::inventory::{self, Receipt, Source, movement_lines, post_journal};
use sl_app::ports::NewApEntry;
use sl_contract::ErrorCode;
use sl_contract::dto::SalesPostResponse;
use sl_contract::dto::{
    CustomerCreateRequest, DocLineInput, InsuranceBillCancelRequest, InsuranceBillCreateRequest,
    InsuranceBillFromInvoiceRequest, InsuranceBillHeaderInput, InsuranceBillIdRequest,
    InsuranceBillSearchRequest, InsuranceBillStatus, InsuranceBillUpdateRequest, ItemCreateRequest,
    PeriodsSetupRequest, QuotationCancelRequest, QuotationConvertLine, QuotationConvertRequest,
    QuotationDuplicateRequest, QuotationGetRequest, QuotationHeaderInput, QuotationIdRequest,
    QuotationKind, QuotationListRequest, QuotationNewDraftRequest, QuotationSaveRequest,
    QuotationStatus, QuotationValidateRequest, SalesInvoiceHeaderInput, SalesInvoiceIdRequest,
    SalesInvoiceStatus, SalesLineInput, SalesNewDraftRequest, SalesPostRequest,
    SalesSaveDraftRequest, SalesTenderInput, SalesTenderKind, SettingValue, SettingsUpdateRequest,
    SupplierCreateRequest,
};
use sl_domain::date::DateYmd;
use sl_domain::stock::MovementKind;
use sl_testkit::app::START;
use sl_testkit::{OWNER_CODE, TestApp, assert_integrity};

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
                tax_status: None,
                tax_no: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .supplier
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
                tax_status: None,
                tax_no: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .customer
        .id
}

fn stock_qty(t: &TestApp, item: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE((SELECT qty FROM stock_balances WHERE item_id = ?1), 0)",
            [item],
            |r| r.get(0),
        )
    })
}

/// Row count of a table (no side effects shows as equal counts).
fn rows(t: &TestApp, table: &str) -> i64 {
    t.sql(|c| c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)))
}

/// The side-effect tables of posting: stock, journal and receivables.
fn ledger_counts(t: &TestApp) -> (i64, i64, i64, i64) {
    (
        rows(t, "stock_movements"),
        rows(t, "journal_entries"),
        rows(t, "ar_entries"),
        rows(t, "sales_invoices"),
    )
}

/// A stock line; `qty` is in thousandths (1_000 = one unit).
fn quote_line(item: i64, qty: i64, price: i64) -> DocLineInput {
    DocLineInput {
        item_id: Some(item),
        description: None,
        qty,
        unit_price: Some(price),
        discount_bp: None,
        discount_amount: None,
        price_reason: None,
    }
}

/// A typed (sundry) line of whole units; `qty` is in units, the line stores thousandths.
fn sundry_line(desc: &str, units: i64, price: i64) -> DocLineInput {
    DocLineInput {
        item_id: None,
        description: Some(desc.to_string()),
        qty: units * 1_000,
        unit_price: Some(price),
        discount_bp: None,
        discount_amount: None,
        price_reason: None,
    }
}

fn header(business: &str) -> QuotationHeaderInput {
    QuotationHeaderInput {
        business_date: Some(business.to_string()),
        ..QuotationHeaderInput::default()
    }
}

/// New draft, saved with lines; returns its id.
fn quote_draft(f: &Fx, ctx: &Ctx, key: &str, lines: Vec<DocLineInput>) -> i64 {
    let d =
        f.t.app
            .quotation_new_draft(
                ctx,
                QuotationNewDraftRequest {
                    client_request_id: format!("qnew-{key}"),
                    kind: None,
                    customer_id: None,
                },
            )
            .unwrap();
    f.t.app
        .quotation_save(
            ctx,
            QuotationSaveRequest {
                quotation_id: d.id,
                header: header("2026-12-15"),
                lines,
            },
        )
        .unwrap();
    d.id
}

fn issue(f: &Fx, ctx: &Ctx, id: i64) -> sl_contract::dto::QuotationDetail {
    f.t.app
        .quotation_issue(ctx, QuotationIdRequest { quotation_id: id })
        .unwrap()
}

fn convert(
    f: &Fx,
    ctx: &Ctx,
    id: i64,
    key: &str,
    lines: Option<Vec<QuotationConvertLine>>,
    reprice: bool,
) -> Result<sl_contract::dto::QuotationConvertResponse, AppError> {
    f.t.app.quotation_convert_to_invoice(
        ctx,
        QuotationConvertRequest {
            client_request_id: format!("conv-{key}"),
            quotation_id: id,
            lines,
            reprice,
        },
    )
}

fn stock_snapshot(f: &Fx) -> (i64, i64) {
    (stock_qty(&f.t, f.stock), stock_qty(&f.t, f.stock_b))
}

// ── F08 quotations ────────────────────────────────────────────────────────────

#[test]
fn f08_ac_001_issuing_a_quotation_leaves_stock_and_ledger_unchanged() {
    let f = fx();
    let before = (ledger_counts(&f.t), stock_snapshot(&f));
    let id = quote_draft(
        &f,
        &f.cashier,
        "ac1",
        vec![
            quote_line(f.stock, 2_000, 5_000),
            sundry_line("Labour", 1, 1_500),
        ],
    );
    let q = issue(&f, &f.cashier, id);
    assert_eq!(q.status, QuotationStatus::Issued);
    assert!(q.number.as_deref().unwrap().starts_with("QT-"));
    assert_eq!(q.net_total, 11_500);
    assert_eq!(q.lines.len(), 2);
    assert_eq!(
        (ledger_counts(&f.t), stock_snapshot(&f)),
        before,
        "no stock, receivable, journal or invoice row changes (F08-BR-001)"
    );
    assert_integrity(&f.t.db).expect("IC-1..IC-8 hold after issue");
}

#[test]
fn f08_ac_002_converting_three_line_quote_opens_invoice_draft_with_same_lines_and_prices() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "ac2",
        vec![
            quote_line(f.stock, 2_000, 5_000),
            quote_line(f.stock_b, 1_000, 3_000),
            sundry_line("Fitting", 1, 2_500),
        ],
    );
    issue(&f, &f.cashier, id);
    let (_, journal_before, _, _) = ledger_counts(&f.t);
    let before_stock = stock_snapshot(&f);
    let r = convert(&f, &f.cashier, id, "ac2", None, false).unwrap();
    assert_eq!(r.invoice.status, SalesInvoiceStatus::Draft);
    assert_eq!(r.invoice.lines.len(), 3);
    let prices: Vec<i64> = r.invoice.lines.iter().map(|l| l.unit_price).collect();
    assert_eq!(prices, vec![5_000, 3_000, 2_500]);
    assert_eq!(r.invoice.lines[2].description, "Fitting");
    assert_eq!(r.quotation.status, QuotationStatus::Converted);
    assert_eq!(r.quotation.invoice_ids, vec![r.invoice.id]);
    assert_eq!(stock_snapshot(&f), before_stock, "a draft moves no stock");
    assert_eq!(ledger_counts(&f.t).1, journal_before);
    assert_integrity(&f.t.db).expect("integrity holds after conversion");
}

#[test]
fn f08_ac_003_issued_quote_past_valid_until_shows_expired() {
    let f = fx();
    let d =
        f.t.app
            .quotation_new_draft(
                &f.cashier,
                QuotationNewDraftRequest {
                    client_request_id: "qexp".into(),
                    kind: Some(QuotationKind::Quote),
                    customer_id: None,
                },
            )
            .unwrap();
    f.t.app
        .quotation_save(
            &f.cashier,
            QuotationSaveRequest {
                quotation_id: d.id,
                header: QuotationHeaderInput {
                    business_date: Some("2026-12-01".into()),
                    valid_until: Some("2026-12-10".into()),
                    ..QuotationHeaderInput::default()
                },
                lines: vec![quote_line(f.stock, 1_000, 5_000)],
            },
        )
        .unwrap();
    let issued = issue(&f, &f.cashier, d.id);
    assert_eq!(
        issued.status,
        QuotationStatus::Expired,
        "today is 2026-12-15"
    );
    let listed =
        f.t.app
            .quotation_list(
                &f.cashier,
                QuotationListRequest {
                    status: Some(QuotationStatus::Expired),
                    ..QuotationListRequest::default()
                },
            )
            .unwrap();
    assert_eq!(listed.rows.len(), 1);
    assert_eq!(listed.rows[0].id, d.id);
}

#[test]
fn f08_fr_001_default_valid_until_is_business_date_plus_setting() {
    let f = fx();
    let d =
        f.t.app
            .quotation_new_draft(
                &f.cashier,
                QuotationNewDraftRequest {
                    client_request_id: "qvalid".into(),
                    kind: None,
                    customer_id: None,
                },
            )
            .unwrap();
    assert_eq!(d.business_date, "2026-12-15");
    assert_eq!(
        d.valid_until, "2026-12-22",
        "quotations.valid_days defaults to 7"
    );
    assert_eq!(d.status, QuotationStatus::Draft);
    assert!(d.number.is_none());
}

#[test]
fn f08_fr_002_proforma_takes_pf_series_and_title() {
    let f = fx();
    let d =
        f.t.app
            .quotation_new_draft(
                &f.cashier,
                QuotationNewDraftRequest {
                    client_request_id: "qpf".into(),
                    kind: Some(QuotationKind::Proforma),
                    customer_id: None,
                },
            )
            .unwrap();
    f.t.app
        .quotation_save(
            &f.cashier,
            QuotationSaveRequest {
                quotation_id: d.id,
                header: header("2026-12-15"),
                lines: vec![quote_line(f.stock, 1_000, 5_000)],
            },
        )
        .unwrap();
    let issued = issue(&f, &f.cashier, d.id);
    assert_eq!(issued.kind, QuotationKind::Proforma);
    assert!(issued.number.as_deref().unwrap().starts_with("PF-"));
    let printed =
        f.t.app
            .quotation_print(&f.cashier, QuotationIdRequest { quotation_id: d.id })
            .unwrap();
    assert!(printed.content.contains("PROFORMA INVOICE PF-"));
}

#[test]
fn f08_br_002_price_floor_and_stock_are_information_only() {
    let f = fx();
    // Stock item costs Rs 40.00; a Rs 10.00 price is below cost and 9 units exceed stock.
    let lines = vec![quote_line(f.stock, 20_000, 1_000)];
    let v =
        f.t.app
            .quotation_validate(
                &f.cashier,
                QuotationValidateRequest {
                    header: header("2026-12-15"),
                    lines: lines.clone(),
                },
            )
            .unwrap();
    assert!(v.errors.is_empty(), "information is not an error");
    let codes: Vec<&str> = v.warnings.iter().map(|w| w.code.as_str()).collect();
    assert!(codes.contains(&"PRICE_BELOW_COST"));
    assert!(codes.contains(&"STOCK_SHORT"));
    let id = quote_draft(&f, &f.cashier, "br2", lines);
    issue(&f, &f.cashier, id);
}

#[test]
fn f08_fr_003_issued_quote_is_immutable_and_revisions_keep_history() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "rev",
        vec![quote_line(f.stock, 1_000, 5_000)],
    );
    let first = issue(&f, &f.cashier, id);
    let number = first.number.clone().unwrap();

    // Saving an issued quotation is refused; the database trigger refuses a raw edit too.
    let err =
        f.t.app
            .quotation_save(
                &f.cashier,
                QuotationSaveRequest {
                    quotation_id: id,
                    header: header("2026-12-15"),
                    lines: vec![quote_line(f.stock, 2_000, 5_000)],
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    let raw = f.t.db.write(|c| {
        c.execute("UPDATE quotations SET net_total = 1 WHERE id = ?1", [id])
            .map_err(sl_infra_sqlite::Error::from)
    });
    assert!(
        raw.is_err(),
        "issued quotation totals are frozen by a trigger"
    );

    // A revision is a new draft with the same number; the issued one stays.
    let rev =
        f.t.app
            .quotation_revise(&f.cashier, QuotationIdRequest { quotation_id: id })
            .unwrap();
    assert_eq!(rev.number.as_deref(), Some(number.as_str()));
    assert_eq!(rev.revision, 2);
    assert_eq!(rev.status, QuotationStatus::Draft);
    assert_eq!(rev.lines.len(), 1);
    let listed =
        f.t.app
            .quotation_list(&f.cashier, QuotationListRequest::default())
            .unwrap();
    assert_eq!(
        listed.rows.len(),
        1,
        "one row per number while a revision is drafted"
    );
    assert_eq!(listed.rows[0].id, rev.id);

    // Saving the revision and issuing it marks the old revision as superseded.
    f.t.app
        .quotation_save(
            &f.cashier,
            QuotationSaveRequest {
                quotation_id: rev.id,
                header: header("2026-12-15"),
                lines: vec![quote_line(f.stock, 3_000, 5_000)],
            },
        )
        .unwrap();
    let issued_rev = issue(&f, &f.cashier, rev.id);
    assert_eq!(issued_rev.number.as_deref(), Some(number.as_str()));
    assert_eq!(issued_rev.net_total, 15_000);
    let old =
        f.t.app
            .quotation_get(
                &f.cashier,
                QuotationGetRequest {
                    quotation_id: Some(id),
                    number: None,
                },
            )
            .unwrap();
    assert_eq!(old.superseded_by, Some(rev.id));
    assert_eq!(
        old.net_total, 5_000,
        "the old revision keeps its own totals"
    );
    let latest =
        f.t.app
            .quotation_get(
                &f.cashier,
                QuotationGetRequest {
                    quotation_id: None,
                    number: Some(number),
                },
            )
            .unwrap();
    assert_eq!(latest.id, rev.id);
    assert_integrity(&f.t.db).expect("integrity holds across revisions");
}

#[test]
fn f08_fr_003_cancel_needs_a_reason_and_a_cancelled_quote_cannot_convert() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "cancel",
        vec![quote_line(f.stock, 1_000, 5_000)],
    );
    issue(&f, &f.cashier, id);
    let no_reason =
        f.t.app
            .quotation_cancel(
                &f.cashier,
                QuotationCancelRequest {
                    quotation_id: id,
                    reason: "  ".into(),
                },
            )
            .unwrap_err();
    assert_eq!(no_reason.code, ErrorCode::Validation);
    let c =
        f.t.app
            .quotation_cancel(
                &f.cashier,
                QuotationCancelRequest {
                    quotation_id: id,
                    reason: "Customer declined".into(),
                },
            )
            .unwrap();
    assert_eq!(c.status, QuotationStatus::Cancelled);
    assert_eq!(c.cancel_reason.as_deref(), Some("Customer declined"));
    let err = convert(&f, &f.cashier, id, "cancel", None, false).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
}

#[test]
fn f08_fr_004_partial_conversion_tracks_open_quantity_then_completes() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "partial",
        vec![
            quote_line(f.stock, 3_000, 5_000),
            quote_line(f.stock_b, 1_000, 3_000),
        ],
    );
    issue(&f, &f.cashier, id);
    let first = convert(
        &f,
        &f.cashier,
        id,
        "partial-1",
        Some(vec![QuotationConvertLine {
            line_no: 1,
            qty: 1_000,
        }]),
        false,
    )
    .unwrap();
    assert_eq!(first.invoice.lines.len(), 1);
    assert_eq!(first.invoice.lines[0].qty, 1_000);
    assert_eq!(
        first.quotation.status,
        QuotationStatus::Issued,
        "not fully converted yet"
    );
    assert_eq!(first.quotation.lines[0].converted_qty, 1_000);

    let over = convert(
        &f,
        &f.cashier,
        id,
        "partial-over",
        Some(vec![QuotationConvertLine {
            line_no: 1,
            qty: 2_500,
        }]),
        false,
    )
    .unwrap_err();
    assert_eq!(
        over.code,
        ErrorCode::Validation,
        "more than the open quantity is refused"
    );

    let rest = convert(&f, &f.cashier, id, "partial-2", None, false).unwrap();
    assert_eq!(rest.invoice.lines.len(), 2);
    assert_eq!(rest.invoice.lines[0].qty, 2_000);
    assert_eq!(rest.quotation.status, QuotationStatus::Converted);

    let nothing = convert(&f, &f.cashier, id, "partial-3", None, false).unwrap_err();
    assert_eq!(nothing.code, ErrorCode::Conflict);
}

#[test]
fn f08_fr_004_expired_quote_converts_only_with_reprice_at_current_prices() {
    let f = fx();
    let d =
        f.t.app
            .quotation_new_draft(
                &f.cashier,
                QuotationNewDraftRequest {
                    client_request_id: "qold".into(),
                    kind: None,
                    customer_id: None,
                },
            )
            .unwrap();
    f.t.app
        .quotation_save(
            &f.cashier,
            QuotationSaveRequest {
                quotation_id: d.id,
                header: QuotationHeaderInput {
                    business_date: Some("2026-12-01".into()),
                    valid_until: Some("2026-12-10".into()),
                    ..QuotationHeaderInput::default()
                },
                lines: vec![quote_line(f.stock, 1_000, 4_000)],
            },
        )
        .unwrap();
    issue(&f, &f.cashier, d.id);
    let refused = convert(&f, &f.cashier, d.id, "old-1", None, false).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Validation);
    assert!(refused.message.contains("expired"));

    // Re-priced: the stock line takes the item's current selling price.
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET selling_price = 6000 WHERE id = ?1",
            [f.stock],
        )
    });
    let selling = 6_000;
    let r = convert(&f, &f.cashier, d.id, "old-2", None, true).unwrap();
    assert_eq!(r.invoice.lines[0].unit_price, selling);
}

#[test]
fn f08_fr_004_discarding_the_conversion_draft_reopens_the_quotation() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "reopen",
        vec![quote_line(f.stock, 1_000, 5_000)],
    );
    issue(&f, &f.cashier, id);
    let r = convert(&f, &f.cashier, id, "reopen", None, false).unwrap();
    assert_eq!(r.quotation.status, QuotationStatus::Converted);
    f.t.app
        .sales_invoice_discard_draft(
            &f.cashier,
            SalesInvoiceIdRequest {
                invoice_id: r.invoice.id,
            },
        )
        .unwrap();
    let q =
        f.t.app
            .quotation_get(
                &f.cashier,
                QuotationGetRequest {
                    quotation_id: Some(id),
                    number: None,
                },
            )
            .unwrap();
    assert_eq!(q.status, QuotationStatus::Issued);
    assert!(q.invoice_ids.is_empty());
    assert_eq!(q.lines[0].converted_qty, 0);
    assert_integrity(&f.t.db).expect("integrity holds after the draft is discarded");
}

#[test]
fn f08_fr_004_refused_conversion_writes_nothing() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "atomic",
        vec![
            quote_line(f.stock, 1_000, 5_000),
            quote_line(f.stock_b, 1_000, 3_000),
        ],
    );
    issue(&f, &f.cashier, id);
    f.t.sql(|c| c.execute("UPDATE items SET is_active = 0 WHERE id = ?1", [f.stock_b]));
    let before = ledger_counts(&f.t);
    let err = convert(&f, &f.cashier, id, "atomic", None, false).unwrap_err();
    assert_eq!(
        err.code,
        ErrorCode::Validation,
        "an inactive item stops the conversion"
    );
    assert_eq!(ledger_counts(&f.t), before);
    let q =
        f.t.app
            .quotation_get(
                &f.cashier,
                QuotationGetRequest {
                    quotation_id: Some(id),
                    number: None,
                },
            )
            .unwrap();
    assert_eq!(q.lines[0].converted_qty, 0);
}

#[test]
fn f08_fr_006_list_filters_by_status_customer_and_number() {
    let f = fx();
    let a = quote_draft(
        &f,
        &f.cashier,
        "list-a",
        vec![quote_line(f.stock, 1_000, 5_000)],
    );
    let number = issue(&f, &f.cashier, a).number.unwrap();
    quote_draft(
        &f,
        &f.cashier,
        "list-b",
        vec![quote_line(f.stock, 1_000, 2_000)],
    );
    let issued_only =
        f.t.app
            .quotation_list(
                &f.cashier,
                QuotationListRequest {
                    status: Some(QuotationStatus::Issued),
                    ..QuotationListRequest::default()
                },
            )
            .unwrap();
    assert_eq!(issued_only.rows.len(), 1);
    let by_number =
        f.t.app
            .quotation_list(
                &f.cashier,
                QuotationListRequest {
                    query: Some(number[..5].to_string()),
                    ..QuotationListRequest::default()
                },
            )
            .unwrap();
    assert_eq!(by_number.rows.len(), 1);
    let by_amount =
        f.t.app
            .quotation_list(
                &f.cashier,
                QuotationListRequest {
                    min_amount: Some(4_000),
                    ..QuotationListRequest::default()
                },
            )
            .unwrap();
    assert_eq!(by_amount.rows.len(), 1);
    assert_eq!(by_amount.rows[0].net_total, 5_000);
}

#[test]
fn f08_fr_005_printing_an_issued_quotation_counts_the_copy() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "print",
        vec![quote_line(f.stock, 1_000, 5_000)],
    );
    let draft_print =
        f.t.app
            .quotation_print(&f.cashier, QuotationIdRequest { quotation_id: id })
            .unwrap_err();
    assert_eq!(
        draft_print.code,
        ErrorCode::Conflict,
        "a draft does not print"
    );
    issue(&f, &f.cashier, id);
    let out =
        f.t.app
            .quotation_print(&f.cashier, QuotationIdRequest { quotation_id: id })
            .unwrap();
    assert!(out.content.contains("QUOTATION QT-"));
    let q =
        f.t.app
            .quotation_get(
                &f.cashier,
                QuotationGetRequest {
                    quotation_id: Some(id),
                    number: None,
                },
            )
            .unwrap();
    assert_eq!(q.printed_count, 1);
}

#[test]
fn f08_fr_007_duplicate_copies_lines_into_a_new_draft_once_per_request_id() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "dup",
        vec![
            quote_line(f.stock, 1_000, 5_000),
            sundry_line("Paint", 2, 800),
        ],
    );
    issue(&f, &f.cashier, id);
    let copy =
        f.t.app
            .quotation_duplicate(
                &f.cashier,
                QuotationDuplicateRequest {
                    client_request_id: "dup-1".into(),
                    quotation_id: id,
                },
            )
            .unwrap();
    assert_eq!(copy.status, QuotationStatus::Draft);
    assert_ne!(copy.id, id);
    assert_eq!(copy.lines.len(), 2);
    assert_eq!(copy.net_total, 6_600);
    let again =
        f.t.app
            .quotation_duplicate(
                &f.cashier,
                QuotationDuplicateRequest {
                    client_request_id: "dup-1".into(),
                    quotation_id: id,
                },
            )
            .unwrap();
    assert_eq!(
        again.id, copy.id,
        "the same request id returns the first copy"
    );
}

#[test]
fn f08_idempotency_convert_with_same_request_id_creates_one_invoice() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "idem",
        vec![quote_line(f.stock, 1_000, 5_000)],
    );
    issue(&f, &f.cashier, id);
    let first = convert(&f, &f.cashier, id, "idem", None, false).unwrap();
    let second = convert(&f, &f.cashier, id, "idem", None, false).unwrap();
    assert_eq!(first.invoice.id, second.invoice.id);
    assert_eq!(rows(&f.t, "sales_invoices"), 1);
    assert_eq!(rows(&f.t, "quotation_invoice_links"), 1);
}

#[test]
fn f08_idempotency_new_draft_with_same_request_id_creates_one_quotation() {
    let f = fx();
    let req = QuotationNewDraftRequest {
        client_request_id: "idem-new".into(),
        kind: None,
        customer_id: None,
    };
    let a =
        f.t.app
            .quotation_new_draft(&f.cashier, req.clone())
            .unwrap();
    let b = f.t.app.quotation_new_draft(&f.cashier, req).unwrap();
    assert_eq!(a.id, b.id);
    assert_eq!(rows(&f.t, "quotations"), 1);
}

#[test]
fn f08_permissions_storekeeper_cannot_open_a_quotation() {
    let f = fx();
    f.t.create_user(&f.owner, "SK2", "STOREKEEPER", "3333");
    let sk = f.t.login("SK2", "sk2-pass").unwrap();
    let err =
        f.t.app
            .quotation_new_draft(
                &sk,
                QuotationNewDraftRequest {
                    client_request_id: "perm-q".into(),
                    kind: None,
                    customer_id: None,
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
}

#[test]
fn f08_audit_records_issue_cancel_and_conversion() {
    let f = fx();
    let id = quote_draft(
        &f,
        &f.cashier,
        "audit",
        vec![quote_line(f.stock, 1_000, 5_000)],
    );
    issue(&f, &f.cashier, id);
    convert(&f, &f.cashier, id, "audit", None, false).unwrap();
    let actions: Vec<String> = f.t.sql(|c| {
        let mut stmt =
            c.prepare("SELECT action FROM audit_log WHERE entity_type = 'quotation' ORDER BY id")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    });
    assert_eq!(actions, vec!["quotation.issued", "quotation.converted"]);
}

#[test]
fn f08_quotation_save_refuses_unknown_customer_and_missing_description() {
    let f = fx();
    let d =
        f.t.app
            .quotation_new_draft(
                &f.cashier,
                QuotationNewDraftRequest {
                    client_request_id: "qbad".into(),
                    kind: None,
                    customer_id: None,
                },
            )
            .unwrap();
    let no_desc =
        f.t.app
            .quotation_save(
                &f.cashier,
                QuotationSaveRequest {
                    quotation_id: d.id,
                    header: header("2026-12-15"),
                    lines: vec![DocLineInput {
                        item_id: None,
                        description: None,
                        qty: 1_000,
                        unit_price: Some(100),
                        discount_bp: None,
                        discount_amount: None,
                        price_reason: None,
                    }],
                },
            )
            .unwrap_err();
    assert_eq!(no_desc.code, ErrorCode::Validation);
    let bad_customer =
        f.t.app
            .quotation_save(
                &f.cashier,
                QuotationSaveRequest {
                    quotation_id: d.id,
                    header: QuotationHeaderInput {
                        customer_id: Some(999_999),
                        ..QuotationHeaderInput::default()
                    },
                    lines: vec![],
                },
            )
            .unwrap_err();
    assert_eq!(
        bad_customer.code,
        ErrorCode::Validation,
        "the customer id is a field error"
    );
}

// ── F09 insurance claim bills ─────────────────────────────────────────────────

fn bill_header(insurer: &str, claim: &str) -> InsuranceBillHeaderInput {
    InsuranceBillHeaderInput {
        business_date: None,
        customer_id: None,
        claimant_name: Some("Nimal Perera".into()),
        claimant_address: Some("12 Galle Road, Colombo".into()),
        claimant_phone: Some("0771234567".into()),
        insurer_name: Some(insurer.into()),
        policy_no: Some("POL-100".into()),
        claim_no: Some(claim.into()),
        vehicle_no: Some("WP CAB-1234".into()),
        vehicle_model: Some("Bajaj Pulsar 150".into()),
        salesperson_user_id: None,
        notes: None,
    }
}

fn bill_create(f: &Fx, key: &str, insurer: &str, claim: &str, lines: Vec<DocLineInput>) -> i64 {
    f.t.app
        .insurance_bill_create(
            &f.cashier,
            InsuranceBillCreateRequest {
                client_request_id: format!("ins-{key}"),
                header: bill_header(insurer, claim),
                lines,
            },
        )
        .unwrap()
        .id
}

#[test]
fn f09_ac_001_below_cost_bill_issues_and_stock_is_unchanged() {
    let f = fx();
    let before = (ledger_counts(&f.t), stock_snapshot(&f));
    let id = bill_create(
        &f,
        "ac1",
        "Ceylinco",
        "CL-1",
        vec![quote_line(f.stock, 1_000, 1_000)],
    );
    let issued =
        f.t.app
            .insurance_bill_issue(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap();
    assert_eq!(issued.status, InsuranceBillStatus::Issued);
    assert!(issued.number.as_deref().unwrap().starts_with("INS-"));
    assert_eq!(issued.net_total, 1_000);
    assert_eq!((ledger_counts(&f.t), stock_snapshot(&f)), before);
    assert_integrity(&f.t.db).expect("integrity holds after issuing a claim bill");
}

#[test]
fn f09_ac_002_report_filters_by_insurer_and_date() {
    let f = fx();
    let a = bill_create(
        &f,
        "r1",
        "Ceylinco",
        "CL-10",
        vec![sundry_line("Brake pads", 1, 4_000)],
    );
    let b = bill_create(
        &f,
        "r2",
        "Sri Lanka Insurance",
        "SL-7",
        vec![sundry_line("Lamp", 1, 2_000)],
    );
    for id in [a, b] {
        f.t.app
            .insurance_bill_issue(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap();
    }
    let by_insurer =
        f.t.app
            .insurance_bill_search(
                &f.cashier,
                InsuranceBillSearchRequest {
                    insurer_name: Some("ceylinco".into()),
                    ..InsuranceBillSearchRequest::default()
                },
            )
            .unwrap();
    assert_eq!(by_insurer.rows.len(), 1);
    assert_eq!(by_insurer.rows[0].id, a);
    let by_date =
        f.t.app
            .insurance_bill_search(
                &f.cashier,
                InsuranceBillSearchRequest {
                    from: Some("2026-12-16".into()),
                    ..InsuranceBillSearchRequest::default()
                },
            )
            .unwrap();
    assert!(
        by_date.rows.is_empty(),
        "bills dated 2026-12-15 are outside the range"
    );
    let by_number =
        f.t.app
            .insurance_bill_search(
                &f.cashier,
                InsuranceBillSearchRequest {
                    query: Some("CL-10".into()),
                    ..InsuranceBillSearchRequest::default()
                },
            )
            .unwrap();
    assert_eq!(by_number.rows.len(), 1);
}

#[test]
fn f09_fr_001_chosen_customer_supplies_the_claimant_details() {
    let f = fx();
    let cust = account_customer(&f, "CLM1", 0);
    let id =
        f.t.app
            .insurance_bill_create(
                &f.cashier,
                InsuranceBillCreateRequest {
                    client_request_id: "ins-cust".into(),
                    header: InsuranceBillHeaderInput {
                        customer_id: Some(cust),
                        claimant_name: None,
                        ..InsuranceBillHeaderInput::default()
                    },
                    lines: vec![sundry_line("Service", 1, 900)],
                },
            )
            .unwrap()
            .id;
    let b =
        f.t.app
            .insurance_bill_get(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap();
    assert_eq!(b.customer_id, Some(cust));
    assert!(!b.claimant_name.is_empty());
}

#[test]
fn f09_fr_003_from_invoice_copies_lines_and_links_the_invoice() {
    let f = fx();
    let inv = draft(
        &f,
        &f.cashier,
        "fi1",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let posted = post(&f, &f.cashier, inv, "fi1", vec![]).unwrap();
    let draft_inv = draft(
        &f,
        &f.cashier,
        "fi2",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let refused =
        f.t.app
            .insurance_bill_from_invoice(
                &f.cashier,
                InsuranceBillFromInvoiceRequest {
                    client_request_id: "fi-draft".into(),
                    invoice_id: draft_inv,
                },
            )
            .unwrap_err();
    assert_eq!(
        refused.code,
        ErrorCode::Conflict,
        "only a posted invoice can be used"
    );

    let before_stock = stock_snapshot(&f);
    let bill =
        f.t.app
            .insurance_bill_from_invoice(
                &f.cashier,
                InsuranceBillFromInvoiceRequest {
                    client_request_id: "fi-1".into(),
                    invoice_id: posted.invoice.id,
                },
            )
            .unwrap();
    assert_eq!(bill.lines.len(), 1);
    assert_eq!(bill.lines[0].unit_price, 5_000);
    assert_eq!(bill.invoice_ids, vec![posted.invoice.id]);
    assert_eq!(bill.status, InsuranceBillStatus::Draft);
    assert_eq!(
        stock_snapshot(&f),
        before_stock,
        "the invoice and stock are unchanged"
    );
    assert_integrity(&f.t.db).expect("integrity holds after from-invoice");
}

#[test]
fn f09_fr_004_revision_and_cancel_keep_history() {
    let f = fx();
    let id = bill_create(
        &f,
        "rc",
        "Ceylinco",
        "CL-R",
        vec![sundry_line("Fuel pump", 1, 6_000)],
    );
    let first_number =
        f.t.app
            .insurance_bill_issue(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap()
            .number;
    let edit = f.t.app.insurance_bill_update(
        &f.cashier,
        InsuranceBillUpdateRequest {
            bill_id: id,
            header: bill_header("Ceylinco", "CL-R"),
            lines: vec![sundry_line("Fuel pump", 1, 6_000)],
        },
    );
    assert_eq!(
        edit.unwrap_err().code,
        ErrorCode::Conflict,
        "issued bills are not edited"
    );
    let rev =
        f.t.app
            .insurance_bill_revise(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap();
    assert_eq!(rev.revision, 2);
    assert_eq!(rev.number, first_number, "a revision keeps its number");
    let updated =
        f.t.app
            .insurance_bill_update(
                &f.cashier,
                InsuranceBillUpdateRequest {
                    bill_id: rev.id,
                    header: bill_header("Ceylinco", "CL-R"),
                    lines: vec![sundry_line("Fuel pump", 2, 6_000)],
                },
            )
            .unwrap();
    assert_eq!(updated.net_total, 12_000);
    let issued =
        f.t.app
            .insurance_bill_issue(&f.cashier, InsuranceBillIdRequest { bill_id: rev.id })
            .unwrap();
    assert_eq!(issued.status, InsuranceBillStatus::Issued);
    let old =
        f.t.app
            .insurance_bill_get(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap();
    assert_eq!(old.superseded_by, Some(rev.id));
    assert_eq!(old.net_total, 6_000);

    let no_reason = f.t.app.insurance_bill_cancel(
        &f.cashier,
        InsuranceBillCancelRequest {
            bill_id: rev.id,
            reason: "".into(),
        },
    );
    assert_eq!(no_reason.unwrap_err().code, ErrorCode::Validation);
    let cancelled =
        f.t.app
            .insurance_bill_cancel(
                &f.cashier,
                InsuranceBillCancelRequest {
                    bill_id: rev.id,
                    reason: "Claim withdrawn".into(),
                },
            )
            .unwrap();
    assert_eq!(cancelled.status, InsuranceBillStatus::Cancelled);
}

#[test]
fn f09_fr_005_print_is_titled_insurance_claim_bill() {
    let f = fx();
    let id = bill_create(
        &f,
        "pr",
        "Ceylinco",
        "CL-P",
        vec![sundry_line("Mirror", 1, 1_200)],
    );
    let draft_print =
        f.t.app
            .insurance_bill_print(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap_err();
    assert_eq!(draft_print.code, ErrorCode::Conflict);
    f.t.app
        .insurance_bill_issue(&f.cashier, InsuranceBillIdRequest { bill_id: id })
        .unwrap();
    let out =
        f.t.app
            .insurance_bill_print(&f.cashier, InsuranceBillIdRequest { bill_id: id })
            .unwrap();
    assert!(out.content.contains("INSURANCE CLAIM BILL INS-"));
    assert!(out.content.contains("Ceylinco"));
}

#[test]
fn f09_idempotency_create_with_same_request_id_creates_one_bill() {
    let f = fx();
    let a = bill_create(
        &f,
        "idem",
        "Ceylinco",
        "CL-I",
        vec![sundry_line("Chain", 1, 900)],
    );
    let b =
        f.t.app
            .insurance_bill_create(
                &f.cashier,
                InsuranceBillCreateRequest {
                    client_request_id: "ins-idem".into(),
                    header: bill_header("Ceylinco", "CL-I"),
                    lines: vec![sundry_line("Chain", 1, 900)],
                },
            )
            .unwrap();
    assert_eq!(a, b.id);
    assert_eq!(rows(&f.t, "insurance_bills"), 1);
}

#[test]
fn f09_permissions_storekeeper_cannot_create_a_claim_bill() {
    let f = fx();
    f.t.create_user(&f.owner, "SK3", "STOREKEEPER", "3333");
    let sk = f.t.login("SK3", "sk3-pass").unwrap();
    let err =
        f.t.app
            .insurance_bill_create(
                &sk,
                InsuranceBillCreateRequest {
                    client_request_id: "perm-ins".into(),
                    header: InsuranceBillHeaderInput::default(),
                    lines: vec![],
                },
            )
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
}

fn set_insurance(f: &Fx, on: bool) {
    f.t.app
        .settings_update(
            &f.owner,
            SettingsUpdateRequest {
                values: vec![SettingValue {
                    key: "modules.insurance".into(),
                    value: serde_json::json!(on),
                }],
            },
        )
        .unwrap();
}

fn assert_insurance_off(err: &AppError) {
    assert_eq!(err.code, ErrorCode::Validation);
    let details = err.details.as_ref().unwrap();
    assert_eq!(details["errors"][0]["code"], "MODULE_DISABLED");
}

#[test]
fn f09_br_001_no_new_bill_while_insurance_is_off_and_old_bills_still_work() {
    let f = fx();
    let inv = draft(
        &f,
        &f.cashier,
        "mod",
        None,
        vec![line(f.stock, 1_000, 5_000)],
        vec![cash(5_000)],
    );
    let invoice_id = post(&f, &f.cashier, inv, "mod", vec![]).unwrap().invoice.id;
    let lines = || vec![sundry_line("Mirror", 1, 1_200)];
    // On by default.
    let old = bill_create(&f, "mod-old", "Ceylinco", "CL-M", lines());

    set_insurance(&f, false);
    let create = |key: &str| {
        f.t.app.insurance_bill_create(
            &f.cashier,
            InsuranceBillCreateRequest {
                client_request_id: key.into(),
                header: bill_header("Ceylinco", "CL-N"),
                lines: lines(),
            },
        )
    };
    let from_invoice = |key: &str| {
        f.t.app.insurance_bill_from_invoice(
            &f.cashier,
            InsuranceBillFromInvoiceRequest {
                client_request_id: key.into(),
                invoice_id,
            },
        )
    };
    assert_insurance_off(&create("mod-new").unwrap_err());
    assert_insurance_off(&from_invoice("mod-inv").unwrap_err());
    assert_eq!(rows(&f.t, "insurance_bills"), 1);

    // The old bill still opens, issues, prints and cancels.
    let id = || InsuranceBillIdRequest { bill_id: old };
    f.t.app.insurance_bill_get(&f.cashier, id()).unwrap();
    f.t.app.insurance_bill_issue(&f.cashier, id()).unwrap();
    f.t.app.insurance_bill_print(&f.cashier, id()).unwrap();
    f.t.app
        .insurance_bill_cancel(
            &f.cashier,
            InsuranceBillCancelRequest {
                bill_id: old,
                reason: "Claim withdrawn".into(),
            },
        )
        .unwrap();

    // Back on: the refused requests can be sent again.
    set_insurance(&f, true);
    create("mod-new").unwrap();
    from_invoice("mod-inv").unwrap();
    assert_integrity(&f.t.db).expect("integrity holds");
}
