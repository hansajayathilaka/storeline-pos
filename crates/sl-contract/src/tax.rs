//! F17 tax engine DTOs: settings, enablement, tax codes and rates, and the output,
//! input and summary reports. Money is `i64` cents; rates are `i64` basis points;
//! dates are `YYYY-MM-DD`. Tax codes are referenced by id.

use crate::dto::FieldError;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Tax settings as the UI shows them (`tax_settings_get`, F17-FR-001/003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxSettingsView {
    /// `tax.enabled` (default off, F17-FR-001).
    pub enabled: bool,
    /// `INCLUSIVE` or `EXCLUSIVE` (`tax.price_basis`).
    pub price_basis: String,
    /// `ALL` or `ON_REQUEST` (`tax.invoice_mode`): when a registered customer's
    /// invoice is issued as a TAX INVOICE with a `TAX-` number.
    pub invoice_mode: String,
    /// First day tax applies (`tax.effective_from`), once enabled.
    #[ts(optional)]
    pub effective_from: Option<String>,
}

/// `tax_settings_update` (Owner: `settings.edit`). Absent fields are unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxSettingsUpdateRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub price_basis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub invoice_mode: Option<String>,
}

/// `tax_enable`: validate the set-up (`validate_only`), or switch tax on from
/// `effective_from` (F17-FR-009). Refused with the list of problems otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxEnableRequest {
    pub effective_from: String,
    #[serde(default)]
    pub validate_only: bool,
}

/// The result of `tax_enable`. `errors` is empty when the set-up is valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxEnableResponse {
    pub enabled: bool,
    pub errors: Vec<FieldError>,
    pub settings: TaxSettingsView,
}

/// One rate of a code: in force from `effective_from` (F17-FR-008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxRate {
    pub effective_from: String,
    pub rate_bp: i64,
}

/// A tax code with its rates (F17-FR-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxCode {
    pub id: i64,
    pub code: String,
    pub name: String,
    /// `STANDARD`, `ZERO_RATED`, `EXEMPT`, `OUT_OF_SCOPE` or `TURNOVER_LEVY` (F17-FR-002).
    pub kind: String,
    #[ts(optional)]
    pub output_account_id: Option<i64>,
    #[ts(optional)]
    pub input_account_id: Option<i64>,
    pub recoverable: bool,
    pub is_active: bool,
    /// Rates by effective date, oldest first.
    pub rates: Vec<TaxRate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxCodesListRequest {
    #[serde(default)]
    pub include_inactive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxCodesResponse {
    pub codes: Vec<TaxCode>,
}

/// `tax_codes_create` (Owner: `settings.edit`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxCodeCreateRequest {
    pub client_request_id: String,
    pub code: String,
    pub name: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub output_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub input_account_id: Option<i64>,
    #[serde(default = "default_true")]
    pub recoverable: bool,
}

fn default_true() -> bool {
    true
}

/// `tax_codes_update`: name, accounts, recoverable flag and active state. The code
/// and its kind are fixed once created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxCodeUpdateRequest {
    pub id: i64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub output_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub input_account_id: Option<i64>,
    pub recoverable: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxCodeIdRequest {
    pub id: i64,
}

/// `customers_tax_status_set` / `suppliers_tax_status_set` (F17-FR-004). A registered
/// party needs its tax number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PartyTaxStatusRequest {
    pub id: i64,
    /// `REGISTERED`, `UNREGISTERED` or `EXEMPT`.
    pub tax_status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tax_no: Option<String>,
}

/// `tax_rates_add`: a new rate from `effective_from`. A rate is never changed in place
/// (F17-FR-008); a second rate on the same date is refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxRateAddRequest {
    pub client_request_id: String,
    pub tax_code_id: i64,
    pub effective_from: String,
    pub rate_bp: i64,
}

/// Period for the tax reports (both ends optional, inclusive).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxReportRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
}

/// Tax by code and rate for one direction (`tax_report_output` or `tax_report_input`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxReportLine {
    pub tax_code_id: i64,
    pub code: String,
    pub kind: String,
    pub rate_bp: i64,
    pub recoverable: bool,
    /// Net of returns and voids (negative when reversals exceed sales).
    pub taxable_total: i64,
    pub tax_total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxReport {
    /// `OUTPUT` (sales) or `INPUT` (purchases).
    pub direction: String,
    #[ts(optional)]
    pub from: Option<String>,
    #[ts(optional)]
    pub to: Option<String>,
    pub lines: Vec<TaxReportLine>,
    pub taxable_total: i64,
    pub tax_total: i64,
}

/// Output tax less recoverable input tax for a period (F17-FR-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxSummary {
    #[ts(optional)]
    pub from: Option<String>,
    #[ts(optional)]
    pub to: Option<String>,
    pub output_tax: i64,
    pub recoverable_input_tax: i64,
    /// Input tax on non-recoverable codes; it is a cost, not a claim.
    pub non_recoverable_input_tax: i64,
    /// Output tax less recoverable input tax (negative when a refund is due).
    pub net_payable: i64,
    /// Turnover levy for the period (F17-FR-002), reported beside the net payable and
    /// not netted against it. Zero unless both `from` and `to` are given.
    #[serde(default)]
    pub turnover_levy: i64,
}

/// `tax_settle` (F17 §8, Dr Tax payable / Cr Input tax / Bank or Cash): clears the tax
/// control accounts up to `business_date` (default today). The difference between the
/// output tax payable and the recoverable input tax is paid from (or refunded to) the
/// cash or bank account named by exactly one of `cash_account_id` or `bank_account_id`.
/// Nothing is written when both balances are zero; the account is needed only when there
/// is a difference to pay or receive.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxSettleRequest {
    pub client_request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub narration: Option<String>,
}

/// The balances a settlement clears, shown before posting. `output_payable` is the
/// credit balance of the tax payable accounts, `input_recoverable` the debit balance of
/// the input tax accounts; `difference` is output less input (positive: pay).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TaxSettlementPreview {
    pub business_date: String,
    pub output_payable: i64,
    pub input_recoverable: i64,
    pub difference: i64,
}

/// `tax_settlement_preview`: the balances a settlement would clear as of `business_date`
/// (default today). Writes nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TaxSettlementPreviewRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
}
