//! Built-in dot-matrix invoice (F19-FR-004): 100 columns, 30 item lines per
//! page, header from the company profile, a "continued" marker between pages,
//! totals on the last page and a `COPY n` marker on reprints (F19-FR-008).

use crate::escp::Escp;
use crate::text_layout::{center, format_money, format_qty, pad_left, pad_right};
use sl_app::render::{CompanyHeader, InvoiceLineView, InvoiceView};

const CODE_W: usize = 15;
const QTY_W: usize = 7;
const PRICE_W: usize = 11;
const AMOUNT_W: usize = 11;

fn desc_width(columns: usize) -> usize {
    columns.saturating_sub(CODE_W + QTY_W + PRICE_W + AMOUNT_W)
}

fn header_lines(header: &CompanyHeader) -> Vec<String> {
    let mut lines = vec![header.name.clone(), header.address1.clone()];
    if !header.address2.is_empty() {
        lines.push(header.address2.clone());
    }
    if !header.address3.is_empty() {
        lines.push(header.address3.clone());
    }
    let mut phone = header.phone1.clone();
    if !header.phone2.is_empty() {
        phone.push_str("  ");
        phone.push_str(&header.phone2);
    }
    if !phone.is_empty() {
        lines.push(format!("Ph: {phone}"));
    }
    if !header.tagline.is_empty() {
        lines.push(header.tagline.clone());
    }
    lines
}

fn emit_header(escp: &mut Escp, header: &CompanyHeader, invoice: &InvoiceView, columns: usize) {
    escp.bold(true);
    for line in header_lines(header) {
        escp.line(&center(&line, columns));
    }
    escp.bold(false);
    escp.blank_line();
    escp.double_width(true);
    escp.line(&center(&invoice.title, columns));
    escp.double_width(false);
    escp.blank_line();

    let half = columns / 2;
    let left = format!("Invoice No : {}", invoice.number);
    let right = format!("Date : {}", invoice.date);
    escp.line(&format!("{}{}", pad_right(&left, half), right));
    let left = format!("Cashier    : {}", invoice.cashier);
    let right = format!("Time : {}", invoice.time);
    escp.line(&format!("{}{}", pad_right(&left, half), right));
    escp.line(&format!("Customer   : {}", invoice.customer_name));
    if !invoice.customer_address.is_empty() {
        escp.line(&format!("             {}", invoice.customer_address));
    }
    escp.blank_line();
}

fn emit_column_header(escp: &mut Escp, columns: usize) {
    let desc_w = desc_width(columns);
    escp.line(&format!(
        "{}{}{}{}{}",
        pad_right("CODE", CODE_W),
        pad_right("DESCRIPTION", desc_w),
        pad_left("QTY", QTY_W),
        pad_left("PRICE", PRICE_W),
        pad_left("AMOUNT", AMOUNT_W),
    ));
    escp.line(&"-".repeat(columns));
}

fn description(line: &InvoiceLineView) -> String {
    match &line.make {
        Some(make) if !make.is_empty() => format!("{} ({make})", line.description),
        _ => line.description.clone(),
    }
}

fn emit_body_line(escp: &mut Escp, line: &InvoiceLineView, columns: usize) {
    let desc_w = desc_width(columns);
    escp.line(&format!(
        "{}{}{}{}{}",
        pad_right(&line.code, CODE_W),
        pad_right(&description(line), desc_w),
        pad_left(&format_qty(line.qty), QTY_W),
        pad_left(&format_money(line.unit_price), PRICE_W),
        pad_left(&format_money(line.amount), AMOUNT_W),
    ));
}

fn emit_totals(escp: &mut Escp, invoice: &InvoiceView, columns: usize) {
    escp.blank_line();
    let block_w = 30;
    let indent = columns.saturating_sub(block_w);
    escp.line(&format!(
        "{}{}{}",
        " ".repeat(indent),
        pad_right("SUBTOTAL", 20),
        pad_left(&format_money(invoice.gross), 10),
    ));
    escp.line(&format!(
        "{}{}{}",
        " ".repeat(indent),
        pad_right("DISCOUNT", 20),
        pad_left(&format_money(invoice.discount), 10),
    ));
    escp.bold(true);
    escp.line(&format!(
        "{}{}{}",
        " ".repeat(indent),
        pad_right("NET TOTAL", 20),
        pad_left(&format_money(invoice.net_total), 10),
    ));
    escp.bold(false);
}

/// Render a dot-matrix invoice to ESC/P bytes.
pub fn render(
    header: &CompanyHeader,
    invoice: &InvoiceView,
    columns: u16,
    body_lines_per_page: u16,
) -> Vec<u8> {
    let columns = columns as usize;
    let per_page = (body_lines_per_page as usize).max(1);
    let pages: Vec<&[InvoiceLineView]> = if invoice.lines.is_empty() {
        vec![&[]]
    } else {
        invoice.lines.chunks(per_page).collect()
    };
    let n_pages = pages.len();

    let mut escp = Escp::new();
    escp.init();
    escp.line_spacing_default();

    for (i, chunk) in pages.iter().enumerate() {
        if i > 0 {
            escp.form_feed();
        }
        emit_header(&mut escp, header, invoice, columns);
        if invoice.reprint {
            escp.line(&center(&format!("COPY {}", invoice.copy_no), columns));
            escp.blank_line();
        }
        emit_column_header(&mut escp, columns);
        for line in *chunk {
            emit_body_line(&mut escp, line, columns);
        }
        if i + 1 < n_pages {
            escp.blank_line();
            escp.line(&center("*** CONTINUED ON NEXT PAGE ***", columns));
        } else {
            emit_totals(&mut escp, invoice, columns);
        }
    }
    escp.into_bytes()
}
