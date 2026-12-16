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
use std::collections::BTreeMap;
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

/// Tables whose row counts go into every manifest and are compared on verify (F20-FR-001).
/// Only tables that exist in the copy are counted.
pub const COUNTED_TABLES: &[&str] = &[
    "users",
    "customers",
    "suppliers",
    "items",
    "stock_movements",
    "sales_invoices",
    "grns",
    "journal_entries",
    "ar_entries",
    "ap_entries",
    "audit_log",
];

/// Row count of each [`COUNTED_TABLES`] table that exists in `conn`.
pub fn row_counts(conn: &Connection) -> Result<BTreeMap<String, i64>> {
    let mut counts = BTreeMap::new();
    for table in COUNTED_TABLES {
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |r| r.get(0),
        )?;
        if exists == 1 {
            let n: i64 =
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
            counts.insert((*table).to_string(), n);
        }
    }
    Ok(counts)
}

/// Create an online backup of `src` into `dest_path`, verify it and write a
/// sidecar manifest (`<dest_path>.manifest.json`).
///
/// `from_version`/`to_version` are the schema versions recorded in the manifest
/// (equal for a plain backup; `from < to` for a pre-upgrade backup). `app_version`
/// is the Storeline version that takes the backup.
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
    app_version: &str,
) -> Result<BackupManifest> {
    remove_file_if_exists(dest_path)?;
    // A stale -wal/-shm/-journal next to the destination belongs to a file that
    // is gone; SQLite would replay it onto the new copy.
    remove_sidecars(dest_path)?;
    remove_file_if_exists(&BackupManifest::sidecar_path(dest_path))?;

    let mut dst = Connection::open(dest_path)?;
    {
        let backup = Backup::new(src, &mut dst)?;
        let (pages, pause) = pace.step();
        backup.run_to_completion(pages, pause, None)?;
    }

    // The live database runs in WAL mode and the copy inherits that. Store the copy as a
    // single file: leaving WAL mode checkpoints it and removes its -wal/-shm sidecars.
    dst.pragma_update(None, "journal_mode", "DELETE")?;

    // Verify the copy before committing to it, and count its rows for the manifest.
    let integrity = integrity_check(&dst)?;
    let counts = row_counts(&dst)?;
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
        app_version: app_version.to_string(),
        row_counts: counts,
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
    let actual = row_counts(&conn)?;
    for (table, expected) in &manifest.row_counts {
        let got = actual.get(table).copied().unwrap_or(-1);
        if got != *expected {
            return Err(BackupError::RowCountMismatch {
                table: table.clone(),
                expected: *expected,
                actual: got,
            });
        }
    }

    Ok(manifest)
}

/// Copy a verified backup (file and sidecar manifest) into `folder`, creating the folder
/// when needed (F20-FR-004: extra targets such as a USB drive or a synced folder). The
/// copy keeps the file name, is flushed to disk and must hash the same as the source.
/// An existing file of that name is never overwritten.
pub fn copy_backup_to_folder(backup_path: &Path, folder: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let name = backup_path.file_name().ok_or_else(|| {
        BackupError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "backup path has no file name",
        ))
    })?;
    let dest = folder.join(name);
    if dest.exists() {
        return Err(BackupError::Io(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "a backup of this name already exists in the folder",
        )));
    }
    copy_and_sync(backup_path, &dest)?;
    let sidecar = BackupManifest::sidecar_path(backup_path);
    if sidecar.exists() {
        copy_and_sync(&sidecar, &BackupManifest::sidecar_path(&dest))?;
    }
    let expected = sha256_file(backup_path)?;
    let actual = sha256_file(&dest)?;
    if expected != actual {
        remove_backup_files(&dest)?;
        return Err(BackupError::ShaMismatch { expected, actual });
    }
    Ok(dest)
}

/// Delete a backup file and its sidecar manifest (rotation, F20-FR-003). A missing file
/// is not an error.
pub fn remove_backup_files(backup_path: &Path) -> Result<()> {
    remove_file_if_exists(backup_path)?;
    remove_file_if_exists(&BackupManifest::sidecar_path(backup_path))
}

/// Restore a backup file over `dest_path` (F20-FR-006).
///
/// The database file at `dest_path` is never moved away or deleted before its
/// replacement is in place, so a crash never leaves the shop without a database
/// file. Steps:
/// 1. if a sidecar manifest exists, the backup's SHA-256 must match it;
/// 2. the backup is copied to `<dest>.restore-tmp` next to the target and
///    fsynced, then checked with `PRAGMA integrity_check`; any failure removes
///    the temp file and its sidecars and leaves the target untouched;
/// 3. only the target's `-wal`, `-shm` and `-journal` files are renamed to
///    `<name>.restore-bak`. Without them SQLite cannot replay a stale log onto
///    the restored file;
/// 4. the temp file is renamed over the target. `rename` replaces the target
///    atomically on one file system, so `dest_path` always names either the old
///    database or the restored one. The directory is then fsynced;
/// 5. only after that are the `.restore-bak` sidecars deleted. If step 4 fails,
///    they are renamed back and the target is exactly as it was.
///
/// A crash after step 3 but before step 4 leaves the old database file without
/// its `-wal` content, which sits in `<name>-wal.restore-bak`. Rename those
/// files back to their live names to recover that content, or run the restore
/// again, which is safe to repeat. A crash after step 4 leaves only stale
/// `.restore-bak` sidecars that belong to the old database. They are harmless
/// and are kept for manual recovery until a later restore overwrites them. The
/// caller must ensure no connection has the target open.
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
    remove_temp(&tmp)?;
    if let Err(e) = stage_copy(backup_path, &tmp) {
        remove_temp_best_effort(&tmp);
        return Err(e);
    }

    let moved = match move_sidecars_aside(dest_path) {
        Ok(moved) => moved,
        Err(e) => {
            remove_temp_best_effort(&tmp);
            return Err(e);
        }
    };
    if let Err(e) = replace_file(&tmp, dest_path) {
        remove_temp_best_effort(&tmp);
        put_back(&moved);
        return Err(e);
    }

    // The restored file is durable before the old logs are discarded.
    sync_parent_dir(dest_path)?;
    // Best effort: a leftover `.restore-bak` sidecar is harmless and the next
    // restore removes it, so it must not turn a finished restore into an error.
    for (_, aside) in &moved {
        let _ = remove_file_if_exists(aside);
    }
    Ok(())
}

/// Copy the backup to `tmp` and check it. On success `tmp` has no sidecars.
fn stage_copy(backup_path: &Path, tmp: &Path) -> Result<()> {
    copy_and_sync(backup_path, tmp)?;
    {
        let conn = Connection::open_with_flags(tmp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let integrity = integrity_check(&conn)?;
        drop(conn);
        if integrity != "ok" {
            return Err(BackupError::IntegrityFailed(integrity));
        }
    }
    // A read-only connection cannot checkpoint, so it may leave `-wal`/`-shm`
    // next to the temp file. They must not outlive the restore.
    remove_sidecars(tmp)
}

/// The `-wal`, `-shm` and `-journal` files that belong to the database at `path`.
fn sidecars(path: &Path) -> Vec<PathBuf> {
    ["-wal", "-shm", "-journal"]
        .iter()
        .map(|suffix| sibling_with_suffix(path, suffix))
        .collect()
}

/// Rename the sidecars of `dest` (those that exist) to `<name>.restore-bak`.
/// The database file itself is not touched. Returns `(original, aside)` pairs.
/// On failure, the sidecars already moved are put back before the error is
/// returned.
fn move_sidecars_aside(dest: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for live in sidecars(dest) {
        if !live.exists() {
            continue;
        }
        let aside = sibling_with_suffix(&live, ".restore-bak");
        let step = clear_read_only(&live).and_then(|()| {
            clear_read_only(&aside)?;
            std::fs::rename(&live, &aside).map_err(BackupError::from)
        });
        match step {
            Ok(()) => moved.push((live, aside)),
            Err(e) => {
                put_back(&moved);
                return Err(e);
            }
        }
    }
    Ok(moved)
}

/// Undo [`move_sidecars_aside`]: rename every moved file back to its original name.
fn put_back(moved: &[(PathBuf, PathBuf)]) {
    for (live, aside) in moved.iter().rev() {
        let _ = std::fs::rename(aside, live);
    }
}

/// Remove a temp file and its sidecars, reporting failures.
fn remove_temp(tmp: &Path) -> Result<()> {
    remove_file_if_exists(tmp)?;
    remove_sidecars(tmp)
}

/// Remove a temp file and its sidecars when an earlier step already failed, so
/// the caller's error is the one reported.
fn remove_temp_best_effort(tmp: &Path) {
    let _ = remove_temp(tmp);
}

/// Copy `src` to a new file `dst` and flush it to disk.
///
/// The copy is written through a handle opened for writing, so `sync_all` can
/// call `FlushFileBuffers` on Windows (which needs write access). Unlike
/// `std::fs::copy`, this does not carry the source's permissions across, so a
/// read-only backup does not produce a read-only temp file that could not be
/// replaced or removed later.
fn copy_and_sync(src: &Path, dst: &Path) -> Result<()> {
    let mut input = std::fs::File::open(src)?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)?;
    std::io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    Ok(())
}

/// Rename `from` over `to`, replacing `to`.
///
/// On Windows the rename is `MoveFileEx(MOVEFILE_REPLACE_EXISTING)`, which
/// fails with access denied when the destination is read-only. The restore is
/// an explicit replacement of the target, so its read-only flag is cleared first.
/// Any other open handle on `to` still makes the rename fail; the caller must
/// close connections before restoring.
fn replace_file(from: &Path, to: &Path) -> Result<()> {
    clear_read_only(to)?;
    std::fs::rename(from, to)?;
    Ok(())
}

/// Remove the `-wal`, `-shm` and `-journal` files next to `path`, if present.
fn remove_sidecars(path: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm", "-journal"] {
        remove_file_if_exists(&sibling_with_suffix(path, suffix))?;
    }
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
    clear_read_only(path)?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(BackupError::Io(e)),
    }
}

/// On Windows, `DeleteFile` and `MoveFileEx` fail with access denied on a
/// read-only file. Clear the flag on an existing file so that our own
/// backup and temp files can be replaced or removed. A missing file is fine.
#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)] // Windows-only: clears the read-only attribute on our own backup/restore files.
fn clear_read_only(path: &Path) -> Result<()> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.permissions().readonly() => {
            let mut perms = meta.permissions();
            perms.set_readonly(false);
            std::fs::set_permissions(path, perms)?;
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(BackupError::Io(e)),
    }
}

/// Nothing to do on Unix: permissions do not block removal or rename there.
#[cfg(not(windows))]
fn clear_read_only(_path: &Path) -> Result<()> {
    Ok(())
}
