//! F06 cash-up (F06-FR-041): one user's count of the till for one business day. A
//! difference from the expected cash posts to Cash over/short after approval by a
//! holder of `sales.cash_up.approve`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One denomination counted: `value` in cents, `count` in notes or coins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CashUpDenomination {
    pub value: i64,
    pub count: i64,
}

/// A cash-up as counted, before it is posted. `expected_cash` is what the till should
/// hold by the books at the time of the count; posting recomputes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CashUpDraft {
    pub business_date: String,
    pub user_id: i64,
    pub user_name: String,
    pub expected_cash: i64,
    pub denominations: Vec<CashUpDenomination>,
    pub note: String,
}

/// A posted cash-up. Append-only: one per user and business day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CashUp {
    pub business_date: String,
    pub user_id: i64,
    pub user_name: String,
    pub expected_cash: i64,
    pub denominations: Vec<CashUpDenomination>,
    pub note: String,
    pub counted_cash: i64,
    /// Counted minus expected: positive is over, negative is short.
    pub difference: i64,
    /// Full name of the supervisor who approved a difference; `None` when there is none.
    pub approved_by: Option<String>,
    pub posted_at: String,
    pub client_request_id: String,
}

/// `cash_up_create`: the draft for a user's day (today and the caller by default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CashUpCreateRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub business_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub user_id: Option<i64>,
}

/// `cash_up_post`: the counted draft. `approval_token` is needed only for a difference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CashUpPostRequest {
    pub draft: CashUpDraft,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_token: Option<String>,
    pub client_request_id: String,
}
