//! Master-data package import from the UI (F22, owner only): `masters_import_preview`
//! checks a package without writing; `masters_import_apply` imports it in one
//! transaction. The package is the `storeline-seed` v1 JSON file that
//! `sl-cli export-masters` writes for the legacy shop (masters only; no transactions,
//! no balances). The file content travels as UTF-8 text in the request body.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The largest package the request accepts, in bytes. The HTTP adapter allows a body
/// of this size plus a small margin for the JSON envelope on these two commands only.
pub const MAX_PACKAGE_BYTES: usize = 16 * 1024 * 1024;

/// `masters_import_preview`: the package to check. `file_name` is shown and recorded
/// as the source of the import; it is not a path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct MastersImportPreviewRequest {
    pub content: String,
    #[serde(default)]
    #[ts(optional)]
    pub file_name: Option<String>,
}

/// `masters_import_apply`: the package to import. Re-sending the same
/// `client_request_id` returns the stored result (rule 9); importing the same package
/// again changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct MastersImportApplyRequest {
    pub content: String,
    pub client_request_id: String,
    #[serde(default)]
    #[ts(optional)]
    pub file_name: Option<String>,
}

/// What one entity of the package does to the database (the seed reconciliation: every
/// file row lands in exactly one of these).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct MastersImportCount {
    /// Entity name, for example `items`, `customers`, `suppliers`.
    pub entity: String,
    #[ts(type = "number")]
    pub file: i64,
    #[ts(type = "number")]
    pub inserted: i64,
    #[ts(type = "number")]
    pub updated: i64,
    #[ts(type = "number")]
    pub unchanged: i64,
    #[ts(type = "number")]
    pub rejected: i64,
}

/// `masters_import_preview`: the package as the app reads it, and what an import would do.
/// `errors` lists what stops the import (the package is not written at all). `can_apply`
/// is false when `errors` is not empty or when `blocked_reason` is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct MastersImportPreviewResponse {
    pub company_name: String,
    pub generated_from: String,
    pub can_apply: bool,
    /// Why the import is refused before it starts, for example posted documents exist.
    pub blocked_reason: Option<String>,
    /// What an import would do: empty when `errors` is not empty.
    pub counts: Vec<MastersImportCount>,
    /// Problems in the package (one line each). Empty when the package can be imported.
    pub errors: Vec<String>,
    /// Problems found while importing, one line per refused row (empty on a clean file).
    pub issues: Vec<String>,
}

/// `masters_import_apply`: the result of the import. The counts are the final numbers
/// of the run; `issues` lists rows the import refused (none in a clean package).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct MastersImportApplyResponse {
    pub company_name: String,
    pub source_name: String,
    /// The time the import was applied (ISO 8601, UTC).
    pub applied_at: String,
    pub counts: Vec<MastersImportCount>,
    pub issues: Vec<String>,
}
