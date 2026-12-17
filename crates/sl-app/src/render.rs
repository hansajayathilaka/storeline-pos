//! Document views and the renderer port (backend plan §4.2, F19 §4).
//!
//! Views are plain data built by `sl-app` from posted documents or sample
//! fixtures. [`Renderer`] turns a [`RenderJob`] into a [`RenderedDoc`]; the
//! implementation lives in `sl-infra-print` (it needs ESC/P, ESC/POS and SVG,
//! and is allowed to use geometry floats). The service layer only sees the
//! readable text, never the raw control bytes.

use crate::error::AppResult;

/// A rendered document, as readable content for preview and goldens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedDoc {
    /// Readable text for preview and goldens (control codes shown as tokens).
    /// For SVG this is one well-formed `<svg>` document that shows every page,
    /// stacked (the pages themselves are in `payloads`).
    pub content: String,
    pub format: RenderFormat,
    /// What goes to the printer, as one entry per output unit. Text is a single
    /// raw ESC/P or ESC/POS stream (form feeds separate its pages). SVG is one
    /// standalone, well-formed UTF-8 `<svg>` document per physical page, so
    /// every page can be opened or sent on its own.
    pub payloads: Vec<Vec<u8>>,
    /// Physical pages (form feeds for text, one `<svg>` per page for SVG).
    pub pages: u32,
}

/// Whether the content is fixed-width text or an SVG page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderFormat {
    Text,
    Svg,
    /// A PDF document (A4/A5 documents, F19-FR-006). Preview content is base64.
    Pdf,
}

/// The shop identity shown in every document header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompanyHeader {
    pub name: String,
    pub address1: String,
    pub address2: String,
    pub address3: String,
    pub phone1: String,
    pub phone2: String,
    pub tagline: String,
    pub footer: String,
}

/// One line of a dot-matrix or thermal invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceLineView {
    pub code: String,
    pub description: String,
    pub make: Option<String>,
    /// Thousandths.
    pub qty: i64,
    /// Cents.
    pub unit_price: i64,
    /// Cents.
    pub amount: i64,
}

/// The tax block of a sales invoice (F17-FR-005). Present only when the document has tax
/// lines or is a TAX INVOICE, so an invoice from a shop with tax off has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaxInvoiceView {
    /// The number is a `TAX-` series number: the document is a TAX INVOICE.
    pub is_tax_invoice: bool,
    /// The shop's tax registration no. (company profile).
    pub company_tax_no: String,
    /// The customer's tax no., when the customer is tax-registered.
    pub customer_tax_no: Option<String>,
    /// The prices include tax (`tax.price_basis` INCLUSIVE when posted).
    pub inclusive: bool,
    /// Tax per code and rate, in code order.
    pub summary: Vec<TaxSummaryView>,
    /// Cents.
    pub tax_total: i64,
}

/// One line of the tax summary: the code and rate, the taxable amount and the tax.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaxSummaryView {
    /// The code and rate, e.g. `VAT 18.00%`.
    pub label: String,
    /// Cents.
    pub taxable: i64,
    /// Cents.
    pub tax: i64,
}

/// A sales invoice, as sent to the renderer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceView {
    pub number: String,
    pub title: String,
    pub customer_name: String,
    pub customer_address: String,
    pub cashier: String,
    /// `dd-mm-yyyy`.
    pub date: String,
    /// `HH:MM`.
    pub time: String,
    pub lines: Vec<InvoiceLineView>,
    pub gross: i64,
    pub discount: i64,
    pub net_total: i64,
    pub copy_no: i64,
    pub reprint: bool,
    /// The tax block (F17-FR-005); `None` when the document has no tax.
    pub tax: Option<TaxInvoiceView>,
}

/// A thermal receipt (F19-FR-005). Payments are shown as tenders; change is
/// computed from the difference between paid and net.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThermalReceiptView {
    pub number: String,
    pub customer_name: String,
    pub cashier: String,
    pub date: String,
    pub time: String,
    pub lines: Vec<InvoiceLineView>,
    pub gross: i64,
    pub discount: i64,
    pub net_total: i64,
    /// Cents per tender (`CASH`, `CHEQUE`, …).
    pub payments: Vec<(String, i64)>,
    pub change: i64,
    /// Copy number; above 1 the receipt is marked `COPY n` (F19-FR-008).
    pub copy_no: i64,
    /// The tax block (F17-FR-005); `None` when the sale has no tax.
    pub tax: Option<TaxInvoiceView>,
}

/// One tag of a dot-matrix tag sheet; coded prices are computed by the renderer
/// from the price-code key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagView {
    pub code: String,
    /// Cents.
    pub selling_price: i64,
    /// Cents.
    pub cost: i64,
    pub model: String,
    pub supplier_short_name: String,
    pub bin: String,
}

/// One label of an A4 sheet or thermal roll. `barcode` is already resolved
/// (an internal EAN-13 is generated upstream for items without one).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelView {
    pub code: String,
    pub description: String,
    /// Cents.
    pub selling_price: i64,
    pub barcode: Option<String>,
}

/// A request to render one document or label sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderJob {
    Invoice(InvoiceRender),
    ThermalReceipt(ThermalReceiptRender),
    TagSheet(TagSheetRender),
    A4Sheet(A4SheetRender),
    ThermalLabels(ThermalLabelsRender),
    /// Any posted document laid out from a [`DocumentView`] (F19-FR-003..006).
    Document(DocumentRender),
    /// A report exported as a file (F18-FR-002): CSV text or an XLSX workbook.
    ReportFile(ReportFileRender),
}

/// The file formats of a report export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFileFormat {
    Csv,
    Xlsx,
}

/// How a table cell is written to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportTableKind {
    Text,
    /// Cents, written as a decimal amount with two places.
    Money,
    /// Thousandths, written with three places.
    Qty,
    /// Basis points, written as a percentage with two places.
    Pct,
    Int,
    /// `YYYY-MM-DD` text.
    Date,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportTableColumn {
    pub header: String,
    pub kind: ReportTableKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportTableCell {
    Empty,
    Text(String),
    Int(i64),
}

/// A report as a flat table: the header lines, the columns, the same rows and
/// totals as the screen (F18-AC-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportTable {
    /// Sheet and print title, e.g. `Daily sales summary`.
    pub title: String,
    /// Header lines above the table, e.g. `("Shop", "Storeline")`.
    pub meta: Vec<(String, String)>,
    pub columns: Vec<ReportTableColumn>,
    pub rows: Vec<Vec<ReportTableCell>>,
    /// One cell per column; empty when the report has no totals row.
    pub totals: Vec<ReportTableCell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportFileRender {
    pub format: ReportFileFormat,
    pub table: ReportTable,
}

/// The paper a document is laid out for (F19-FR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Medium {
    /// Fixed-width ESC/P text, 80/100/136 columns.
    DotMatrix,
    /// ESC/POS text, 42/48 characters, cut at the end.
    Thermal,
    /// One SVG page per physical A4 page.
    A4,
    /// One SVG page per physical A5 page.
    A5,
}

/// One table column of a [`DocumentView`]. A `flex` column takes the width the
/// others leave; `width` is used for the others.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocColumn {
    pub header: String,
    pub width: usize,
    pub right: bool,
    pub flex: bool,
}

/// A posted document in print-ready form. Cells and labels are already formatted;
/// totals stay in cents so the renderer can align them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocumentView {
    /// The heading, e.g. `GOODS RECEIVED NOTE GRN-000001`.
    pub title: String,
    /// `*** REVERSED ***`, `*** VOID ***`, `DRAFT` or `None`.
    pub status_marker: Option<String>,
    /// Copy number; a value above 1 prints a `COPY n` marker (F19-FR-008).
    pub copy_no: i64,
    /// Label/value pairs printed above the table, e.g. `Supplier: Acme`.
    pub meta: Vec<(String, String)>,
    pub columns: Vec<DocColumn>,
    pub rows: Vec<Vec<String>>,
    /// Totals block, label and cents, printed after the last row.
    pub totals: Vec<(String, i64)>,
    /// Free text printed after the totals (e.g. the reason for a return).
    pub notes: Vec<String>,
    /// Signature captions, e.g. `Checked by`, `Received by`.
    pub signature_labels: Vec<String>,
}

/// A generic document request (every document type except the built-in invoice
/// and thermal receipt layouts, which keep their own renderers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentRender {
    pub header: CompanyHeader,
    pub document: DocumentView,
    pub medium: Medium,
    /// Text width for dot-matrix and thermal; the logical column count for A4/A5.
    pub width: u16,
    /// Table rows per page (before the totals and signatures on the last page).
    pub lines_per_page: u16,
    /// `Page x of y` on every page (A4/A5 templates).
    pub page_numbers: bool,
    /// Print the signature captions (template `signature_lines`).
    pub signature_lines: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceRender {
    pub header: CompanyHeader,
    pub invoice: InvoiceView,
    /// `80`, `100` or `136`.
    pub columns: u16,
    /// Item lines per page (built-in: 30, F19-FR-004).
    pub body_lines_per_page: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThermalReceiptRender {
    pub header: CompanyHeader,
    pub receipt: ThermalReceiptView,
    /// `42` or `48` characters.
    pub width_chars: u16,
    /// Pulse the cash drawer before the receipt (F19-FR-011). Set by the service
    /// only for a cash sale on a printer with the drawer wired.
    pub drawer_kick: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagSheetRender {
    pub header: CompanyHeader,
    pub tags: Vec<TagView>,
    /// The parsed `layout_json` of a `DOT_MATRIX` template.
    pub layout: serde_json::Value,
    /// 10 distinct letters for digits 0–9 (F14-FR-005).
    pub price_code_key: String,
    /// 1-based first free position; earlier tags are left blank (F14-FR-004).
    pub start_position: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct A4SheetRender {
    pub labels: Vec<LabelView>,
    /// 1-based first free position on the first sheet; earlier cells stay blank.
    pub start_position: i64,
    /// The parsed `layout_json` of an `A4_SHEET` template.
    pub layout: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThermalLabelsRender {
    pub labels: Vec<LabelView>,
    /// The parsed `layout_json` of a `THERMAL` template.
    pub layout: serde_json::Value,
}

/// Renders documents and labels (implemented by `sl-infra-print`).
pub trait Renderer: Send + Sync {
    fn render(&self, job: &RenderJob) -> AppResult<RenderedDoc>;
}

/// One finished print job handed to the output [`PrintSink`].
#[derive(Debug, Clone, Copy)]
pub struct SinkJob<'a> {
    /// A file-name safe stem such as `label-job-12`; the sink adds the
    /// extension and may make it unique.
    pub name: &'a str,
    pub format: RenderFormat,
    /// Every output unit of the job, in print order (see
    /// [`RenderedDoc::payloads`]). A sink must deliver all of them.
    pub payloads: &'a [Vec<u8>],
    /// The printer profile the job is for; `None` when no printer is chosen
    /// (the output then goes to the print folder).
    pub device: Option<&'a SinkDevice>,
}

/// The printer a job is delivered to, as the sink needs it (F02-FR-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinkDevice {
    pub printer_profile_id: i64,
    pub kind: sl_contract::dto::PrinterKind,
    /// The Windows printer queue name (`os_printer_name`), when one is set.
    pub os_printer_name: Option<String>,
    /// Whether the cash drawer is wired to this printer (F19-FR-011).
    pub drawer_kick: bool,
}

/// Where rendered output goes: a spooler, a file, a test collector.
/// Implemented by `sl-infra-print`. A failed delivery must be reported as an
/// error so the caller does not record the job as printed.
pub trait PrintSink: Send + Sync {
    /// Deliver the job; returns a short description of where it went.
    fn deliver(&self, job: &SinkJob<'_>) -> AppResult<String>;
}
