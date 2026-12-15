//! Audit-log hash chain (F21-FR-003).
//!
//! Each row stores `hash = SHA-256(prev_hash ‖ canonical_json)`, where `prev_hash`
//! is the raw 32 bytes of the previous row's hash (nothing for the first row) and
//! `canonical_json` is built by hand by [`canonical_json`]: a JSON object with
//! the keys below in this fixed order, no whitespace, `null` for absent values,
//! strings escaped by `serde_json`, and `prev_hash` as lower-case hex.
//!
//! `action, app_version, approver_id, at, client, diff_json, entity_code,
//!  entity_id, entity_type, prev_hash, summary, user_id`
//!
//! The order is written out here instead of relying on `serde_json::Map`, whose
//! key order depends on the `preserve_order` feature: a feature unified into one
//! binary but not another would otherwise break verification between them.

use crate::error::Result;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

/// Values for one audit row (id and hash are computed).
#[derive(Debug, Clone, Copy)]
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

/// The canonical JSON of a row (see the module docs for the exact form).
pub fn canonical_json(row: &AuditRow<'_>, prev_hash: Option<&[u8]>) -> Result<String> {
    let prev_hex = prev_hash.map(hex::encode);
    let mut out = String::with_capacity(256);
    out.push('{');
    push_field(&mut out, "action", &json_str(Some(row.action))?, true);
    push_field(&mut out, "app_version", &json_str(row.app_version)?, false);
    push_field(&mut out, "approver_id", &json_int(row.approver_id), false);
    push_field(&mut out, "at", &json_str(Some(row.at))?, false);
    push_field(&mut out, "client", &json_str(row.client)?, false);
    push_field(&mut out, "diff_json", &json_str(row.diff_json)?, false);
    push_field(&mut out, "entity_code", &json_str(row.entity_code)?, false);
    push_field(&mut out, "entity_id", &json_int(row.entity_id), false);
    push_field(&mut out, "entity_type", &json_str(row.entity_type)?, false);
    push_field(
        &mut out,
        "prev_hash",
        &json_str(prev_hex.as_deref())?,
        false,
    );
    push_field(&mut out, "summary", &json_str(row.summary)?, false);
    push_field(&mut out, "user_id", &json_int(Some(row.user_id)), false);
    out.push('}');
    Ok(out)
}

/// `SHA-256(prev_hash ‖ canonical_json)`.
pub fn row_hash(row: &AuditRow<'_>, prev_hash: Option<&[u8]>) -> Result<[u8; 32]> {
    let canonical = canonical_json(row, prev_hash)?;
    let mut hasher = Sha256::new();
    if let Some(prev) = prev_hash {
        hasher.update(prev);
    }
    hasher.update(canonical.as_bytes());
    Ok(hasher.finalize().into())
}

fn push_field(out: &mut String, key: &str, value: &str, first: bool) {
    if !first {
        out.push(',');
    }
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    out.push_str(value);
}

fn json_str(value: Option<&str>) -> Result<String> {
    Ok(match value {
        Some(s) => serde_json::to_string(s)?,
        None => "null".to_string(),
    })
}

fn json_int(value: Option<i64>) -> String {
    value.map_or_else(|| "null".to_string(), |v| v.to_string())
}

/// Insert an audit row, chaining it to the previous row's hash. Returns the id.
pub fn insert(conn: &Connection, row: AuditRow<'_>) -> Result<i64> {
    let prev_hash: Option<Vec<u8>> = conn
        .query_row(
            "SELECT hash FROM audit_log ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get::<_, Option<Vec<u8>>>(0),
        )
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })?;

    let hash = row_hash(&row, prev_hash.as_deref())?;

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

/// Walk the chain in id order. Returns the id of the first row whose `prev_hash`
/// or `hash` does not match, or `None` when the whole chain verifies.
pub fn verify_chain(conn: &Connection) -> Result<Option<i64>> {
    let mut stmt = conn.prepare(
        "SELECT id, at, user_id, approver_id, action, entity_type, entity_id, entity_code,
                summary, diff_json, client, app_version, prev_hash, hash
         FROM audit_log ORDER BY id",
    )?;
    let mut rows = stmt.query([])?;
    let mut expected_prev: Option<Vec<u8>> = None;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let at: String = r.get(1)?;
        let action: String = r.get(4)?;
        let entity_type: Option<String> = r.get(5)?;
        let entity_code: Option<String> = r.get(7)?;
        let summary: Option<String> = r.get(8)?;
        let diff_json: Option<String> = r.get(9)?;
        let client: Option<String> = r.get(10)?;
        let app_version: Option<String> = r.get(11)?;
        let prev_hash: Option<Vec<u8>> = r.get(12)?;
        let hash: Option<Vec<u8>> = r.get(13)?;

        let row = AuditRow {
            at: &at,
            user_id: r.get(2)?,
            approver_id: r.get(3)?,
            action: &action,
            entity_type: entity_type.as_deref(),
            entity_id: r.get(6)?,
            entity_code: entity_code.as_deref(),
            summary: summary.as_deref(),
            diff_json: diff_json.as_deref(),
            client: client.as_deref(),
            app_version: app_version.as_deref(),
        };

        if prev_hash != expected_prev {
            return Ok(Some(id));
        }
        let computed = row_hash(&row, prev_hash.as_deref())?;
        if hash.as_deref() != Some(computed.as_slice()) {
            return Ok(Some(id));
        }
        expected_prev = hash;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_row() -> AuditRow<'static> {
        AuditRow {
            at: "2026-12-14T10:00:00.000Z",
            user_id: 1,
            approver_id: None,
            action: "schema.migrated",
            entity_type: Some("schema"),
            entity_id: None,
            entity_code: None,
            summary: Some("schema migrated from 12 to 15 \"quoted\""),
            diff_json: None,
            client: None,
            app_version: Some("0.1.0"),
        }
    }

    /// Known answer: pins the canonical bytes and the hash so any change to the
    /// canonical form (or a serde_json feature flip) fails here first.
    #[test]
    fn f21_fr_003_canonical_json_known_answer() {
        let row = fixed_row();
        let canonical = canonical_json(&row, None).unwrap();
        assert_eq!(
            canonical,
            r#"{"action":"schema.migrated","app_version":"0.1.0","approver_id":null,"at":"2026-12-14T10:00:00.000Z","client":null,"diff_json":null,"entity_code":null,"entity_id":null,"entity_type":"schema","prev_hash":null,"summary":"schema migrated from 12 to 15 \"quoted\"","user_id":1}"#
        );
        assert_eq!(
            hex::encode(row_hash(&row, None).unwrap()),
            KNOWN_HASH_FIRST_ROW
        );

        let prev = [0xabu8; 32];
        let chained = canonical_json(&row, Some(&prev)).unwrap();
        assert!(chained.contains(&format!("\"prev_hash\":\"{}\"", "ab".repeat(32))));
        assert_eq!(
            hex::encode(row_hash(&row, Some(&prev)).unwrap()),
            KNOWN_HASH_CHAINED_ROW
        );
    }

    // sha256 of the canonical string above (computed independently with
    // `printf '%s' '<canonical>' | sha256sum`).
    const KNOWN_HASH_FIRST_ROW: &str =
        "100f7a538966d4775c86bf33d2ca7c1ad5e6b2d625d99b0e5f8e5f76ecf099c8";
    // sha256 of 32 bytes 0xab followed by the canonical string with that prev_hash.
    const KNOWN_HASH_CHAINED_ROW: &str =
        "ed7d836e6db40939b7dbb2ed935bed49b678144241f1adac261a62820fde0d04";
}
