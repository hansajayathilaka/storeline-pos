//! F19 printing DTOs: preview, print, the print log, document templates (versioned,
//! F19-FR-003/007), printer profiles and the document → printer map (F02-FR-004),
//! OS printer discovery and printer test pages (F19 §7).

use crate::admin::PrinterKind;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A document that can be printed or previewed (F19-FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DocType {
    /// Sales invoice (F06). Dot-matrix, thermal receipt and A4/A5 templates.
    Invoice,
    /// Customer receipt voucher (F10).
    Receipt,
    SalesReturn,
    Grn,
    PurchaseReturn,
    /// Supplier payment voucher (F12).
    SupplierPayment,
    /// Commission payment voucher (F15-FR-030).
    CommissionPayment,
    BankDeposit,
    /// Quotation or proforma invoice (F08-FR-005). Prints once issued.
    Quotation,
    /// Insurance claim bill, titled INSURANCE CLAIM BILL (F09-FR-005).
    InsuranceBill,
    /// Cash or bank voucher posted through the GL (F16-FR-024 / F16 vouchers).
    GlVoucher,
    /// Manual journal entry (F16). Prints the entry's debit and credit lines.
    GlJournal,
}

impl DocType {
    /// Every document type, in catalogue order.
    pub const ALL: [Self; 12] = [
        Self::Invoice,
        Self::Receipt,
        Self::SalesReturn,
        Self::Grn,
        Self::PurchaseReturn,
        Self::SupplierPayment,
        Self::CommissionPayment,
        Self::BankDeposit,
        Self::Quotation,
        Self::InsuranceBill,
        Self::GlVoucher,
        Self::GlJournal,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Invoice => "INVOICE",
            Self::Receipt => "RECEIPT",
            Self::SalesReturn => "SALES_RETURN",
            Self::Grn => "GRN",
            Self::PurchaseReturn => "PURCHASE_RETURN",
            Self::SupplierPayment => "SUPPLIER_PAYMENT",
            Self::CommissionPayment => "COMMISSION_PAYMENT",
            Self::BankDeposit => "BANK_DEPOSIT",
            Self::Quotation => "QUOTATION",
            Self::InsuranceBill => "INSURANCE_BILL",
            Self::GlVoucher => "GL_VOUCHER",
            Self::GlJournal => "GL_JOURNAL",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// Where the preview data comes from. `Sample` is a fixed example; `Document`
/// reads a posted (or draft) document by `doc_id`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PrintSource {
    #[default]
    Sample,
    Document,
}

/// The format of a rendered document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RenderFormat {
    /// Fixed-width text with ESC/P or ESC/POS control sequences shown as tokens.
    Text,
    /// An SVG page (A4/A5 label sheets).
    Svg,
    /// A PDF document (A4/A5 documents). The preview `content` is base64.
    Pdf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PrintPreviewRequest {
    pub doc_type: DocType,
    #[serde(default)]
    pub source: PrintSource,
    /// Required when `source` is `DOCUMENT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doc_id: Option<i64>,
    /// Defaults to the document type's default template for the printer kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub template_id: Option<i64>,
    /// Defaults to a dot-matrix printer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub printer_kind: Option<PrinterKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrintPreviewResponse {
    pub doc_type: DocType,
    pub template_id: Option<i64>,
    pub format: RenderFormat,
    pub content: String,
    pub pages: i64,
    pub is_reprint: bool,
    pub copy_no: i64,
}

/// Print a posted document (F19-FR-001..010). Printed copies are counted on the
/// document; a failed delivery changes nothing and is logged as FAILED.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PrintDocumentRequest {
    pub client_request_id: String,
    pub doc_type: DocType,
    pub doc_id: i64,
    /// Defaults to the user's printer for this document type, then the shop-wide one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub printer_profile_id: Option<i64>,
    /// 1 to 10. Defaults: the first print of a cash invoice follows
    /// `sales.copies_cash`, of a credit invoice `sales.copies_credit`; otherwise 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub copies: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub template_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrintDocumentResponse {
    pub doc_type: DocType,
    pub doc_id: i64,
    pub template_id: i64,
    pub template_version: i64,
    pub printer_profile_id: Option<i64>,
    /// Copy numbers delivered, in print order (empty for an uncounted print).
    pub copy_nos: Vec<i64>,
    pub pages: i64,
    /// Where the output went (for a file sink, the file names).
    pub destination: String,
    /// Copies counted on the document after this print.
    pub printed_count: i64,
    pub is_reprint: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PrintLogListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doc_type: Option<DocType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doc_id: Option<i64>,
    /// Newest first; default 100, at most 500.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

/// One print-log row (F19-FR-009). `status` is `OK` or `FAILED`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrintLogEntry {
    pub id: i64,
    pub doc_type: String,
    pub doc_id: Option<i64>,
    pub template_id: Option<i64>,
    pub template_version: Option<i64>,
    pub printer_profile_id: Option<i64>,
    pub user_id: Option<i64>,
    pub copy_no: i64,
    pub is_reprint: bool,
    pub printed_at: String,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrintLogListResponse {
    pub entries: Vec<PrintLogEntry>,
}

/// A document template (F19-FR-003/007). Templates are versioned: an edit creates
/// the next version of the same `name`, and old versions stay for the print log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DocumentTemplate {
    pub id: i64,
    pub doc_type: DocType,
    pub printer_kind: PrinterKind,
    pub name: String,
    pub version: i64,
    /// The editable options: `columns`, `lines_per_page`, `footer` and `show` flags.
    #[ts(type = "Record<string, unknown>")]
    pub source: serde_json::Value,
    pub is_builtin: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DocumentTemplatesResponse {
    pub templates: Vec<DocumentTemplate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DocumentTemplateIdRequest {
    pub id: i64,
}

/// A new template family (version 1) for a document type and printer kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DocumentTemplateCreateRequest {
    pub client_request_id: String,
    pub doc_type: DocType,
    pub printer_kind: PrinterKind,
    pub name: String,
    #[ts(type = "Record<string, unknown>")]
    pub source: serde_json::Value,
}

/// Edit a template: a new name or source creates the next version. Setting
/// `is_default` makes the (new) version the default for its type and printer kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DocumentTemplateUpdateRequest {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    #[ts(type = "Record<string, unknown>")]
    pub source: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_default: Option<bool>,
}

/// A printer the operating system reports. Discovery is not built yet (spike S2):
/// the list is empty and `supported` is false.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct OsPrinter {
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrinterOsListResponse {
    pub supported: bool,
    /// Why the list is empty, or what the user can do instead.
    pub note: String,
    pub printers: Vec<OsPrinter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PrinterTestRequest {
    pub printer_profile_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrinterTestResponse {
    pub destination: String,
    pub pages: i64,
}

/// Create (no `id`) or update a printer profile (F02-FR-004).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PrinterProfileSaveRequest {
    pub client_request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<i64>,
    pub name: String,
    pub kind: PrinterKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub os_printer_name: Option<String>,
    /// Dot-matrix 80/100/136, thermal 42/48.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub columns: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lines_per_page: Option<i64>,
    #[serde(default)]
    pub condensed: bool,
    #[serde(default)]
    pub cut_paper: bool,
    #[serde(default)]
    pub drawer_kick: bool,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

const fn default_true() -> bool {
    true
}

/// Set (or clear, with no printer) the printer for a document type. With a
/// `user_id` it is that user's override; without, the shop-wide default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DocumentPrinterMapSetRequest {
    pub doc_type: DocType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub printer_profile_id: Option<i64>,
    /// 1 to 10 copies per print of this document type.
    pub copies: i64,
}
