//! F16 general ledger DTOs: chart of accounts, posting map, bank and cash
//! accounts, fiscal periods, manual vouchers, journal entries and the
//! statements (trial balance, profit and loss, balance sheet, account history,
//! day book).
//!
//! Money is `i64` cents, dates are `YYYY-MM-DD` strings (data-conventions §1).
//! Every money field is a non-negative amount unless it is a balance, which
//! may be negative (debit minus credit).

use crate::common::Warning;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ── Chart of accounts (F16-FR-001) ──────────────────────────────────────────

/// One account of the chart. `has_postings` tells the UI why the code or type
/// cannot change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GlAccount {
    pub id: i64,
    pub code: String,
    pub name: String,
    #[serde(rename = "type")]
    pub account_type: String,
    pub sub_type: String,
    pub parent_id: Option<i64>,
    pub is_control: bool,
    pub control_kind: Option<String>,
    pub is_cash: bool,
    pub is_bank: bool,
    pub allow_manual: bool,
    pub is_active: bool,
    pub has_postings: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlAccountsListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub include_inactive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub account_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GlAccountsListResponse {
    pub accounts: Vec<GlAccount>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlAccountCreateRequest {
    pub client_request_id: String,
    pub code: String,
    pub name: String,
    #[serde(rename = "type")]
    pub account_type: String,
    pub sub_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub allow_manual: Option<bool>,
}

/// Every field is optional; a missing field keeps its value. `clear_parent`
/// removes the grouping parent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlAccountUpdateRequest {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    #[ts(optional, rename = "type")]
    pub account_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sub_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub clear_parent: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub allow_manual: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_active: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

// ── Posting map (F16-FR-002) ────────────────────────────────────────────────

/// A posting key from the catalogue and the account type it must map to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PostingKeyInfo {
    pub key: String,
    pub expected_type: String,
    /// The default map leaves this key unmapped (it depends on a bank account).
    pub bank_linked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PostingMapEntry {
    pub event_key: String,
    #[ts(optional)]
    pub qualifier: Option<String>,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PostingMapResponse {
    pub entries: Vec<PostingMapEntry>,
    pub keys: Vec<PostingKeyInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PostingMapEntryInput {
    pub event_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub qualifier: Option<String>,
    pub account_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PostingMapUpdateRequest {
    pub entries: Vec<PostingMapEntryInput>,
}

/// Go-live is blocked while `errors` is not empty (F16-FR-002). Each error names
/// the event key in `field`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PostingMapValidateResponse {
    pub valid: bool,
    pub errors: Vec<crate::common::FieldError>,
}

// ── Bank and cash accounts (F16-FR-003) ─────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankAccount {
    pub id: i64,
    pub name: String,
    pub bank_id: Option<i64>,
    pub bank_name: Option<String>,
    pub branch: Option<String>,
    pub account_no: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub next_cheque_no: Option<i64>,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankAccountsListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankAccountsListResponse {
    pub bank_accounts: Vec<BankAccount>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankAccountCreateRequest {
    pub client_request_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub branch: Option<String>,
    pub account_no: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_cheque_no: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankAccountUpdateRequest {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub account_no: Option<String>,
    /// Cheque numbers may only move forward (no duplicate cheque numbers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_cheque_no: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_active: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CashAccount {
    pub id: i64,
    pub name: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CashAccountsListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CashAccountsListResponse {
    pub cash_accounts: Vec<CashAccount>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CashAccountCreateRequest {
    pub client_request_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CashAccountUpdateRequest {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_active: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

// ── Manual vouchers (F16-FR-020..022) and the general journal (F16-FR-023) ──

/// One voucher line: the account and the amount (cents, above zero).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlVoucherLineInput {
    pub account_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    pub amount: i64,
}

/// `kind` is `PAYMENT`, `RECEIPT` or `TRANSFER`. A payment and a receipt take
/// `lines`; a transfer takes `amount`, `cash_account_id` or `bank_account_id`
/// as the source, and `to_cash_account_id` or `to_bank_account_id` as the
/// destination.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlVoucherPostRequest {
    pub client_request_id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    /// `CASH`, `CHEQUE` or `BANK_TRANSFER` (payments and receipts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_cash_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_bank_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub payee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub narration: Option<String>,
    #[serde(default)]
    pub lines: Vec<GlVoucherLineInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub amount: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlVoucherReverseRequest {
    pub id: i64,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
}

/// `gl_vouchers_list` (F16-FR-020..022): posted and reversed vouchers, newest first by date.
/// `kind` narrows to `PAYMENT`, `RECEIPT` or `TRANSFER`; both dates are optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlVouchersListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GlVouchersListResponse {
    pub vouchers: Vec<GlVoucher>,
    pub total_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GlVoucherLine {
    pub line_no: i64,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
    pub description: Option<String>,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GlVoucher {
    pub id: i64,
    pub number: String,
    pub kind: String,
    pub method: Option<String>,
    pub business_date: String,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub to_cash_account_id: Option<i64>,
    pub to_bank_account_id: Option<i64>,
    pub cheque_no: Option<String>,
    pub payee: Option<String>,
    pub narration: String,
    pub total: i64,
    pub status: String,
    pub journal_entry_id: Option<i64>,
    pub journal_entry_number: Option<String>,
    pub lines: Vec<GlVoucherLine>,
}

/// One line of a general journal entry. Exactly one of `debit` and `credit` is
/// above zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct JournalLineInput {
    pub account_id: i64,
    #[serde(default)]
    pub debit: i64,
    #[serde(default)]
    pub credit: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    /// `CUSTOMER`, `SUPPLIER` or `MECHANIC`, with `party_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub party_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub party_id: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlJournalPostRequest {
    pub client_request_id: String,
    pub business_date: String,
    pub narration: String,
    pub lines: Vec<JournalLineInput>,
    /// Reverse the entry automatically on this date (F16-FR-023, optional). Must be after
    /// `business_date`; the reversing entry is dated on this day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reversal_date: Option<String>,
}

/// The automatic reversal set on a journal entry (F16-FR-023).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ScheduledReversal {
    pub reversal_date: String,
    /// `PENDING`, `DONE` or `CANCELLED`.
    pub status: String,
    /// The reversing entry, once `DONE`.
    pub reversal_entry_id: Option<i64>,
}

/// `gl_journal_reversals_run`: settles every scheduled reversal due on or before today
/// (F16-FR-023). Idempotent: a settled reversal is never reversed again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct JournalReversalsRunResponse {
    /// Entries reversed by this run.
    pub reversed: i64,
    /// Due entries left PENDING because their date falls in a closed period.
    pub blocked: i64,
    /// Scheduled reversals cancelled because the entry was reversed by hand.
    pub cancelled: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlJournalReverseRequest {
    pub entry_id: i64,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct JournalLine {
    pub line_no: i64,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
    pub debit: i64,
    pub credit: i64,
    pub description: Option<String>,
    pub party_type: Option<String>,
    pub party_id: Option<i64>,
    pub cleared_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct JournalEntry {
    pub id: i64,
    pub number: String,
    pub business_date: String,
    pub period_id: i64,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub narration: String,
    pub status: String,
    pub reversal_of_id: Option<i64>,
    pub created_at: String,
    /// Σ debit of the entry (equal to Σ credit).
    pub total: i64,
    pub lines: Vec<JournalLine>,
    /// The automatic reversal set on this entry, if any (F16-FR-023).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scheduled_reversal: Option<ScheduledReversal>,
}

// ── Fiscal periods (F16-FR-040/041) ─────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GlPeriod {
    pub id: i64,
    pub fiscal_year_id: i64,
    pub period_no: i64,
    pub start_date: String,
    pub end_date: String,
    pub status: String,
    pub closed_at: Option<String>,
    pub reopened_at: Option<String>,
    pub reopen_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct FiscalYear {
    pub id: i64,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub status: String,
    pub periods: Vec<GlPeriod>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PeriodsListResponse {
    pub fiscal_years: Vec<FiscalYear>,
}

/// Creates the fiscal year that starts in `start_year` (its months follow
/// `gl.fiscal_year_start_month`). Creating an existing year returns it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PeriodsSetupRequest {
    pub client_request_id: String,
    pub start_year: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PeriodCloseRequest {
    pub period_id: i64,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PeriodCloseResponse {
    pub period: GlPeriod,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PeriodReopenRequest {
    pub period_id: i64,
    pub reason: String,
}

// ── Year-end close (F16-FR-042) ─────────────────────────────────────────────

/// One line of the year-end checklist. `key` is the refusal reason when it fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct YearCloseCheck {
    pub key: String,
    pub passed: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct YearClosePreviewRequest {
    pub fiscal_year_id: i64,
}

/// What the year-end close would do, read without writing (F16-FR-042).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct YearClosePreview {
    pub fiscal_year: FiscalYear,
    pub checks: Vec<YearCloseCheck>,
    pub warnings: Vec<Warning>,
    /// Profit for the year (positive) or loss (negative), in cents.
    pub net_profit: i64,
    /// Drawings moved to capital, in cents (0 when the setting is off).
    pub drawings_to_capital: i64,
    /// Income and expense accounts with a balance to clear, plus retained earnings.
    pub closing_line_count: i64,
    /// True when every check passes. Warnings are acknowledged in the close request.
    pub can_close: bool,
}

/// Close the fiscal year: post the closing entry and lock the year (F16-FR-042,
/// F16-AC-004). Owner only. `client_request_id` makes a retry safe.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct YearCloseRequest {
    pub client_request_id: String,
    pub fiscal_year_id: i64,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct YearCloseResponse {
    pub fiscal_year: FiscalYear,
    /// Number of the closing entry (`JE-`), absent when there was nothing to close.
    pub closing_entry_number: Option<String>,
    pub net_profit: i64,
    pub drawings_to_capital: i64,
    pub warnings: Vec<Warning>,
}

// ── Statements (F16-FR-050..054) ────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TrialBalanceRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_date: Option<String>,
    pub to_date: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TrialBalanceRow {
    pub account_id: i64,
    pub code: String,
    pub name: String,
    #[serde(rename = "type")]
    pub account_type: String,
    pub opening_debit: i64,
    pub opening_credit: i64,
    pub movement_debit: i64,
    pub movement_credit: i64,
    pub closing_debit: i64,
    pub closing_credit: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TrialBalanceTotals {
    pub opening_debit: i64,
    pub opening_credit: i64,
    pub movement_debit: i64,
    pub movement_credit: i64,
    pub closing_debit: i64,
    pub closing_credit: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct TrialBalance {
    pub from_date: Option<String>,
    pub to_date: String,
    pub rows: Vec<TrialBalanceRow>,
    pub totals: TrialBalanceTotals,
    /// Debit and credit totals agree in every column.
    pub balanced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StatementRequest {
    pub from_date: String,
    pub to_date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compare_from_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub compare_to_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StatementLine {
    pub account_id: i64,
    pub code: String,
    pub name: String,
    pub amount: i64,
    /// Same account over the comparison period, when one was asked for.
    pub compare_amount: Option<i64>,
}

/// A profit-and-loss section. `key` is `REVENUE`, `COST_OF_SALES`,
/// `OPERATING_EXPENSES` or `OTHER_INCOME`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StatementSection {
    pub key: String,
    pub lines: Vec<StatementLine>,
    pub total: i64,
    pub compare_total: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ProfitAndLoss {
    pub from_date: String,
    pub to_date: String,
    pub compare_from_date: Option<String>,
    pub compare_to_date: Option<String>,
    pub revenue: StatementSection,
    pub cost_of_sales: StatementSection,
    pub gross_profit: i64,
    pub compare_gross_profit: Option<i64>,
    pub operating_expenses: StatementSection,
    pub other_income: StatementSection,
    pub net_profit: i64,
    pub compare_net_profit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BalanceSheetRequest {
    pub as_of_date: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BalanceSheet {
    pub as_of_date: String,
    pub assets: StatementSection,
    pub liabilities: StatementSection,
    pub equity: StatementSection,
    /// Net profit not yet closed to retained earnings: all income and expense up
    /// to the date (F16-FR-052). Earlier years are included until year-end closing.
    pub current_year_profit: i64,
    pub total_assets: i64,
    pub total_liabilities_and_equity: i64,
    pub balanced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct AccountHistoryRequest {
    pub account_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct HistoryLine {
    pub entry_id: i64,
    pub entry_number: String,
    pub business_date: String,
    pub narration: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub entry_status: String,
    pub description: Option<String>,
    pub debit: i64,
    pub credit: i64,
    /// Net balance of the account after this line (debit minus credit).
    pub running_balance: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct AccountHistory {
    pub account: GlAccount,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    /// Net balance before `from_date` (debit minus credit).
    pub opening_balance: i64,
    pub closing_balance: i64,
    pub rows: Vec<HistoryLine>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DayBookRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_date: Option<String>,
    /// Only entries of this source (`JOURNAL` for the manual journal, `VOUCHER`, `TAX_SETTLEMENT`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DayBook {
    pub entries: Vec<JournalEntry>,
    pub total_count: i64,
}

// ── Cash and bank books (F16-FR-030) ────────────────────────────────────────

/// A cash or bank book: the cash account (`cash_book`) or bank account (`bank_book`) by
/// its own id, with an optional date range. Open bounds read from the start or the end.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct AccountBookRequest {
    pub account_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_date: Option<String>,
}

/// One line of a cash or bank book. `receipt` is money in (debit), `payment` money out
/// (credit); `running_balance` is the balance after the line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BookLine {
    pub entry_id: i64,
    pub entry_number: String,
    pub business_date: String,
    pub narration: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub description: Option<String>,
    pub receipt: i64,
    pub payment: i64,
    pub running_balance: i64,
    /// Set once a finished bank reconciliation has cleared the line (bank books only).
    pub cleared_date: Option<String>,
}

/// A cash book (`kind` CASH) or bank book (`kind` BANK): opening balance, receipts,
/// payments, closing balance and the lines in date order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct AccountBook {
    pub kind: String,
    pub account_id: i64,
    pub account_name: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub opening_balance: i64,
    pub receipts: i64,
    pub payments: i64,
    pub closing_balance: i64,
    pub lines: Vec<BookLine>,
}

// ── Bank reconciliation (F16-FR-032) ────────────────────────────────────────

/// Reconciliations, optionally of one bank account and one status (`DRAFT`, `FINISHED`, `CANCELLED`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankRecListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<String>,
}

/// One reconciliation. For a draft, the balances are live; for a finished one they are
/// the saved values (`book_balance`, `expected_balance`, `difference` at finish).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankReconciliation {
    pub id: i64,
    pub bank_account_id: i64,
    pub bank_account_name: String,
    pub gl_account_code: String,
    pub statement_date: String,
    pub statement_balance: i64,
    pub book_balance: i64,
    pub expected_balance: i64,
    pub difference: i64,
    pub difference_reason: Option<String>,
    pub status: String,
    pub cleared_count: i64,
    pub finished_at: Option<String>,
    pub cancelled_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankRecListResponse {
    pub reconciliations: Vec<BankReconciliation>,
}

/// Start a reconciliation of a bank account at a statement date and balance (F16-BR-008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankRecStartRequest {
    pub client_request_id: String,
    pub bank_account_id: i64,
    pub statement_date: String,
    pub statement_balance: i64,
}

/// `gl_voucher_print`: a posted cash or bank voucher (F19 document).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlVoucherIdRequest {
    pub voucher_id: i64,
}

/// `gl_voucher_get`: one voucher with its lines (F16-FR-020..022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlVoucherGetRequest {
    pub voucher_id: i64,
}

/// `gl_journal_print`: a journal entry (F19 document).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GlJournalIdRequest {
    pub entry_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankRecIdRequest {
    pub reconciliation_id: i64,
}

/// Tick (`cleared` true) or untick a listed line of a draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankRecToggleRequest {
    pub reconciliation_id: i64,
    pub journal_line_id: i64,
    pub cleared: bool,
}

/// A bank charge (`CHARGE`) or interest credit (`INTEREST`) entered from a draft. It posts a
/// voucher to the bank account and is ticked on the statement at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankRecAdjustmentRequest {
    pub client_request_id: String,
    pub reconciliation_id: i64,
    pub kind: String,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
}

/// Finish a draft. A non-zero difference needs `difference_reason` (F16-BR-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankRecFinishRequest {
    pub client_request_id: String,
    pub reconciliation_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub difference_reason: Option<String>,
}

/// One line of a reconciliation: an uncleared bank line up to the statement date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankRecLine {
    pub line_id: i64,
    pub entry_id: i64,
    pub entry_number: String,
    pub business_date: String,
    pub narration: String,
    pub description: Option<String>,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub debit: i64,
    pub credit: i64,
    /// Ticked on the statement.
    pub cleared: bool,
    /// Set on a finished line (the statement date it was cleared on).
    pub cleared_date: Option<String>,
}

/// A reconciliation with its lines and the outstanding totals. `outstanding_*` are the
/// unticked lines: a deposit not yet on the statement and a payment not yet on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankReconciliationDetail {
    pub reconciliation: BankReconciliation,
    pub lines: Vec<BankRecLine>,
    pub outstanding_deposits: i64,
    pub outstanding_payments: i64,
}
