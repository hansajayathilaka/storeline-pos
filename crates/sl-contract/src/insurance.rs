//! F09 insurance claim bills (F09 §5): priced parts bills for vehicle insurance
//! claims. A bill is a claim document: it has no price floor and no effect on stock,
//! receivables, the ledger or commission (F09-FR-002, F09-AC-001).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::quotations::{DocLineDetail, DocLineInput};

/// Status of a bill (F09-FR-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InsuranceBillStatus {
    Draft,
    Issued,
    Cancelled,
}

/// The header of a bill as typed (F09-FR-001). Claimant details are typed unless a
/// customer account is chosen; the account's name, address and phone are copied.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InsuranceBillHeaderInput {
    /// `YYYY-MM-DD`; default today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claimant_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claimant_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claimant_phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub insurer_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub policy_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claim_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub salesperson_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
}

/// `insurance_bill_create`: a new DRAFT bill. Repeating the same `client_request_id`
/// returns the first bill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InsuranceBillCreateRequest {
    pub client_request_id: String,
    pub header: InsuranceBillHeaderInput,
    pub lines: Vec<DocLineInput>,
}

/// `insurance_bill_update`: replaces the header and lines of a DRAFT bill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InsuranceBillUpdateRequest {
    pub bill_id: i64,
    pub header: InsuranceBillHeaderInput,
    pub lines: Vec<DocLineInput>,
}

/// Commands that take one bill id (issue, revise, get, print).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InsuranceBillIdRequest {
    pub bill_id: i64,
}

/// `insurance_bill_cancel`: an issued bill. The reason is required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InsuranceBillCancelRequest {
    pub bill_id: i64,
    pub reason: String,
}

/// `insurance_bill_from_invoice` (F09-FR-003): a new DRAFT bill with the lines of a
/// sales invoice, linked to that invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InsuranceBillFromInvoiceRequest {
    pub client_request_id: String,
    pub invoice_id: i64,
}

/// A bill with its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct InsuranceBillDetail {
    pub id: i64,
    /// `INS-000001`; `None` for a draft.
    pub number: Option<String>,
    pub revision: i64,
    pub status: InsuranceBillStatus,
    pub business_date: String,
    pub customer_id: Option<i64>,
    pub claimant_name: String,
    pub claimant_address: String,
    pub claimant_phone: String,
    pub insurer_name: String,
    pub policy_no: String,
    pub claim_no: String,
    pub vehicle_no: String,
    pub vehicle_model: String,
    pub salesperson_user_id: i64,
    pub salesperson_name: String,
    pub gross: i64,
    pub discount: i64,
    pub net_total: i64,
    pub notes: String,
    pub superseded_by: Option<i64>,
    pub cancel_reason: Option<String>,
    /// Sales invoices this bill was made from (F09-FR-003).
    pub invoice_ids: Vec<i64>,
    pub printed_count: i64,
    pub lines: Vec<DocLineDetail>,
    pub editable: bool,
    pub can_revise: bool,
    pub can_cancel: bool,
    pub row_version: i64,
}

/// One row of the bill report (`insurance_bill_search`, F09-FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct InsuranceBillSummary {
    pub id: i64,
    pub number: Option<String>,
    pub revision: i64,
    pub status: InsuranceBillStatus,
    pub business_date: String,
    pub claimant_name: String,
    pub insurer_name: String,
    pub claim_no: String,
    pub salesperson_user_id: i64,
    pub net_total: i64,
}

/// Filters of the bill report. Every filter is optional; they combine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct InsuranceBillSearchRequest {
    /// Number (`INS-000001`), claim number or claimant name, case-insensitive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    /// Insurer name, case-insensitive, exact after trim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub insurer_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub salesperson_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<InsuranceBillStatus>,
    /// Business date range, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

/// `insurance_bill_search` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct InsuranceBillSearchResponse {
    pub rows: Vec<InsuranceBillSummary>,
}
