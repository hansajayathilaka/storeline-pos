//! F19 document views: each printable document type is read from its posted
//! record and turned into print-ready data ([`DocumentView`]). The invoice and the
//! thermal receipt also keep their dedicated views for the built-in dot-matrix and
//! thermal layouts, so those print exactly as approved.
//!
//! Views never contain cost fields unless the reader may see costs (ITEMS_VIEW_COST).

use crate::error::{AppError, AppResult};
use crate::ports::Tx;
use crate::render::{
    DocColumn, DocumentView, InvoiceLineView, InvoiceView, TaxInvoiceView, TaxSummaryView,
    ThermalReceiptView,
};
use sl_contract::dto::{
    DocType, InsuranceBillStatus, QuotationStatus, SalesInvoiceStatus, SalesTenderKind,
};
use sl_domain::date::DateYmd;
use std::collections::BTreeMap;

/// Whether a document is counted: a counted print increments `printed_count` and
/// is a copy the shop keeps records of (F19-FR-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocState {
    /// Not posted: a preview only, never sent to a printer or counted.
    Draft,
    /// Posted and live: each print is a counted copy.
    Counted,
    /// Posted but voided or reversed: printed with its marker, never counted.
    Uncounted,
}

/// A document read for printing.
pub(crate) struct Loaded {
    pub doc: DocType,
    pub state: DocState,
    /// Copies already counted on the document.
    pub printed_count: i64,
    /// Invoices only: the sale was on account (credit).
    pub credit: bool,
    pub view: DocumentView,
    /// Dot-matrix invoice layout (INVOICE only).
    pub invoice: Option<InvoiceView>,
    /// Thermal receipt layout (INVOICE only).
    pub receipt: Option<ThermalReceiptView>,
}

pub(crate) fn not_found(doc: DocType) -> AppError {
    let what = match doc {
        DocType::Invoice => "Invoice",
        DocType::Receipt => "Receipt",
        DocType::SalesReturn => "Sales return",
        DocType::Grn => "GRN",
        DocType::PurchaseReturn => "Purchase return",
        DocType::SupplierPayment => "Supplier payment",
        DocType::CommissionPayment => "Commission payment",
        DocType::BankDeposit => "Bank deposit",
        DocType::Quotation => "Quotation",
        DocType::InsuranceBill => "Insurance claim bill",
        DocType::GlVoucher => "Voucher",
        DocType::GlJournal => "Journal entry",
    };
    AppError::not_found(format!("{what} not found"))
}

/// Documents that may be previewed before posting (returns and GRNs). The rest
/// print only once posted.
pub(crate) const fn previews_drafts(doc: DocType) -> bool {
    matches!(
        doc,
        DocType::SalesReturn | DocType::Grn | DocType::PurchaseReturn
    )
}

/// The permissions that let a user print a document type (F19 §3 and the
/// document's own screen rights).
pub(crate) fn print_permissions(doc: DocType) -> &'static [&'static str] {
    use sl_contract::permissions::{
        CHEQUES_MANAGE, COMMISSION_PAY, GL_VIEW, PAYABLES_ADJUST, PAYABLES_PAYMENT,
        RECEIVABLES_ADJUST, RECEIVABLES_RECEIPT, REPORTS_SALES, SALES_INSURANCE_BILL_ALL,
        SALES_INVOICE_CREATE, SALES_QUOTATION_ALL, SALES_REPRINT, SALES_RETURN_CREATE,
        STOCK_RECEIVE, STOCK_VIEW,
    };
    match doc {
        DocType::Invoice => &[SALES_REPRINT, SALES_INVOICE_CREATE],
        DocType::Receipt => &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST],
        DocType::SalesReturn => &[SALES_RETURN_CREATE, SALES_REPRINT, REPORTS_SALES],
        DocType::Grn | DocType::PurchaseReturn => &[STOCK_RECEIVE, STOCK_VIEW],
        DocType::SupplierPayment => &[PAYABLES_PAYMENT, PAYABLES_ADJUST],
        DocType::CommissionPayment => &[COMMISSION_PAY],
        DocType::BankDeposit => &[CHEQUES_MANAGE],
        DocType::Quotation => &[SALES_QUOTATION_ALL],
        DocType::InsuranceBill => &[SALES_INSURANCE_BILL_ALL],
        DocType::GlVoucher | DocType::GlJournal => &[GL_VIEW],
    }
}

/// `HH:MM` from a stored timestamp (`2026-12-15T10:30:00+05:30`), or empty.
fn time_of(stamp: Option<&str>) -> String {
    match stamp {
        Some(s) if s.len() >= 16 && s.as_bytes().get(10) == Some(&b'T') => s[11..16].to_string(),
        _ => String::new(),
    }
}

/// `dd-mm-yyyy` from a stored `yyyy-mm-dd` date (other input passes through).
fn dmy(ymd: &str) -> String {
    let parts: Vec<&str> = ymd.split('-').collect();
    match parts.as_slice() {
        [y, m, d] if y.len() == 4 => format!("{d}-{m}-{y}"),
        _ => ymd.to_string(),
    }
}

fn col(header: &str, width: usize, right: bool) -> DocColumn {
    DocColumn {
        header: header.to_string(),
        width,
        right,
        flex: false,
    }
}

fn flex(header: &str) -> DocColumn {
    DocColumn {
        header: header.to_string(),
        width: 0,
        right: false,
        flex: true,
    }
}

fn titled(prefix: &str, number: Option<&str>, draft_text: &str) -> String {
    match number {
        Some(n) if !n.is_empty() => format!("{prefix} {n}"),
        _ => format!("{prefix} {draft_text}"),
    }
}

fn meta(label: &str, value: impl Into<String>) -> (String, String) {
    (label.to_string(), value.into())
}

/// The tax block of a sales invoice (F17-FR-005). It is `None` when the invoice has no tax
/// lines and is not a TAX INVOICE, so a shop with tax off prints no tax elements
/// (F17-AC-001). Voided invoices net to zero, and their empty groups are left out.
fn tax_block(
    tx: &dyn Tx,
    d: &sl_contract::dto::SalesInvoiceDetail,
) -> AppResult<Option<TaxInvoiceView>> {
    let rows = tx.tax().document_lines("SALE", d.id)?;
    let is_tax_invoice = d.number.as_deref().is_some_and(|n| n.starts_with("TAX-"));
    if rows.is_empty() && !is_tax_invoice {
        return Ok(None);
    }
    let codes: BTreeMap<i64, String> = tx
        .tax()
        .codes(true)?
        .into_iter()
        .map(|c| (c.id, c.code))
        .collect();
    let mut groups: BTreeMap<(i64, i64), (i64, i64)> = BTreeMap::new();
    for r in &rows {
        let g = groups.entry((r.tax_code_id, r.rate_bp)).or_insert((0, 0));
        g.0 += r.taxable;
        g.1 += r.tax;
    }
    let summary: Vec<TaxSummaryView> = groups
        .into_iter()
        .filter(|(_, (taxable, tax))| *taxable != 0 || *tax != 0)
        .map(|((code_id, rate_bp), (taxable, tax))| TaxSummaryView {
            label: format!(
                "{} {}",
                codes.get(&code_id).map_or("TAX", String::as_str),
                rate_text(rate_bp)
            ),
            taxable,
            tax,
        })
        .collect();
    let tax_total: i64 = summary.iter().map(|s| s.tax).sum();
    let inclusive = rows.first().is_some_and(|r| r.price_basis == "INCLUSIVE");
    let company = tx.company().get()?.unwrap_or_default();
    let customer_tax_no = match d.customer_id {
        Some(cid) => tx
            .customers()
            .get(cid)?
            .filter(|c| c.tax_status == "REGISTERED")
            .and_then(|c| c.tax_no)
            .filter(|n| !n.trim().is_empty()),
        None => None,
    };
    Ok(Some(TaxInvoiceView {
        is_tax_invoice,
        company_tax_no: company.tax_registration_no,
        customer_tax_no,
        inclusive,
        summary,
        tax_total,
    }))
}

/// A rate in basis points as text, e.g. `18.00%`.
fn rate_text(rate_bp: i64) -> String {
    format!("{}.{:02}%", rate_bp / 100, rate_bp % 100)
}

/// The dot-matrix invoice view from a sales invoice detail.
fn invoice_views(
    d: &sl_contract::dto::SalesInvoiceDetail,
    tax: Option<&TaxInvoiceView>,
) -> (InvoiceView, ThermalReceiptView) {
    let number = d.number.clone().unwrap_or_default();
    let customer = d
        .customer_name
        .clone()
        .or_else(|| d.customer_code.clone())
        .unwrap_or_else(|| "Walk-in".to_string());
    let lines: Vec<InvoiceLineView> = d
        .lines
        .iter()
        .map(|l| InvoiceLineView {
            code: l.item_code.clone(),
            description: l.description.clone(),
            make: None,
            qty: l.qty,
            unit_price: l.net_unit_price,
            amount: l.amount,
        })
        .collect();
    let discount = d.line_discount_total + d.invoice_discount;
    let date = dmy(&d.business_date);
    let time = time_of(d.posted_at.as_deref());
    let title = if tax.is_some_and(|t| t.is_tax_invoice) {
        "TAX INVOICE"
    } else {
        "INVOICE"
    };
    let invoice = InvoiceView {
        number: number.clone(),
        title: title.to_string(),
        customer_name: customer.clone(),
        customer_address: d.customer_address.clone().unwrap_or_default(),
        cashier: d.salesperson_name.clone(),
        date: date.clone(),
        time: time.clone(),
        lines: lines.clone(),
        gross: d.gross,
        discount,
        net_total: d.net_total,
        copy_no: 1,
        reprint: false,
        tax: tax.cloned(),
    };
    let receipt = ThermalReceiptView {
        number,
        customer_name: if d.customer_name.is_some() || d.customer_code.is_some() {
            customer
        } else {
            String::new()
        },
        cashier: d.salesperson_name.clone(),
        date,
        time,
        lines,
        gross: d.gross,
        discount,
        net_total: d.net_total,
        payments: d
            .tenders
            .iter()
            .map(|t| (tender_text(t.kind).to_string(), t.amount))
            .collect(),
        change: d.change_given,
        copy_no: 1,
        tax: tax.cloned(),
    };
    (invoice, receipt)
}

fn tender_text(k: SalesTenderKind) -> &'static str {
    match k {
        SalesTenderKind::Cash => "CASH",
        SalesTenderKind::Cheque => "CHEQUE",
        SalesTenderKind::Card => "CARD",
        SalesTenderKind::OnAccount => "ON ACCOUNT",
    }
}

fn invoice_document(
    d: &sl_contract::dto::SalesInvoiceDetail,
    tax: Option<&TaxInvoiceView>,
) -> DocumentView {
    let heading = if tax.is_some_and(|t| t.is_tax_invoice) {
        "TAX INVOICE"
    } else {
        "INVOICE"
    };
    let mut view = DocumentView {
        title: titled(heading, d.number.as_deref(), "(draft)"),
        status_marker: match d.status {
            SalesInvoiceStatus::Void => Some("*** VOID ***".to_string()),
            SalesInvoiceStatus::Draft => Some("DRAFT".to_string()),
            SalesInvoiceStatus::Posted => None,
        },
        copy_no: 1,
        meta: vec![
            meta("Date", dmy(&d.business_date)),
            meta(
                "Customer",
                d.customer_name
                    .clone()
                    .or_else(|| d.customer_code.clone())
                    .unwrap_or_else(|| "Walk-in".to_string()),
            ),
        ],
        columns: vec![
            col("CODE", 14, false),
            flex("DESCRIPTION"),
            col("QTY", 9, true),
            col("PRICE", 11, true),
            col("AMOUNT", 12, true),
        ],
        ..DocumentView::default()
    };
    if let Some(p) = &d.customer_phone {
        view.meta.push(meta("Phone", p.clone()));
    }
    view.meta.push(meta("Cashier", d.salesperson_name.clone()));
    if let Some(addr) = d.customer_address.as_deref().filter(|a| !a.is_empty()) {
        view.meta.push(meta("Address", addr.to_string()));
    }
    if let Some(t) = tax {
        if !t.company_tax_no.trim().is_empty() {
            view.meta.push(meta("Tax reg no", t.company_tax_no.clone()));
        }
        if let Some(no) = &t.customer_tax_no {
            view.meta.push(meta("Customer tax no", no.clone()));
        }
    }
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            vec![
                l.item_code.clone(),
                l.description.clone(),
                crate::purchasing::qty_text(l.qty),
                crate::purchasing::money_text(l.net_unit_price),
                crate::purchasing::money_text(l.amount),
            ]
        })
        .collect();
    let discount = d.line_discount_total + d.invoice_discount;
    view.totals.push(("Gross".to_string(), d.gross));
    if discount > 0 {
        view.totals.push(("Discount".to_string(), discount));
    }
    if d.rounding != 0 {
        view.totals.push(("Rounding".to_string(), d.rounding));
    }
    // Tax added to the prices sits before the net; tax already inside them is shown after it.
    let tax_total = tax.map_or(0, |t| t.tax_total);
    let inclusive = tax.is_some_and(|t| t.inclusive);
    if tax.is_some() && !inclusive {
        view.totals.push(("Tax".to_string(), tax_total));
    }
    view.totals.push(("Net total".to_string(), d.net_total));
    if tax.is_some() && inclusive {
        view.totals.push(("Included tax".to_string(), tax_total));
    }
    if let Some(t) = tax.filter(|t| !t.summary.is_empty()) {
        view.notes.push("Tax summary".to_string());
        for s in &t.summary {
            view.notes.push(format!(
                "{}: taxable {} tax {}",
                s.label,
                crate::purchasing::money_text(s.taxable),
                crate::purchasing::money_text(s.tax)
            ));
        }
    }
    if d.on_account > 0 {
        view.notes.push(format!(
            "On account: {}",
            crate::purchasing::money_text(d.on_account)
        ));
    }
    view
}

fn sales_return_document(d: &sl_contract::dto::SalesReturnDetail) -> DocumentView {
    let mut view = DocumentView {
        title: titled("SALES RETURN / CREDIT NOTE", d.number.as_deref(), "(draft)"),
        status_marker: (d.status == sl_contract::dto::SalesReturnStatus::Draft)
            .then(|| "DRAFT".to_string()),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    if let Some(inv) = &d.original_invoice_number {
        view.meta.push(meta("Original invoice", inv.clone()));
    }
    if let Some(name) = &d.customer_name {
        view.meta.push(meta("Customer", name.clone()));
    }
    if let Some(reason) = d.reason_code {
        view.meta.push(meta(
            "Reason",
            crate::sales_return::reason_text(reason).to_string(),
        ));
    }
    view.columns = vec![
        col("CODE", 14, false),
        flex("DESCRIPTION"),
        col("QTY", 9, true),
        col("PRICE", 11, true),
        col("AMOUNT", 12, true),
    ];
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            vec![
                l.item_code.clone().unwrap_or_default(),
                l.description.clone(),
                crate::purchasing::qty_text(l.qty),
                crate::purchasing::money_text(l.net_unit_price),
                crate::purchasing::money_text(l.amount),
            ]
        })
        .collect();
    view.totals.push(("Credit total".to_string(), d.net_total));
    if let Some(note) = d.reason_note.as_deref().filter(|n| !n.is_empty()) {
        view.notes.push(format!("Note: {note}"));
    }
    view
}

fn grn_document(d: &sl_contract::dto::GrnDetail, show_cost: bool) -> DocumentView {
    use sl_contract::dto::GrnStatus;
    let mut view = DocumentView {
        title: titled("GOODS RECEIVED NOTE", d.number.as_deref(), "(draft)"),
        status_marker: match d.status {
            GrnStatus::Reversed => Some("*** REVERSED ***".to_string()),
            GrnStatus::Draft => Some("DRAFT".to_string()),
            GrnStatus::Posted => None,
        },
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    view.meta.push(meta("Supplier", d.supplier_name.clone()));
    view.meta
        .push(meta("Supplier invoice", d.supplier_invoice_no.clone()));
    view.columns = vec![
        col("CODE", 14, false),
        flex("DESCRIPTION"),
        col("QTY", 10, true),
    ];
    if show_cost {
        view.columns.push(col("PRICE", 12, true));
        view.columns.push(col("DISC %", 8, true));
    }
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            let mut row = vec![
                l.item_code.clone(),
                l.item_description.clone(),
                crate::purchasing::qty_text(l.qty),
            ];
            if show_cost {
                row.push(
                    l.supplier_price
                        .map(crate::purchasing::money_text)
                        .unwrap_or_default(),
                );
                row.push(
                    l.discount_bp
                        .map(|bp| crate::purchasing::pct_text(i64::from(bp)))
                        .unwrap_or_default(),
                );
            }
            row
        })
        .collect();
    // Totals are costs: a copy printed for a user without items.view_cost has none.
    if show_cost {
        if let Some(net) = d.totals.net_total {
            view.totals.push(("Net total".to_string(), net));
        }
        if let Some(extra) = d.totals.extra_cost_total {
            view.totals.push(("Extra costs".to_string(), extra));
        }
        if let Some(grand) = d.totals.grand_total {
            view.totals.push(("Grand total".to_string(), grand));
        }
    }
    view.signature_labels = vec!["Checked by".to_string(), "Received by".to_string()];
    view
}

fn purchase_return_document(
    d: &sl_contract::dto::PurchaseReturnDetail,
    show_cost: bool,
) -> DocumentView {
    let mut view = DocumentView {
        title: titled("PURCHASE RETURN", d.number.as_deref(), "(draft)"),
        status_marker: (d.status == sl_contract::dto::PurchaseReturnStatus::Draft)
            .then(|| "DRAFT".to_string()),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    view.meta.push(meta("Supplier", d.supplier_name.clone()));
    if let Some(grn) = &d.original_grn_number {
        view.meta.push(meta("Original GRN", grn.clone()));
    }
    view.meta.push(meta("Reason", d.reason.clone()));
    view.columns = vec![
        col("CODE", 14, false),
        flex("DESCRIPTION"),
        col("QTY", 10, true),
    ];
    if show_cost {
        view.columns.push(col("UNIT COST", 12, true));
        view.columns.push(col("VALUE", 12, true));
    }
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            let mut row = vec![
                l.item_code.clone(),
                l.item_description.clone(),
                crate::purchasing::qty_text(l.qty),
            ];
            if show_cost {
                row.push(
                    l.unit_cost
                        .map(crate::purchasing::money_text)
                        .unwrap_or_default(),
                );
                row.push(
                    l.value
                        .map(crate::purchasing::money_text)
                        .unwrap_or_default(),
                );
            }
            row
        })
        .collect();
    if show_cost && let Some(total) = d.total {
        view.totals.push(("Total".to_string(), total));
    }
    view
}

fn receipt_document(d: &sl_contract::dto::ReceiptDetail) -> DocumentView {
    let mut view = DocumentView {
        title: format!("RECEIPT {}", d.number),
        status_marker: (d.status == "REVERSED").then(|| "*** REVERSED ***".to_string()),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    view.meta
        .push(meta("Received from", d.customer_name.clone()));
    view.meta.push(meta("Applied to", ""));
    view.columns = vec![
        flex("DOCUMENT"),
        col("DATE", 12, false),
        col("APPLIED", 14, true),
    ];
    view.rows = d
        .allocations
        .iter()
        .map(|a| {
            vec![
                a.doc_no.clone(),
                dmy(&a.business_date),
                crate::purchasing::money_text(a.amount),
            ]
        })
        .collect();
    view.totals = d
        .tenders
        .iter()
        .map(|t| (receipt_tender_text(t.kind).to_string(), t.amount))
        .collect();
    if d.advance_amount > 0 {
        view.totals.push(("Advance".to_string(), d.advance_amount));
    }
    view.totals
        .push(("Total received".to_string(), d.tender_total));
    if let Some(reason) = d.reversal_reason.as_deref() {
        view.notes.push(format!("Reversed: {reason}"));
    }
    view
}

fn receipt_tender_text(k: sl_contract::dto::ReceiptTenderKind) -> &'static str {
    use sl_contract::dto::ReceiptTenderKind as K;
    match k {
        K::Cash => "Cash",
        K::Cheque => "Cheque",
        K::Card => "Card",
    }
}

/// The commission payment voucher (F15-FR-030): the entries paid, and the total.
fn commission_document(d: &sl_contract::dto::CommissionPayment) -> DocumentView {
    let mut view = DocumentView {
        title: format!("PAYMENT VOUCHER {}", d.number),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    view.meta.push(meta("Paid to", d.mechanic_name.clone()));
    let method = match d.method {
        sl_contract::dto::CommissionPaymentMethod::Cash => "Cash",
        sl_contract::dto::CommissionPaymentMethod::BankTransfer => "Bank transfer",
        sl_contract::dto::CommissionPaymentMethod::Cheque => "Cheque",
        sl_contract::dto::CommissionPaymentMethod::Setoff => "Set off against the customer account",
    };
    view.meta.push(meta("Method", method));
    if let Some(r) = &d.reversal {
        view.meta.push(meta("Reversed on", dmy(&r.business_date)));
        view.meta.push(meta("Reversal reason", r.reason.clone()));
    }
    if let Some(no) = &d.cheque_no {
        view.meta.push(meta("Cheque no", no.clone()));
    }
    view.columns = vec![
        flex("DOCUMENT"),
        col("DATE", 12, false),
        col("COMMISSION", 14, true),
    ];
    view.rows = d
        .entries
        .iter()
        .map(|e| {
            vec![
                e.doc_no.clone(),
                dmy(&e.business_date),
                crate::purchasing::money_text(e.amount),
            ]
        })
        .collect();
    view.totals.push(("Total paid".to_string(), d.amount));
    view.signature_labels = vec!["Approved by".to_string(), "Received by".to_string()];
    view
}

fn payment_document(d: &sl_contract::dto::SupplierPaymentDetail) -> DocumentView {
    let mut view = DocumentView {
        title: format!("PAYMENT VOUCHER {}", d.number),
        status_marker: (d.status == "REVERSED").then(|| "*** REVERSED ***".to_string()),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    view.meta.push(meta("Paid to", d.supplier_name.clone()));
    view.meta.push(meta("Method", d.method.clone()));
    if let Some(no) = &d.cheque_no {
        view.meta.push(meta("Cheque no", no.clone()));
    }
    view.columns = vec![
        flex("DOCUMENT"),
        col("DATE", 12, false),
        col("AMOUNT", 14, true),
    ];
    view.rows = d
        .allocations
        .iter()
        .map(|a| {
            vec![
                a.doc_no.clone(),
                dmy(&a.business_date),
                crate::purchasing::money_text(a.amount),
            ]
        })
        .collect();
    view.totals.push(("Applied".to_string(), d.allocated_total));
    if d.advance_amount > 0 {
        view.totals.push(("Advance".to_string(), d.advance_amount));
    }
    view.totals.push(("Total paid".to_string(), d.amount));
    if let Some(reason) = d.reversal_reason.as_deref() {
        view.notes.push(format!("Reversed: {reason}"));
    }
    view.signature_labels = vec!["Approved by".to_string(), "Received by".to_string()];
    view
}

fn deposit_document(
    row: &crate::ports::BankDepositRow,
    cheques: &[(String, String, i64)],
) -> DocumentView {
    let mut view = DocumentView {
        title: titled("BANK DEPOSIT", row.number.as_deref(), "(draft)"),
        status_marker: (row.status == "REVERSED").then(|| "*** REVERSED ***".to_string()),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&row.business_date)));
    view.meta
        .push(meta("Bank account", row.bank_account_name.clone()));
    view.columns = vec![
        col("CHEQUE NO", 14, false),
        flex("BANK"),
        col("AMOUNT", 14, true),
    ];
    view.rows = cheques
        .iter()
        .map(|(no, bank, amount)| {
            vec![
                no.clone(),
                bank.clone(),
                crate::purchasing::money_text(*amount),
            ]
        })
        .collect();
    view.totals.push(("Cheques".to_string(), row.cheque_total));
    view.totals.push(("Cash".to_string(), row.cash_total));
    view.totals
        .push(("Total".to_string(), row.cheque_total + row.cash_total));
    view.signature_labels = vec!["Checked by".to_string(), "Deposited by".to_string()];
    view
}

/// Read a document for printing. `show_cost` follows ITEMS_VIEW_COST. `today` is the
/// business day used for cheque context.
pub(crate) fn load(
    tx: &dyn Tx,
    doc: DocType,
    doc_id: i64,
    show_cost: bool,
    today: DateYmd,
) -> AppResult<Loaded> {
    match doc {
        DocType::Invoice => {
            let row = tx.sales().invoice(doc_id)?.ok_or_else(|| not_found(doc))?;
            let d = crate::sales::detail_of(tx, &row, show_cost)?;
            let state = match d.status {
                SalesInvoiceStatus::Draft => DocState::Draft,
                SalesInvoiceStatus::Posted => DocState::Counted,
                SalesInvoiceStatus::Void => DocState::Uncounted,
            };
            let tax = tax_block(tx, &d)?;
            let (invoice, receipt) = invoice_views(&d, tax.as_ref());
            Ok(Loaded {
                doc,
                state,
                printed_count: row.printed_count,
                credit: d.on_account > 0,
                view: invoice_document(&d, tax.as_ref()),
                invoice: Some(invoice),
                receipt: Some(receipt),
            })
        }
        DocType::SalesReturn => {
            let row = tx
                .returns()
                .sales_return(doc_id)?
                .ok_or_else(|| not_found(doc))?;
            let d = crate::sales_return::detail(tx, row.id, show_cost)?;
            let state = match d.status {
                sl_contract::dto::SalesReturnStatus::Draft => DocState::Draft,
                sl_contract::dto::SalesReturnStatus::Posted => DocState::Counted,
            };
            Ok(plain_loaded(
                doc,
                state,
                d.printed_count,
                sales_return_document(&d),
            ))
        }
        DocType::Grn => {
            let d = crate::purchasing::grn_detail(tx, doc_id, show_cost)?;
            let state = match d.status {
                sl_contract::dto::GrnStatus::Draft => DocState::Draft,
                sl_contract::dto::GrnStatus::Posted => DocState::Counted,
                sl_contract::dto::GrnStatus::Reversed => DocState::Uncounted,
            };
            Ok(plain_loaded(
                doc,
                state,
                d.printed_count,
                grn_document(&d, show_cost),
            ))
        }
        DocType::PurchaseReturn => {
            let row = tx
                .purchasing()
                .purchase_return(doc_id)?
                .ok_or_else(|| not_found(doc))?;
            let d = crate::purchase_return::detail(tx, row.id, show_cost)?;
            let state = match d.status {
                sl_contract::dto::PurchaseReturnStatus::Draft => DocState::Draft,
                sl_contract::dto::PurchaseReturnStatus::Posted => DocState::Counted,
            };
            Ok(plain_loaded(
                doc,
                state,
                d.printed_count,
                purchase_return_document(&d, show_cost),
            ))
        }
        DocType::Receipt => {
            let row = crate::receivables::receipt_row(tx, doc_id)?;
            let d = crate::receivables::receipt_detail(tx, &row)?;
            let state = receipt_state(&d.status);
            let view = receipt_document(&d);
            Ok(plain_loaded(doc, state, d.printed_count, view))
        }
        DocType::CommissionPayment => {
            let row = crate::commission::payment_row(tx, doc_id)?;
            let d = crate::commission::payment_detail(tx, &row)?;
            Ok(plain_loaded(
                doc,
                receipt_state("POSTED"),
                d.printed_count,
                commission_document(&d),
            ))
        }
        DocType::SupplierPayment => {
            let row = crate::payables::payment_row(tx, doc_id)?;
            let d = crate::payables::payment_detail(tx, &row)?;
            let state = receipt_state(&d.status);
            Ok(plain_loaded(
                doc,
                state,
                d.printed_count,
                payment_document(&d),
            ))
        }
        DocType::Quotation => {
            let row = tx
                .quotations()
                .quotation(doc_id)?
                .ok_or_else(|| not_found(doc))?;
            let d = crate::quotations::quotation_detail(tx, &row, today)?;
            let state = match d.status {
                QuotationStatus::Draft => DocState::Draft,
                QuotationStatus::Cancelled => DocState::Uncounted,
                _ => DocState::Counted,
            };
            Ok(plain_loaded(
                doc,
                state,
                d.printed_count,
                quotation_document(&d),
            ))
        }
        DocType::InsuranceBill => {
            let row = tx.insurance().bill(doc_id)?.ok_or_else(|| not_found(doc))?;
            let d = crate::insurance::bill_detail(tx, &row)?;
            let state = match d.status {
                InsuranceBillStatus::Draft => DocState::Draft,
                InsuranceBillStatus::Cancelled => DocState::Uncounted,
                InsuranceBillStatus::Issued => DocState::Counted,
            };
            Ok(plain_loaded(
                doc,
                state,
                d.printed_count,
                insurance_document(&d),
            ))
        }
        DocType::GlVoucher => {
            let row = tx.gl().voucher(doc_id)?.ok_or_else(|| not_found(doc))?;
            let d = crate::gl_entries::voucher_dto(tx, &row)?;
            let state = receipt_state(&d.status);
            let copies = gl_printed_copies(tx, doc, doc_id)?;
            let view = gl_voucher_document(&d);
            Ok(plain_loaded(doc, state, copies, view))
        }
        DocType::GlJournal => {
            let row = tx.gl().entry(doc_id)?.ok_or_else(|| not_found(doc))?;
            let d = crate::gl_entries::journal_dto(tx, &row)?;
            let state = receipt_state(&d.status);
            let copies = gl_printed_copies(tx, doc, doc_id)?;
            let view = gl_journal_document(&d);
            Ok(plain_loaded(doc, state, copies, view))
        }
        DocType::BankDeposit => {
            let row = crate::cheques::deposit_row(tx, doc_id)?;
            let detail = crate::cheques::deposit_detail(tx, &row, today, Vec::new())?;
            let cheques: Vec<(String, String, i64)> = detail
                .cheques
                .iter()
                .map(|c| (c.cheque_no.clone(), c.bank_name.clone(), c.amount))
                .collect();
            let state = match row.number {
                Some(_) => receipt_state(&row.status),
                None => DocState::Draft,
            };
            let view = deposit_document(&row, &cheques);
            Ok(plain_loaded(doc, state, row.printed_count, view))
        }
    }
}

/// Copies already printed for a GL document, from the print log (the highest
/// successful copy number; GL rows themselves are never updated).
fn gl_printed_copies(tx: &dyn Tx, doc: DocType, doc_id: i64) -> AppResult<i64> {
    let logs = tx.print_log().list(Some(doc.as_str()), Some(doc_id), 500)?;
    Ok(logs
        .iter()
        .filter(|l| l.status == "OK")
        .map(|l| l.copy_no)
        .max()
        .unwrap_or(0))
}

/// Cash or bank voucher: the paid-from/to account, the lines and the total.
fn gl_voucher_document(d: &sl_contract::gl::GlVoucher) -> DocumentView {
    let kind = match d.kind.as_str() {
        "PAYMENT" => "PAYMENT",
        "RECEIPT" => "RECEIPT",
        _ => "TRANSFER",
    };
    let mut view = DocumentView {
        title: format!("{kind} VOUCHER {}", d.number),
        status_marker: (d.status == "REVERSED").then(|| "*** REVERSED ***".to_string()),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    if let Some(method) = &d.method {
        view.meta.push(meta("Method", method.clone()));
    }
    if let Some(no) = &d.cheque_no {
        view.meta.push(meta("Cheque no", no.clone()));
    }
    if let Some(payee) = &d.payee {
        view.meta.push(meta("Payee", payee.clone()));
    }
    if let Some(entry) = &d.journal_entry_number {
        view.meta.push(meta("Journal", entry.clone()));
    }
    view.columns = vec![
        col("CODE", 10, false),
        flex("ACCOUNT"),
        flex("DESCRIPTION"),
        col("AMOUNT", 14, true),
    ];
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            vec![
                l.account_code.clone(),
                l.account_name.clone(),
                l.description.clone().unwrap_or_default(),
                crate::purchasing::money_text(l.amount),
            ]
        })
        .collect();
    view.totals.push(("Total".to_string(), d.total));
    if !d.narration.is_empty() {
        view.notes.push(d.narration.clone());
    }
    view.signature_labels = vec!["Prepared by".to_string(), "Received by".to_string()];
    view
}

/// Journal entry: every line with its debit and credit, and the totals.
fn gl_journal_document(d: &sl_contract::gl::JournalEntry) -> DocumentView {
    let mut view = DocumentView {
        title: format!("JOURNAL ENTRY {}", d.number),
        status_marker: (d.status == "REVERSED").then(|| "*** REVERSED ***".to_string()),
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    if !d.narration.is_empty() {
        view.meta.push(meta("Narration", d.narration.clone()));
    }
    view.columns = vec![
        col("CODE", 10, false),
        flex("ACCOUNT"),
        flex("DESCRIPTION"),
        col("DEBIT", 14, true),
        col("CREDIT", 14, true),
    ];
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            vec![
                l.account_code.clone(),
                l.account_name.clone(),
                l.description.clone().unwrap_or_default(),
                money_or_blank(l.debit),
                money_or_blank(l.credit),
            ]
        })
        .collect();
    let credit_total: i64 = d.lines.iter().map(|l| l.credit).sum();
    view.totals.push(("Debit total".to_string(), d.total));
    view.totals.push(("Credit total".to_string(), credit_total));
    if !d.source_type.is_empty() {
        view.notes.push(format!("Source: {}", d.source_type));
    }
    if let Some(id) = d.reversal_of_id {
        view.notes.push(format!("Reversal of entry {id}"));
    }
    view.signature_labels = vec!["Prepared by".to_string(), "Approved by".to_string()];
    view
}

fn money_or_blank(cents: i64) -> String {
    if cents == 0 {
        String::new()
    } else {
        crate::purchasing::money_text(cents)
    }
}

fn plain_loaded(doc: DocType, state: DocState, printed_count: i64, view: DocumentView) -> Loaded {
    Loaded {
        doc,
        state,
        printed_count,
        credit: false,
        view,
        invoice: None,
        receipt: None,
    }
}

/// Receipts, payments and deposits: a reversed record is uncounted; anything else
/// posted is counted.
fn receipt_state(status: &str) -> DocState {
    match status {
        "DRAFT" => DocState::Draft,
        "REVERSED" | "VOID" => DocState::Uncounted,
        _ => DocState::Counted,
    }
}

/// Write the printed-copy count back to the document (absolute value).
pub(crate) fn set_printed_count(
    tx: &dyn Tx,
    doc: DocType,
    doc_id: i64,
    count: i64,
) -> AppResult<()> {
    match doc {
        DocType::Invoice => {
            let mut row = tx.sales().invoice(doc_id)?.ok_or_else(|| not_found(doc))?;
            row.printed_count = count;
            tx.sales().save_invoice(&row)
        }
        DocType::SalesReturn => {
            let mut row = tx
                .returns()
                .sales_return(doc_id)?
                .ok_or_else(|| not_found(doc))?;
            row.printed_count = count;
            tx.returns().save_sales_return(&row)
        }
        DocType::Grn => {
            let mut row = tx.purchasing().grn(doc_id)?.ok_or_else(|| not_found(doc))?;
            row.printed_count = count;
            tx.purchasing().save_grn(&row)
        }
        DocType::PurchaseReturn => {
            let mut row = tx
                .purchasing()
                .purchase_return(doc_id)?
                .ok_or_else(|| not_found(doc))?;
            row.printed_count = count;
            tx.purchasing().save_purchase_return(&row)
        }
        DocType::Receipt => {
            let mut row = crate::receivables::receipt_row(tx, doc_id)?;
            row.printed_count = count;
            tx.receivables().save_receipt(&row)
        }
        DocType::SupplierPayment => {
            let mut row = crate::payables::payment_row(tx, doc_id)?;
            row.printed_count = count;
            tx.payables().save_payment(&row)
        }
        DocType::CommissionPayment => tx.commission().set_payment_printed(doc_id, count),
        DocType::BankDeposit => tx.cheques().set_deposit_printed(doc_id, count),
        DocType::Quotation => {
            let mut row = tx
                .quotations()
                .quotation(doc_id)?
                .ok_or_else(|| not_found(doc))?;
            row.printed_count = count;
            tx.quotations().save_quotation(&row)
        }
        DocType::InsuranceBill => {
            let mut row = tx.insurance().bill(doc_id)?.ok_or_else(|| not_found(doc))?;
            row.printed_count = count;
            tx.insurance().save_bill(&row)
        }
        // Posted GL rows are append-only, so their copy count lives in the
        // print log (one OK row per copy); nothing is written to the document.
        DocType::GlVoucher | DocType::GlJournal => Ok(()),
    }
}

/// The view of a sample invoice used by previews without a document.
pub(crate) fn sample_loaded(
    doc: DocType,
    invoice: InvoiceView,
    receipt: ThermalReceiptView,
) -> Loaded {
    let view = DocumentView {
        title: "INVOICE INV-000001".to_string(),
        copy_no: 1,
        meta: vec![
            meta("Date", invoice.date.clone()),
            meta("Customer", invoice.customer_name.clone()),
            meta("Cashier", invoice.cashier.clone()),
        ],
        columns: vec![
            col("CODE", 14, false),
            flex("DESCRIPTION"),
            col("QTY", 9, true),
            col("PRICE", 11, true),
            col("AMOUNT", 12, true),
        ],
        rows: invoice
            .lines
            .iter()
            .map(|l| {
                vec![
                    l.code.clone(),
                    l.description.clone(),
                    crate::purchasing::qty_text(l.qty),
                    crate::purchasing::money_text(l.unit_price),
                    crate::purchasing::money_text(l.amount),
                ]
            })
            .collect(),
        totals: vec![
            ("Gross".to_string(), invoice.gross),
            ("Net total".to_string(), invoice.net_total),
        ],
        ..DocumentView::default()
    };
    Loaded {
        doc,
        state: DocState::Counted,
        printed_count: 0,
        credit: false,
        view,
        invoice: Some(invoice),
        receipt: Some(receipt),
    }
}

/// A sample of a document type for previews that name no document.
pub(crate) fn sample_loaded_for(doc: DocType) -> Loaded {
    if doc == DocType::Invoice {
        let invoice = crate::print::sample_invoice();
        let receipt = crate::print::sample_receipt(&invoice);
        return sample_loaded(doc, invoice, receipt);
    }
    let (noun, sig): (&str, Vec<String>) = match doc {
        DocType::Receipt => ("RECEIPT", Vec::new()),
        DocType::SalesReturn => ("SALES RETURN / CREDIT NOTE", Vec::new()),
        DocType::Grn => (
            "GOODS RECEIVED NOTE",
            vec!["Checked by".into(), "Received by".into()],
        ),
        DocType::PurchaseReturn => ("PURCHASE RETURN", Vec::new()),
        DocType::SupplierPayment => (
            "PAYMENT VOUCHER",
            vec!["Approved by".into(), "Received by".into()],
        ),
        DocType::CommissionPayment => (
            "PAYMENT VOUCHER",
            vec!["Approved by".into(), "Received by".into()],
        ),
        DocType::BankDeposit => (
            "BANK DEPOSIT",
            vec!["Checked by".into(), "Deposited by".into()],
        ),
        DocType::Invoice => ("INVOICE", Vec::new()),
        DocType::Quotation => ("QUOTATION", Vec::new()),
        DocType::InsuranceBill => (
            "INSURANCE CLAIM BILL",
            vec!["Prepared by".into(), "Claimant".into()],
        ),
        DocType::GlVoucher => ("VOUCHER", vec!["Prepared by".into(), "Received by".into()]),
        DocType::GlJournal => (
            "JOURNAL ENTRY",
            vec!["Prepared by".into(), "Approved by".into()],
        ),
    };
    let view = DocumentView {
        title: format!("{noun} SAMPLE-0001"),
        copy_no: 1,
        meta: vec![meta("Date", "15-12-2026"), meta("Party", "Sample party")],
        columns: vec![
            col("CODE", 14, false),
            flex("DESCRIPTION"),
            col("AMOUNT", 14, true),
        ],
        rows: vec![
            vec![
                "MBRK CT100 01".into(),
                "Brake shoe set rear".into(),
                "895.00".into(),
            ],
            vec![
                "MOIL 4T2050 01".into(),
                "Engine oil 4T 20W-50 1L".into(),
                "1,450.00".into(),
            ],
        ],
        totals: vec![("Total".to_string(), 234_500)],
        signature_labels: sig,
        ..DocumentView::default()
    };
    plain_loaded(doc, DocState::Counted, 0, view)
}

/// A quotation or proforma invoice as a document (F08-FR-005).
fn quotation_document(d: &sl_contract::dto::QuotationDetail) -> DocumentView {
    let kind = crate::quotations::kind_text(d.kind);
    let title_word = if kind == "PROFORMA" {
        "PROFORMA INVOICE"
    } else {
        "QUOTATION"
    };
    let mut view = DocumentView {
        title: titled(title_word, d.number.as_deref(), "(draft)"),
        status_marker: match d.status {
            sl_contract::dto::QuotationStatus::Draft => Some("DRAFT".to_string()),
            sl_contract::dto::QuotationStatus::Cancelled => Some("CANCELLED".to_string()),
            _ => None,
        },
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    view.meta.push(meta("Valid until", dmy(&d.valid_until)));
    if !d.customer_name.is_empty() {
        view.meta.push(meta("Customer", d.customer_name.clone()));
    }
    if !d.customer_address.is_empty() {
        view.meta.push(meta("Address", d.customer_address.clone()));
    }
    if !d.customer_phone.is_empty() {
        view.meta.push(meta("Phone", d.customer_phone.clone()));
    }
    view.meta
        .push(meta("Salesperson", d.salesperson_name.clone()));
    view.columns = vec![
        col("CODE", 14, false),
        flex("DESCRIPTION"),
        col("QTY", 9, true),
        col("PRICE", 11, true),
        col("AMOUNT", 12, true),
    ];
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            vec![
                l.item_code.clone().unwrap_or_default(),
                l.description.clone(),
                crate::purchasing::qty_text(l.qty),
                crate::purchasing::money_text(l.net_unit_price),
                crate::purchasing::money_text(l.amount),
            ]
        })
        .collect();
    view.totals.push(("Gross".to_string(), d.gross));
    if d.discount > 0 {
        view.totals.push(("Discount".to_string(), d.discount));
    }
    view.totals.push(("Net total".to_string(), d.net_total));
    if !d.notes.is_empty() {
        view.notes.push(d.notes.clone());
    }
    view
}

/// An insurance claim bill, titled INSURANCE CLAIM BILL (F09-FR-005).
fn insurance_document(d: &sl_contract::dto::InsuranceBillDetail) -> DocumentView {
    let mut view = DocumentView {
        title: titled("INSURANCE CLAIM BILL", d.number.as_deref(), "(draft)"),
        status_marker: match d.status {
            sl_contract::dto::InsuranceBillStatus::Draft => Some("DRAFT".to_string()),
            sl_contract::dto::InsuranceBillStatus::Cancelled => Some("CANCELLED".to_string()),
            sl_contract::dto::InsuranceBillStatus::Issued => None,
        },
        copy_no: 1,
        ..DocumentView::default()
    };
    view.meta.push(meta("Date", dmy(&d.business_date)));
    view.meta.push(meta("Claimant", d.claimant_name.clone()));
    if !d.claimant_address.is_empty() {
        view.meta.push(meta("Address", d.claimant_address.clone()));
    }
    if !d.claimant_phone.is_empty() {
        view.meta.push(meta("Phone", d.claimant_phone.clone()));
    }
    view.meta.push(meta("Insurer", d.insurer_name.clone()));
    view.meta.push(meta("Policy no.", d.policy_no.clone()));
    view.meta.push(meta("Claim no.", d.claim_no.clone()));
    view.meta.push(meta("Vehicle no.", d.vehicle_no.clone()));
    if !d.vehicle_model.is_empty() {
        view.meta
            .push(meta("Vehicle model", d.vehicle_model.clone()));
    }
    view.columns = vec![
        col("CODE", 14, false),
        flex("DESCRIPTION"),
        col("QTY", 9, true),
        col("PRICE", 11, true),
        col("AMOUNT", 12, true),
    ];
    view.rows = d
        .lines
        .iter()
        .map(|l| {
            vec![
                l.item_code.clone().unwrap_or_default(),
                l.description.clone(),
                crate::purchasing::qty_text(l.qty),
                crate::purchasing::money_text(l.net_unit_price),
                crate::purchasing::money_text(l.amount),
            ]
        })
        .collect();
    view.totals.push(("Gross".to_string(), d.gross));
    if d.discount > 0 {
        view.totals.push(("Discount".to_string(), d.discount));
    }
    view.totals.push(("Net total".to_string(), d.net_total));
    if !d.notes.is_empty() {
        view.notes.push(d.notes.clone());
    }
    view.signature_labels = vec!["Prepared by".to_string(), "Claimant".to_string()];
    view
}
