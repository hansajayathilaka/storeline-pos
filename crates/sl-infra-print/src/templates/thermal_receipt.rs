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
pub fn render(
    header: &CompanyHeader,
    receipt: &ThermalReceiptView,
    width: usize,
    drawer_kick: bool,
) -> Vec<u8> {
    let mut p = EscPos::new();
    p.init();
    if drawer_kick {
        // F19-FR-011: the drawer pulse comes before the paper, so the drawer opens
        // as the receipt starts to print.
        p.drawer_kick();
    }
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
    if let Some(tax) = &receipt.tax {
        if tax.is_tax_invoice {
            p.bold(true);
            p.line(&center("TAX INVOICE", width));
            p.bold(false);
        }
        if !tax.company_tax_no.is_empty() {
            p.line(&center(
                &format!("Tax reg no: {}", tax.company_tax_no),
                width,
            ));
        }
    }

    p.line(&format!("Invoice : {}", receipt.number));
    p.line(&format!("Date    : {}  {}", receipt.date, receipt.time));
    p.line(&format!("Cashier : {}", receipt.cashier));
    if !receipt.customer_name.is_empty() {
        p.line(&format!("Customer: {}", receipt.customer_name));
    }
    if let Some(no) = receipt
        .tax
        .as_ref()
        .and_then(|t| t.customer_tax_no.as_deref())
    {
        p.line(&format!("Tax no  : {no}"));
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
    if let Some(tax) = &receipt.tax {
        for s in &tax.summary {
            p.line(&format!(
                "{}{}",
                pad_right(
                    &format!("{} on {}", s.label, format_money(s.taxable)),
                    width.saturating_sub(16)
                ),
                pad_left(&format_money(s.tax), 16)
            ));
        }
        if tax.inclusive && tax.tax_total != 0 {
            p.line(&center(
                &format!("Prices include tax {}", format_money(tax.tax_total)),
                width,
            ));
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt() -> ThermalReceiptView {
        ThermalReceiptView {
            number: "INV-000001".into(),
            customer_name: String::new(),
            cashier: "CASH1".into(),
            date: "15-12-2026".into(),
            time: "10:30".into(),
            lines: Vec::new(),
            gross: 0,
            discount: 0,
            net_total: 0,
            payments: vec![("CASH".into(), 0)],
            change: 0,
            copy_no: 1,
            tax: None,
        }
    }

    #[test]
    fn f19_fr_011_drawer_pulse_follows_init_and_precedes_the_receipt() {
        let bytes = render(&CompanyHeader::default(), &receipt(), 48, true);
        // ESC @ (init), then ESC p 0 25 250: pin 2, 25 ms on, 250 ms off.
        assert_eq!(&bytes[..2], &[0x1B, b'@']);
        assert_eq!(&bytes[2..7], &[0x1B, b'p', 0, 25, 250]);
    }

    #[test]
    fn f19_fr_011_no_drawer_pulse_when_not_requested() {
        let bytes = render(&CompanyHeader::default(), &receipt(), 48, false);
        assert!(!bytes.windows(2).any(|w| w == [0x1B, b'p']));
    }
}
