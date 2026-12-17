//! A4/A5 documents are valid PDF files (F19-FR-006) and the thermal receipt
//! pulses the drawer only when asked (F19-FR-011).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::render::{
    CompanyHeader, DocColumn, DocumentRender, DocumentView, Medium, RenderFormat, RenderJob,
    Renderer, ThermalReceiptRender,
};
use sl_infra_print::PrintRenderer;

fn document(medium: Medium, rows: usize) -> RenderJob {
    let document = DocumentView {
        title: "GOODS RECEIVED NOTE GRN-000001".into(),
        copy_no: 1,
        meta: vec![("Supplier".into(), "Ceylon Parts (Pvt) Ltd".into())],
        columns: vec![
            DocColumn {
                header: "CODE".into(),
                width: 14,
                right: false,
                flex: false,
            },
            DocColumn {
                header: "DESCRIPTION".into(),
                width: 0,
                right: false,
                flex: true,
            },
            DocColumn {
                header: "QTY".into(),
                width: 8,
                right: true,
                flex: false,
            },
        ],
        rows: (0..rows)
            .map(|i| {
                vec![
                    format!("CODE{i:04}"),
                    "Brake shoe (rear) & pads".into(),
                    "2".into(),
                ]
            })
            .collect(),
        totals: vec![("Total".into(), 12345)],
        notes: Vec::new(),
        signature_labels: vec!["Checked by".into(), "Received by".into()],
        status_marker: None,
    };
    RenderJob::Document(DocumentRender {
        header: CompanyHeader {
            name: "Storeline Test Shop".into(),
            ..CompanyHeader::default()
        },
        document,
        medium,
        width: 100,
        lines_per_page: 40,
        page_numbers: true,
        signature_lines: true,
    })
}

fn pdf_pages(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    text.matches("/Type /Page ").count()
}

#[test]
fn f19_fr_006_a4_document_is_one_pdf_with_every_page() {
    let doc = PrintRenderer
        .render(&document(Medium::A4, 90))
        .expect("render");
    assert_eq!(doc.format, RenderFormat::Pdf);
    assert_eq!(doc.payloads.len(), 1, "one PDF per copy");
    let pdf = &doc.payloads[0];
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(pdf.ends_with(b"%%EOF\n"));
    assert!(
        pdf.windows(b"/MediaBox [0 0 595.276 841.89]".len())
            .any(|w| w == b"/MediaBox [0 0 595.276 841.89]")
    );
    // 90 rows at 40 per page: three pages, and the document says so.
    assert_eq!(doc.pages, 3);
    assert_eq!(pdf_pages(pdf), 3);
    // The preview is the same file, base64 encoded.
    assert!(doc.content.starts_with("JVBERi0"), "base64 of %PDF");
}

#[test]
fn f19_fr_006_a5_document_uses_the_a5_page_size() {
    let doc = PrintRenderer
        .render(&document(Medium::A5, 5))
        .expect("render");
    let text = String::from_utf8_lossy(&doc.payloads[0]).to_string();
    assert!(text.contains("/MediaBox [0 0 419.528 595.276]"));
    assert_eq!(doc.pages, 1);
}

#[test]
fn f19_fr_006_empty_document_still_has_one_page() {
    let doc = PrintRenderer
        .render(&document(Medium::A4, 0))
        .expect("render");
    assert_eq!(doc.pages, 1);
    assert_eq!(pdf_pages(&doc.payloads[0]), 1);
}

#[test]
fn f19_fr_011_cash_sale_receipt_pulses_drawer_once_when_requested() {
    let receipt = sl_app::render::ThermalReceiptView {
        number: "INV-000002".into(),
        customer_name: String::new(),
        cashier: "CASH1".into(),
        date: "15-12-2026".into(),
        time: "10:31".into(),
        lines: Vec::new(),
        gross: 0,
        discount: 0,
        net_total: 0,
        payments: vec![("CASH".into(), 0)],
        change: 0,
        copy_no: 1,
        tax: None,
    };
    let kicked = PrintRenderer
        .render(&RenderJob::ThermalReceipt(ThermalReceiptRender {
            header: CompanyHeader::default(),
            receipt: receipt.clone(),
            width_chars: 48,
            drawer_kick: true,
        }))
        .expect("render");
    let plain = PrintRenderer
        .render(&RenderJob::ThermalReceipt(ThermalReceiptRender {
            header: CompanyHeader::default(),
            receipt,
            width_chars: 48,
            drawer_kick: false,
        }))
        .expect("render");
    assert!(
        kicked.content.contains("<ESC>p<0x00>"),
        "kick token: {}",
        kicked.content
    );
    assert!(!plain.content.contains("<ESC>p"));
    assert_eq!(kicked.payloads[0].len(), plain.payloads[0].len() + 5);
}
