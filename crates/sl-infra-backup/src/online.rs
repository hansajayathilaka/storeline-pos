//! Online backup, verify and restore using SQLite's online backup API.
//!
//! The backup is taken with `rusqlite::backup::Backup` (sqlite3_backup), so the
//! source connection stays usable while the copy is made (F20-FR-001).

use crate::error::{BackupError, Result};
use crate::manifest::BackupManifest;
use rusqlite::Connection;
use rusqlite::backup::Backup;
use sha2::{Digest, Sha256};
use sl_domain::date::Timestamp;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How fast the backup copies pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupPace {
    /// Small steps with pauses, so the shop keeps working while a scheduled or
    /// manual backup runs (F20-FR-001).
    Online,
    /// Copy everything in one step. For start-up (pre-upgrade) backups, when
    /// nothing else is writing and the user is waiting.
    Fast,
}

impl BackupPace {
    fn step(self) -> (std::os::raw::c_int, Duration) {
        match self {
            Self::Online => (100, Duration::from_millis(10)),
            // rusqlite rejects -1 ("all"), so use the largest step: one pass.
            Self::Fast => (std::os::raw::c_int::MAX, Duration::ZERO),
        }
    }
}

/// Create an online backup of `src` into `dest_path`, verify it and write a
/// sidecar manifest (`<dest_path>.manifest.json`).
///
/// `from_version`/`to_version` are the schema versions recorded in the manifest
/// (equal for a plain backup; `from < to` for a pre-upgrade backup).
///
/// Fails with [`BackupError::IntegrityFailed`] (and removes the copy) when
/// `PRAGMA integrity_check` on the copy is not `ok`, so a caller can never go on
/// with an unusable backup. The destination file is (re)created from scratch.
pub fn create_backup(
    src: &Connection,
    dest_path: &Path,
    from_version: i32,
    to_version: i32,
    pace: BackupPace,
) -> Result<BackupManifest> {
    remove_file_if_exists(dest_path)?;

    let mut dst = Connection::open(dest_path)?;
    {
        let backup = Backup::new(src, &mut dst)?;
        let (pages, pause) = pace.step();
        backup.run_to_completion(pages, pause, None)?;
    }

    // Verify the copy before committing to it.
    let integrity = integrity_check(&dst)?;
    // Close the destination so its contents are fully on disk before hashing.
    drop(dst);

    if integrity != "ok" {
        remove_file_if_exists(dest_path)?;
        return Err(BackupError::IntegrityFailed(integrity));
    }

    let sha256 = sha256_file(dest_path)?;
    let manifest = BackupManifest {
        source_db: source_db_label(src),
        from_schema_version: from_version,
        to_schema_version: to_version,
        created_at: now_utc_iso(),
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

/// Restore a backup file over `dest_path` (F20-FR-006).
///
/// Safe with WAL and against a crash part-way through:
/// 1. if a sidecar manifest exists, the backup's SHA-256 must match it;
/// 2. the backup is copied to `<dest>.restore-tmp` next to the target and
///    fsynced, then checked with `PRAGMA integrity_check`;
/// 3. the target's `-wal`, `-shm` and `-journal` files are removed, so SQLite
///    cannot replay a stale log onto the restored file;
/// 4. the temp file is renamed over the target (atomic on one file system) and
///    the directory is fsynced.
///
/// A crash before step 4 leaves the old target in place and the backup intact,
/// so the restore can simply be repeated. The caller must ensure no connection
/// has the target open.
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

    let tmp = sibling_with_suffix(dest_path, ".restore-tmp");
    remove_file_if_exists(&tmp)?;
    std::fs::copy(backup_path, &tmp)?;
    std::fs::File::open(&tmp)?.sync_all()?;

    {
        let conn = Connection::open_with_flags(&tmp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let integrity = integrity_check(&conn)?;
        if integrity != "ok" {
            drop(conn);
            remove_file_if_exists(&tmp)?;
            return Err(BackupError::IntegrityFailed(integrity));
        }
    }

    for suffix in ["-wal", "-shm", "-journal"] {
        remove_file_if_exists(&sibling_with_suffix(dest_path, suffix))?;
    }
    std::fs::rename(&tmp, dest_path)?;
    sync_parent_dir(dest_path)?;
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

/// Current UTC time, fixed millisecond precision (`2026-12-14T12:34:56.789Z`).
pub fn now_utc_iso() -> String {
    Timestamp::now_utc().to_iso8601()
}

fn source_db_label(conn: &Connection) -> String {
    conn.path()
        .map(std::string::ToString::to_string)
        .unwrap_or_else(|| ":memory:".to_string())
}

fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

#[cfg(unix)]
fn sync_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) -> Result<()> {
    // Windows has no directory handle fsync through std; the rename itself is
    // MoveFileEx with replace, which NTFS journals.
    Ok(())
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(BackupError::Io(e)),
    }
}
