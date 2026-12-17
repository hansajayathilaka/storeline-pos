//! F17-FR-005 / F17-AC-001 TAX INVOICE layout: a TAX- invoice to a tax-registered customer
//! prints the TAX INVOICE title, the company and customer tax numbers and the tax per code
//! on the dot-matrix, thermal and A4 layouts. With tax off no tax element is printed.
//!
//! Money is integer cents: Rs 1,180.00 is `118_000`; quantities are thousandths.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::dto::{
    CompanyUpdateRequest, DocType, PartyTaxStatusRequest, PrintPreviewRequest, PrintSource,
    PrinterKind, TaxEnableRequest, TaxRateAddRequest, TaxSettingsUpdateRequest,
};

const TIN: &str = "TIN-100-200-300";
const CUSTOMER_TIN: &str = "VAT-998877";

fn company_row_version(f: &Fx) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT row_version FROM company_profile WHERE id = 1",
            [],
            |r| r.get(0),
        )
    })
}

/// Tax on from 2026-12-01 with the company tax number, a VAT rate of 18% and the VAT code
/// on the stock items (the owner's set-up, as in `tax.rs`).
fn tax_on(f: &Fx, invoice_mode: &str) {
    f.t.app
        .company_update(
            &f.owner,
            CompanyUpdateRequest {
                business_name: "Storeline Test Shop".into(),
                tax_registration_no: TIN.into(),
                row_version: Some(company_row_version(f)),
                ..Default::default()
            },
        )
        .unwrap();
    let vat: i64 = f.t.sql(|c| {
        c.query_row("SELECT id FROM tax_codes WHERE code = 'VAT'", [], |r| {
            r.get(0)
        })
    });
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
    f.t.app
        .tax_settings_update(
            &f.owner,
            TaxSettingsUpdateRequest {
                price_basis: None,
                invoice_mode: Some(invoice_mode.into()),
            },
        )
        .unwrap();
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

fn preview(f: &Fx, invoice: i64, kind: PrinterKind) -> String {
    f.t.app
        .print_preview(
            &f.cashier,
            PrintPreviewRequest {
                doc_type: DocType::Invoice,
                source: PrintSource::Document,
                doc_id: Some(invoice),
                template_id: None,
                printer_kind: Some(kind),
            },
        )
        .unwrap()
        .content
}

/// A TAX- invoice for Rs 1,180.00 (inclusive: 1,000.00 + 180.00 VAT) to a tax-registered
/// customer with a tax number.
fn tax_invoice(f: &Fx) -> i64 {
    let cust = account_customer(f, "TAXC1", 0);
    f.t.app
        .customers_tax_status_set(
            &f.owner,
            PartyTaxStatusRequest {
                id: cust,
                tax_status: "REGISTERED".into(),
                tax_no: Some(CUSTOMER_TIN.into()),
            },
        )
        .unwrap();
    let posted = sell(
        f,
        &f.cashier,
        "tax-print",
        Some(cust),
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let number = posted.invoice.number.clone().unwrap_or_default();
    assert!(number.starts_with("TAX-"), "a TAX- number, got {number}");
    posted.invoice.id
}

#[test]
fn f17_fr_005_tax_invoice_dot_matrix_prints_title_both_tax_numbers_and_summary() {
    let f = fx();
    tax_on(&f, "ALL");
    let invoice = tax_invoice(&f);
    let text = preview(&f, invoice, PrinterKind::DotMatrix);
    assert!(text.contains("TAX INVOICE"), "{text}");
    assert!(text.contains(&format!("Tax reg no: {TIN}")), "{text}");
    assert!(
        text.contains(&format!("Tax no     : {CUSTOMER_TIN}")),
        "{text}"
    );
    assert!(text.contains("TAX SUMMARY"), "{text}");
    assert!(text.contains("VAT 18.00%"), "{text}");
    // Inclusive prices: the tax is shown as included in the net total.
    assert!(text.contains("INCLUDED TAX"), "{text}");
    assert!(text.contains("180.00"), "{text}");
}

#[test]
fn f17_fr_005_tax_invoice_thermal_and_a4_print_the_same_tax_block() {
    let f = fx();
    tax_on(&f, "ALL");
    let invoice = tax_invoice(&f);

    let thermal = preview(&f, invoice, PrinterKind::Thermal);
    assert!(thermal.contains("TAX INVOICE"), "{thermal}");
    assert!(thermal.contains(&format!("Tax reg no: {TIN}")), "{thermal}");
    assert!(
        thermal.contains(&format!("Tax no  : {CUSTOMER_TIN}")),
        "{thermal}"
    );
    assert!(thermal.contains("VAT 18.00% on 1,000.00"), "{thermal}");

    // The A4 preview is the PDF in base64; its text is written as plain PDF strings.
    let a4 = preview(&f, invoice, PrinterKind::A4);
    let pdf = base64_decode(&a4);
    assert!(pdf.starts_with(b"%PDF"), "a PDF preview");
    for needle in ["TAX INVOICE", TIN, CUSTOMER_TIN, "VAT 18.00%"] {
        assert!(
            pdf.windows(needle.len()).any(|w| w == needle.as_bytes()),
            "the A4 PDF should print `{needle}`"
        );
    }
}

/// Standard base64 (with `=` padding) to bytes; test-only, no extra dependency.
fn base64_decode(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for b in text
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
    {
        let v = ALPHABET.iter().position(|a| *a == b).expect("base64 digit") as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

#[test]
fn f17_ac_001_with_tax_off_the_invoice_prints_no_tax_elements() {
    let f = fx();
    let posted = sell(
        &f,
        &f.cashier,
        "plain-print",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let text = preview(&f, posted.invoice.id, PrinterKind::DotMatrix);
    assert!(text.contains("INVOICE"), "{text}");
    assert!(
        !text.to_uppercase().contains("TAX"),
        "no tax element may print: {text}"
    );
    let thermal = preview(&f, posted.invoice.id, PrinterKind::Thermal);
    assert!(!thermal.to_uppercase().contains("TAX"), "{thermal}");
}

#[test]
fn f17_fr_005_plain_invoice_with_tax_shows_the_summary_but_not_the_tax_title() {
    let f = fx();
    tax_on(&f, "ON_REQUEST");
    // Not a registered customer and not asked for a tax invoice: an INV- number.
    let posted = sell(
        &f,
        &f.cashier,
        "plain-taxed",
        None,
        vec![line(f.stock, 1_000, 118_000)],
        vec![cash(118_000)],
    );
    let number = posted.invoice.number.clone().unwrap_or_default();
    assert!(number.starts_with("INV-"), "{number}");
    let text = preview(&f, posted.invoice.id, PrinterKind::DotMatrix);
    assert!(!text.contains("TAX INVOICE"), "{text}");
    assert!(text.contains("TAX SUMMARY"), "{text}");
    assert!(text.contains("VAT 18.00%"), "{text}");
    assert!(text.contains(&format!("Tax reg no: {TIN}")), "{text}");
    assert!(!text.contains("Tax no     :"), "no customer tax no: {text}");
}
