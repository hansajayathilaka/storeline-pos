//! F07 sales-return DTOs (F07 §7): from an invoice or without one, validation,
//! posting, lookup, search, print and the exchange link.
//!
//! Cost fields (`unit_cost`, `cost_amount`, `cost_total`) are `null` for users
//! without `items.view_cost` (SEC-009). Money is cents, quantities are thousandths.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::common::{FieldError, Warning};

/// Return lifecycle: a draft is edited freely; a posted return is final.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SalesReturnStatus {
    Draft,
    Posted,
}

/// Reason of a return (F07-FR-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReturnReasonCode {
    WrongPart,
    Defective,
    NotNeeded,
    Warranty,
    Other,
}

/// What happens to a returned line's stock (F07-FR-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReturnCondition {
    /// Back into saleable stock at the original FIFO cost (F07-BR-002).
    Restock,
    /// Into stock, then written off at once (F07-FR-004).
    Damaged,
}

/// How the value of the return reaches the customer (F07-FR-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReturnRefundMethod {
    /// Cash handed back at the counter (Cr cash).
    Cash,
    /// Credit item on the customer's account (F07-BR-004, F07-AC-003).
    Account,
    /// Credit item on the account, to be applied to a new invoice with
    /// `sales_return_apply_exchange`.
    Exchange,
}

/// One line of a draft return. `original_line_id` is set for a return from an
/// invoice (the item and price come from that line); a return without an invoice
/// names the `item_id`, and its `unit_price` defaults to the item's selling price
/// (F07-FR-003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnLineInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub original_line_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item_id: Option<i64>,
    /// Quantity returned in thousandths. A zero line is ignored.
    pub qty: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit_price: Option<i64>,
    pub condition: ReturnCondition,
}

/// Start a return from a posted invoice (F07-FR-001). Lines are pre-filled with the
/// sold quantities; the user enters what comes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnFromInvoiceRequest {
    pub client_request_id: String,
    pub invoice_id: i64,
}

/// Start a return without an invoice (F07-FR-003). Needs `sales.return.without_invoice`
/// or an approval at posting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnNewDraftRequest {
    pub client_request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
}

/// Replace the header and lines of a draft return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnSaveDraftRequest {
    pub return_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason_code: Option<ReturnReasonCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason_note: Option<String>,
    pub refund_method: ReturnRefundMethod,
    /// Only for a return without an invoice; an invoice return keeps its customer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    pub lines: Vec<SalesReturnLineInput>,
}

/// A return by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnIdRequest {
    pub return_id: i64,
}

/// Post a draft return (F07 §7). An approval token clears a return without an
/// invoice, or one after `returns.max_days`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnPostRequest {
    pub return_id: i64,
    pub client_request_id: String,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_token: Option<String>,
}

/// Search posted and draft returns (F07 §7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnSearchRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub invoice_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<SalesReturnStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

/// One row of a return search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesReturnSummary {
    pub id: i64,
    pub number: Option<String>,
    pub status: SalesReturnStatus,
    pub business_date: String,
    pub original_invoice_id: Option<i64>,
    pub original_invoice_number: Option<String>,
    pub customer_name: Option<String>,
    pub refund_method: ReturnRefundMethod,
    pub net_total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesReturnSearchResponse {
    pub rows: Vec<SalesReturnSummary>,
}

/// One line of a return. `sold_qty` and `returnable_qty` are set for a line of an
/// invoice; `returned_before` counts posted returns of the same invoice line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesReturnLineDetail {
    pub line_no: i64,
    pub original_line_id: Option<i64>,
    pub item_id: i64,
    pub item_code: Option<String>,
    pub description: String,
    pub is_stock: bool,
    pub sold_qty: Option<i64>,
    pub returned_before: Option<i64>,
    pub returnable_qty: Option<i64>,
    pub qty: i64,
    pub unit_price: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub condition: ReturnCondition,
    pub unit_cost: Option<i64>,
    pub cost_amount: Option<i64>,
    pub stock_movement_id: Option<i64>,
    pub write_off_movement_id: Option<i64>,
}

/// A return with its lines. Totals are the value returned to the customer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesReturnDetail {
    pub id: i64,
    pub number: Option<String>,
    pub status: SalesReturnStatus,
    pub business_date: String,
    pub original_invoice_id: Option<i64>,
    pub original_invoice_number: Option<String>,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub reason_code: Option<ReturnReasonCode>,
    pub reason_note: Option<String>,
    pub refund_method: ReturnRefundMethod,
    pub net_total: i64,
    pub cost_total: Option<i64>,
    pub exchange_invoice_id: Option<i64>,
    pub exchange_invoice_number: Option<String>,
    pub lines: Vec<SalesReturnLineDetail>,
    pub posted_at: Option<String>,
    pub printed_count: i64,
}

/// What validation reports for a draft return (F07 §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesReturnValidateResponse {
    pub net_total: i64,
    pub cost_total: Option<i64>,
    pub warnings: Vec<Warning>,
    pub errors: Vec<FieldError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesReturnPostResponse {
    pub sales_return: SalesReturnDetail,
    pub journal_number: String,
    pub warnings: Vec<Warning>,
}

/// Apply the return's exchange credit to the balance on account of a new invoice
/// (F07-FR-005, EXCHANGE). The return must be posted with that method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesReturnApplyExchangeRequest {
    pub return_id: i64,
    pub invoice_id: i64,
}
