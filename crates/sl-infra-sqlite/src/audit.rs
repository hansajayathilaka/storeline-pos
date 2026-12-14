//! Audit-log hash chain (F21-FR-003).
//!
//! Each row stores `hash = SHA-256(prev_hash ‖ canonical_json)` where the
//! canonical JSON serialises every column except `id` and `hash` (with the
//! previous hash as a hex string). `prev_hash` of the first row is `NULL`, and
//! the chain is verified later by walking the rows in id order.
//!
//! The canonical form uses `serde_json` object serialisation, whose keys are
//! alphabetically sorted (BTreeMap), which makes it deterministic without
//! relying on feature flags.

use crate::error::Result;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

/// Values for one audit row (id and hash are computed).
pub struct AuditRow<'a> {
    pub at: &'a str,
    pub user_id: i64,
    pub approver_id: Option<i64>,
    pub action: &'a str,
    pub entity_type: Option<&'a str>,
    pub entity_id: Option<i64>,
    pub entity_code: Option<&'a str>,
    pub summary: Option<&'a str>,
    pub diff_json: Option<&'a str>,
    pub client: Option<&'a str>,
    pub app_version: Option<&'a str>,
}

/// Insert an audit row, chaining it to the previous row's hash. Returns the id.
pub fn insert(conn: &Connection, row: AuditRow<'_>) -> Result<i64> {
    let prev_hash: Option<Vec<u8>> = conn.query_row(
        "SELECT hash FROM audit_log ORDER BY id DESC LIMIT 1",
        [],
        |r| r.get::<_, Option<Vec<u8>>>(0),
    )?;

    let canonical = serde_json::json!({
        "at": row.at,
        "user_id": row.user_id,
        "approver_id": row.approver_id,
        "action": row.action,
        "entity_type": row.entity_type,
        "entity_id": row.entity_id,
        "entity_code": row.entity_code,
        "summary": row.summary,
        "diff_json": row.diff_json,
        "client": row.client,
        "app_version": row.app_version,
        "prev_hash": prev_hash.as_ref().map(hex::encode),
    });
    let canonical_json = serde_json::to_string(&canonical)?;

    let mut hasher = Sha256::new();
    if let Some(prev) = &prev_hash {
        hasher.update(prev);
    }
    hasher.update(canonical_json.as_bytes());
    let hash = hasher.finalize();

    conn.execute(
        "INSERT INTO audit_log
             (at, user_id, approver_id, action, entity_type, entity_id, entity_code,
              summary, diff_json, client, app_version, prev_hash, hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        rusqlite::params![
            row.at,
            row.user_id,
            row.approver_id,
            row.action,
            row.entity_type,
            row.entity_id,
            row.entity_code,
            row.summary,
            row.diff_json,
            row.client,
            row.app_version,
            prev_hash,
            hash.as_slice(),
        ],
    )?;

    Ok(conn.last_insert_rowid())
}
