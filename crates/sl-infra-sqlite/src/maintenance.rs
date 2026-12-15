//! Database checks and backup bookkeeping used by `sl-cli`.

use crate::audit::{self, AuditRow};
use crate::db::Db;
use crate::error::Result;
use crate::integrity;
use rusqlite::{Connection, TransactionBehavior};
use sl_infra_backup::{BackupManifest, now_utc_iso};
use std::path::Path;

/// Run IC-1/IC-2/IC-8, the audit hash chain, `foreign_key_check` and
/// `integrity_check`. Returns every problem found (empty when the file is good).
pub fn check(conn: &Connection) -> Result<Vec<String>> {
    let mut problems = integrity::violations(conn)?;

    if let Some(id) = audit::verify_chain(conn)? {
        problems.push(format!("audit: hash chain is broken at row {id}"));
    }

    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        problems.push(format!(
            "foreign key: table {} rowid {:?} has no parent in {}",
            row.get::<_, String>(0)?,
            row.get::<_, Option<i64>>(1)?,
            row.get::<_, String>(2)?
        ));
    }

    let integrity = sl_infra_backup::integrity_check(conn)?;
    if integrity != "ok" {
        problems.push(format!("integrity_check: {integrity}"));
    }
    Ok(problems)
}

/// Record a verified manual backup: the `backup_runs` row and its audit row
/// commit together.
pub fn record_manual_backup(
    db: &Db,
    backup_path: &Path,
    manifest: &BackupManifest,
    app_version: &str,
) -> Result<()> {
    let size = i64::try_from(std::fs::metadata(backup_path)?.len()).unwrap_or(i64::MAX);
    let verified = i64::from(manifest.integrity_check == "ok");
    let file_name = backup_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());

    db.write(|conn| {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let finished_at = now_utc_iso();
        tx.execute(
            "INSERT INTO backup_runs
                 (started_at, finished_at, kind, file_path, size, sha256, verified)
             VALUES (?1, ?2, 'MANUAL', ?3, ?4, ?5, ?6)",
            rusqlite::params![
                manifest.created_at,
                finished_at,
                backup_path.to_string_lossy(),
                size,
                manifest.sha256,
                verified
            ],
        )?;
        let run_id = tx.last_insert_rowid();
        audit::insert(
            &tx,
            AuditRow {
                at: &finished_at,
                user_id: 1,
                approver_id: None,
                action: "backup.created",
                entity_type: Some("backup_run"),
                entity_id: Some(run_id),
                entity_code: file_name.as_deref(),
                summary: Some("manual backup"),
                diff_json: None,
                client: Some("sl-cli"),
                app_version: Some(app_version),
            },
        )?;
        tx.commit()?;
        Ok(())
    })
}
