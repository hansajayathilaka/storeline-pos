//! Shared DTOs: empty bodies, field errors, warnings and validate responses.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// An empty request or response body (`{}`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Empty {}

/// One invalid field (`VALIDATION` details list these).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct FieldError {
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub line_no: Option<i32>,
    pub code: String,
    pub message: String,
}

/// A business warning the user must acknowledge (CLAUDE.md rule 8). The client
/// re-submits with the `key` in `acknowledged_warnings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct Warning {
    pub code: String,
    pub key: String,
    pub message: String,
    #[ts(type = "Record<string, string | number>")]
    pub details: BTreeMap<String, serde_json::Value>,
}

/// Result of a `*_validate` command: recomputed totals plus warnings and errors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ValidateResponse<T> {
    pub totals: T,
    pub warnings: Vec<Warning>,
    pub errors: Vec<FieldError>,
}
