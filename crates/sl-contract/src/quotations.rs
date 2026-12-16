//! F08 quotations and proforma invoices (F08 §7) and the line/total shapes they
//! share with F09 insurance claim bills.
//!
//! Money is cents, quantities are thousandths, percentages are basis points. A
//! quotation never touches stock, receivables, the ledger or commission
//! (F08-BR-001). `status` is the effective status: an issued quotation past its
//! valid-until date is reported as `EXPIRED` (F08-AC-003).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::common::{FieldError, Warning};

/// A quotation (`QT-`) or a proforma invoice (`PF-`), F08-FR-002.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QuotationKind {
    Quote,
    Proforma,
}

/// Effective status (F08-FR-003). `Expired` is derived, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QuotationStatus {
    Draft,
    Issued,
    Converted,
    Expired,
    Cancelled,
}

/// One line of a quotation or an insurance bill as typed. `item_id` absent means a
/// typed sundry line (F06 convention); `description` is then required. Discounts:
/// give a percentage or an amount per unit, not both (F06-BR-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DocLineInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    pub qty: i64,
    /// Absent = the item's selling price (stock lines); required for sundry lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit_price: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub discount_bp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub discount_amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub price_reason: Option<String>,
}

/// A priced line as stored and returned. `converted_qty` is the quantity already put
/// on invoice drafts or posted invoices (F08-FR-004).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DocLineDetail {
    pub line_no: i64,
    pub item_id: Option<i64>,
    pub item_code: Option<String>,
    pub description: String,
    pub unit: Option<String>,
    pub qty: i64,
    pub unit_price: i64,
    pub discount_bp: i64,
    pub discount_amount: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub price_reason: Option<String>,
    pub converted_qty: i64,
}

/// Totals of a priced document (no invoice discount; line discounts only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DocTotals {
    pub gross: i64,
    pub discount: i64,
    pub net_total: i64,
}

/// The header of a quotation as typed (F08-FR-001). Absent fields keep their value
/// on save; `customer_id` takes the customer's name, address and phone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationHeaderInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<QuotationKind>,
    /// `YYYY-MM-DD`; default today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    /// `YYYY-MM-DD`; default business date + `quotations.valid_days`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub valid_until: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub salesperson_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mechanic_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
}

/// `quotation_new_draft`: a new DRAFT quotation with no lines (F08-FR-001).
/// Repeating the same `client_request_id` returns the first draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationNewDraftRequest {
    pub client_request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<QuotationKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
}

/// `quotation_validate`: prices a draft without saving it. Problems are shown, not
/// refused: `errors` block issue, `warnings` are information (F08-BR-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationValidateRequest {
    pub header: QuotationHeaderInput,
    pub lines: Vec<DocLineInput>,
}

/// The result of `quotation_validate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct QuotationValidateResponse {
    pub lines: Vec<DocLineDetail>,
    pub totals: DocTotals,
    pub warnings: Vec<Warning>,
    pub errors: Vec<FieldError>,
}

/// `quotation_save`: replaces the header and lines of a DRAFT quotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationSaveRequest {
    pub quotation_id: i64,
    pub header: QuotationHeaderInput,
    pub lines: Vec<DocLineInput>,
}

/// A quotation with its lines (the view and the editor).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct QuotationDetail {
    pub id: i64,
    /// `QT-000001` or `PF-000001`; `None` for a draft.
    pub number: Option<String>,
    pub kind: QuotationKind,
    pub revision: i64,
    pub status: QuotationStatus,
    pub business_date: String,
    pub valid_until: String,
    pub customer_id: Option<i64>,
    pub customer_name: String,
    pub customer_address: String,
    pub customer_phone: String,
    pub salesperson_user_id: i64,
    pub salesperson_name: String,
    pub mechanic_id: Option<i64>,
    pub gross: i64,
    pub discount: i64,
    pub net_total: i64,
    pub notes: String,
    /// The newer revision that replaced this one, if any.
    pub superseded_by: Option<i64>,
    pub cancel_reason: Option<String>,
    /// Invoice drafts and posted invoices this quotation was converted to.
    pub invoice_ids: Vec<i64>,
    pub printed_count: i64,
    pub lines: Vec<DocLineDetail>,
    /// Headers and lines can be changed (DRAFT).
    pub editable: bool,
    /// Revision and cancel are allowed (ISSUED, nothing converted yet).
    pub can_revise: bool,
    pub can_cancel: bool,
    pub row_version: i64,
}

/// One row of the quotation list (`quotation_list`, F08-FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct QuotationSummary {
    pub id: i64,
    pub number: Option<String>,
    pub kind: QuotationKind,
    pub revision: i64,
    pub status: QuotationStatus,
    pub business_date: String,
    pub valid_until: String,
    pub customer_name: String,
    pub salesperson_user_id: i64,
    pub net_total: i64,
}

/// `quotation_list` filters. Every filter is optional; they combine. Only the
/// latest revision of each quotation is listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationListRequest {
    /// Matches the number or the customer name (case-insensitive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<QuotationStatus>,
    /// Business date range, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub min_amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

/// `quotation_list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct QuotationListResponse {
    pub rows: Vec<QuotationSummary>,
}

/// `quotation_get`: by id, or by number (the latest revision).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationGetRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub quotation_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub number: Option<String>,
}

/// Commands that take one quotation id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationIdRequest {
    pub quotation_id: i64,
}

/// `quotation_cancel`: an issued quotation with nothing converted. The reason is
/// required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationCancelRequest {
    pub quotation_id: i64,
    pub reason: String,
}

/// `quotation_duplicate` (F08-FR-007): a new DRAFT with the same kind, customer and
/// lines, at today's date. The copy has its own number when issued.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationDuplicateRequest {
    pub client_request_id: String,
    pub quotation_id: i64,
}

/// One line to convert. Omit `lines` in the request to convert every open line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationConvertLine {
    pub line_no: i64,
    /// Quantity to put on the invoice; at most the open quantity (partial conversion).
    pub qty: i64,
}

/// `quotation_convert_to_invoice` (F08-FR-004): opens an invoice DRAFT with the
/// customer and the lines at the quoted prices. `reprice` (expired quotations)
/// uses today's selling prices for stock lines instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct QuotationConvertRequest {
    pub client_request_id: String,
    pub quotation_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lines: Option<Vec<QuotationConvertLine>>,
    #[serde(default)]
    pub reprice: bool,
}

/// The result of a conversion: the updated quotation and the invoice draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct QuotationConvertResponse {
    pub quotation: QuotationDetail,
    pub invoice: crate::sales::SalesInvoiceDetail,
}

/// `quotation_discard_draft` result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct QuotationDiscardResponse {
    pub discarded: bool,
}
