//! F15 mechanics and commission DTOs: schemes and rules (Owner), bulk attribution,
//! payable entries, commission payments (CP-), statements and the summary.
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

/// A commission scheme with its rules. `scheme_type` is `FLAT`, `CATEGORY` or
/// `FIXED_PER_ITEM` (`TIERED` is deferred); `base` is `SALES` or `GROSS_PROFIT`;
/// `payable_on` is `POSTING` or `FULL_PAYMENT`.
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
}

/// `commission_schemes_update` (Owner). Rules are replaced as a whole. Changes apply to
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionEntry {
    pub id: i64,
    pub mechanic_id: i64,
    pub invoice_id: i64,
    /// `ACCRUAL`, `RETURN`, `VOID`, `REASSIGN_OUT` or `REASSIGN_IN`.
    pub kind: String,
    /// `SALE`, `SALE_RETURN`, `SALE_VOID` or `SALE_REASSIGN`.
    pub source_type: String,
    pub doc_no: String,
    pub business_date: String,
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

/// How a commission payment is made. Set-off against the mechanic's customer account is
/// deferred (see the F15 deferred scope).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommissionPaymentMethod {
    Cash,
    BankTransfer,
    Cheque,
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
    pub entries: Vec<CommissionEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CommissionPaymentIdRequest {
    pub payment_id: i64,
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
