//! F19 printing: preview the built-in dot-matrix invoice and thermal receipt
//! against a sample view (backend plan §4.6). `source = Sample` only until
//! posted documents exist.

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::AppResult;
use crate::render::{CompanyHeader, InvoiceLineView, InvoiceView, RenderJob, ThermalReceiptView};
use sl_contract::dto::{CompanyProfile, DocType, PrintPreviewRequest, PrintPreviewResponse};
use sl_contract::print::RenderFormat;

/// Build the shop header from the company profile (F19-FR-004).
pub(crate) fn company_header(profile: &CompanyProfile) -> CompanyHeader {
    CompanyHeader {
        name: profile.business_name.clone(),
        address1: profile.address1.clone(),
        address2: profile.address2.clone(),
        address3: profile.address3.clone(),
        phone1: profile.phone1.clone(),
        phone2: profile.phone2.clone(),
        tagline: profile.tagline.clone(),
        footer: profile.document_footer.clone(),
    }
}

/// A fixed sample invoice (backend plan §4.6 "sample view from the seed").
fn sample_invoice() -> InvoiceView {
    let lines = vec![
        sample_line(
            "MBRK CT100 01",
            "Brake shoe set rear",
            Some("Bajaj CT100"),
            1,
            89500,
        ),
        sample_line(
            "TPST RE205 02",
            "Timing piston set",
            Some("Bajaj RE 205"),
            2,
            3850000,
        ),
        sample_line(
            "MOIL 4T2050 01",
            "Engine oil 4T 20W-50 1L",
            Some("Universal"),
            1,
            145000,
        ),
    ];
    let gross = lines.iter().map(|l| l.amount).sum();
    InvoiceView {
        number: "INV-000001".to_string(),
        title: "INVOICE".to_string(),
        customer_name: "Walk-in customer".to_string(),
        customer_address: String::new(),
        cashier: "CASH1".to_string(),
        date: "15-12-2026".to_string(),
        time: "10:30".to_string(),
        lines,
        gross,
        discount: 0,
        net_total: gross,
        copy_no: 1,
        reprint: false,
    }
}

fn sample_line(
    code: &str,
    description: &str,
    make: Option<&str>,
    units: i64,
    price: i64,
) -> InvoiceLineView {
    InvoiceLineView {
        code: code.to_string(),
        description: description.to_string(),
        make: make.map(str::to_string),
        qty: units * 1000,
        unit_price: price,
        amount: units * price,
    }
}

fn sample_receipt() -> ThermalReceiptView {
    let invoice = sample_invoice();
    ThermalReceiptView {
        number: invoice.number,
        customer_name: invoice.customer_name,
        cashier: invoice.cashier,
        date: invoice.date,
        time: invoice.time,
        lines: invoice.lines,
        gross: invoice.gross,
        discount: invoice.discount,
        net_total: invoice.net_total,
        payments: vec![("CASH".to_string(), invoice.net_total)],
        change: 0,
    }
}

impl App {
    /// F19-FR-004/005 preview. The header always reads the current company
    /// profile, so a phone change shows on the next preview (F02-AC-001).
    pub fn print_preview(
        &self,
        ctx: &Ctx,
        req: PrintPreviewRequest,
    ) -> AppResult<PrintPreviewResponse> {
        self.authorize(ctx, None)?;
        let profile = self.read(|tx| tx.company().get())?.unwrap_or_default();
        let header = company_header(&profile);

        let (job, format) = match req.doc_type {
            DocType::Invoice => (
                RenderJob::Invoice(crate::render::InvoiceRender {
                    header,
                    invoice: sample_invoice(),
                    columns: 100,
                    body_lines_per_page: 30,
                }),
                RenderFormat::Text,
            ),
            DocType::Receipt => (
                RenderJob::ThermalReceipt(crate::render::ThermalReceiptRender {
                    header,
                    receipt: sample_receipt(),
                    width_chars: 48,
                }),
                RenderFormat::Text,
            ),
        };
        let doc = self.renderer.render(&job)?;
        Ok(PrintPreviewResponse {
            doc_type: req.doc_type,
            template_id: req.template_id,
            format: contract_format(format),
            content: doc.content,
            pages: i64::from(doc.pages),
            is_reprint: false,
            copy_no: 1,
        })
    }
}

fn contract_format(f: RenderFormat) -> sl_contract::print::RenderFormat {
    match f {
        RenderFormat::Text => sl_contract::print::RenderFormat::Text,
        RenderFormat::Svg => sl_contract::print::RenderFormat::Svg,
    }
}
