//! Tests for the online backup, manifest, verify and restore helpers.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_infra_backup::manifest::BackupManifest;
use sl_infra_backup::{
    BackupPace, create_backup, integrity_check, restore_backup, sha256_file, verify_backup,
};

fn source_with_data() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL);
         INSERT INTO items (code) VALUES ('MBRK CT100 01'), ('TPST RE205 02');
         PRAGMA user_version = 3;",
    )
    .unwrap();
    conn
}

#[test]
fn backup_creates_file_and_passes_integrity_check() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let dest = dir.path().join("shop.db");

    let manifest = create_backup(&src, &dest, 3, 3, BackupPace::Online, "0.1.0").unwrap();

    assert!(dest.exists(), "backup file must exist");
    assert_eq!(manifest.integrity_check, "ok");
    assert_eq!(manifest.from_schema_version, 3);
    assert_eq!(manifest.to_schema_version, 3);

    // Re-open the copy and check it holds the source's data.
    let copy = Connection::open(&dest).unwrap();
    let count: i64 = copy
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(integrity_check(&copy).unwrap(), "ok");
}

#[test]
fn manifest_sha_matches_backup_file() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let dest = dir.path().join("shop.db");

    let manifest = create_backup(&src, &dest, 3, 3, BackupPace::Online, "0.1.0").unwrap();

    let file_sha = sha256_file(&dest).unwrap();
    assert_eq!(manifest.sha256, file_sha);

    // The sidecar manifest round-trips and matches.
    let reloaded = BackupManifest::read_sidecar(&dest).unwrap().unwrap();
    assert_eq!(reloaded, manifest);
}

#[test]
fn verify_backup_reports_mismatch_when_file_changes() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let dest = dir.path().join("shop.db");

    create_backup(&src, &dest, 3, 3, BackupPace::Online, "0.1.0").unwrap();
    assert!(verify_backup(&dest).is_ok());

    // Tamper with the file: the manifest sha no longer matches.
    let conn = Connection::open(&dest).unwrap();
    conn.execute_batch("INSERT INTO items (code) VALUES ('TAMPER');")
        .unwrap();
    drop(conn);

    assert!(verify_backup(&dest).is_err());
}

#[test]
fn restore_copies_backup_back_onto_target() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("shop.bmbak");
    let restore_target = dir.path().join("shop_restored.db");

    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();

    restore_backup(&backup_path, &restore_target).unwrap();

    assert!(restore_target.exists());
    let restored = Connection::open(&restore_target).unwrap();
    let count: i64 = restored
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(integrity_check(&restored).unwrap(), "ok");
}

fn count_items(path: &std::path::Path) -> i64 {
    let conn = Connection::open(path).unwrap();
    conn.query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap()
}

/// M3: a stale `-wal` left next to the target (another connection never
/// checkpointed, or the app crashed) must not be replayed onto the restored file.
#[test]
fn f20_fr_006_restore_removes_stale_wal_and_shm() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("shop.db");
    let backup_path = dir.path().join("pre.db");

    // A WAL database with two rows, backed up.
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL);
             INSERT INTO items (code) VALUES ('A'), ('B');",
        )
        .unwrap();
        create_backup(&conn, &backup_path, 1, 2, BackupPace::Fast, "0.1.0").unwrap();
    }

    // More rows written to the WAL only; snapshot the -wal/-shm files while the
    // connection is open (before the close-time checkpoint deletes them).
    let wal = dir.path().join("shop.db-wal");
    let shm = dir.path().join("shop.db-shm");
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA wal_autocheckpoint = 0;
             INSERT INTO items (code) VALUES ('C'), ('D'), ('E');",
        )
        .unwrap();
        std::fs::copy(&wal, dir.path().join("stale-wal")).unwrap();
        std::fs::copy(&shm, dir.path().join("stale-shm")).unwrap();
    }
    // Simulate an unclean shutdown: the stale log files are back on disk.
    std::fs::copy(dir.path().join("stale-wal"), &wal).unwrap();
    std::fs::copy(dir.path().join("stale-shm"), &shm).unwrap();

    restore_backup(&backup_path, &db_path).unwrap();

    assert!(!wal.exists(), "stale -wal must be removed");
    assert!(!shm.exists(), "stale -shm must be removed");
    assert!(!dir.path().join("shop.db.restore-tmp").exists());
    assert_eq!(count_items(&db_path), 2, "only the backup's rows survive");
    let conn = Connection::open(&db_path).unwrap();
    assert_eq!(integrity_check(&conn).unwrap(), "ok");
}

#[test]
fn f20_fr_006_restore_refuses_tampered_backup_and_keeps_target() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("pre.db");
    let target = dir.path().join("shop.db");

    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();
    {
        let conn = Connection::open(&target).unwrap();
        conn.execute_batch(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL);
             INSERT INTO items (code) VALUES ('ONLY');",
        )
        .unwrap();
    }
    {
        let conn = Connection::open(&backup_path).unwrap();
        conn.execute_batch("INSERT INTO items (code) VALUES ('TAMPER');")
            .unwrap();
    }

    assert!(restore_backup(&backup_path, &target).is_err());
    assert_eq!(count_items(&target), 1, "target untouched");
}

/// M1: a copy that fails `PRAGMA integrity_check` is an error, not an `Ok`
/// manifest with a bad result inside.
#[test]
fn nfr_rel_006_backup_of_corrupt_source_fails() {
    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("corrupt.db");
    {
        let conn = Connection::open(&src_path).unwrap();
        conn.execute_batch(
            "PRAGMA page_size = 4096;
             CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL);
             CREATE INDEX idx_items_code ON items(code);",
        )
        .unwrap();
        conn.execute_batch(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
             INSERT INTO items (code) SELECT printf('CODE%06d', i) FROM n;",
        )
        .unwrap();
    }
    // Scribble over a page in the middle of the file.
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(&src_path)
            .unwrap();
        f.seek(SeekFrom::Start(4096 * 6 + 100)).unwrap();
        f.write_all(&[0x5a; 512]).unwrap();
    }

    let src = Connection::open(&src_path).unwrap();
    let dest = dir.path().join("backup.db");
    let result = create_backup(&src, &dest, 1, 1, BackupPace::Fast, "0.1.0");
    assert!(result.is_err(), "corrupt copy must not produce a manifest");
    assert!(!dest.exists());
    assert!(!BackupManifest::sidecar_path(&dest).exists());
}

/// A WAL database with `rows` items whose `-wal` and `-shm` are copied aside
/// while the connection is still open (before the close-time checkpoint deletes
/// them). Returns the copies' paths.
fn wal_leftovers(dir: &std::path::Path, rows: &[&str]) -> (std::path::PathBuf, std::path::PathBuf) {
    let db = dir.join("other.db");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA wal_autocheckpoint = 0;
         CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL);",
    )
    .unwrap();
    for code in rows {
        conn.execute("INSERT INTO items (code) VALUES (?1)", [code])
            .unwrap();
    }
    let wal = dir.join("stale-wal");
    let shm = dir.join("stale-shm");
    std::fs::copy(dir.join("other.db-wal"), &wal).unwrap();
    std::fs::copy(dir.join("other.db-shm"), &shm).unwrap();
    (wal, shm)
}

/// A stale `-wal` left next to a backup *destination* must not be replayed onto
/// the new copy.
#[test]
fn f20_fr_001_backup_ignores_stale_wal_next_to_destination() {
    let dir = tempfile::tempdir().unwrap();
    let (wal, shm) = wal_leftovers(dir.path(), &["GHOST-1", "GHOST-2"]);
    let dest = dir.path().join("shop.db");
    std::fs::copy(&wal, dir.path().join("shop.db-wal")).unwrap();
    std::fs::copy(&shm, dir.path().join("shop.db-shm")).unwrap();

    let src = source_with_data();
    create_backup(&src, &dest, 3, 3, BackupPace::Fast, "0.1.0").unwrap();

    assert!(
        !dir.path().join("shop.db-wal").exists(),
        "stale wal removed"
    );
    assert_eq!(count_items(&dest), 2, "only the source's rows");
    let conn = Connection::open(&dest).unwrap();
    let ghosts: i64 = conn
        .query_row(
            "SELECT count(*) FROM items WHERE code LIKE 'GHOST%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ghosts, 0);
}

/// Re-backing up over an earlier backup replaces its manifest: the sidecar
/// describes the new file, never the old one.
#[test]
fn f20_fr_001_rebackup_replaces_leftover_manifest_sidecar() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("shop.bmbak");
    let src = source_with_data();
    let first = create_backup(&src, &dest, 3, 3, BackupPace::Fast, "0.1.0").unwrap();

    src.execute_batch("INSERT INTO items (code) VALUES ('THIRD');")
        .unwrap();
    let second = create_backup(&src, &dest, 3, 3, BackupPace::Fast, "0.1.0").unwrap();

    assert_ne!(first.sha256, second.sha256);
    let reloaded = BackupManifest::read_sidecar(&dest).unwrap().unwrap();
    assert_eq!(reloaded, second);
    assert_eq!(reloaded.sha256, sha256_file(&dest).unwrap());
    assert!(verify_backup(&dest).is_ok());
    assert_eq!(count_items(&dest), 3);
}

/// A backup whose manifest is missing still restores when it is intact; a
/// backup that fails the integrity check leaves no `.restore-tmp` behind and
/// the target untouched.
#[test]
fn f20_fr_006_failed_integrity_check_removes_restore_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("pre.db");
    let target = dir.path().join("shop.db");
    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();
    // Remove the manifest so the SHA check is skipped, then damage a page.
    std::fs::remove_file(BackupManifest::sidecar_path(&backup_path)).unwrap();
    {
        let conn = Connection::open(&target).unwrap();
        conn.execute_batch("CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL); INSERT INTO items (code) VALUES ('ONLY');")
            .unwrap();
    }
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(&backup_path)
            .unwrap();
        // Overwrite the schema page header so the file no longer parses.
        f.seek(SeekFrom::Start(0)).unwrap();
        f.write_all(&[0xff; 100]).unwrap();
    }

    assert!(restore_backup(&backup_path, &target).is_err());
    assert!(!dir.path().join("shop.db.restore-tmp").exists());
    assert!(!dir.path().join("shop.db.restore-tmp-wal").exists());
    assert!(!dir.path().join("shop.db.restore-tmp-shm").exists());
    assert_eq!(count_items(&target), 1, "target untouched");
    assert!(!dir.path().join("shop.db.restore-bak").exists());
}

/// A backup file that is read-only (for example copied from a read-only medium)
/// restores normally, and the restored file is writable.
#[test]
fn f20_fr_006_restore_from_read_only_backup() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("pre.db");
    let target = dir.path().join("shop.db");
    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();
    let mut perms = std::fs::metadata(&backup_path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&backup_path, perms).unwrap();

    restore_backup(&backup_path, &target).unwrap();

    assert_eq!(count_items(&target), 2);
    assert!(!dir.path().join("shop.db.restore-tmp").exists());
    let conn = Connection::open(&target).unwrap();
    conn.execute_batch("INSERT INTO items (code) VALUES ('AFTER');")
        .unwrap();
    assert_eq!(count_items(&target), 3);
}

/// Restoring over a target that holds a stale `-wal`/`-shm`/`-journal` from a
/// different database: the old sidecars are gone and the restored data is intact.
#[test]
fn f20_fr_006_restore_over_existing_stale_sidecars_keeps_backup_rows() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("pre.db");
    let target = dir.path().join("shop.db");
    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();
    let (wal, _shm) = wal_leftovers(dir.path(), &["STALE"]);
    std::fs::copy(&wal, dir.path().join("shop.db-wal")).unwrap();
    std::fs::write(dir.path().join("shop.db-journal"), b"junk").unwrap();
    std::fs::write(&target, b"not a database").unwrap();

    restore_backup(&backup_path, &target).unwrap();

    assert_eq!(count_items(&target), 2);
    assert!(!dir.path().join("shop.db-wal").exists());
    assert!(!dir.path().join("shop.db-journal").exists());
    assert!(!dir.path().join("shop.db.restore-bak").exists());
    assert!(!dir.path().join("shop.db-wal.restore-bak").exists());
}

/// Windows: a read-only target (and a read-only backup) is replaced, not refused.
#[cfg(windows)]
#[test]
fn f20_fr_006_restore_over_read_only_target_on_windows() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("pre.db");
    let target = dir.path().join("shop.db");
    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();
    std::fs::write(&target, b"old").unwrap();
    let mut perms = std::fs::metadata(&target).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&target, perms).unwrap();

    restore_backup(&backup_path, &target).unwrap();

    assert_eq!(count_items(&target), 2);
}

/// F20-FR-006: the target file is never moved away before its replacement is
/// in place. When the final rename fails, the target's sidecars are put back
/// where they were, no `.restore-bak` is left, and the temp file is removed.
/// The target here is a non-empty directory, so the file rename cannot replace it.
#[test]
fn f20_fr_006_failed_replace_puts_sidecars_back_and_keeps_target() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("pre.db");
    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();

    let target = dir.path().join("shop.db");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"x").unwrap();
    let wal = dir.path().join("shop.db-wal");
    std::fs::write(&wal, b"wal-bytes").unwrap();

    assert!(restore_backup(&backup_path, &target).is_err());

    assert!(target.is_dir(), "the target is untouched");
    assert!(target.join("keep.txt").exists());
    assert_eq!(
        std::fs::read(&wal).unwrap(),
        b"wal-bytes",
        "sidecar put back"
    );
    assert!(!dir.path().join("shop.db-wal.restore-bak").exists());
    assert!(!dir.path().join("shop.db.restore-tmp").exists());
}

/// F20-FR-006: a successful restore leaves `dest_path` as a database file at
/// every step, so the target always exists afterwards and no `.restore-bak`
/// remains, even when the target had a live `-wal`.
#[test]
fn f20_fr_006_successful_restore_leaves_database_file_and_no_restore_bak() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup_path = dir.path().join("pre.db");
    let target = dir.path().join("shop.db");
    create_backup(&src, &backup_path, 3, 3, BackupPace::Fast, "0.1.0").unwrap();
    std::fs::write(&target, b"old database bytes").unwrap();
    std::fs::write(dir.path().join("shop.db-wal"), b"stale").unwrap();

    restore_backup(&backup_path, &target).unwrap();

    assert_eq!(count_items(&target), 2);
    assert!(!dir.path().join("shop.db-wal").exists());
    assert!(!dir.path().join("shop.db-wal.restore-bak").exists());
    assert!(!dir.path().join("shop.db.restore-bak").exists());
}

#[test]
fn f20_ac_001_manifest_records_row_counts_and_app_version() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let dest = dir.path().join("shop.bmbak");
    let manifest = create_backup(&src, &dest, 3, 3, BackupPace::Online, "0.1.0").unwrap();

    assert_eq!(manifest.app_version, "0.1.0");
    assert_eq!(manifest.row_counts.get("items"), Some(&2));
    let read = BackupManifest::read_sidecar(&dest).unwrap().unwrap();
    assert_eq!(read.row_counts.get("items"), Some(&2));
}

#[test]
fn f20_fr_002_verify_reports_a_row_count_that_no_longer_matches_the_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let dest = dir.path().join("shop.bmbak");
    create_backup(&src, &dest, 3, 3, BackupPace::Online, "0.1.0").unwrap();

    // Change the recorded count in the sidecar; the file itself still matches its SHA-256.
    let sidecar = BackupManifest::sidecar_path(&dest);
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&sidecar).unwrap()).unwrap();
    json["row_counts"]["items"] = serde_json::json!(5);
    std::fs::write(&sidecar, serde_json::to_string_pretty(&json).unwrap()).unwrap();

    let err = verify_backup(&dest).unwrap_err();
    assert!(
        matches!(
            err,
            sl_infra_backup::BackupError::RowCountMismatch { ref table, expected: 5, actual: 2 }
                if table == "items"
        ),
        "{err:?}"
    );
}

#[test]
fn f20_fr_004_copy_to_folder_copies_file_and_sidecar_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup = dir.path().join("shop_20261215_1000.bmbak");
    create_backup(&src, &backup, 3, 3, BackupPace::Online, "0.1.0").unwrap();
    let folder = dir.path().join("usb");

    let copied = sl_infra_backup::copy_backup_to_folder(&backup, &folder).unwrap();
    assert!(copied.exists());
    assert!(BackupManifest::sidecar_path(&copied).exists());
    assert_eq!(
        sha256_file(&copied).unwrap(),
        sha256_file(&backup).unwrap(),
        "the copy must match the original"
    );
    assert!(
        sl_infra_backup::copy_backup_to_folder(&backup, &folder).is_err(),
        "an existing copy is never overwritten"
    );
}

#[test]
fn f20_fr_003_remove_backup_files_removes_the_file_and_its_sidecar() {
    let dir = tempfile::tempdir().unwrap();
    let src = source_with_data();
    let backup = dir.path().join("old.bmbak");
    create_backup(&src, &backup, 3, 3, BackupPace::Online, "0.1.0").unwrap();

    sl_infra_backup::remove_backup_files(&backup).unwrap();
    assert!(!backup.exists());
    assert!(!BackupManifest::sidecar_path(&backup).exists());
    // A second removal of missing files is not an error.
    sl_infra_backup::remove_backup_files(&backup).unwrap();
}

#[test]
fn f20_fr_001_a_backup_of_a_wal_database_is_one_file_with_no_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    let live = dir.path().join("live.db");
    {
        let conn = Connection::open(&live).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.execute_batch(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL);
             INSERT INTO items (code) VALUES ('MBRK CT100 01');
             PRAGMA user_version = 3;",
        )
        .unwrap();
        let dest = dir.path().join("shop.bmbak");
        create_backup(&conn, &dest, 3, 3, BackupPace::Online, "0.1.0").unwrap();
        verify_backup(&dest).unwrap();
        assert!(
            !dir.path().join("shop.bmbak-wal").exists(),
            "no -wal next to the backup"
        );
        assert!(
            !dir.path().join("shop.bmbak-shm").exists(),
            "no -shm next to the backup"
        );
    }
}
