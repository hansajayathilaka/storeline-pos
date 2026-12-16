//! Applies a restore requested in the previous session (F20-FR-006).
//!
//! The application cannot replace the database file while it has it open, so
//! `backup_restore` only writes `backups/restore-pending.json` and refuses writes. This
//! module runs at start-up, before the database is opened or migrated:
//!
//! 1. the marker is read; a marker that does not parse is set aside (`*.failed.json`);
//! 2. the backup and the safety copy are checked against the marker's SHA-256 and the
//!    backup passes `sl_infra_backup::verify_backup`;
//! 3. `sl_infra_backup::restore_backup` replaces the database file. It never removes the
//!    file before its replacement is in place (see its documentation);
//! 4. the marker is removed. The caller records the restore in the restored database.
//!
//! A request that fails any step is set aside, the database is left as it was, and the
//! reason is logged. The shop then starts on the current data.

use sl_contract::backup::{RESTORE_MARKER_FILE, RestoreMarker};
use sl_infra_backup::{BackupManifest, restore_backup, sha256_file, verify_backup};
use std::path::{Path, PathBuf};

/// Apply the restore waiting in `<data_dir>/backups`, if any. Returns the marker when the
/// database was replaced; `None` when nothing was waiting or the request was set aside.
pub fn apply_pending_restore(data_dir: &Path, db_path: &Path) -> Option<RestoreMarker> {
    let backups_dir = data_dir.join("backups");
    let marker_path = backups_dir.join(RESTORE_MARKER_FILE);
    if !marker_path.exists() {
        return None;
    }
    let marker: RestoreMarker = match std::fs::read_to_string(&marker_path)
        .map_err(|e| e.to_string())
        .and_then(|json| serde_json::from_str(&json).map_err(|e| e.to_string()))
    {
        Ok(marker) => marker,
        Err(reason) => {
            set_aside(
                &marker_path,
                &format!("the restore request cannot be read: {reason}"),
            );
            return None;
        }
    };
    match apply(&marker, &backups_dir, db_path) {
        Ok(()) => {
            let _ = std::fs::remove_file(&marker_path);
            Some(marker)
        }
        Err(reason) => {
            set_aside(&marker_path, &reason);
            None
        }
    }
}

/// Check both files and replace the database. Any `Err` leaves the database untouched.
fn apply(marker: &RestoreMarker, backups_dir: &Path, db_path: &Path) -> Result<(), String> {
    let backup = resolve(&marker.backup_file, backups_dir)
        .ok_or_else(|| format!("the backup {} is missing", marker.backup_file))?;
    let safety = resolve(&marker.safety_file, backups_dir)
        .ok_or_else(|| format!("the safety copy {} is missing", marker.safety_file))?;

    let safety_sha = sha256_file(&safety).map_err(|e| e.to_string())?;
    if safety_sha != marker.safety_sha256 {
        return Err("the safety copy does not match its record".to_string());
    }
    verify_backup(&backup).map_err(|e| format!("the backup does not pass its check: {e}"))?;
    if let Ok(Some(manifest)) = BackupManifest::read_sidecar(&backup)
        && manifest.sha256 != marker.backup_sha256
    {
        return Err("the backup does not match its record".to_string());
    }
    restore_backup(&backup, db_path).map_err(|e| format!("the restore failed: {e}"))
}

/// The recorded path, or the same name in the backups folder when the data folder moved.
fn resolve(recorded: &str, backups_dir: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(recorded);
    if path.exists() {
        return Some(path);
    }
    let name = path.file_name()?;
    let moved = backups_dir.join(name);
    moved.exists().then_some(moved)
}

/// Keep a request that cannot be applied, so it is not retried at every start.
fn set_aside(marker_path: &Path, reason: &str) {
    tracing::error!(%reason, "the waiting restore was not applied; the database is unchanged");
    let failed = marker_path.with_extension("failed.json");
    let _ = std::fs::rename(marker_path, failed);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use sl_infra_backup::{BackupPace, create_backup, sha256_file};

    /// A database file with one `items` row per code, as the live database would be.
    fn make_db(path: &Path, codes: &[&str]) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL);
             PRAGMA user_version = 3;",
        )
        .unwrap();
        for code in codes {
            conn.execute("INSERT INTO items (code) VALUES (?1)", [code])
                .unwrap();
        }
    }

    fn item_codes(path: &Path) -> Vec<String> {
        let conn = Connection::open(path).unwrap();
        let mut stmt = conn.prepare("SELECT code FROM items ORDER BY id").unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    /// Writes a backup of the database at `db_path` into `backups/` and returns its path.
    fn backup_of(db_path: &Path, backups: &Path, name: &str) -> PathBuf {
        let dest = backups.join(name);
        let conn = Connection::open(db_path).unwrap();
        create_backup(&conn, &dest, 3, 3, BackupPace::Online, "0.1.0").unwrap();
        dest
    }

    fn marker_for(backup: &Path, safety: &Path) -> RestoreMarker {
        RestoreMarker {
            backup_file: backup.to_string_lossy().into_owned(),
            backup_sha256: sha256_file(backup).unwrap(),
            backup_run_id: 1,
            safety_file: safety.to_string_lossy().into_owned(),
            safety_sha256: sha256_file(safety).unwrap(),
            safety_started_at: "2026-12-16T09:00:00Z".to_string(),
            requested_at: "2026-12-16T09:01:00Z".to_string(),
            requested_by: 2,
        }
    }

    /// Lays out a data folder with a live database, a backup to restore and a safety copy.
    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().to_path_buf();
        let db = data.join("shop.db");
        let backups = data.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        make_db(&db, &["MBRK CT100 01", "TPST RE205 02"]);
        let backup = backup_of(&db, &backups, "shop_20261215_1000.bmbak");
        // The live data changes after the backup was taken.
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute("DELETE FROM items", []).unwrap();
            conn.execute("INSERT INTO items (code) VALUES ('NEW ONLY')", [])
                .unwrap();
        }
        let safety = backup_of(&db, &backups, "shop_safety_1.bmbak");
        (
            dir,
            data,
            db,
            backups,
            backup.with_file_name(safety.file_name().unwrap()),
        )
    }

    fn write_marker(backups: &Path, marker: &RestoreMarker) {
        let json = serde_json::to_string_pretty(marker).unwrap();
        std::fs::write(backups.join(RESTORE_MARKER_FILE), json).unwrap();
    }

    #[test]
    fn f20_fr_006_pending_restore_replaces_the_database_and_removes_the_marker() {
        let (_dir, data, db, backups, _) = setup();
        let backup = backups.join("shop_20261215_1000.bmbak");
        let safety = backups.join("shop_safety_1.bmbak");
        write_marker(&backups, &marker_for(&backup, &safety));

        let applied = apply_pending_restore(&data, &db).expect("the restore is applied");

        assert_eq!(applied.backup_file, backup.to_string_lossy());
        assert_eq!(item_codes(&db), vec!["MBRK CT100 01", "TPST RE205 02"]);
        assert!(!backups.join(RESTORE_MARKER_FILE).exists());
    }

    #[test]
    fn f20_fr_006_nothing_waiting_leaves_the_database_alone() {
        let (_dir, data, db, _, _) = setup();
        assert!(apply_pending_restore(&data, &db).is_none());
        assert_eq!(item_codes(&db), vec!["NEW ONLY"]);
    }

    #[test]
    fn f20_fr_006_a_safety_copy_that_does_not_match_is_set_aside_and_the_database_is_kept() {
        let (_dir, data, db, backups, _) = setup();
        let backup = backups.join("shop_20261215_1000.bmbak");
        let safety = backups.join("shop_safety_1.bmbak");
        let mut marker = marker_for(&backup, &safety);
        marker.safety_sha256 = "0".repeat(64);
        write_marker(&backups, &marker);

        assert!(apply_pending_restore(&data, &db).is_none());
        assert_eq!(
            item_codes(&db),
            vec!["NEW ONLY"],
            "the live data is untouched"
        );
        assert!(!backups.join(RESTORE_MARKER_FILE).exists());
        assert!(backups.join("restore-pending.failed.json").exists());
    }

    #[test]
    fn f20_fr_006_a_missing_backup_is_set_aside_and_the_database_is_kept() {
        let (_dir, data, db, backups, _) = setup();
        let safety = backups.join("shop_safety_1.bmbak");
        let mut marker = marker_for(&backups.join("shop_20261215_1000.bmbak"), &safety);
        std::fs::remove_file(backups.join("shop_20261215_1000.bmbak")).unwrap();
        marker.backup_file = backups.join("gone.bmbak").to_string_lossy().into_owned();
        write_marker(&backups, &marker);

        assert!(apply_pending_restore(&data, &db).is_none());
        assert_eq!(item_codes(&db), vec!["NEW ONLY"]);
        assert!(backups.join("restore-pending.failed.json").exists());
    }

    #[test]
    fn f20_fr_006_an_unreadable_marker_is_set_aside() {
        let (_dir, data, db, backups, _) = setup();
        std::fs::write(backups.join(RESTORE_MARKER_FILE), "{ not json").unwrap();

        assert!(apply_pending_restore(&data, &db).is_none());
        assert_eq!(item_codes(&db), vec!["NEW ONLY"]);
        assert!(backups.join("restore-pending.failed.json").exists());
    }
}
