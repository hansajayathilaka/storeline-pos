//! F12 supplier payables DTOs: the payables ledger (open items, ledger, ageing, balances,
//! payment proposal), supplier payments (validate, post, reverse, print), supplier bills
//! and supplier credit and debit notes (F12 §7). Money is cents. Dates are `YYYY-MM-DD`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::common::{FieldError, Warning};

/// One item of the payables ledger with its open amount (F12-FR-010/011). Owed items are
/// positive, settling items (payments, credit notes, returns) negative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApItem {
    pub entry_id: i64,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub business_date: String,
    #[ts(optional)]
    pub due_date: Option<String>,
    pub doc_type: String,
    pub doc_no: String,
    #[ts(optional)]
    pub supplier_invoice_no: Option<String>,
    pub amount: i64,
    pub open_amount: i64,
    /// `OPEN`, `PART_PAID` or `SETTLED`.
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApOpenItemsRequest {
    #[serde(default)]
    #[ts(optional)]
    pub supplier_id: Option<i64>,
    /// Items open on this day (default today). Items dated after it are left out.
    #[serde(default)]
    #[ts(optional)]
    pub as_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApOpenItemsResponse {
    pub items: Vec<ApItem>,
    /// Σ open amounts of the listed items (positive = owed).
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApLedgerRequest {
    pub supplier_id: i64,
}

/// A line of the supplier ledger: one item with the running balance after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApLedgerLine {
    pub business_date: String,
    pub doc_type: String,
    pub doc_no: String,
    pub amount: i64,
    pub balance: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApLedgerResponse {
    pub supplier_id: i64,
    pub supplier_name: String,
    pub lines: Vec<ApLedgerLine>,
    /// The supplier balance now: Σ amounts (F12-BR-001).
    pub balance: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApAgeingRequest {
    #[serde(default)]
    #[ts(optional)]
    pub as_of: Option<String>,
}

/// One supplier's open owed items by age (days past due). `buckets` are, in order: not due,
/// 1–30, 31–60, 61–90 and over 90 days past due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApAgeingRow {
    pub supplier_id: i64,
    pub supplier_name: String,
    pub buckets: Vec<i64>,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApAgeingResponse {
    pub as_of: String,
    pub rows: Vec<ApAgeingRow>,
    pub totals: Vec<i64>,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApBalancesRequest {
    /// Include suppliers whose balance is zero (default false).
    #[serde(default)]
    pub include_zero: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApBalanceRow {
    pub supplier_id: i64,
    pub supplier_name: String,
    pub balance: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApBalancesResponse {
    pub rows: Vec<ApBalanceRow>,
    /// Σ balances: equals the payables control account (IC-4).
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApPaymentProposalRequest {
    /// Owed items due on or before this day are proposed.
    pub due_by: String,
    #[serde(default)]
    #[ts(optional)]
    pub supplier_id: Option<i64>,
}

/// One proposed settlement: the open amount of an item that falls due by the chosen day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApProposalLine {
    pub entry_id: i64,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub doc_no: String,
    pub due_date: String,
    pub open_amount: i64,
    /// Suggested to pay: the whole open amount.
    pub suggested_amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApPaymentProposalResponse {
    pub lines: Vec<ApProposalLine>,
    pub total: i64,
}

/// How a supplier payment is made (F12-FR-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SupplierPaymentMethod {
    Cash,
    Cheque,
    BankTransfer,
}

/// The cheque to issue with a cheque payment (F11-FR-008). The cheque number is the next
/// number of the bank account unless `cheque_no` is given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct IssuedChequeInput {
    #[serde(default)]
    #[ts(optional)]
    pub cheque_no: Option<String>,
    /// May be after today (a post-dated cheque to the supplier).
    pub cheque_date: String,
    #[serde(default)]
    #[ts(optional)]
    pub branch: Option<String>,
}

/// One allocation of a payment to a supplier item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PaymentAllocationInput {
    pub entry_id: i64,
    pub amount: i64,
}

/// A supplier payment (validate and post take the same body). Allocations settle items
/// of the supplier; the rest is an advance. With `auto_allocate` the amount settles the
/// oldest open items first (F12-FR-020).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SupplierPaymentRequest {
    pub client_request_id: String,
    pub supplier_id: i64,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
    pub method: SupplierPaymentMethod,
    pub amount: i64,
    #[serde(default)]
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub cheque: Option<IssuedChequeInput>,
    #[serde(default)]
    pub allocations: Vec<PaymentAllocationInput>,
    #[serde(default)]
    pub auto_allocate: bool,
    /// Needed to pay more than the supplier is owed (F12-FR-021): the rest is an advance.
    #[serde(default)]
    pub confirm_advance: bool,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
}

/// An allocation as resolved by the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PaymentAllocationDetail {
    pub entry_id: i64,
    pub doc_type: String,
    pub doc_no: String,
    pub business_date: String,
    #[ts(optional)]
    pub due_date: Option<String>,
    pub open_amount: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierPaymentValidateResponse {
    pub errors: Vec<FieldError>,
    pub warnings: Vec<Warning>,
    pub allocations: Vec<PaymentAllocationDetail>,
    pub allocated_total: i64,
    pub advance_amount: i64,
}

/// A posted or reversed supplier payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierPaymentDetail {
    pub id: i64,
    pub number: String,
    /// `POSTED` or `REVERSED`.
    pub status: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub method: String,
    #[ts(optional)]
    pub cash_account_id: Option<i64>,
    #[ts(optional)]
    pub bank_account_id: Option<i64>,
    #[ts(optional)]
    pub cheque_id: Option<i64>,
    #[ts(optional)]
    pub cheque_no: Option<String>,
    pub amount: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
    pub allocations: Vec<PaymentAllocationDetail>,
    #[ts(optional)]
    pub notes: Option<String>,
    #[ts(optional)]
    pub journal_number: Option<String>,
    #[ts(optional)]
    pub reversal_reason: Option<String>,
    pub printed_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierPaymentPostResponse {
    pub payment: SupplierPaymentDetail,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SupplierPaymentIdRequest {
    pub payment_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SupplierPaymentReverseRequest {
    pub payment_id: i64,
    pub reason: String,
}

/// One line of a supplier bill: a non-stock cost on an expense account (F12 §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SupplierLineInput {
    pub description: String,
    pub gl_account_id: i64,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SupplierBillPostRequest {
    pub client_request_id: String,
    pub supplier_id: i64,
    pub supplier_invoice_no: String,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
    /// Defaults to the supplier's terms after the business date (F12-BR-002).
    #[serde(default)]
    #[ts(optional)]
    pub due_date: Option<String>,
    pub lines: Vec<SupplierLineInput>,
    #[serde(default)]
    #[ts(optional)]
    pub notes: Option<String>,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierBillDetail {
    pub id: i64,
    pub number: String,
    pub business_date: String,
    pub due_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub total: i64,
    pub lines: Vec<SupplierBillLineDetail>,
    #[ts(optional)]
    pub notes: Option<String>,
    #[ts(optional)]
    pub journal_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierBillLineDetail {
    pub line_no: i64,
    pub description: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierBillPostResponse {
    pub bill: SupplierBillDetail,
    pub warnings: Vec<Warning>,
}

/// Credit note (the supplier gives a discount or correction, reduces what is owed) or
/// debit note (the supplier charges more, increases what is owed) (F12-FR-030/031).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SupplierNoteKind {
    Credit,
    Debit,
}

/// One line of a note. A credit note line may name the supplier invoice it applies to, and
/// give its amount, or a percentage of that invoice's open amount (F12-FR-030).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SupplierNoteLineInput {
    pub description: String,
    /// The GL account (default for a credit note: Discount received).
    #[serde(default)]
    #[ts(optional)]
    pub gl_account_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub owed_entry_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<i64>,
    /// Basis points of the invoice's open amount (500 = 5 %); used instead of `amount`.
    #[serde(default)]
    #[ts(optional)]
    pub percent_bp: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SupplierNotePostRequest {
    pub client_request_id: String,
    pub kind: SupplierNoteKind,
    pub supplier_id: i64,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
    pub reason: String,
    pub lines: Vec<SupplierNoteLineInput>,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierNoteLineDetail {
    pub line_no: i64,
    #[ts(optional)]
    pub owed_entry_id: Option<i64>,
    #[ts(optional)]
    pub invoice_no: Option<String>,
    pub description: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierNoteDetail {
    pub id: i64,
    pub number: String,
    pub kind: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub reason: String,
    pub total: i64,
    pub lines: Vec<SupplierNoteLineDetail>,
    #[ts(optional)]
    pub journal_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierNotePostResponse {
    pub note: SupplierNoteDetail,
    pub warnings: Vec<Warning>,
}
