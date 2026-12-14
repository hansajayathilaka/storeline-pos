//! Tests for the online backup, manifest, verify and restore helpers.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use sl_infra_backup::manifest::BackupManifest;
use sl_infra_backup::{create_backup, integrity_check, restore_backup, sha256_file, verify_backup};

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

    let manifest = create_backup(&src, &dest, 3, 3).unwrap();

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

    let manifest = create_backup(&src, &dest, 3, 3).unwrap();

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

    create_backup(&src, &dest, 3, 3).unwrap();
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

    create_backup(&src, &backup_path, 3, 3).unwrap();

    restore_backup(&backup_path, &restore_target).unwrap();

    assert!(restore_target.exists());
    let restored = Connection::open(&restore_target).unwrap();
    let count: i64 = restored
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(integrity_check(&restored).unwrap(), "ok");
}
