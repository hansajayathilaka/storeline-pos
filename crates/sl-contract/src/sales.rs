//! F06 counter-sale DTOs: draft invoices, validation, posting, lookup, search,
//! void, print and the day summary (F06 §8).
//!
//! Cost fields (`cost_amount`, `cost_total`, `cost_estimate`, `profit_estimate`,
//! `margin_bp`) are `null` for users without `items.view_cost` (SEC-009).
//! Money is cents, quantities are thousandths, percentages are basis points.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::common::{FieldError, Warning};

/// Invoice lifecycle (F06 §6): a draft is edited freely; a posted invoice is
/// read-only except for its print count and a void (F06-FR-032/033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SalesInvoiceStatus {
    Draft,
    Posted,
    Void,
}

/// How a payment is made (F06-FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SalesTenderKind {
    Cash,
    Cheque,
    Card,
    OnAccount,
}

/// A cheque taken as payment (F06-FR-022, F11-FR-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesChequeInput {
    pub bank_id: i64,
    pub branch: String,
    pub cheque_no: String,
    /// `YYYY-MM-DD`; a date after the business date makes a post-dated cheque (PDC).
    pub cheque_date: String,
}

/// One tender line of a draft. An `ON_ACCOUNT` amount sent by the client must equal
/// the amount the server computes (backend plan §6.3); the server sets it on posting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesTenderInput {
    pub kind: SalesTenderKind,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cheque: Option<SalesChequeInput>,
}

/// One line of a draft. `item_id` absent means a typed non-stock (sundry) line.
/// `discount_bp` and `discount_amount` (per unit) are alternatives; when both are
/// absent the customer's group discount applies only if
/// `pricing.group_discounts_enabled` is on (F06-FR-008, F06-AC-008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesLineInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub item_id: Option<i64>,
    /// Required for non-stock lines; ignored for stock lines (the item's description).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    pub qty: i64,
    /// Absent = the item's selling price (stock lines only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit_price: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub discount_bp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub discount_amount: Option<i64>,
    /// `FREE` for a zero-price line (F06-BR-002).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub price_reason: Option<String>,
}

/// The header of a draft (F06-FR-001, F06-FR-011, F06-FR-020/021).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesInvoiceHeaderInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    /// Walk-in name (F06-FR-020).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub salesperson_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mechanic_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
    /// Invoice discount in cents. Give this or `invoice_discount_bp`, not both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub invoice_discount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub invoice_discount_bp: Option<i32>,
}

/// `sales_invoice_new_draft` (F06-FR-001). Repeating the same `client_request_id`
/// returns the first draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesNewDraftRequest {
    pub client_request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
}

/// `sales_invoice_save_draft`: replaces the header, lines and tenders of a draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesSaveDraftRequest {
    pub invoice_id: i64,
    #[serde(default)]
    pub header: SalesInvoiceHeaderInput,
    #[serde(default)]
    pub lines: Vec<SalesLineInput>,
    #[serde(default)]
    pub tenders: Vec<SalesTenderInput>,
}

/// Identifies one invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesInvoiceIdRequest {
    pub invoice_id: i64,
}

/// One row of a list of invoices or drafts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesInvoiceSummary {
    pub id: i64,
    pub number: Option<String>,
    pub status: SalesInvoiceStatus,
    pub business_date: String,
    pub customer_name: Option<String>,
    pub salesperson_user_id: i64,
    pub salesperson_name: String,
    pub line_count: i64,
    pub net_total: i64,
    pub on_account: i64,
    pub printed_count: i64,
    pub posted_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesDraftsResponse {
    pub drafts: Vec<SalesInvoiceSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesDiscardResponse {
    pub discarded: bool,
}

/// Totals of a draft (F06-FR-009). Cost-derived fields need `items.view_cost`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesTotals {
    pub gross: i64,
    pub line_discount_total: i64,
    pub invoice_discount: i64,
    /// Rounding line (`sales.invoice_rounding`); 0 with no rounding.
    pub rounding: i64,
    /// Tax on the lines (F17). 0 while tax is off.
    #[serde(default)]
    pub tax_total: i64,
    pub net_total: i64,
    /// Amount on account, computed by the server (backend plan §6.3).
    pub on_account: i64,
    pub change_given: i64,
    pub paid_total: i64,
    pub item_count: i64,
    pub qty_count: i64,
    /// Last cost × qty of the stock lines (an estimate; posting uses FIFO).
    pub cost_estimate: Option<i64>,
    pub profit_estimate: Option<i64>,
    /// Estimated margin on net sales, basis points.
    pub margin_bp: Option<i64>,
}

/// `sales_invoice_validate`: the totals and every problem with the draft.
/// `errors` must be empty to post. `warnings` are acknowledged by key on posting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesValidateResponse {
    pub totals: SalesTotals,
    pub warnings: Vec<Warning>,
    pub errors: Vec<FieldError>,
}

/// `sales_invoice_post` (F06-FR-030). The three approval tokens are single-use and
/// bound to this invoice; each is needed only when its check fails (F06-FR-004,
/// F06-FR-007, F05-FR-003 under `BLOCK`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesPostRequest {
    pub client_request_id: String,
    pub invoice_id: i64,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    /// Issue as a TAX INVOICE (`TAX-` number) when the customer is tax-registered and
    /// `tax.invoice_mode` is `ON_REQUEST` (F17-FR-005).
    #[serde(default)]
    pub tax_invoice: bool,
    /// `sales.invoice.price_below_cost` approval (F06-AC-004).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub price_approval_token: Option<String>,
    /// `sales.invoice.discount_above_max` approval (F06-FR-007).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub discount_approval_token: Option<String>,
    /// `stock.adjust.approve` approval for negative stock under the `BLOCK` policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stock_approval_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesPostResponse {
    pub invoice: SalesInvoiceDetail,
    /// Copies to print right after posting: `sales.copies_cash` or
    /// `sales.copies_credit`, by whether the sale is on account (F06-FR-031).
    pub copies: i64,
    /// Warnings that were acknowledged for this posting.
    pub warnings: Vec<Warning>,
}

/// One line of a posted or draft invoice (F06-BR-005 snapshot).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesLineDetail {
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub description: String,
    pub is_stock: bool,
    pub unit: String,
    pub qty: i64,
    pub unit_price: i64,
    pub discount_bp: i64,
    pub discount_amount: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub price_reason: Option<String>,
    /// FIFO cost of the line after posting (`null` before posting or without
    /// `items.view_cost`).
    pub cost_amount: Option<i64>,
    pub approval_id: Option<i64>,
    pub stock_movement_id: Option<i64>,
}

/// One tender of a posted or draft invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesTenderDetail {
    pub kind: SalesTenderKind,
    pub amount: i64,
    pub reference: Option<String>,
    pub cheque_id: Option<i64>,
    pub cheque_no: Option<String>,
    pub cheque_date: Option<String>,
}

/// A full invoice: header snapshot, lines and tenders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesInvoiceDetail {
    pub id: i64,
    pub number: Option<String>,
    pub status: SalesInvoiceStatus,
    pub business_date: String,
    pub customer_id: Option<i64>,
    pub customer_code: Option<String>,
    pub customer_name: Option<String>,
    pub customer_address: Option<String>,
    pub customer_phone: Option<String>,
    pub salesperson_user_id: i64,
    pub salesperson_name: String,
    pub mechanic_id: Option<i64>,
    pub mechanic_name: Option<String>,
    pub vehicle_no: Option<String>,
    pub notes: Option<String>,
    pub gross: i64,
    pub line_discount_total: i64,
    pub invoice_discount: i64,
    pub tax_total: i64,
    pub rounding: i64,
    pub net_total: i64,
    pub paid_total: i64,
    pub on_account: i64,
    pub change_given: i64,
    pub cost_total: Option<i64>,
    pub printed_count: i64,
    pub posted_at: Option<String>,
    pub void_reason: Option<String>,
    pub voided_at: Option<String>,
    pub lines: Vec<SalesLineDetail>,
    pub tenders: Vec<SalesTenderDetail>,
}

/// `sales_invoice_search` (F06-FR-034). Every filter is optional; they combine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesInvoiceSearchRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub number: Option<String>,
    /// `YYYY-MM-DD`, inclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub customer_id: Option<i64>,
    /// Net total at least this, in cents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub amount_min: Option<i64>,
    /// Net total at most this, in cents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub amount_max: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<SalesInvoiceStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesInvoiceSearchResponse {
    pub rows: Vec<SalesInvoiceSummary>,
}

/// `sales_invoice_void` (F06-FR-033): the reason is required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesVoidRequest {
    pub invoice_id: i64,
    pub reason: String,
}

/// `sales_day_summary` (F06-FR-040): one day's sales, returns, receipts and expected
/// cash, for every user or for one user. Without `reports.sales` the caller sees only
/// their own figures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SalesDaySummaryRequest {
    /// `YYYY-MM-DD`; today when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub date: Option<String>,
    /// One salesperson or cashier; every user when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub user_id: Option<i64>,
}

/// A user the caller may pick in the day summary or cash-up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesDaySummaryUser {
    pub id: i64,
    pub code: String,
    pub full_name: String,
}

/// The day summary (F06-FR-040). Money is cents. Invoices are counted by salesperson;
/// returns and receipts by the user who posted them. Expected cash = cash sales −
/// change + cash receipts − cash refunds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SalesDaySummaryResponse {
    pub business_date: String,
    /// The user the figures are for; `None` for every user.
    pub user_id: Option<i64>,
    /// The user's name, or empty for every user.
    pub user_name: String,
    pub invoice_count: i64,
    pub gross_sales: i64,
    pub net_sales: i64,
    pub cash_sales: i64,
    pub credit_sales: i64,
    /// Net value of posted sales returns (F07).
    pub returns: i64,
    pub cheques: i64,
    pub card: i64,
    /// Receipts on account (F10) received, all tenders.
    pub receipts_on_account: i64,
    /// Cash part of the receipts on account.
    pub cash_receipts: i64,
    pub expected_cash: i64,
    /// Users the caller may pick: all active users with `reports.sales`, otherwise only
    /// the caller.
    pub available_users: Vec<SalesDaySummaryUser>,
}
