//! F11 cheque DTOs: the cheque register and history, the PDC register, bank deposits
//! (draft, post, print), clearing, returns, redeposit, close and cancellation of issued
//! cheques (F11 §8). Money is cents. Dates are `YYYY-MM-DD`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::common::Warning;

/// A cheque as the register lists it (F11 §7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ChequeRow {
    pub id: i64,
    /// `IN` (received) or `OUT` (issued).
    pub direction: String,
    pub status: String,
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[ts(optional)]
    pub customer_name: Option<String>,
    #[ts(optional)]
    pub supplier_id: Option<i64>,
    #[ts(optional)]
    pub supplier_name: Option<String>,
    #[ts(optional)]
    pub payee: Option<String>,
    pub bank_id: i64,
    pub bank_name: String,
    pub branch: String,
    pub cheque_no: String,
    pub cheque_date: String,
    pub amount: i64,
    pub source_type: String,
    #[ts(optional)]
    pub source_id: Option<i64>,
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[ts(optional)]
    pub deposit_id: Option<i64>,
    #[ts(optional)]
    pub cleared_date: Option<String>,
    #[ts(optional)]
    pub return_reason: Option<String>,
    pub charges: i64,
    #[ts(optional)]
    pub notes: Option<String>,
    /// Days from today to the cheque date (positive = not yet due). Held cheques only.
    pub days_until_due: i64,
    pub row_version: i64,
}

/// One line of the cheque history (`cheque_events`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ChequeEventDto {
    pub id: i64,
    pub event: String,
    pub business_date: String,
    pub at: String,
    pub user_id: i64,
    #[ts(optional)]
    pub deposit_id: Option<i64>,
    #[ts(optional)]
    pub journal_entry_id: Option<i64>,
    #[ts(optional)]
    pub ar_entry_id: Option<i64>,
    #[ts(optional)]
    pub return_reason: Option<String>,
    pub charges: i64,
    #[ts(optional)]
    pub recovered: Option<bool>,
    #[ts(optional)]
    pub reason: Option<String>,
}

/// A cheque with its history, and the other cheque it duplicates (F11-FR-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ChequeDetail {
    pub cheque: ChequeRow,
    pub events: Vec<ChequeEventDto>,
    #[ts(optional)]
    pub duplicate_of: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChequesSearchRequest {
    #[serde(default)]
    #[ts(optional)]
    pub direction: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub status: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub supplier_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub cheque_no: Option<String>,
    /// At most this many rows (default 200, max 500).
    #[serde(default)]
    #[ts(optional)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ChequesSearchResponse {
    pub cheques: Vec<ChequeRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChequeIdRequest {
    pub cheque_id: i64,
}

/// The PDC register filters (F11-FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PdcRegisterFilter {
    All,
    DueToday,
    Overdue,
    Next7Days,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PdcRegisterRequest {
    pub filter: PdcRegisterFilter,
    #[serde(default)]
    #[ts(optional)]
    pub customer_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PdcRegisterResponse {
    /// Ordered by cheque date, oldest first.
    pub cheques: Vec<ChequeRow>,
    /// Σ amounts of the listed cheques.
    pub total: i64,
}

/// A bank deposit: the due cheques and an optional cash total (F11-FR-004).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankDepositRow {
    pub id: i64,
    #[ts(optional)]
    pub number: Option<String>,
    /// `DRAFT` or `POSTED`.
    pub status: String,
    pub business_date: String,
    pub bank_account_id: i64,
    pub bank_account_name: String,
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    pub cheque_total: i64,
    pub cash_total: i64,
    /// Total of the deposit: cheques plus cash.
    pub total: i64,
    #[ts(optional)]
    pub notes: Option<String>,
    pub printed_count: i64,
    #[ts(optional)]
    pub posted_at: Option<String>,
    #[ts(optional)]
    pub journal_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BankDepositDetail {
    pub deposit: BankDepositRow,
    pub cheques: Vec<ChequeRow>,
    /// Cheques dated after the deposit day: posting needs the early-deposit approval.
    pub early_cheque_ids: Vec<i64>,
    pub warnings: Vec<Warning>,
}

/// Create a draft deposit (F11-FR-004). Nothing is posted until `bank_deposit_post`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankDepositCreateRequest {
    pub client_request_id: String,
    pub bank_account_id: i64,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
    pub cheque_ids: Vec<i64>,
    /// Cash to deposit with the cheques; needs `cash_account_id` when above zero.
    #[serde(default)]
    pub cash_total: i64,
    #[serde(default)]
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
}

/// Post a draft deposit. `approval_token` is the early-deposit approval, needed only when a
/// cheque is dated after the deposit day (F11-BR-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankDepositPostRequest {
    pub deposit_id: i64,
    #[serde(default)]
    #[ts(optional)]
    pub approval_token: Option<String>,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BankDepositIdRequest {
    pub deposit_id: i64,
}

/// The reason a returned cheque bounced (F11-FR-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ChequeReturnReason {
    InsufficientFunds,
    Signature,
    Stale,
    Stopped,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChequeClearRequest {
    pub cheque_id: i64,
    #[serde(default)]
    #[ts(optional)]
    pub cleared_date: Option<String>,
}

/// Return a deposited cheque. With `recover` the customer gets a debit item for the amount
/// plus the charges; without it the amount and the charges are written off (F11-FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChequeReturnRequest {
    pub cheque_id: i64,
    pub reason: ChequeReturnReason,
    #[serde(default)]
    pub charges: i64,
    pub recover: bool,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ChequeReturnResponse {
    pub cheque: ChequeDetail,
    /// The customer's debit item, when the return was recovered.
    #[ts(optional)]
    pub customer_debit_entry_id: Option<i64>,
    pub journal_number: String,
}

/// Present a returned cheque again (F11-FR-007): a deposit of its own, which settles the
/// customer's debit item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChequeRedepositRequest {
    pub client_request_id: String,
    pub cheque_id: i64,
    pub bank_account_id: i64,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ChequeRedepositResponse {
    pub deposit: BankDepositDetail,
    pub cheque: ChequeDetail,
}

/// Close a returned cheque that the customer settled another way (F11-FR-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChequeCloseRequest {
    pub cheque_id: i64,
    pub reason: String,
}

/// Cancel an issued cheque that no posted payment uses (F11-FR-008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChequeIssuedCancelRequest {
    pub cheque_id: i64,
    pub reason: String,
}
