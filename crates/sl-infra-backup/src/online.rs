//! Online backup, verify and restore using SQLite's online backup API.
//!
//! The backup is taken with `rusqlite::backup::Backup` (sqlite3_backup), so the
//! source connection stays usable while the copy is made (F20-FR-001).

use crate::error::{BackupError, Result};
use crate::manifest::BackupManifest;
use rusqlite::Connection;
use rusqlite::backup::Backup;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Create an online backup of `src` into `dest_path`, then verify it and write a
/// sidecar manifest (`<dest_path>.manifest.json`).
///
/// `from_version`/`to_version` are the schema versions recorded in the manifest
/// (equal for a plain backup; `from < to` for a pre-upgrade backup).
///
/// The destination file is (re)created from scratch; any existing file at
/// `dest_path` is removed first.
pub fn create_backup(
    src: &Connection,
    dest_path: &Path,
    from_version: i32,
    to_version: i32,
) -> Result<BackupManifest> {
    remove_file_if_exists(dest_path)?;

    let mut dst = Connection::open(dest_path)?;
    {
        let backup = Backup::new(src, &mut dst)?;
        backup.run_to_completion(5, Duration::from_millis(250), None)?;
    }

    // Verify the copy before committing to it.
    let integrity = integrity_check(&dst)?;
    // Close the destination so its contents are fully on disk before hashing.
    drop(dst);

    let sha256 = sha256_file(dest_path)?;
    let manifest = BackupManifest {
        source_db: source_db_label(src),
        from_schema_version: from_version,
        to_schema_version: to_version,
        created_at: now_utc_iso()?,
        sha256,
        integrity_check: integrity,
    };
    manifest.write_sidecar(dest_path)?;
    Ok(manifest)
}

/// Verify a backup file: re-run `PRAGMA integrity_check` and compare the file
/// SHA-256 against its sidecar manifest.
pub fn verify_backup(backup_path: &Path) -> Result<BackupManifest> {
    let manifest = BackupManifest::read_sidecar(backup_path)?.ok_or(BackupError::Io(
        std::io::Error::new(std::io::ErrorKind::NotFound, "manifest not found"),
    ))?;

    let actual = sha256_file(backup_path)?;
    if actual != manifest.sha256 {
        return Err(BackupError::ShaMismatch {
            expected: manifest.sha256.clone(),
            actual,
        });
    }

    let conn =
        Connection::open_with_flags(backup_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let integrity = integrity_check(&conn)?;
    if integrity != "ok" {
        return Err(BackupError::IntegrityFailed(integrity));
    }

    Ok(manifest)
}

/// Restore a backup file over `dest_path` by copying it back (F20-FR-006).
///
/// If a sidecar manifest exists, its SHA-256 is verified against the backup file
/// before the copy. The caller must ensure the destination is not currently open.
pub fn restore_backup(backup_path: &Path, dest_path: &Path) -> Result<()> {
    if let Some(manifest) = BackupManifest::read_sidecar(backup_path)? {
        let actual = sha256_file(backup_path)?;
        if actual != manifest.sha256 {
            return Err(BackupError::ShaMismatch {
                expected: manifest.sha256,
                actual,
            });
        }
    }
    std::fs::copy(backup_path, dest_path)?;
    Ok(())
}

/// Run `PRAGMA integrity_check` and return "ok" or the reported problem text.
pub fn integrity_check(conn: &Connection) -> Result<String> {
    let mut problems: Vec<String> = Vec::new();
    {
        let mut stmt = conn.prepare("PRAGMA integrity_check")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let text: String = row.get(0)?;
            if text != "ok" {
                problems.push(text);
            }
        }
    }
    if problems.is_empty() {
        Ok("ok".to_string())
    } else {
        Ok(problems.join("; "))
    }
}

/// SHA-256 of a file's contents, hex encoded.
pub fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

/// Current UTC time as an ISO-8601 string (`2026-12-14T12:34:56Z`).
pub fn now_utc_iso() -> Result<String> {
    Ok(OffsetDateTime::now_utc().format(&Rfc3339)?)
}

fn source_db_label(conn: &Connection) -> String {
    conn.path()
        .map(std::string::ToString::to_string)
        .unwrap_or_else(|| ":memory:".to_string())
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(BackupError::Io(e)),
    }
}
