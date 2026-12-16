//! F05 stock DTOs: on-hand, history, valuation, integrity, stock counts and stock
//! adjustments. Quantities are thousandths and money is cents (rule 4). Cost and
//! value fields are `None` unless the caller holds `items.view_cost` (SEC-009).
//! `stock_on_hand` reads `stock_balances`; a missing row means zero.

use crate::common::Warning;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ── On hand (F05-FR-002) ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockOnHandRequest {
    pub item_ids: Vec<i64>,
}

/// On-hand quantity (thousandths) and FIFO value (cents) of one item. `value`
/// is cost information (SEC-009): only set for users with `items.view_cost`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockOnHandItem {
    pub item_id: i64,
    pub qty: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockOnHandResponse {
    pub on_hand: Vec<StockOnHandItem>,
}

// ── History (F05-FR-004) ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockHistoryRequest {
    pub item_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to: Option<String>,
}

/// One movement with the running balance after it. Movements are listed in
/// posting order; running figures follow that order (F05-BR-004).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockHistoryLine {
    pub movement_id: i64,
    pub business_date: String,
    /// Movement type, as in F05 §4.5 (`SALE`, `GRN`, …).
    pub kind: String,
    pub qty: i64,
    pub unit_cost: Option<i64>,
    pub total_cost: Option<i64>,
    pub settlement_cost: Option<i64>,
    pub running_qty: i64,
    pub running_value: Option<i64>,
    /// Link to the document that caused it.
    pub source_type: String,
    pub source_id: Option<i64>,
    pub source_line_id: Option<i64>,
    pub party_name: Option<String>,
    pub reversal_of_id: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockHistory {
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    /// Balance brought forward, before the first movement in the range.
    pub opening_qty: i64,
    pub opening_value: Option<i64>,
    pub closing_qty: i64,
    pub closing_value: Option<i64>,
    pub lines: Vec<StockHistoryLine>,
}

// ── Valuation (F05-FR-015) ───────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockValuationRequest {
    /// Business date; default today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub as_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub make_id: Option<i64>,
    #[serde(default)]
    pub include_zero: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ValuationItem {
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    pub qty: i64,
    pub unit_cost: Option<i64>,
    pub value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockValuation {
    pub as_of: String,
    pub items: Vec<ValuationItem>,
    pub total_value: Option<i64>,
}

// ── Integrity (F05-AC-005) ───────────────────────────────────────────────────

/// Result of the integrity checks (IC-1…IC-8). `ok` is true when no violation
/// was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockIntegrityReport {
    pub ok: bool,
    pub violations: Vec<String>,
}

// ── Stock counts (F05-FR-020..025) ───────────────────────────────────────────

/// `NORMAL` counts a stock-taking; `OPENING` is the go-live count (F05-FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CountMode {
    Normal,
    Opening,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CountStatus {
    Draft,
    Counting,
    Posted,
    Cancelled,
}

/// What posting does with items that were not counted (F05-FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UncountedMode {
    /// Leave the quantity of an uncounted item unchanged (the default).
    #[default]
    Keep,
    /// Set the quantity of every uncounted item to zero.
    Zero,
}

/// The scope of a count (F05-FR-020). All fields are optional; an empty scope
/// is every active stock item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CountScope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub make_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub supplier_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bin_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bin_to: Option<String>,
    #[serde(default)]
    pub item_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockCount {
    pub id: i64,
    /// `CNT-000001`, given when the count is posted.
    pub number: Option<String>,
    pub mode: CountMode,
    pub status: CountStatus,
    pub business_date: String,
    pub scope: CountScope,
    pub zero_uncounted: bool,
    pub note: Option<String>,
    pub line_count: i64,
    pub counted_count: i64,
    pub created_at: String,
    pub posted_at: Option<String>,
    pub row_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CountLine {
    pub id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub bin_location: Option<String>,
    pub unit: String,
    /// Quantity snapshotted when the count started (0 for an opening count).
    pub system_qty: i64,
    pub counted_qty: Option<i64>,
    /// Cents per unit for a gain or opening line; `None` uses the item's last cost.
    pub unit_cost: Option<i64>,
    pub counted_by: Option<i64>,
    pub counted_at: Option<String>,
    pub note: Option<String>,
    /// An Owner approval was used to count this item again in an opening count.
    pub approved: bool,
    pub last_cost: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockCountDetail {
    pub count: StockCount,
    pub lines: Vec<CountLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockCountCreateRequest {
    pub client_request_id: String,
    pub mode: CountMode,
    #[serde(default)]
    pub scope: CountScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockCountIdRequest {
    pub count_id: i64,
}

/// One counted line. `counted_qty` is the total for the item (set, not added).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CountLineInput {
    pub item_id: i64,
    pub counted_qty: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit_cost: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
    /// Owner approval for counting an item again in an opening count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockCountAddLinesRequest {
    pub count_id: i64,
    pub lines: Vec<CountLineInput>,
}

/// One barcode scan: adds `qty` (thousandths, default one unit) to the item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockCountScanRequest {
    pub count_id: i64,
    pub barcode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub qty: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct VarianceRow {
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub system_qty: i64,
    /// `None` when the item was not counted.
    pub counted_qty: Option<i64>,
    pub difference: Option<i64>,
    /// Estimated at last cost; posting uses FIFO for losses (F05-FR-023).
    pub value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockCountVariance {
    pub count_id: i64,
    pub rows: Vec<VarianceRow>,
    pub uncounted: i64,
    pub gain_value: Option<i64>,
    pub loss_value: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockCountPostRequest {
    pub client_request_id: String,
    pub count_id: i64,
    #[serde(default)]
    pub uncounted: UncountedMode,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    /// The date the count posts on (F05-FR-023); defaults to today. The count's
    /// start date does not decide the posting period.
    #[serde(default)]
    pub business_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockCountPostResponse {
    pub count: StockCount,
    /// Movements written (gains, losses and opening lines).
    pub movements: i64,
    pub gain_value: Option<i64>,
    pub loss_value: Option<i64>,
    pub warnings: Vec<Warning>,
}

// ── Stock adjustments (F05-FR-030/031) ───────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AdjustmentReason {
    Damaged,
    Lost,
    Found,
    WarrantyReplacement,
    OwnUse,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AdjustmentStatus {
    Draft,
    Posted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockAdjustmentLineInput {
    pub item_id: i64,
    /// Signed thousandths: positive increases stock, negative decreases it.
    pub qty: i64,
    /// Cents per unit for an increase; `None` uses the item's last cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit_cost: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct AdjustmentLine {
    pub id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    pub qty: i64,
    pub unit_cost: Option<i64>,
    pub last_cost: Option<i64>,
    pub note: Option<String>,
    pub stock_movement_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockAdjustment {
    pub id: i64,
    /// `ADJ-000001`, given when the adjustment is posted.
    pub number: Option<String>,
    pub reason: AdjustmentReason,
    pub status: AdjustmentStatus,
    pub business_date: String,
    pub note: Option<String>,
    pub lines: Vec<AdjustmentLine>,
    pub posted_at: Option<String>,
    pub row_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockAdjustmentCreateRequest {
    pub client_request_id: String,
    pub reason: AdjustmentReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
    pub lines: Vec<StockAdjustmentLineInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockAdjustmentUpdateRequest {
    pub adjustment_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
    pub reason: AdjustmentReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
    pub lines: Vec<StockAdjustmentLineInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockAdjustmentIdRequest {
    pub adjustment_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockAdjustmentPostRequest {
    pub client_request_id: String,
    pub adjustment_id: i64,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
    /// Supervisor approval for a posting that takes stock below zero under `BLOCK`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockAdjustmentPostResponse {
    pub adjustment: StockAdjustment,
    pub movements: i64,
    pub gain_value: Option<i64>,
    pub loss_value: Option<i64>,
    pub warnings: Vec<Warning>,
}

/// Stock counts, newest first, optionally one status (F05; the label source picker, F14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StockCountListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status: Option<CountStatus>,
    /// At most this many counts; the service caps it at 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct StockCountListResponse {
    pub counts: Vec<StockCount>,
}
