//! F13 purchasing DTOs: goods receiving notes (GRN), their pricing, purchase
//! returns and the GRN register (F13 §7).
//!
//! Cost fields (`unit_cost`, `landed_unit_cost`, `value`, `extra_cost_share`,
//! `last_cost`) are `null` for users without `items.view_cost` (SEC-009).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::common::Warning;

/// GRN lifecycle (F13 §6): a draft is editable; a posted GRN is read-only until
/// it is reversed (F13-FR-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GrnStatus {
    Draft,
    Posted,
    Reversed,
}

/// How the supplier is paid for the stock lines (F13-FR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GrnPaymentType {
    Credit,
    Cash,
}

/// Who an extra cost (freight, loading) is paid to (F13-FR-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExtraCostPayee {
    /// The supplier (the GRN's supplier, or `payee_supplier_id`): a payable.
    Supplier,
    /// Another payee, credited to `gl_account_id`.
    Other,
    /// Paid in cash now.
    Cash,
}

/// How a purchase return is settled (F13-FR-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RefundType {
    /// The supplier owes us less: the payable is reduced.
    Payable,
    /// The supplier refunds cash.
    Cash,
}

/// Purchase return lifecycle (F13 §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PurchaseReturnStatus {
    Draft,
    Posted,
}

/// GRN totals (F13-FR-007). `tax_total` is 0 while the tax engine is off (F17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnTotals {
    /// Cost values are absent (`None`) for a user without `items.view_cost` (SEC-009).
    pub gross: Option<i64>,
    pub discount_total: Option<i64>,
    pub net_total: Option<i64>,
    pub extra_cost_total: Option<i64>,
    pub tax_total: Option<i64>,
    pub grand_total: Option<i64>,
    /// Grand total less the supplier's invoice total, when an invoice total was entered
    /// and the user may see costs.
    pub invoice_difference: Option<i64>,
}

/// One line as entered. Omitted rate fields take their defaults (F13-FR-003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnLineInput {
    pub item_id: i64,
    /// Thousandths of a unit; positive (F13-BR-004).
    pub qty: i64,
    /// Defaults to the item's last supplier price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_price: Option<i64>,
    /// Defaults to the previous line's discount (the item's last discount on the first line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub discount_bp: Option<i32>,
    /// Defaults to the previous line's margin (the category's default margin on the first line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub margin_bp: Option<i32>,
    /// Overrides the calculated selling price (F13-FR-004).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selling_price: Option<i64>,
    /// Write the selling price to the item when posting. Defaults to on when the price changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub update_price: Option<bool>,
    /// Labels to print for the line. Defaults to the quantity (F13-FR-002).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label_qty: Option<i64>,
}

/// One extra cost as entered (F13-FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnExtraCostInput {
    pub description: String,
    /// Cents; positive.
    pub amount: i64,
    pub payable_to: ExtraCostPayee,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub payee_supplier_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub gl_account_id: Option<i64>,
}

/// A GRN line as stored, with the calculated values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnLineDetail {
    pub id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    pub qty: i64,
    /// Supplier price and discount are purchase costs: `null` without
    /// `items.view_cost` (SEC-009).
    pub supplier_price: Option<i64>,
    pub discount_bp: Option<i32>,
    pub margin_bp: i32,
    /// The item's selling price when the line was saved.
    pub previous_selling_price: Option<i64>,
    pub selling_price: i64,
    /// Change from `previous_selling_price` to `selling_price` in basis points (F13-FR-004).
    pub price_change_bp: Option<i32>,
    pub update_price: bool,
    pub label_qty: i64,
    pub unit_cost: Option<i64>,
    pub landed_unit_cost: Option<i64>,
    pub value: Option<i64>,
    pub extra_cost_share: Option<i64>,
    /// The item's last cost before this GRN (view only, for the price panel).
    pub last_cost: Option<i64>,
    pub stock_movement_id: Option<i64>,
}

/// One extra cost as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnExtraCostDetail {
    pub id: i64,
    pub description: String,
    pub amount: i64,
    pub payable_to: ExtraCostPayee,
    pub payee_supplier_id: Option<i64>,
    pub gl_account_id: Option<i64>,
}

/// A GRN with its lines and totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnDetail {
    pub id: i64,
    /// `GRN-000001`, given when the GRN is posted.
    pub number: Option<String>,
    pub status: GrnStatus,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub supplier_invoice_date: Option<String>,
    pub supplier_invoice_total: Option<i64>,
    pub payment_type: GrnPaymentType,
    pub notes: Option<String>,
    pub totals: GrnTotals,
    pub lines: Vec<GrnLineDetail>,
    pub extra_costs: Vec<GrnExtraCostDetail>,
    pub posted_at: Option<String>,
    pub reversed_at: Option<String>,
    pub printed_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnNewDraftRequest {
    pub client_request_id: String,
    pub supplier_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
}

/// Replace the header, lines and extra costs of a draft (F13-FR-008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnSaveDraftRequest {
    pub grn_id: i64,
    pub supplier_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_invoice_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_invoice_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_invoice_total: Option<i64>,
    pub payment_type: GrnPaymentType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
    pub lines: Vec<GrnLineInput>,
    #[serde(default)]
    pub extra_costs: Vec<GrnExtraCostInput>,
}

/// Price calculation for one line (F13-FR-002..004). Give `unit_cost` to recalculate
/// the discount from a cost; otherwise give `discount_bp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnCalculateLineRequest {
    pub supplier_price: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub discount_bp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit_cost: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub margin_bp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub current_selling_price: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnCalculateLineResponse {
    pub unit_cost: i64,
    pub discount_bp: i32,
    pub margin_bp: i32,
    pub selling_price: i64,
    pub price_change_bp: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnIdRequest {
    pub grn_id: i64,
}

/// Result of `grn_validate`: totals, warnings the user must acknowledge, and the
/// problems that block posting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnValidateResponse {
    pub totals: GrnTotals,
    pub warnings: Vec<Warning>,
    pub errors: Vec<crate::common::FieldError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnSearchRequest {
    /// A GRN number, supplier invoice number or supplier name fragment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<GrnStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

/// One GRN in a search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnSummary {
    pub id: i64,
    pub number: Option<String>,
    pub status: GrnStatus,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub grand_total: i64,
    pub line_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnSearchResponse {
    pub rows: Vec<GrnSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnPostRequest {
    pub client_request_id: String,
    pub grn_id: i64,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

/// One line to print labels for after posting (F14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnLabelLine {
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub label_qty: i64,
    pub selling_price: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnPostResponse {
    pub grn: GrnDetail,
    pub journal_number: String,
    /// Stock movements written (one per stock line).
    pub movements: i64,
    pub label_lines: Vec<GrnLabelLine>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnReverseRequest {
    pub client_request_id: String,
    pub grn_id: i64,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
}

/// A printed document as plain text (F13-FR-011; the dot-matrix template is F19).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DocumentTextResponse {
    pub content: String,
    pub copy_no: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct GrnRegisterRequest {
    /// `YYYY-MM-DD`, inclusive.
    pub from: String,
    /// `YYYY-MM-DD`, inclusive.
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_id: Option<i64>,
}

/// One GRN line in the register (F13 §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnRegisterRow {
    pub grn_id: i64,
    pub number: Option<String>,
    pub business_date: String,
    pub status: GrnStatus,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub item_code: String,
    pub item_description: String,
    pub qty: i64,
    /// `null` without `items.view_cost` (SEC-009), as `unit_cost` and `value`.
    pub supplier_price: Option<i64>,
    pub discount_bp: Option<i32>,
    pub margin_bp: i32,
    pub selling_price: i64,
    pub unit_cost: Option<i64>,
    pub value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct GrnRegisterResponse {
    pub rows: Vec<GrnRegisterRow>,
    /// Σ value of the rows (view-cost users only).
    pub total_value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PurchaseReturnFromGrnRequest {
    pub client_request_id: String,
    pub grn_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PurchaseReturnNewDraftRequest {
    pub client_request_id: String,
    pub supplier_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PurchaseReturnLineInput {
    /// The GRN line returned, when the return is against a GRN (F13-FR-020).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub grn_line_id: Option<i64>,
    pub item_id: i64,
    /// Thousandths of a unit; positive.
    pub qty: i64,
}

/// Replace the header and lines of a draft return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PurchaseReturnSaveDraftRequest {
    pub return_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    /// Required to post (F13-FR-020).
    #[serde(default)]
    pub reason: String,
    pub refund_type: RefundType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
    pub lines: Vec<PurchaseReturnLineInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PurchaseReturnIdRequest {
    pub return_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PurchaseReturnPostRequest {
    pub client_request_id: String,
    pub return_id: i64,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    /// A supervisor's approval token (`stock.adjust.approve`) when the return would
    /// leave stock negative under `stock.negative_policy = BLOCK` (F05-FR-003).
    #[serde(default)]
    pub approval_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PurchaseReturnLineDetail {
    pub id: i64,
    pub line_no: i64,
    pub grn_line_id: Option<i64>,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    pub qty: i64,
    /// Units of the GRN line that can still be returned (linked lines only).
    pub returnable_qty: Option<i64>,
    pub unit_cost: Option<i64>,
    pub value: Option<i64>,
    pub stock_movement_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PurchaseReturnDetail {
    pub id: i64,
    /// `PR-000001`, given when the return is posted.
    pub number: Option<String>,
    pub status: PurchaseReturnStatus,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub original_grn_id: Option<i64>,
    pub original_grn_number: Option<String>,
    pub reason: String,
    pub refund_type: RefundType,
    pub notes: Option<String>,
    pub total: Option<i64>,
    pub lines: Vec<PurchaseReturnLineDetail>,
    pub posted_at: Option<String>,
    pub printed_count: i64,
}

/// One payables open item of a supplier (F12 §6, `ap_entries` less allocations).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApOpenItem {
    pub id: i64,
    pub business_date: String,
    /// `GRN`, `GRN_EXTRA_COST`, `GRN_REVERSAL` or `PURCHASE_RETURN`.
    pub doc_type: String,
    pub doc_no: String,
    pub supplier_invoice_no: Option<String>,
    /// Owed to the supplier when positive, owed by the supplier when negative (cents).
    pub amount: i64,
    pub allocated: i64,
    pub open_amount: i64,
}

/// A supplier's payables: the balance is Σ open amounts (F13-AC-004, F12 §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SupplierPayablesResponse {
    pub supplier_id: i64,
    pub balance: i64,
    pub open_items: Vec<ApOpenItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PurchaseReturnPostResponse {
    pub purchase_return: PurchaseReturnDetail,
    pub journal_number: String,
    pub movements: i64,
    pub warnings: Vec<Warning>,
}
