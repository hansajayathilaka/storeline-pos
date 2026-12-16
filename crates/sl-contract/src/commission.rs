//! F15 mechanics and commission DTOs: schemes, rules and tiers (Owner), bulk attribution,
//! payable entries, commission payments (CP-) and their reversal, the month-end tier
//! settlement, statements and the summary.
//! Money is `i64` cents; rates are `i64` basis points; dates are `YYYY-MM-DD`.

use crate::dto::Mechanic;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One rule of a CATEGORY (rate) or FIXED_PER_ITEM (amount) scheme. Exactly one of the
/// three ids is set (F15-FR-021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionRuleInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub make_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item_id: Option<i64>,
    /// Rate for a CATEGORY scheme, in basis points.
    #[serde(default)]
    pub rate_bp: i64,
    /// Amount per unit for a FIXED_PER_ITEM scheme, in cents.
    #[serde(default)]
    pub fixed_amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionRule {
    pub id: i64,
    pub category_id: Option<i64>,
    pub make_id: Option<i64>,
    pub item_id: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

/// One band of a TIERED scheme (F15-FR-021). `to_amount` is exclusive; the last band is
/// open (`None`). `rate_bp` applies to the part of the month's sales inside the band;
/// `fixed_amount` is added once the month's sales are above the band's `from_amount`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionTierInput {
    pub from_amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_amount: Option<i64>,
    #[serde(default)]
    pub rate_bp: i64,
    #[serde(default)]
    pub fixed_amount: i64,
}

/// A saved tier band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionTier {
    pub from_amount: i64,
    pub to_amount: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

/// A commission scheme with its rules and tiers. `scheme_type` is `FLAT`, `CATEGORY`,
/// `FIXED_PER_ITEM` or `TIERED`; `base` is `SALES` or `GROSS_PROFIT` (a TIERED scheme
/// takes `SALES` only); `payable_on` is `POSTING` or `FULL_PAYMENT`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionScheme {
    pub id: i64,
    pub name: String,
    pub scheme_type: String,
    pub base: String,
    pub include_non_stock: bool,
    pub payable_on: String,
    pub default_rate_bp: i64,
    pub is_active: bool,
    pub row_version: i64,
    pub rules: Vec<CommissionRule>,
    /// The bands of a TIERED scheme, lowest first; empty for other types.
    pub tiers: Vec<CommissionTier>,
    /// Mechanics that have this scheme.
    pub mechanic_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSchemeListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSchemeListResponse {
    pub schemes: Vec<CommissionScheme>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSchemeIdRequest {
    pub id: i64,
}

/// `commission_schemes_create` (Owner; F15-FR-021..022, F15-FR-024).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSchemeCreateRequest {
    pub client_request_id: String,
    pub name: String,
    pub scheme_type: String,
    pub base: String,
    #[serde(default)]
    pub include_non_stock: bool,
    pub payable_on: String,
    #[serde(default)]
    pub default_rate_bp: i64,
    #[serde(default)]
    pub rules: Vec<CommissionRuleInput>,
    /// The bands of a TIERED scheme, lowest first.
    #[serde(default)]
    pub tiers: Vec<CommissionTierInput>,
}

/// `commission_schemes_update` (Owner). Rules and tiers are replaced as a whole. Changes apply to
/// invoices posted after the change; posted commission entries keep their amounts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSchemeUpdateRequest {
    pub id: i64,
    pub name: String,
    pub scheme_type: String,
    pub base: String,
    #[serde(default)]
    pub include_non_stock: bool,
    pub payable_on: String,
    #[serde(default)]
    pub default_rate_bp: i64,
    #[serde(default = "default_true")]
    pub is_active: bool,
    #[serde(default)]
    pub rules: Vec<CommissionRuleInput>,
    /// The bands of a TIERED scheme, lowest first.
    #[serde(default)]
    pub tiers: Vec<CommissionTierInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

fn default_true() -> bool {
    true
}

/// `mechanics_bulk_assign` (F15-FR-011): sets the mechanic on the posted invoices dated
/// in `[from, to]`. With `unassigned_only`, invoices that already have a mechanic are left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct MechanicBulkAssignRequest {
    pub client_request_id: String,
    pub mechanic_id: i64,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub unassigned_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct MechanicBulkAssignResponse {
    /// Invoice numbers whose mechanic was set or changed.
    pub reassigned: Vec<String>,
    /// Invoice numbers left alone because commission on them is already paid (F15-BR-003).
    pub skipped_paid: Vec<String>,
    /// Invoices that already had this mechanic, or were skipped as assigned.
    pub unchanged: i64,
}

/// One commission entry (F15 §6). `amount` is negative for a return, void or reversal.
/// A `TIER_ADJUST` entry (the month-end tier settlement) has no invoice and names its month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionEntry {
    pub id: i64,
    pub mechanic_id: i64,
    pub invoice_id: Option<i64>,
    /// `ACCRUAL`, `RETURN`, `VOID`, `REASSIGN_OUT`, `REASSIGN_IN` or `TIER_ADJUST`.
    pub kind: String,
    /// `SALE`, `SALE_RETURN`, `SALE_VOID`, `SALE_REASSIGN` or `TIER_SETTLEMENT`.
    pub source_type: String,
    pub doc_no: String,
    pub business_date: String,
    /// The month a tier adjustment trues up (`YYYY-MM`).
    pub tier_month: Option<String>,
    pub base_amount: i64,
    pub amount: i64,
    /// `PENDING`, `PAYABLE` or `PAID`.
    pub status: String,
    pub payment_id: Option<i64>,
    pub paid_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPayableRequest {
    pub mechanic_id: i64,
}

/// `commission_payable`: what a mechanic is owed now (payable entries) and what is still
/// pending on unpaid invoices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPayable {
    pub mechanic: Mechanic,
    pub payable: Vec<CommissionEntry>,
    pub payable_total: i64,
    pub pending_total: i64,
}

/// How a commission payment is made. `Setoff` credits the mechanic's customer account
/// with the amount (an AR credit item) and clears the commission; the mechanic must have a
/// linked customer account (F15-FR-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommissionPaymentMethod {
    Cash,
    BankTransfer,
    Cheque,
    Setoff,
}

/// The cheque written for a commission payment (F11, issued cheque).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionChequeInput {
    pub cheque_no: String,
    pub cheque_date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub branch: Option<String>,
}

/// `commission_payment_post` (F15-FR-030). With `entry_ids` absent, every payable entry of
/// the mechanic is paid; the amount is the sum of the chosen entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPaymentPostRequest {
    pub client_request_id: String,
    pub mechanic_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entry_ids: Option<Vec<i64>>,
    pub method: CommissionPaymentMethod,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cheque: Option<CommissionChequeInput>,
    /// Back-dating needs `documents.backdate`; defaults to today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
}

/// A posted commission payment (CP-).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPayment {
    pub id: i64,
    pub number: String,
    pub business_date: String,
    pub mechanic_id: i64,
    pub mechanic_name: String,
    pub amount: i64,
    pub method: CommissionPaymentMethod,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub cheque_id: Option<i64>,
    pub cheque_no: Option<String>,
    pub journal_number: Option<String>,
    pub notes: Option<String>,
    pub printed_count: i64,
    /// Set when the payment has been reversed (its entries are payable again).
    pub reversal: Option<CommissionPaymentReversal>,
    pub entries: Vec<CommissionEntry>,
}

/// The reversal of a commission payment (F15-FR-030). The journal of the payment is
/// reversed on `business_date`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPaymentReversal {
    pub business_date: String,
    pub reason: String,
    pub journal_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPaymentIdRequest {
    pub payment_id: i64,
}

/// `commission_payment_reverse` (F15-FR-030). Refused for a cleared cheque, for a set-off
/// whose credit has been applied, and for a payment already reversed. A cheque still issued
/// is cancelled; the payable entries of the payment are payable again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPaymentReverseRequest {
    pub client_request_id: String,
    pub payment_id: i64,
    pub reason: String,
}

/// `commission_tier_settle` (F15-FR-025): trues a TIERED mechanic's month up to the tier
/// total. `month` is `YYYY-MM` and must be a month that has ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionTierSettleRequest {
    pub client_request_id: String,
    pub mechanic_id: i64,
    pub month: String,
}

/// The result of a tier settlement. `adjustment` is `commission - provisional`; `entry` is
/// absent when there is nothing to true up (the settlement is then a no-op).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionTierSettlement {
    pub mechanic_id: i64,
    pub month: String,
    /// Attributed net sales of the month.
    pub sales_base: i64,
    /// What the tier bands earn on `sales_base`.
    pub commission: i64,
    /// What the month's entries already carry (invoices, returns and earlier settlements).
    pub provisional: i64,
    pub adjustment: i64,
    pub entry: Option<CommissionEntry>,
}

/// `commission_statement` (F15-FR-031). The lines are the entries dated in the period; the
/// totals for base and commission are for the period, `paid_total` is paid in the period,
/// and `balance_due` is outstanding as of today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionStatementRequest {
    pub mechanic_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionStatementLine {
    pub entry: CommissionEntry,
    /// The effective rate of the entry: `amount / base` in basis points (0 when base is 0).
    pub rate_bp: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionStatement {
    pub mechanic: Mechanic,
    pub from: Option<String>,
    pub to: Option<String>,
    pub lines: Vec<CommissionStatementLine>,
    pub base_total: i64,
    pub commission_total: i64,
    pub paid_total: i64,
    pub balance_due: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSummaryRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
}

/// One mechanic's line of the summary (F15-FR-032). Sales, earned and paid are for the
/// period; `outstanding` is as of today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSummaryRow {
    pub mechanic_id: i64,
    pub mechanic_code: String,
    pub mechanic_name: String,
    pub sales_attributed: i64,
    pub earned: i64,
    pub paid: i64,
    pub outstanding: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionSummary {
    pub rows: Vec<CommissionSummaryRow>,
    pub total: CommissionSummaryRow,
}
