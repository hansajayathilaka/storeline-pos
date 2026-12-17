//! F17 tax engine at service level: acceptance criteria F17-AC-001..003, business rules
//! F17-BR-001..003, tax set-up and enable validation, TAX invoice numbering, sales
//! return tax reversal, reports and permissions. Money is integer cents; quantities are
//! thousandths. Tax is off unless a test enables it; the posting tests end with the
//! integrity checks.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CompanyUpdateRequest, Empty, PartyTaxStatusRequest, ReturnCondition, ReturnReasonCode,
    ReturnRefundMethod, SalesPostRequest, SalesReturnFromInvoiceRequest, SalesReturnLineInput,
    SalesReturnPostRequest, SalesReturnSaveDraftRequest, TaxCodeCreateRequest, TaxCodesListRequest,
    TaxEnableRequest, TaxRateAddRequest, TaxReportRequest, TaxSettingsUpdateRequest,
    TaxSettleRequest, TaxSettlementPreviewRequest,
};
use sl_contract::reports::{ReportFilters, ReportId, ReportRunRequest, ReportValue};
use sl_testkit::TestApp;
use sl_testkit::assert_integrity;

/// Enables tax the way the owner does it: company tax number, a VAT rate in force from
/// 2026-01-01 (18%), the VAT code on the stock items, then `tax_enable` from 2026-12-01.
fn enable_tax(f: &Fx, basis: Option<&str>) {
    f.t.app
        .company_update(
            &f.owner,
            CompanyUpdateRequest {
                business_name: "Storeline Test Shop".into(),
                tax_registration_no: "TIN-100-200-300".into(),
                row_version: Some(company_row_version(&f.t)),
                ..Default::default()
            },
        )
        .unwrap();
    let vat = vat_code_id(f);
    f.t.app
        .tax_rates_add(
            &f.owner,
            TaxRateAddRequest {
                client_request_id: "vat-rate-2026".into(),
                tax_code_id: vat,
                effective_from: "2026-01-01".into(),
                rate_bp: 1800,
            },
        )
        .unwrap();
    if let Some(basis) = basis {
        f.t.app
            .tax_settings_update(
                &f.owner,
                TaxSettingsUpdateRequest {
                    price_basis: Some(basis.into()),
                    invoice_mode: None,
                },
            )
            .unwrap();
    }
    let resp =
        f.t.app
            .tax_enable(
                &f.owner,
                TaxEnableRequest {
                    effective_from: "2026-12-01".into(),
                    validate_only: false,
                },
            )
            .unwrap();
    assert!(resp.enabled, "tax should be on: {:?}", resp.errors);
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET tax_code_id = ?1 WHERE is_stock = 1",
            [vat],
        )
    });
}

fn company_row_version(t: &TestApp) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT row_version FROM company_profile WHERE id = 1",
            [],
            |r| r.get(0),
        )
    })
}

fn vat_code_id(f: &Fx) -> i64 {
    f.t.sql(|c| {
        c.query_row("SELECT id FROM tax_codes WHERE code = 'VAT'", [], |r| {
            r.get(0)
        })
    })
}

/// Document tax lines of one invoice: (taxable, tax, rate_bp, price_basis).
fn tax_lines(t: &TestApp, invoice: i64) -> Vec<(i64, i64, i64, String)> {
    t.sql(|c| {
        let mut stmt = c.prepare(
            "SELECT taxable_amount, tax_amount, rate_bp, price_basis FROM document_tax_lines \
             WHERE doc_type = 'SALE' AND doc_id = ?1 ORDER BY id",
        )?;
        let rows = stmt
            .query_map([invoice], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}

/// Net credit balance of a GL account (credits minus debits), by account code.
fn gl_credit(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(l.credit) - SUM(l.debit), 0) FROM journal_lines l \
             JOIN gl_accounts a ON a.id = l.account_id WHERE a.code = ?1",
            [code],
            |r| r.get(0),
        )
    })
}

fn account_id(f: &Fx, code: &str) -> i64 {
    f.t.sql(|c| {
        c.query_row("SELECT id FROM gl_accounts WHERE code = ?1", [code], |r| {
            r.get(0)
        })
    })
}

fn first_invoice_line(t: &TestApp, invoice: i64) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM sales_invoice_lines WHERE invoice_id = ?1 ORDER BY line_no LIMIT 1",
            [invoice],
            |r| r.get(0),
        )
    })
}

// ---- F17-AC-001: tax off by default ------------------------------------------------

#[test]
fn f17_ac_001_tax_off_posts_sale_without_tax_lines_or_tax_accounts() {
    let f = fx();
    let settings = f.t.app.tax_settings_get(&f.owner, Empty {}).unwrap();
    assert!(!settings.enabled, "tax must be off by default");

    let sale = sell(
        &f,
        &f.cashier,
        "off",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    assert!(sale.invoice.id > 0);
    assert!(tax_lines(&f.t, sale.invoice.id).is_empty());
    assert_eq!(gl_credit(&f.t, "2100"), 0, "no output tax accrued");
    assert_integrity(&f.t.db).unwrap();
}

// ---- F17-AC-002: inclusive and exclusive per-line tax ------------------------------

#[test]
fn f17_ac_002_inclusive_18_percent_splits_1180_into_1000_and_180() {
    let f = fx();
    enable_tax(&f, None);
    let sale = sell(
        &f,
        &f.cashier,
        "incl",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );

    let lines = tax_lines(&f.t, sale.invoice.id);
    assert_eq!(
        lines,
        vec![(100_000, 18_000, 1_800, "INCLUSIVE".to_string())]
    );
    assert_eq!(
        gl_credit(&f.t, "2100"),
        18_000,
        "output tax on the tax payable account"
    );
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f17_ac_002_exclusive_adds_18_percent_on_top_of_the_net_price() {
    let f = fx();
    enable_tax(&f, Some("EXCLUSIVE"));
    let sale = sell(
        &f,
        &f.cashier,
        "excl",
        None,
        vec![line(f.stock, 1_000, 100_000)],
        vec![cash(118_000)],
    );

    let lines = tax_lines(&f.t, sale.invoice.id);
    assert_eq!(
        lines,
        vec![(100_000, 18_000, 1_800, "EXCLUSIVE".to_string())]
    );
    assert_eq!(gl_credit(&f.t, "2100"), 18_000);
    assert_integrity(&f.t.db).unwrap();
}

// ---- F17-AC-003: rates are dated; future rates do not apply yet -----------------------

#[test]
fn f17_ac_003_future_dated_rate_is_not_applied_to_todays_sale() {
    let f = fx();
    enable_tax(&f, None);
    f.t.app
        .tax_rates_add(
            &f.owner,
            TaxRateAddRequest {
                client_request_id: "vat-rate-2027".into(),
                tax_code_id: vat_code_id(&f),
                effective_from: "2027-01-01".into(),
                rate_bp: 2500,
            },
        )
        .unwrap();
    let sale = sell(
        &f,
        &f.cashier,
        "future",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let lines = tax_lines(&f.t, sale.invoice.id);
    assert_eq!(lines[0].2, 1_800, "the 2026 rate applies today");
    assert_eq!(lines[0].1, 18_000);
}

// ---- F17-BR-001: discounts reduce the taxable amount -------------------------------

#[test]
fn f17_br_001_line_discount_reduces_the_taxable_amount() {
    let f = fx();
    enable_tax(&f, None);
    let mut l = line(f.stock, 1_000, 118_000);
    l.discount_bp = Some(1_000); // 10% off the gross 1,180.00 -> 1,062.00
    let sale = sell(&f, &f.cashier, "disc", None, vec![l], vec![cash(106_200)]);

    // Gross after discount 106,200 inclusive at 18%: tax 16,200, taxable 90,000.
    assert_eq!(
        tax_lines(&f.t, sale.invoice.id),
        vec![(90_000, 16_200, 1_800, "INCLUSIVE".to_string())]
    );
    assert_integrity(&f.t.db).unwrap();
}

// ---- F17-BR-002: zero-rated and exempt lines carry no tax -------------------------

#[test]
fn f17_br_002_zero_rated_and_exempt_lines_carry_no_tax() {
    let f = fx();
    enable_tax(&f, None);
    let zero: i64 = f.t.sql(|c| {
        c.query_row("SELECT id FROM tax_codes WHERE code = 'ZERO'", [], |r| {
            r.get(0)
        })
    });
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET tax_code_id = ?1 WHERE id = ?2",
            (zero, f.stock),
        )
    });
    let sale = sell(
        &f,
        &f.cashier,
        "zero",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    assert!(tax_lines(&f.t, sale.invoice.id).iter().all(|l| l.1 == 0));
    assert_eq!(gl_credit(&f.t, "2100"), 0);
    assert_integrity(&f.t.db).unwrap();
}

// ---- F17-BR-003: per-line tax rounds half-up to the cent --------------------------

#[test]
fn f17_br_003_per_line_tax_rounds_half_up_to_cents() {
    let f = fx();
    enable_tax(&f, None);
    // 10,100 cents inclusive at 18%: 10,100 x 1800 / 11800 = 1540.67 -> 1541 cents of tax.
    let sale = sell(
        &f,
        &f.cashier,
        "round",
        None,
        vec![line(f.stock, 1_000, 10_100)],
        vec![cash(10_100)],
    );
    assert_eq!(
        tax_lines(&f.t, sale.invoice.id),
        vec![(8_559, 1_541, 1_800, "INCLUSIVE".to_string())]
    );
    assert_integrity(&f.t.db).unwrap();
}

// ---- Returns and void reverse the tax of the original sale -------------------------

#[test]
fn f17_br_003_sales_return_reverses_tax_on_the_returned_quantity() {
    let f = fx();
    enable_tax(&f, None);
    let sale = sell(
        &f,
        &f.cashier,
        "ret-sale",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let original = first_invoice_line(&f.t, sale.invoice.id);

    let draft =
        f.t.app
            .sales_return_from_invoice(
                &f.cashier,
                SalesReturnFromInvoiceRequest {
                    client_request_id: "ret-tax".into(),
                    invoice_id: sale.invoice.id,
                },
            )
            .unwrap();
    f.t.app
        .sales_return_save_draft(
            &f.cashier,
            SalesReturnSaveDraftRequest {
                return_id: draft.id,
                business_date: None,
                reason_code: Some(ReturnReasonCode::WrongPart),
                reason_note: None,
                refund_method: ReturnRefundMethod::Cash,
                customer_id: None,
                lines: vec![SalesReturnLineInput {
                    original_line_id: Some(original),
                    item_id: None,
                    qty: 1_000,
                    unit_price: None,
                    condition: ReturnCondition::Restock,
                }],
            },
        )
        .unwrap();
    f.t.app
        .sales_return_post(
            &f.cashier,
            SalesReturnPostRequest {
                return_id: draft.id,
                client_request_id: "ret-tax-post".into(),
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();

    // The sale's tax (18,000) is reversed; output tax nets to zero.
    let reversed: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(tax_amount), 0) FROM document_tax_lines WHERE doc_type = 'SALE_RETURN'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(reversed, -18_000);
    assert_eq!(gl_credit(&f.t, "2100"), 0);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f17_br_003_voiding_a_taxed_sale_reverses_its_tax_lines() {
    let f = fx();
    enable_tax(&f, None);
    let sale = sell(
        &f,
        &f.cashier,
        "void",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    f.t.app
        .sales_invoice_void(
            &f.owner,
            sl_contract::dto::SalesVoidRequest {
                invoice_id: sale.invoice.id,
                reason: "Test void".into(),
            },
        )
        .unwrap();
    let net: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(tax_amount), 0) FROM document_tax_lines",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(net, 0, "the sale and its void net to zero tax");
    assert_eq!(gl_credit(&f.t, "2100"), 0);
    assert_integrity(&f.t.db).unwrap();
}

// ---- TAX invoice numbering (F17-FR-004/005) ----------------------------------------

#[test]
fn f17_br_001_registered_customer_gets_tax_number_when_mode_is_all() {
    let f = fx();
    enable_tax(&f, None);
    f.t.app
        .tax_settings_update(
            &f.owner,
            TaxSettingsUpdateRequest {
                price_basis: None,
                invoice_mode: Some("ALL".into()),
            },
        )
        .unwrap();
    let cust = account_customer(&f, "TAXC1", 0);
    f.t.app
        .customers_tax_status_set(
            &f.owner,
            PartyTaxStatusRequest {
                id: cust,
                tax_status: "REGISTERED".into(),
                tax_no: Some("VAT-998877".into()),
            },
        )
        .unwrap();
    let id = draft(
        &f,
        &f.cashier,
        "tax-inv",
        Some(cust),
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let posted =
        f.t.app
            .sales_invoice_post(
                &f.cashier,
                SalesPostRequest {
                    tax_invoice: false,
                    client_request_id: "post-tax-inv".into(),
                    invoice_id: id,
                    acknowledged_warnings: vec![],
                    price_approval_token: None,
                    discount_approval_token: None,
                    stock_approval_token: None,
                },
            )
            .unwrap();
    assert!(invoice_number(&f, &f.cashier, posted.invoice.id).starts_with("TAX-"));
}

#[test]
fn f17_br_001_on_request_mode_numbers_tax_invoices_only_when_asked() {
    let f = fx();
    enable_tax(&f, None);
    let cust = account_customer(&f, "TAXC2", 0);
    f.t.app
        .customers_tax_status_set(
            &f.owner,
            PartyTaxStatusRequest {
                id: cust,
                tax_status: "REGISTERED".into(),
                tax_no: Some("VAT-112233".into()),
            },
        )
        .unwrap();
    let plain = sell(
        &f,
        &f.cashier,
        "plain",
        Some(cust),
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    assert!(invoice_number(&f, &f.cashier, plain.invoice.id).starts_with("INV-"));

    let id = draft(
        &f,
        &f.cashier,
        "req",
        Some(cust),
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let asked =
        f.t.app
            .sales_invoice_post(
                &f.cashier,
                SalesPostRequest {
                    tax_invoice: true,
                    client_request_id: "post-req".into(),
                    invoice_id: id,
                    acknowledged_warnings: vec![],
                    price_approval_token: None,
                    discount_approval_token: None,
                    stock_approval_token: None,
                },
            )
            .unwrap();
    assert!(invoice_number(&f, &f.cashier, asked.invoice.id).starts_with("TAX-"));
}

#[test]
fn f17_br_001_registered_customer_without_tax_number_cannot_get_tax_invoice() {
    let f = fx();
    enable_tax(&f, None);
    f.t.app
        .tax_settings_update(
            &f.owner,
            TaxSettingsUpdateRequest {
                price_basis: None,
                invoice_mode: Some("ALL".into()),
            },
        )
        .unwrap();
    let cust = account_customer(&f, "TAXC3", 0);
    let err =
        f.t.app
            .customers_tax_status_set(
                &f.owner,
                PartyTaxStatusRequest {
                    id: cust,
                    tax_status: "REGISTERED".into(),
                    tax_no: None,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);
}

// ---- Enable validation (F17-FR-009) -----------------------------------------------

#[test]
fn f17_ac_001_validate_only_lists_problems_and_leaves_tax_off() {
    let f = fx();
    let resp =
        f.t.app
            .tax_enable(
                &f.owner,
                TaxEnableRequest {
                    effective_from: "2026-12-01".into(),
                    validate_only: true,
                },
            )
            .unwrap();
    assert!(!resp.enabled);
    assert!(
        resp.errors.iter().any(|e| e.code == "TAX_REG_NO_MISSING"),
        "missing company tax number is reported: {:?}",
        resp.errors
    );
    assert!(
        !f.t.app
            .tax_settings_get(&f.owner, Empty {})
            .unwrap()
            .enabled
    );
}

#[test]
fn f17_ac_001_enable_refused_with_problems_when_set_up_is_incomplete() {
    let f = fx();
    let err =
        f.t.app
            .tax_enable(
                &f.owner,
                TaxEnableRequest {
                    effective_from: "2026-12-01".into(),
                    validate_only: false,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);
}

// ---- Permissions, conflicts and idempotency ---------------------------------------

#[test]
fn f17_ac_001_cashier_cannot_create_tax_codes() {
    let f = fx();
    let err =
        f.t.app
            .tax_codes_create(
                &f.cashier,
                TaxCodeCreateRequest {
                    client_request_id: "cash-code".into(),
                    code: "CESS".into(),
                    name: "Cess".into(),
                    kind: "STANDARD".into(),
                    output_account_id: None,
                    input_account_id: None,
                    recoverable: true,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Forbidden);
}

#[test]
fn f17_br_002_duplicate_rate_date_conflicts_and_repeat_request_is_idempotent() {
    let f = fx();
    let vat = vat_code_id(&f);
    let add = |key: &str, date: &str, rate: i64| TaxRateAddRequest {
        client_request_id: key.into(),
        tax_code_id: vat,
        effective_from: date.into(),
        rate_bp: rate,
    };
    f.t.app
        .tax_rates_add(&f.owner, add("r-1", "2026-06-01", 1_500))
        .unwrap();
    let again =
        f.t.app
            .tax_rates_add(&f.owner, add("r-1", "2026-06-01", 1_500));
    assert!(again.is_ok(), "same client_request_id replays");
    let err =
        f.t.app
            .tax_rates_add(&f.owner, add("r-2", "2026-06-01", 1_700))
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Conflict);
    let rates: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM tax_rates WHERE tax_code_id = ?1 AND effective_from = '2026-06-01'",
            [vat],
            |r| r.get(0),
        )
    });
    assert_eq!(rates, 1);
}

// ---- Reports (F17-FR-011..013) -----------------------------------------------------

#[test]
fn f17_ac_002_output_report_and_summary_match_document_tax_lines() {
    let f = fx();
    enable_tax(&f, None);
    sell(
        &f,
        &f.cashier,
        "rep",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let out =
        f.t.app
            .tax_report_output(&f.owner, TaxReportRequest::default())
            .unwrap();
    assert_eq!(out.tax_total, 18_000);
    assert_eq!(out.taxable_total, 100_000);
    let summary =
        f.t.app
            .tax_report_summary(&f.owner, TaxReportRequest::default())
            .unwrap();
    assert_eq!(summary.output_tax, 18_000);
    assert_eq!(summary.net_payable, 18_000);
    let from_rows: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(tax_amount), 0) FROM document_tax_lines WHERE direction = 'OUTPUT'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(from_rows, out.tax_total);
}

#[test]
fn f17_ac_001_tax_codes_list_reports_seeded_codes() {
    let f = fx();
    let codes =
        f.t.app
            .tax_codes_list(
                &f.owner,
                TaxCodesListRequest {
                    include_inactive: false,
                },
            )
            .unwrap();
    let names: Vec<&str> = codes.codes.iter().map(|c| c.code.as_str()).collect();
    assert!(names.contains(&"VAT") && names.contains(&"ZERO") && names.contains(&"EXEMPT"));
}

// ---- F17-FR-006: input tax on GRN and purchase returns -------------------------------

fn grn_line(item: i64, qty: i64, price: i64) -> sl_contract::dto::GrnLineInput {
    sl_contract::dto::GrnLineInput {
        item_id: item,
        qty,
        supplier_price: Some(price),
        discount_bp: None,
        margin_bp: None,
        selling_price: None,
        update_price: None,
        label_qty: None,
    }
}

/// Posts a credit GRN of one line and returns its id.
fn post_grn(f: &Fx, key: &str, item: i64, price: i64) -> i64 {
    // A supplier of its own: the fixture's receipt already holds the first GRN number
    // for the shared supplier (ap_entries is unique per document and supplier).
    let supplier =
        f.t.app
            .suppliers_create(
                &f.owner,
                sl_contract::dto::SupplierCreateRequest {
                    client_request_id: format!("sup-{key}"),
                    code: format!("S{key}").to_uppercase(),
                    name: format!("Supplier {key}"),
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
    let d =
        f.t.app
            .grn_new_draft(
                &f.owner,
                sl_contract::dto::GrnNewDraftRequest {
                    client_request_id: format!("grn-draft-{key}"),
                    supplier_id: supplier,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    f.t.app
        .grn_save_draft(
            &f.owner,
            sl_contract::dto::GrnSaveDraftRequest {
                grn_id: d.id,
                supplier_id: supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some(format!("SINV-{key}")),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: sl_contract::dto::GrnPaymentType::Credit,
                notes: None,
                lines: vec![grn_line(item, 1_000, price)],
                extra_costs: vec![],
            },
        )
        .unwrap();
    f.t.app
        .grn_post(
            &f.owner,
            sl_contract::dto::GrnPostRequest {
                client_request_id: format!("grn-post-{key}"),
                grn_id: d.id,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    d.id
}

#[test]
fn f17_fr_006_recoverable_grn_tax_goes_to_input_tax_account() {
    let f = fx();
    enable_tax(&f, None);
    let grn = post_grn(&f, "rec", f.stock, 118_000);

    let rows: (i64, i64, String) = f.t.sql(|c| {
        c.query_row(
            "SELECT tax_amount, taxable_amount, direction FROM document_tax_lines \
             WHERE doc_type = 'GRN' AND doc_id = ?1",
            [grn],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    });
    assert_eq!(rows, (18_000, 100_000, "INPUT".to_string()));
    assert_eq!(
        gl_credit(&f.t, "1400"),
        -18_000,
        "input tax is a recoverable debit"
    );
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f17_fr_006_non_recoverable_grn_tax_is_added_to_cost_not_input_account() {
    let f = fx();
    enable_tax(&f, None);
    let code =
        f.t.app
            .tax_codes_create(
                &f.owner,
                TaxCodeCreateRequest {
                    client_request_id: "nonrec-code".into(),
                    code: "NONREC".into(),
                    name: "Non-recoverable standard".into(),
                    kind: "STANDARD".into(),
                    output_account_id: Some(account_id(&f, "2100")),
                    input_account_id: Some(account_id(&f, "1400")),
                    recoverable: false,
                },
            )
            .unwrap();
    f.t.app
        .tax_rates_add(
            &f.owner,
            TaxRateAddRequest {
                client_request_id: "nonrec-rate".into(),
                tax_code_id: code.id,
                effective_from: "2026-01-01".into(),
                rate_bp: 1800,
            },
        )
        .unwrap();
    f.t.sql(|c| {
        c.execute(
            "UPDATE items SET tax_code_id = ?1 WHERE id = ?2",
            (code.id, f.stock),
        )
    });
    let grn = post_grn(&f, "nonrec", f.stock, 118_000);

    let recoverable: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(tax_amount), 0) FROM document_tax_lines \
             WHERE doc_type = 'GRN' AND doc_id = ?1 AND recoverable = 1",
            [grn],
            |r| r.get(0),
        )
    });
    assert_eq!(recoverable, 0);
    assert_eq!(gl_credit(&f.t, "1400"), 0, "no input tax recoverable");
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f17_br_003_purchase_return_reverses_the_recoverable_input_tax() {
    let f = fx();
    enable_tax(&f, None);
    let grn = post_grn(&f, "pr", f.stock, 118_000);
    let ret =
        f.t.app
            .purchase_return_from_grn(
                &f.owner,
                sl_contract::dto::PurchaseReturnFromGrnRequest {
                    client_request_id: "pr-tax".into(),
                    grn_id: grn,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    let grn_line: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM grn_lines WHERE grn_id = ?1 ORDER BY id LIMIT 1",
            [grn],
            |r| r.get(0),
        )
    });
    f.t.app
        .purchase_return_save_draft(
            &f.owner,
            sl_contract::dto::PurchaseReturnSaveDraftRequest {
                return_id: ret.id,
                business_date: None,
                reason: "Damaged in transit".into(),
                refund_type: sl_contract::dto::RefundType::Payable,
                notes: None,
                lines: vec![sl_contract::dto::PurchaseReturnLineInput {
                    grn_line_id: Some(grn_line),
                    item_id: f.stock,
                    qty: 1_000,
                }],
            },
        )
        .unwrap();
    f.t.app
        .purchase_return_post(
            &f.owner,
            sl_contract::dto::PurchaseReturnPostRequest {
                client_request_id: "pr-tax-post".into(),
                return_id: ret.id,
                acknowledged_warnings: vec![],
                approval_token: None,
            },
        )
        .unwrap();
    let reversed: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(tax_amount), 0) FROM document_tax_lines \
             WHERE doc_type = 'PURCHASE_RETURN'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(reversed, -18_000);
    assert_eq!(gl_credit(&f.t, "1400"), 0, "the input tax is reversed");
    assert_integrity(&f.t.db).unwrap();
}

// ---- Rollback and idempotency of taxed posting ---------------------------------------

#[test]
fn f17_br_003_failed_taxed_post_rolls_back_tax_lines_number_and_stock() {
    let f = fx();
    enable_tax(&f, None);
    close_today(&f);
    let id = draft(
        &f,
        &f.cashier,
        "rb",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let qty_before = stock_qty(&f.t, f.stock);
    let err =
        f.t.app
            .sales_invoice_post(
                &f.cashier,
                SalesPostRequest {
                    tax_invoice: false,
                    client_request_id: "post-rb".into(),
                    invoice_id: id,
                    acknowledged_warnings: vec![],
                    price_approval_token: None,
                    discount_approval_token: None,
                    stock_approval_token: None,
                },
            )
            .unwrap_err();
    assert!(!err.message.is_empty());
    assert!(
        tax_lines(&f.t, id).is_empty(),
        "no tax lines survive a failed post"
    );
    assert_eq!(stock_qty(&f.t, f.stock), qty_before);
    assert_eq!(gl_credit(&f.t, "2100"), 0);
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f17_br_003_repeated_taxed_post_with_same_request_writes_tax_lines_once() {
    let f = fx();
    enable_tax(&f, None);
    let id = draft(
        &f,
        &f.cashier,
        "idem",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let req = || SalesPostRequest {
        tax_invoice: false,
        client_request_id: "post-idem".into(),
        invoice_id: id,
        acknowledged_warnings: vec![],
        price_approval_token: None,
        discount_approval_token: None,
        stock_approval_token: None,
    };
    let first = f.t.app.sales_invoice_post(&f.cashier, req()).unwrap();
    let second = f.t.app.sales_invoice_post(&f.cashier, req()).unwrap();
    assert_eq!(first.invoice.id, second.invoice.id);
    assert_eq!(tax_lines(&f.t, id).len(), 1);
    assert_eq!(gl_credit(&f.t, "2100"), 18_000);
    assert_integrity(&f.t.db).unwrap();
}

// ---- F17-FR-002/007: turnover levy -------------------------------------------------

/// Creates the turnover levy code `LEVY` at 0.5 % from 2026-01-01.
fn levy_code(f: &Fx) -> i64 {
    let code =
        f.t.app
            .tax_codes_create(
                &f.owner,
                TaxCodeCreateRequest {
                    client_request_id: "levy-code".into(),
                    code: "LEVY".into(),
                    name: "Turnover levy".into(),
                    kind: "TURNOVER_LEVY".into(),
                    output_account_id: None,
                    input_account_id: None,
                    recoverable: false,
                },
            )
            .unwrap();
    f.t.app
        .tax_rates_add(
            &f.owner,
            TaxRateAddRequest {
                client_request_id: "levy-rate".into(),
                tax_code_id: code.id,
                effective_from: "2026-01-01".into(),
                rate_bp: 50,
            },
        )
        .unwrap();
    code.id
}

fn levy_filters() -> ReportFilters {
    ReportFilters {
        from: Some("2000-01-01".into()),
        to: Some("2099-12-31".into()),
        ..Default::default()
    }
}

/// F17-FR-002: the levy is turnover × rate on the period's sales revenue (tax excluded), not a
/// line tax. The sale carries only its VAT line; the levy shows on the turnover report and
/// in the summary beside, not netted against, the net payable.
#[test]
fn f17_fr_002_turnover_levy_is_charged_on_period_turnover_not_on_lines() {
    let f = fx();
    enable_tax(&f, None);
    levy_code(&f);
    let sale = sell(
        &f,
        &f.cashier,
        "levy-sale",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let lines = tax_lines(&f.t, sale.invoice.id);
    assert_eq!(lines.len(), 1, "one VAT line only: {lines:?}");
    assert_eq!(lines[0].1, 18_000);

    // Turnover is the sale's taxable 1,000.00, so 0.5 % is 5.00.
    let report =
        f.t.app
            .report_run(
                &f.owner,
                ReportRunRequest {
                    report_id: ReportId::TurnoverLevy,
                    filters: levy_filters(),
                    page: None,
                    page_size: None,
                },
            )
            .unwrap();
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.totals.get("levy"), Some(&ReportValue::Int(500)));
    assert_eq!(
        report.rows[0].cells.get("turnover"),
        Some(&ReportValue::Int(100_000))
    );

    let summary =
        f.t.app
            .tax_report_summary(
                &f.owner,
                TaxReportRequest {
                    from: Some("2000-01-01".into()),
                    to: Some("2099-12-31".into()),
                },
            )
            .unwrap();
    assert_eq!(summary.turnover_levy, 500);
    assert_eq!(summary.net_payable, 18_000, "the levy is not netted");

    // With no period the summary carries no levy, and the report has no rows.
    let open_ended =
        f.t.app
            .tax_report_summary(&f.owner, TaxReportRequest::default())
            .unwrap();
    assert_eq!(open_ended.turnover_levy, 0);
    assert_integrity(&f.t.db).unwrap();
}

/// F17-FR-002: a levy code takes rates, but its turnover does not depend on the sale's
/// lines, and the report needs a period; a rate change applies from its date only.
#[test]
fn f17_fr_002_levy_rate_applies_from_its_effective_date() {
    let f = fx();
    enable_tax(&f, None);
    let code = levy_code(&f);
    sell(
        &f,
        &f.cashier,
        "levy-rate-sale",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    f.t.app
        .tax_rates_add(
            &f.owner,
            TaxRateAddRequest {
                client_request_id: "levy-rate-2".into(),
                tax_code_id: code,
                effective_from: "2099-06-01".into(),
                rate_bp: 100,
            },
        )
        .unwrap();
    // Period end before the new rate: the old 0.5 % applies.
    let before =
        f.t.app
            .tax_report_summary(
                &f.owner,
                TaxReportRequest {
                    from: Some("2000-01-01".into()),
                    to: Some("2099-05-31".into()),
                },
            )
            .unwrap();
    assert_eq!(before.turnover_levy, 500);
    // Period end on or after the new rate: 1 % applies.
    let after =
        f.t.app
            .tax_report_summary(
                &f.owner,
                TaxReportRequest {
                    from: Some("2000-01-01".into()),
                    to: Some("2099-12-31".into()),
                },
            )
            .unwrap();
    assert_eq!(after.turnover_levy, 1_000);
}

/// F17-FR-002: a turnover levy kind is refused on a document as a line's tax; it is also
/// refused by the rate guard for kinds that carry no rate.
#[test]
fn f17_fr_002_turnover_levy_is_not_a_line_code_and_exempt_takes_no_rate() {
    let f = fx();
    let levy = levy_code(&f);
    let exempt = f.t.sql(|c| {
        c.query_row("SELECT id FROM tax_codes WHERE code = 'EXEMPT'", [], |r| {
            r.get::<_, i64>(0)
        })
    });
    let err =
        f.t.app
            .tax_rates_add(
                &f.owner,
                TaxRateAddRequest {
                    client_request_id: "exempt-rate".into(),
                    tax_code_id: exempt,
                    effective_from: "2026-01-01".into(),
                    rate_bp: 100,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);
    assert!(levy > 0);
    assert!(sl_domain::tax::TaxKind::parse("TURNOVER_LEVY").is_some_and(|k| !k.usable_on_lines()));
}

// ── Tax settlement (F17 §8): Dr Tax payable, Cr Input tax, difference through cash or bank ──

fn counter_cash(f: &Fx) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT id FROM cash_accounts WHERE name = 'Counter'",
            [],
            |r| r.get(0),
        )
    })
}

fn settle_request(key: &str, cash_account_id: Option<i64>) -> TaxSettleRequest {
    TaxSettleRequest {
        client_request_id: key.into(),
        business_date: None,
        cash_account_id,
        bank_account_id: None,
        narration: None,
    }
}

fn journal_count(t: &TestApp) -> i64 {
    t.sql(|c| c.query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0)))
}

#[test]
fn f17_s8_settlement_clears_output_tax_and_pays_the_difference_from_cash() {
    let f = fx();
    enable_tax(&f, None);
    sell(
        &f,
        &f.cashier,
        "settle-sale",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    assert_eq!(gl_credit(&f.t, "2100"), 18_000);

    let before = journal_count(&f.t);
    let preview =
        f.t.app
            .tax_settlement_preview(&f.owner, TaxSettlementPreviewRequest::default())
            .unwrap();
    assert_eq!(preview.output_payable, 18_000);
    assert_eq!(preview.input_recoverable, 0);
    assert_eq!(preview.difference, 18_000);
    assert_eq!(journal_count(&f.t), before, "the preview writes nothing");

    let entry =
        f.t.app
            .tax_settle(&f.owner, settle_request("settle-1", Some(counter_cash(&f))))
            .unwrap();
    assert_eq!(entry.source_type, "TAX_SETTLEMENT");
    assert!(entry.number.starts_with("JE-"));
    assert_eq!(entry.total, 18_000);
    assert_eq!(journal_count(&f.t), before + 1);

    // Dr 2100 Tax payable 180.00, Cr the Counter cash 180.00; the tax payable is now clear.
    assert_eq!(gl_credit(&f.t, "2100"), 0);
    let lines: Vec<(String, i64, i64)> = entry
        .lines
        .iter()
        .map(|l| (l.account_code.clone(), l.debit, l.credit))
        .collect();
    assert!(
        lines.contains(&("2100".to_string(), 18_000, 0)),
        "{lines:?}"
    );
    let cash_code: String = f.t.sql(|c| {
        c.query_row(
            "SELECT a.code FROM cash_accounts c JOIN gl_accounts a ON a.id = c.gl_account_id WHERE c.name = 'Counter'",
            [],
            |r| r.get(0),
        )
    });
    assert!(lines.contains(&(cash_code, 0, 18_000)), "{lines:?}");
    assert_integrity(&f.t.db).unwrap();
}

#[test]
fn f17_s8_settlement_is_refused_when_the_tax_accounts_are_already_clear() {
    let f = fx();
    enable_tax(&f, None);
    let before = journal_count(&f.t);
    let err =
        f.t.app
            .tax_settle(
                &f.owner,
                settle_request("settle-empty", Some(counter_cash(&f))),
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Conflict);
    assert_eq!(
        journal_count(&f.t),
        before,
        "a refused settlement writes nothing"
    );
}

#[test]
fn f17_s8_settlement_needs_a_cash_or_bank_account_only_for_a_difference() {
    let f = fx();
    enable_tax(&f, None);
    sell(
        &f,
        &f.cashier,
        "settle-needs-account",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let err =
        f.t.app
            .tax_settle(&f.owner, settle_request("settle-no-account", None))
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);
    assert_eq!(gl_credit(&f.t, "2100"), 18_000, "nothing was settled");
}

#[test]
fn f17_s8_settlement_replay_returns_the_same_entry_and_later_settlements_carry_only_new_tax() {
    let f = fx();
    enable_tax(&f, None);
    sell(
        &f,
        &f.cashier,
        "settle-a",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let before = journal_count(&f.t);
    let first =
        f.t.app
            .tax_settle(
                &f.owner,
                settle_request("settle-replay", Some(counter_cash(&f))),
            )
            .unwrap();
    let replay =
        f.t.app
            .tax_settle(
                &f.owner,
                settle_request("settle-replay", Some(counter_cash(&f))),
            )
            .unwrap();
    assert_eq!(first.id, replay.id, "same request id, same entry");
    assert_eq!(
        journal_count(&f.t),
        before + 1,
        "the replay posts nothing new"
    );

    // A second sale is the only tax the next settlement clears.
    sell(
        &f,
        &f.cashier,
        "settle-b",
        None,
        vec![line(f.stock, 1_000, 59_000)],
        vec![cash(59_000)],
    );
    let second =
        f.t.app
            .tax_settle(&f.owner, settle_request("settle-2", Some(counter_cash(&f))))
            .unwrap();
    assert_eq!(second.total, 9_000);
    assert_eq!(gl_credit(&f.t, "2100"), 0);
    assert_integrity(&f.t.db).unwrap();
}
