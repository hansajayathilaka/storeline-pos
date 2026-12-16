//! Built-in thermal receipt (F19-FR-005): shop header, invoice no., date/time,
//! cashier, customer, lines, totals, payments, change, footer and a Code 128
//! barcode of the invoice number for return lookup.

use crate::escpos::EscPos;
use crate::text_layout::{center, format_money, format_qty, pad_left, pad_right};
use sl_app::render::{CompanyHeader, ThermalReceiptView};

fn rule(width: usize) -> String {
    "-".repeat(width)
}

/// Render a thermal receipt to ESC/POS bytes.
pub fn render(header: &CompanyHeader, receipt: &ThermalReceiptView, width: usize) -> Vec<u8> {
    let mut p = EscPos::new();
    p.init();
    p.align(1);
    p.bold(true);
    p.line(&center(&header.name, width));
    p.bold(false);
    p.line(&center(&header.address1, width));
    let mut phone = header.phone1.clone();
    if !header.phone2.is_empty() {
        phone.push_str("  ");
        phone.push_str(&header.phone2);
    }
    p.line(&center(&format!("Ph: {phone}"), width));
    if !header.tagline.is_empty() {
        p.line(&center(&header.tagline, width));
    }
    p.align(0);
    p.line(&rule(width));

    p.line(&format!("Invoice : {}", receipt.number));
    p.line(&format!("Date    : {}  {}", receipt.date, receipt.time));
    p.line(&format!("Cashier : {}", receipt.cashier));
    if !receipt.customer_name.is_empty() {
        p.line(&format!("Customer: {}", receipt.customer_name));
    }
    p.line(&rule(width));
    if receipt.copy_no > 1 {
        p.align(1);
        p.line(&format!("COPY {}", receipt.copy_no));
        p.align(0);
    }

    for line in &receipt.lines {
        let desc = pad_right(&line.description, width.saturating_sub(16));
        p.line(&format!(
            "{}{}",
            desc,
            pad_left(&format_money(line.amount), 16)
        ));
        p.line(&format!(
            "    {} x {}",
            format_qty(line.qty),
            format_money(line.unit_price)
        ));
    }
    p.line(&rule(width));

    p.line(&format!(
        "{}{}",
        pad_right("TOTAL", width.saturating_sub(16)),
        pad_left(&format_money(receipt.net_total), 16)
    ));
    p.bold(true);
    for (kind, amount) in &receipt.payments {
        p.line(&format!(
            "{}{}",
            pad_right(kind, width.saturating_sub(16)),
            pad_left(&format_money(*amount), 16)
        ));
    }
    p.bold(false);
    p.line(&format!(
        "{}{}",
        pad_right("CHANGE", width.saturating_sub(16)),
        pad_left(&format_money(receipt.change), 16)
    ));

    if !header.footer.is_empty() {
        p.blank_line();
        p.align(1);
        p.line(&center(&header.footer, width));
        p.align(0);
    }
    p.blank_line();
    p.align(1);
    p.barcode_code128(&receipt.number);
    p.align(0);
    p.blank_line();
    p.cut();
    p.into_bytes()
}
