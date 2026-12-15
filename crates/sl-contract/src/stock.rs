//! F05 stock query DTOs. `stock_on_hand` reads `stock_balances`; a missing row
//! means zero.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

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
