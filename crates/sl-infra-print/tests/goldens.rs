//! Golden tests for the print and label renderers (backend plan §4.5). Snapshots
//! are committed and reviewed once; CI runs with `INSTA_UPDATE=no`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::render::{
    A4SheetRender, CompanyHeader, InvoiceLineView, InvoiceRender, InvoiceView, LabelView,
    RenderJob, Renderer, TagSheetRender, TagView, ThermalLabelsRender, ThermalReceiptRender,
    ThermalReceiptView,
};
use sl_domain::barcode::internal_ean13;
use sl_domain::ids::ItemId;
use sl_infra_print::PrintRenderer;

fn company() -> CompanyHeader {
    CompanyHeader {
        name: "Sumudu Motor Spares".into(),
        address1: "No. 45, Dambulla Road".into(),
        address2: "Kurunegala".into(),
        address3: String::new(),
        phone1: "037 555 0145".into(),
        phone2: "071 555 0145".into(),
        tagline: "Dealers of Motorcycle & Three-Wheeler Parts".into(),
        footer: "Goods once sold cannot be returned without the invoice. Thank you!".into(),
    }
}

fn line(code: &str, units: i64, price: i64) -> InvoiceLineView {
    InvoiceLineView {
        code: code.to_string(),
        description: format!("Item {code}"),
        make: Some("Bajaj CT100".to_string()),
        qty: units * 1000,
        unit_price: price,
        amount: units * price,
    }
}

fn invoice(lines: Vec<InvoiceLineView>) -> InvoiceView {
    let gross = lines.iter().map(|l| l.amount).sum();
    InvoiceView {
        number: "INV-000231".into(),
        title: "INVOICE".into(),
        customer_name: "Lakmal Auto Garage".into(),
        customer_address: "Dambulla Road, Kurunegala".into(),
        cashier: "CASH1".into(),
        date: "15-12-2026".into(),
        time: "10:30".into(),
        gross,
        discount: 0,
        net_total: gross,
        copy_no: 1,
        reprint: false,
        lines,
    }
}

fn render(job: RenderJob) -> String {
    PrintRenderer.render(&job).expect("render").content
}

fn tag_layout(positions: u16) -> serde_json::Value {
    serde_json::json!({
        "printer_columns": 136,
        "condensed": true,
        "tags_across": 5,
        "tag_width": 27,
        "gutter": 0,
        "lines_per_tag": 4,
        "row_pitch_lines": 6,
        "top_margin_lines": 0,
        "positions_per_sheet": positions
    })
}

#[test]
fn f19_ac_001_35_line_invoice_two_pages_continued() {
    let lines = (1..=35)
        .map(|i| line(&format!("L{i:02}"), 1, 500 + i))
        .collect();
    let job = RenderJob::Invoice(InvoiceRender {
        header: company(),
        invoice: invoice(lines),
        columns: 100,
        body_lines_per_page: 30,
    });
    insta::assert_snapshot!(render(job));
}

#[test]
fn f19_fr_004_invoice_header_from_company_profile() {
    let job = RenderJob::Invoice(InvoiceRender {
        header: company(),
        invoice: invoice(vec![line("MBRK CT100 01", 1, 89500)]),
        columns: 100,
        body_lines_per_page: 30,
    });
    insta::assert_snapshot!(render(job));
}

#[test]
fn f19_fr_008_reprint_marked_copy() {
    let mut inv = invoice(vec![line("MBRK CT100 01", 1, 89500)]);
    inv.reprint = true;
    inv.copy_no = 2;
    let job = RenderJob::Invoice(InvoiceRender {
        header: company(),
        invoice: inv,
        columns: 100,
        body_lines_per_page: 30,
    });
    insta::assert_snapshot!(render(job));
}

#[test]
fn f19_fr_005_thermal_receipt_48_cols() {
    let inv = invoice(vec![
        line("MBRK CT100 01", 1, 89500),
        line("MOIL 4T2050 01", 2, 145000),
    ]);
    let receipt = ThermalReceiptView {
        number: inv.number,
        customer_name: inv.customer_name,
        cashier: inv.cashier,
        date: inv.date,
        time: inv.time,
        lines: inv.lines,
        gross: inv.gross,
        discount: inv.discount,
        net_total: inv.net_total,
        payments: vec![("CASH".into(), inv.net_total)],
        change: 0,
    };
    let job = RenderJob::ThermalReceipt(ThermalReceiptRender {
        header: company(),
        receipt,
        width_chars: 48,
    });
    insta::assert_snapshot!(render(job));
}

fn tag(code: &str, price: i64, cost: i64) -> TagView {
    TagView {
        code: code.to_string(),
        selling_price: price,
        cost,
        model: "CT100".to_string(),
        supplier_short_name: "CEYLON".to_string(),
        bin: "A-04-3".to_string(),
    }
}

#[test]
fn f14_ac_001_tag_line2_reads_rba_hab() {
    let job = RenderJob::TagSheet(TagSheetRender {
        header: company(),
        tags: vec![tag("MBRK CT100 01", 60500, 45000)],
        layout: tag_layout(5),
        price_code_key: "BTUSHARIDK".into(),
        start_position: 1,
    });
    insta::assert_snapshot!(render(job));
}

#[test]
fn f14_ac_002_tag_price_607_prints_rba() {
    let job = RenderJob::TagSheet(TagSheetRender {
        header: company(),
        tags: vec![tag("MBRK CT100 01", 60700, 45000)],
        layout: tag_layout(5),
        price_code_key: "BTUSHARIDK".into(),
        start_position: 1,
    });
    insta::assert_snapshot!(render(job));
}

#[test]
fn f14_fr_003_tag_sheet_5_across_4_lines_no_barcode() {
    let tags = (1..=5)
        .map(|i| {
            tag(
                &format!("MBRK CT100 0{i}"),
                50000 + i * 1000,
                40000 + i * 1000,
            )
        })
        .collect();
    let job = RenderJob::TagSheet(TagSheetRender {
        header: company(),
        tags,
        layout: tag_layout(5),
        price_code_key: "BTUSHARIDK".into(),
        start_position: 1,
    });
    insta::assert_snapshot!(render(job));
}

#[test]
fn f14_fr_004_start_position_13_skips_12_tags() {
    let tags = (1..=3)
        .map(|i| {
            tag(
                &format!("MBRK CT100 0{i}"),
                50000 + i * 1000,
                40000 + i * 1000,
            )
        })
        .collect();
    let job = RenderJob::TagSheet(TagSheetRender {
        header: company(),
        tags,
        layout: tag_layout(15),
        price_code_key: "BTUSHARIDK".into(),
        start_position: 13,
    });
    insta::assert_snapshot!(render(job));
}

fn a4_layout() -> serde_json::Value {
    serde_json::json!({
        "rows": 8,
        "columns": 3,
        "margins_mm": [15.0, 15.0, 15.0, 15.0],
        "label_width_mm": 60.0,
        "label_height_mm": 35.0,
        "fields": ["code", "description", "selling_price", "barcode"],
        "barcode": true
    })
}

#[test]
fn f14_fr_003_a4_sheet_3x8_layout() {
    let labels = (1..=3)
        .map(|i| LabelView {
            code: format!("MBRK CT100 0{i}"),
            description: format!("Brake shoe set {i}"),
            selling_price: 50000 + i * 1000,
            barcode: Some(internal_ean13(ItemId::new(i)).expect("valid ean")),
        })
        .collect();
    let job = RenderJob::A4Sheet(A4SheetRender {
        labels,
        layout: a4_layout(),
    });
    insta::assert_snapshot!(render(job));
}

fn thermal_layout() -> serde_json::Value {
    serde_json::json!({
        "width_chars": 42,
        "fields": ["code", "description", "selling_price", "barcode"],
        "barcode": true
    })
}

#[test]
fn f14_fr_003_thermal_label_has_code128() {
    let labels = vec![LabelView {
        code: "MBRK CT100 01".into(),
        description: "Brake shoe set rear".into(),
        selling_price: 89500,
        barcode: Some("MBRKCT10001".into()),
    }];
    let job = RenderJob::ThermalLabels(ThermalLabelsRender {
        labels,
        layout: thermal_layout(),
    });
    insta::assert_snapshot!(render(job));
}
