//! F10 receivables DTOs: receipts (validate, post, get, print, reverse), applying
//! credits, open items, the customer ledger, statements, ageing and balances
//! (F10 §7). Money is cents. A credit item's amount and open amount are negative.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::common::{FieldError, Warning};
use crate::sales::SalesChequeInput;

/// How a receipt's money is received (F10-FR-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReceiptTenderKind {
    Cash,
    Cheque,
    Card,
}

/// One tender of a receipt. A cheque carries its details (F11-FR-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReceiptTenderInput {
    pub kind: ReceiptTenderKind,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cheque: Option<SalesChequeInput>,
}

/// Cash applied to one debit item, and the settlement discount on it (F10-FR-023).
/// `amount` is the cash part; the discount is extra and reduces the item too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReceiptAllocationInput {
    pub debit_entry_id: i64,
    pub amount: i64,
    #[serde(default)]
    pub discount_amount: i64,
}

/// A receipt (validate and post take the same body). With `auto_allocate` the tender
/// is applied to the oldest open items first and the rest is an advance (F10-FR-021).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReceiptRequest {
    pub client_request_id: String,
    pub customer_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    pub tenders: Vec<ReceiptTenderInput>,
    #[serde(default)]
    pub allocations: Vec<ReceiptAllocationInput>,
    #[serde(default)]
    pub auto_allocate: bool,
    /// Optional: when given it must equal the advance the allocations leave (F10-FR-022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub advance_amount: Option<i64>,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
}

/// An allocation as resolved by the server: the item it hits and what it applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReceiptAllocationDetail {
    pub debit_entry_id: i64,
    pub doc_type: String,
    pub doc_no: String,
    pub business_date: String,
    pub due_date: Option<String>,
    pub original_amount: i64,
    /// Open amount before this receipt.
    pub open_before: i64,
    pub amount: i64,
    pub discount_amount: i64,
}

/// What validation reports (F10 §8 receipt_validate): the split and any errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReceiptValidateResponse {
    pub tender_total: i64,
    pub allocated_total: i64,
    pub settlement_discount: i64,
    pub advance_amount: i64,
    pub allocations: Vec<ReceiptAllocationDetail>,
    pub warnings: Vec<Warning>,
    pub errors: Vec<FieldError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReceiptTenderDetail {
    pub kind: ReceiptTenderKind,
    pub amount: i64,
    pub reference: Option<String>,
    pub cheque_id: Option<i64>,
    pub cheque_no: Option<String>,
    pub cheque_date: Option<String>,
    pub cheque_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReceiptDetail {
    pub id: i64,
    pub number: String,
    pub status: String,
    pub business_date: String,
    pub customer_id: i64,
    pub customer_name: String,
    pub tender_total: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
    pub settlement_discount: i64,
    pub notes: Option<String>,
    pub tenders: Vec<ReceiptTenderDetail>,
    pub allocations: Vec<ReceiptAllocationDetail>,
    pub posted_at: String,
    pub reversed_at: Option<String>,
    pub reversal_reason: Option<String>,
    pub printed_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ReceiptPostResponse {
    pub receipt: ReceiptDetail,
    pub journal_number: String,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReceiptIdRequest {
    pub receipt_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ReceiptReverseRequest {
    pub receipt_id: i64,
    pub reason: String,
}

/// One allocation to make between a debit item and a credit item (apply credits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArCreditAllocationInput {
    pub debit_entry_id: i64,
    pub credit_entry_id: i64,
    pub amount: i64,
}

/// Apply existing advances and credit items to open debits (F10-FR-025). With no
/// allocations the server applies every credit to the oldest debits it can.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArApplyCreditsRequest {
    pub client_request_id: String,
    pub customer_id: i64,
    #[serde(default)]
    pub allocations: Vec<ArCreditAllocationInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArApplyCreditsResponse {
    pub applied_total: i64,
    pub allocations: Vec<ArCreditAllocationInput>,
}

/// Open items of one customer, as at a date (default today).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArOpenItemsRequest {
    pub customer_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ArItemStatus {
    Open,
    PartlyPaid,
    Settled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArItem {
    pub entry_id: i64,
    pub doc_type: String,
    pub doc_id: i64,
    pub doc_no: String,
    pub business_date: String,
    pub due_date: Option<String>,
    pub original_amount: i64,
    pub open_amount: i64,
    pub status: ArItemStatus,
    /// Days past the due date at the as-of date (debit items only).
    pub overdue_days: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArOpenItemsResponse {
    pub customer_id: i64,
    pub as_of: String,
    pub items: Vec<ArItem>,
    pub balance: i64,
}

/// A date range of one customer's ledger (`from`/`to` inclusive; open ends are the
/// first and last posted dates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArLedgerRequest {
    pub customer_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
}

/// One ledger line; debits raise the balance, credits lower it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArLedgerLine {
    pub entry_id: i64,
    pub business_date: String,
    pub doc_type: String,
    pub doc_no: String,
    pub debit: i64,
    pub credit: i64,
    pub running_balance: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArLedgerResponse {
    pub customer_id: i64,
    pub opening_balance: i64,
    pub lines: Vec<ArLedgerLine>,
    pub closing_balance: i64,
}

/// Ageing columns: index 0 is "not yet due", then one per `ageing.buckets` limit, and
/// a last column for the days beyond the last limit. `credits` holds the unallocated
/// credit items (advances, credit notes), not aged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct AgeingRow {
    pub customer_id: i64,
    pub customer_code: String,
    pub customer_name: String,
    pub columns: Vec<i64>,
    pub credits: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AgeingBasis {
    /// Days past the due date (F10-FR-041, default).
    Due,
    /// Days since the document date.
    Document,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArAgeingRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub basis: Option<AgeingBasis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArAgeingResponse {
    pub as_of: String,
    pub basis: AgeingBasis,
    /// The `ageing.buckets` limits in days.
    pub bucket_limits: Vec<i64>,
    pub rows: Vec<AgeingRow>,
    /// Column totals; `total` is Σ balances, equal to the receivables control account.
    pub totals: AgeingRow,
    pub control_balance: i64,
}

/// A statement for one customer and a date range (F10-FR-040): opening balance,
/// lines, closing balance and the ageing as at the end date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArStatementRequest {
    pub customer_id: i64,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArStatementResponse {
    pub customer_id: i64,
    pub customer_name: String,
    pub from: String,
    pub to: String,
    pub opening_balance: i64,
    pub total_debits: i64,
    pub total_credits: i64,
    pub closing_balance: i64,
    pub lines: Vec<ArLedgerLine>,
    pub ageing: AgeingRow,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArBalancesRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArBalanceRow {
    pub customer_id: i64,
    pub customer_code: String,
    pub customer_name: String,
    pub balance: i64,
    pub overdue: i64,
    pub credit_limit: i64,
    pub on_hold: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArBalancesResponse {
    pub as_of: String,
    pub rows: Vec<ArBalanceRow>,
    /// Σ of the customer balances.
    pub total: i64,
    /// The receivables control account (F16 control kind AR).
    pub control_balance: i64,
}

/// Kind of a customer note (F10-FR-030): a credit note reduces what the customer owes
/// (CN-), a debit note increases it (DN-).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CustomerNoteKind {
    Credit,
    Debit,
}

/// One line of a customer note. The GL account defaults to Discount allowed on a credit
/// note; a debit note line needs one. A credit note line may name the invoice (debit item)
/// it settles: that amount is allocated to the invoice (F10-BR-003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CustomerNoteLineInput {
    pub description: String,
    pub amount: i64,
    #[serde(default)]
    #[ts(optional)]
    pub gl_account_id: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub debit_entry_id: Option<i64>,
}

/// `customer_note_post` (F10-FR-030). Needs `receivables.adjust`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CustomerNotePostRequest {
    pub client_request_id: String,
    pub kind: CustomerNoteKind,
    pub customer_id: i64,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
    pub reason: String,
    pub lines: Vec<CustomerNoteLineInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CustomerNoteLineDetail {
    pub line_no: i64,
    #[ts(optional)]
    pub debit_entry_id: Option<i64>,
    #[ts(optional)]
    pub doc_no: Option<String>,
    pub description: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CustomerNoteDetail {
    pub id: i64,
    pub number: String,
    pub kind: String,
    /// MANUAL, or WRITE_OFF for a note posted by the bulk write-off.
    pub source: String,
    pub business_date: String,
    pub customer_id: i64,
    pub customer_name: String,
    pub reason: String,
    pub total: i64,
    /// The part of a credit note allocated to invoices (the rest stays on account).
    pub allocated_total: i64,
    pub lines: Vec<CustomerNoteLineDetail>,
    #[ts(optional)]
    pub journal_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CustomerNotePostResponse {
    pub note: CustomerNoteDetail,
}

/// `ar_write_off` (F10-FR-031): write off the small balances (0 < balance ≤ threshold) of
/// the customers named (all customers when none is named) to Bad debts, one credit note
/// (CN-) per customer, in one transaction. `dry_run` previews the same rows and posts
/// nothing. Needs `receivables.write_off` (Owner and Manager).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ArWriteOffRequest {
    pub client_request_id: String,
    /// Largest balance written off, in cents (≥ 0).
    pub threshold: i64,
    pub reason: String,
    #[serde(default)]
    pub customer_ids: Vec<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub business_date: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArWriteOffRow {
    pub customer_id: i64,
    pub customer_code: String,
    pub customer_name: String,
    /// The customer's balance before the write-off.
    pub balance: i64,
    /// The amount written off (equal to the balance).
    pub amount: i64,
    #[ts(optional)]
    pub note_number: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ArWriteOffResponse {
    pub business_date: String,
    pub threshold: i64,
    /// False for a dry run: nothing was posted and `note_number` is empty.
    pub posted: bool,
    pub rows: Vec<ArWriteOffRow>,
    pub total: i64,
}
