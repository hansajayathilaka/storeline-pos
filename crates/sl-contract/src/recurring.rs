//! F16-FR-024 recurring voucher DTOs: templates and their lines, generation of due months,
//! and posting or skipping a due month. Money is `i64` cents; periods are `YYYY-MM`; dates
//! are `YYYY-MM-DD`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One line of a template (the account must allow manual postings).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringLineInput {
    pub account_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    pub amount: i64,
}

/// A template as the owner enters it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringTemplateInput {
    pub code: String,
    pub name: String,
    /// `PAYMENT` or `RECEIPT`.
    pub kind: String,
    /// `CASH` (with a cash account) or `BANK_TRANSFER` (with a bank account).
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub payee: Option<String>,
    /// Day of the month the voucher falls due, 1 to 28.
    pub day_of_month: i64,
    /// First period, `YYYY-MM`.
    pub start_period: String,
    /// Last period, `YYYY-MM`; open-ended when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end_period: Option<String>,
    pub is_active: bool,
    pub lines: Vec<RecurringLineInput>,
}

/// One stored line of a template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RecurringLine {
    pub line_no: i64,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    pub amount: i64,
}

/// A stored template with its lines and total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RecurringTemplate {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub payee: Option<String>,
    pub day_of_month: i64,
    pub start_period: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end_period: Option<String>,
    pub is_active: bool,
    pub row_version: i64,
    pub lines: Vec<RecurringLine>,
    /// Sum of the line amounts (cents).
    pub total: i64,
}

/// A due month: `DRAFT` until it is posted (`POSTED`, with its voucher) or skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RecurringInstance {
    pub id: i64,
    pub template_id: i64,
    pub template_code: String,
    pub template_name: String,
    pub period: String,
    pub due_date: String,
    /// `DRAFT`, `POSTED` or `SKIPPED`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub gl_voucher_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub voucher_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skip_reason: Option<String>,
    /// The template's total: what posting the draft will record.
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RecurringTemplatesResponse {
    pub templates: Vec<RecurringTemplate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringTemplateCreateRequest {
    pub client_request_id: String,
    pub template: RecurringTemplateInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringTemplateUpdateRequest {
    pub id: i64,
    /// The `row_version` the screen loaded; a stale save is refused.
    pub row_version: i64,
    pub template: RecurringTemplateInput,
}

/// Creates the drafts of every active template that is due up to `as_of` (F16-BR-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringGenerateRequest {
    pub client_request_id: String,
    pub as_of: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RecurringGenerateResponse {
    /// Drafts created by this run (a repeat run creates none).
    pub created: i64,
    pub drafts: Vec<RecurringInstance>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringInstancesRequest {
    /// `DRAFT`, `POSTED` or `SKIPPED`; all when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub template_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RecurringInstancesResponse {
    pub instances: Vec<RecurringInstance>,
}

/// Posts a draft as a voucher dated on its due date (F16-FR-024, F16-BR-012).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringPostRequest {
    pub client_request_id: String,
    pub instance_id: i64,
}

/// Skips a draft with a reason (3 to 200 characters); it is final.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecurringSkipRequest {
    pub client_request_id: String,
    pub instance_id: i64,
    pub reason: String,
}
