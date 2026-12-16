//! F20 backups at service level: an online copy with its manifest (F20-FR-001), the
//! history (`backup_runs`), verification (F20-FR-002), a failed copy recorded as a
//! failed run, the permission, and the audit trail. Files live in a temporary folder,
//! and the clock is fixed, so the file names are deterministic.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;

use sl_app::ports::{BackupCheck, BackupCopy, BackupFiles};
use sl_app::{App, AppDeps, AppError, Ctx};
use sl_contract::ErrorCode;
use sl_contract::common::Empty;
use sl_contract::dto::{BackupKind, BackupVerifyRequest};
use sl_infra_sqlite::SqliteStore;
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp, assert_integrity};

fn owner(t: &TestApp) -> Ctx {
    let (ctx, _) = t.setup_owner();
    ctx
}

fn audit_count(t: &TestApp, action: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = ?1",
            [action],
            |r| r.get(0),
        )
    })
}

/// The one backup file in the folder that ends with `.bmbak` and has a manifest.
fn backup_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bmbak"))
        .collect();
    files.sort();
    files
}

#[test]
fn f20_fr_001_backup_run_writes_a_verified_copy_with_manifest_history_and_audit() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let res = t.app.backup_run(&ctx, Empty {}).unwrap();

    assert!(res.info.ok);
    assert!(res.info.verified);
    assert_eq!(res.info.kind, BackupKind::Manual);
    assert_eq!(res.warning, None);
    // START is 04:30 UTC, which is 10:00 in Colombo (F20-FR-001 names files in local time).
    assert_eq!(
        res.info.file_name.as_deref(),
        Some("shop_20261215_1000.bmbak")
    );
    assert!(res.info.size_bytes > 0);
    assert_eq!(
        res.info.targets,
        vec![t.backups_dir().to_string_lossy().into_owned()]
    );

    let files = backup_files(&t.backups_dir());
    assert_eq!(files.len(), 1, "one backup file");
    let manifest_path = PathBuf::from(format!("{}.manifest.json", files[0].display()));
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    assert_eq!(
        manifest["sha256"].as_str(),
        res.info.sha256.as_deref(),
        "the manifest and the history agree on the SHA-256"
    );
    assert_eq!(manifest["integrity_check"], "ok");

    // The copy opens on its own and holds the live data.
    let copy = rusqlite::Connection::open_with_flags(
        &files[0],
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let users: i64 = copy
        .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
        .unwrap();
    let live: i64 = t.sql(|c| c.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)));
    assert_eq!(users, live);

    let list = t.app.backup_list(&ctx, Empty {}).unwrap();
    assert_eq!(list.backups.len(), 1);
    assert_eq!(list.backups[0].id, res.info.id);
    assert_eq!(audit_count(&t, "backup.created"), 1);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f20_fr_001_two_backups_in_one_minute_are_two_files_and_list_newest_first() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let first = t.app.backup_run(&ctx, Empty {}).unwrap().info;
    let second = t.app.backup_run(&ctx, Empty {}).unwrap().info;
    assert_ne!(
        first.file_name, second.file_name,
        "no backup file is overwritten"
    );
    assert_eq!(
        second.file_name.as_deref(),
        Some("shop_20261215_1000_2.bmbak")
    );
    assert_eq!(backup_files(&t.backups_dir()).len(), 2);

    let list = t.app.backup_list(&ctx, Empty {}).unwrap().backups;
    assert_eq!(
        list.iter().map(|b| b.id).collect::<Vec<_>>(),
        vec![second.id, first.id],
        "newest first"
    );
}

#[test]
fn f20_fr_002_verify_passes_then_a_changed_file_fails_with_the_reason() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = t.app.backup_run(&ctx, Empty {}).unwrap().info;

    let ok = t
        .app
        .backup_verify(&ctx, BackupVerifyRequest { id: info.id })
        .unwrap();
    assert!(ok.verified);
    assert_eq!(ok.error, None);

    // Change the file after the backup was taken: the SHA-256 no longer matches.
    let file = backup_files(&t.backups_dir()).remove(0);
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap()
        .write_all(b"tampered")
        .unwrap();
    let bad = t
        .app
        .backup_verify(&ctx, BackupVerifyRequest { id: info.id })
        .unwrap();
    assert!(!bad.verified);
    assert!(!bad.ok, "a failed check leaves the backup not ok");
    assert!(
        bad.error
            .as_deref()
            .is_some_and(|e| e.contains("sha256 mismatch"))
    );
    assert_eq!(audit_count(&t, "backup.verified"), 2);
}

#[test]
fn f20_fr_002_verify_of_a_missing_file_says_so() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = t.app.backup_run(&ctx, Empty {}).unwrap().info;
    std::fs::remove_file(backup_files(&t.backups_dir()).remove(0)).unwrap();
    let res = t
        .app
        .backup_verify(&ctx, BackupVerifyRequest { id: info.id })
        .unwrap();
    assert!(!res.verified);
    assert_eq!(res.error.as_deref(), Some("The backup file is missing"));
}

#[test]
fn f20_fr_002_verify_of_an_unknown_backup_is_not_found() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let err = t
        .app
        .backup_verify(&ctx, BackupVerifyRequest { id: 999 })
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
}

#[test]
fn f20_fr_005_backup_needs_a_session() {
    let t = TestApp::new();
    let _ = owner(&t);
    let err = t.app.backup_list(&Ctx::anonymous(), Empty {}).unwrap_err();
    assert_eq!(err.code, ErrorCode::AuthRequired);
    let err = t.app.backup_run(&Ctx::anonymous(), Empty {}).unwrap_err();
    assert_eq!(err.code, ErrorCode::AuthRequired);
    assert!(backup_files(&t.backups_dir()).is_empty());
}

/// A copy that always fails (a full disk, say).
struct FailingFiles;

impl BackupFiles for FailingFiles {
    fn copy_live(&self, _dest: &std::path::Path) -> Result<BackupCopy, AppError> {
        Err(AppError::internal("the backup failed: disk full"))
    }
    fn check_file(&self, _path: &std::path::Path) -> Result<BackupCheck, AppError> {
        Ok(BackupCheck {
            sha256: None,
            size: None,
            problem: Some("unused".into()),
        })
    }
}

#[test]
fn f20_fr_005_a_failed_copy_is_recorded_as_a_failed_run_and_reported() {
    let t = TestApp::new();
    let _ = owner(&t);
    // A second App on the same database, whose copies fail; it has its own sessions.
    let app = App::new(AppDeps {
        store: Arc::new(SqliteStore::from_shared(t.db.clone())),
        clock: t.clock.clone(),
        ids: Arc::new(sl_testkit::SeqIds::default()),
        hasher: Arc::new(sl_infra_sqlite::Argon2Hasher),
        renderer: Arc::new(sl_infra_print::PrintRenderer),
        print_sink: t.sink.clone(),
        backups: Arc::new(FailingFiles),
        backups_dir: t.backups_dir(),
        app_version: "test".into(),
    })
    .unwrap();
    let session = app
        .auth_login(
            &Ctx::anonymous(),
            sl_contract::dto::LoginRequest {
                user_code: OWNER_CODE.into(),
                secret: OWNER_PASSWORD.into(),
            },
        )
        .unwrap();
    let ctx = Ctx::with_token(session.token.clone());

    let err = app.backup_run(&ctx, Empty {}).unwrap_err();
    assert!(err.message.contains("disk full"));
    let history = app.backup_list(&ctx, Empty {}).unwrap().backups;
    assert_eq!(history.len(), 1);
    assert!(!history[0].ok);
    assert!(!history[0].verified);
    assert_eq!(history[0].file_name, None);
    assert!(history[0].error.as_deref().unwrap().contains("disk full"));
    assert_eq!(audit_count(&t, "backup.failed"), 1);
    assert!(backup_files(&t.backups_dir()).is_empty());
}
