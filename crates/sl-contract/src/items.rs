//! F04 item catalogue DTOs: master record, search, fitments, barcodes and price
//! history. Cost and margin fields (`last_cost`, `margin_bp`,
//! `last_supplier_discount_bp`) are `None` in responses unless the caller holds
//! `items.view_cost` (SEC-009, F04-AC-004).

use crate::common::Warning;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Vehicle type letter used in an item code (F04-FR-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ItemCodeType {
    /// Motorcycle.
    M,
    /// Three-wheeler.
    T,
    /// General (no model).
    G,
}

/// A fitment as shown on an item (ids plus display names).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemFitment {
    pub vehicle_brand_id: Option<i64>,
    pub vehicle_brand_name: Option<String>,
    pub vehicle_model_id: Option<i64>,
    pub vehicle_model_name: Option<String>,
    pub is_universal: bool,
}

/// A fitment to create or replace on an item (ids only).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ItemFitmentInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_brand_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_model_id: Option<i64>,
    #[serde(default)]
    pub is_universal: bool,
}

/// The item master record (F04 §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct Item {
    pub id: i64,
    pub code: String,
    pub part_no: Option<String>,
    pub description: String,
    pub make_id: Option<i64>,
    pub make_name: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub country_id: Option<i64>,
    /// Default tax code (F17-FR-004); used when the item is sold or received with tax.
    #[serde(default)]
    #[ts(optional)]
    pub tax_code_id: Option<i64>,
    pub unit: String,
    pub is_stock: bool,
    pub bin_location: Option<String>,
    pub selling_price: i64,
    pub min_price: Option<i64>,
    /// Cost data; `None` without `items.view_cost`.
    pub last_cost: Option<i64>,
    pub last_supplier_discount_bp: Option<i64>,
    pub margin_bp: Option<i64>,
    pub preferred_supplier_id: Option<i64>,
    pub reorder_level: i64,
    pub reorder_qty: i64,
    pub notes: Option<String>,
    pub is_sundry: bool,
    pub is_active: bool,
    pub row_version: i64,
    pub barcodes: Vec<String>,
    pub fitments: Vec<ItemFitment>,
}

/// A one-line equivalent item shown under a search hit (F04-FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemEquivalent {
    pub id: i64,
    pub code: String,
    pub description: String,
    pub on_hand: i64,
}

/// One item found by search (F04-FR-010).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemSearchHit {
    pub id: i64,
    pub code: String,
    pub part_no: Option<String>,
    pub description: String,
    pub make: Option<String>,
    pub category: Option<String>,
    pub vehicles: Option<String>,
    pub bin_location: Option<String>,
    pub on_hand: i64,
    pub selling_price: i64,
    /// Cost data; `None` without `items.view_cost`.
    pub last_cost: Option<i64>,
    pub equivalents: Vec<ItemEquivalent>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ItemSearchRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub make_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_model_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_brand_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub in_stock_only: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub include_inactive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemSearchResponse {
    pub hits: Vec<ItemSearchHit>,
}

/// `items_get` by id, code or barcode (exactly one).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ItemGetRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub barcode: Option<String>,
}

fn default_true() -> bool {
    true
}

/// `items_create` (F04-FR-001; §6.1 quick-add from a GRN). `code` may be empty:
/// the server applies `items_suggest_code`. `selling_price` must be absent or 0
/// for a caller without `items.edit_price` (F04-BR-003 / F13-FR-005).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ItemCreateRequest {
    pub client_request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
    pub description: String,
    pub category_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub make_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub country_id: Option<i64>,
    /// Default tax code (F17-FR-004); used when the item is sold or received with tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tax_code_id: Option<i64>,
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub part_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub barcode: Option<String>,
    #[serde(default = "default_true")]
    pub is_stock: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bin_location: Option<String>,
    #[serde(default)]
    pub fitments: Vec<ItemFitmentInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selling_price: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub min_price: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub margin_bp: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reorder_level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reorder_qty: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preferred_supplier_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemCreateResponse {
    pub item: Item,
    pub warnings: Vec<Warning>,
}

/// `items_update` — master fields and prices. `approval_token` allows a manual
/// `last_cost` change (F04-BR-003).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ItemUpdateRequest {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub category_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub make_id: Option<i64>,
    /// Remove the make (F04-FR-017). Not together with `make_id`.
    #[serde(default)]
    pub clear_make: bool,
    /// Absent = unchanged, empty = remove all, otherwise replace all (F04-BR-010).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fitments: Option<Vec<ItemFitmentInput>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub country_id: Option<i64>,
    /// Default tax code (F17-FR-004); used when the item is sold or received with tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tax_code_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub part_no: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_stock: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bin_location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selling_price: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub min_price: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub margin_bp: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_cost: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reorder_level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reorder_qty: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preferred_supplier_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_token: Option<String>,
    #[serde(default)]
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemUpdateResponse {
    pub item: Item,
    pub warnings: Vec<Warning>,
}

/// `items_deactivate` (F04-FR-014).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ItemIdRequest {
    pub id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemSuggestCodeRequest {
    pub category_id: i64,
    pub vehicle_type: ItemCodeType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_model_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemSuggestCodeResponse {
    pub code: String,
}

/// `items_generate_barcode` (F04-FR-004): an internal EAN-13 (`2` + id + check).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemGenerateBarcodeResponse {
    pub barcode: String,
}

/// One row of `item_price_history` (F04-FR-007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PriceHistoryEntry {
    pub id: i64,
    pub field: String,
    pub old_value: Option<i64>,
    pub new_value: Option<i64>,
    pub changed_at: String,
    pub changed_by: String,
    pub source: String,
}

/// `items_card` (F04-FR-009). Purchases, sales and average monthly sales are
/// empty/0 until documents exist (M3+); FIFO value is `None` without
/// `items.view_cost`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ItemCard {
    pub item: Item,
    pub on_hand: i64,
    pub fifo_value: Option<i64>,
    pub price_history: Vec<PriceHistoryEntry>,
}
