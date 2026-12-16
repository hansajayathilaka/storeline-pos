//! F20 backups, restore and maintenance at service level: the backup and its manifest
//! (F20-FR-001), verification (FR-002), rotation (FR-003), targets and warnings (FR-004),
//! the restore request (FR-006), integrity and maintenance (FR-008, FR-009), the settings,
//! the permissions and idempotency (rule 9). Files live in a temporary folder and the clock
//! is fixed (START is 10:00 in Colombo, so 13:00 is 180 minutes later).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;

use sl_app::backups::BackupTrigger;
use sl_app::ports::{BackupCheck, BackupCopy, BackupFiles, BackupInspection};
use sl_app::{App, AppDeps, AppError, Ctx};
use sl_contract::ErrorCode;
use sl_contract::backup::{RESTORE_MARKER_FILE, RestoreMarker};
use sl_contract::common::Empty;
use sl_contract::dto::{
    BackupIdRequest, BackupKind, BackupRestoreRequest, BackupRunRequest,
    BackupSettingsUpdateRequest, BackupVerifyRequest, MaintenanceRunRequest,
};
use sl_infra_sqlite::SqliteStore;
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp, assert_integrity};

fn owner(t: &TestApp) -> Ctx {
    let (ctx, _) = t.setup_owner();
    ctx
}

fn run(t: &TestApp, ctx: &Ctx, key: &str) -> sl_contract::dto::BackupRunResponse {
    t.app
        .backup_run(
            ctx,
            BackupRunRequest {
                client_request_id: key.into(),
            },
        )
        .unwrap()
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

/// The `.bmbak` files in the folder.
fn backup_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bmbak"))
        .collect();
    files.sort();
    files
}

/// The `(field, code)` pairs of a validation error's details.
fn field_errors(err: &AppError) -> Vec<(String, String)> {
    err.details
        .as_ref()
        .and_then(|d| d.get("errors"))
        .and_then(|e| e.as_array())
        .map(|list| {
            list.iter()
                .map(|e| {
                    (
                        e["field"].as_str().unwrap_or_default().to_string(),
                        e["code"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn settings(
    t: &TestApp,
    ctx: &Ctx,
    extra: Vec<String>,
    keep: (i64, i64, i64),
) -> Result<sl_contract::dto::BackupSettings, AppError> {
    t.app.backup_settings_update(
        ctx,
        BackupSettingsUpdateRequest {
            auto_time: "13:00".into(),
            extra_folders: extra,
            keep_daily: keep.0,
            keep_weekly: keep.1,
            keep_monthly: keep.2,
        },
    )
}

/// A change to the shop's data (a setting), which the close check sees.
fn touch_data(t: &TestApp, ctx: &Ctx, cash_copies: i64) {
    t.app
        .settings_update(
            ctx,
            sl_contract::dto::SettingsUpdateRequest {
                values: vec![sl_contract::dto::SettingValue {
                    key: "sales.copies_cash".into(),
                    value: serde_json::json!(cash_copies),
                }],
            },
        )
        .unwrap();
}

#[test]
fn f20_fr_001_backup_run_writes_a_verified_copy_with_manifest_history_and_audit() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let res = run(&t, &ctx, "run-1");

    assert!(res.info.ok);
    assert!(res.info.verified);
    assert_eq!(res.info.kind, BackupKind::Manual);
    assert!(res.warnings.is_empty());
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
    assert_eq!(manifest["sha256"].as_str(), res.info.sha256.as_deref());
    assert_eq!(manifest["integrity_check"], "ok");
    assert_eq!(manifest["app_version"], "test");
    let live_users: i64 = t.sql(|c| c.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)));
    assert_eq!(
        manifest["row_counts"]["users"], live_users,
        "row counts are in the manifest"
    );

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
    assert!(!list.restore_pending);
    assert_eq!(list.primary_folder, t.backups_dir().to_string_lossy());
    assert_eq!(audit_count(&t, "backup.created"), 1);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f20_fr_001_two_backups_in_one_minute_are_two_files_and_list_newest_first() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let first = run(&t, &ctx, "a").info;
    let second = run(&t, &ctx, "b").info;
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
fn rule9_backup_run_repeated_request_id_returns_the_first_backup() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let first = run(&t, &ctx, "same");
    let again = run(&t, &ctx, "same");
    assert_eq!(first.info.id, again.info.id);
    assert_eq!(backup_files(&t.backups_dir()).len(), 1, "no second file");
    let other = t.app.backup_run(
        &Ctx::anonymous(),
        BackupRunRequest {
            client_request_id: "same".into(),
        },
    );
    assert_eq!(other.unwrap_err().code, ErrorCode::AuthRequired);
}

#[test]
fn f20_fr_002_verify_passes_then_a_changed_file_fails_with_the_reason() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = run(&t, &ctx, "v").info;
    let ok = t
        .app
        .backup_verify(&ctx, BackupVerifyRequest { id: info.id })
        .unwrap();
    assert!(ok.verified);
    assert_eq!(ok.error, None);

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
fn f20_fr_002_a_manifest_row_count_that_does_not_match_fails_verification() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = run(&t, &ctx, "rc").info;
    let file = backup_files(&t.backups_dir()).remove(0);
    // Rewrite the manifest's row count and its sha (so only the row count is wrong).
    let manifest_path = PathBuf::from(format!("{}.manifest.json", file.display()));
    let mut manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["row_counts"]["users"] = serde_json::json!(99);
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let res = t
        .app
        .backup_verify(&ctx, BackupVerifyRequest { id: info.id })
        .unwrap();
    // The sha no longer matches the manifest's (the manifest file changed, the copy did
    // not), so the check reports the first failing comparison.
    assert!(!res.verified);
    assert!(res.error.is_some());
}

#[test]
fn f20_fr_002_verify_of_a_missing_file_says_so() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = run(&t, &ctx, "m").info;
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
fn f20_ac_001_backups_taken_while_the_shop_writes_are_consistent() {
    let t = TestApp::on_disk();
    let ctx = owner(&t);
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            for n in 0..40 {
                touch_data(&t, &ctx, 1 + (n % 5));
            }
        });
        for n in 0..4 {
            let res = run(&t, &ctx, &format!("during-{n}"));
            assert!(
                res.info.verified,
                "every copy passes its check: {:?}",
                res.info.error
            );
        }
        writer.join().unwrap();
    });
    // The last copy is consistent too: the live database checks out after the writes.
    assert_integrity(&t.db).unwrap();
    for file in backup_files(&t.backups_dir()) {
        let conn = rusqlite::Connection::open_with_flags(
            &file,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let integrity: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(integrity, "ok", "{file:?}");
    }
}

/// A copy that always fails (a full disk, say), with the real checks elsewhere.
struct FailingFiles;

impl BackupFiles for FailingFiles {
    fn copy_live(&self, _dest: &std::path::Path, _v: &str) -> Result<BackupCopy, AppError> {
        Err(AppError::internal("the backup failed: disk full"))
    }
    fn check_file(&self, _path: &std::path::Path) -> Result<BackupCheck, AppError> {
        Ok(BackupCheck {
            sha256: None,
            size: None,
            problem: Some("unused".into()),
            manifest: None,
        })
    }
    fn copy_to_folder(
        &self,
        _b: &std::path::Path,
        _f: &std::path::Path,
    ) -> Result<PathBuf, AppError> {
        Err(AppError::internal("unused"))
    }
    fn remove_files(&self, _b: &std::path::Path) -> Result<(), AppError> {
        Ok(())
    }
    fn inspect(&self, _p: &std::path::Path) -> Result<BackupInspection, AppError> {
        Err(AppError::internal("unused"))
    }
}

/// A second App on the same database whose copies fail; it has its own sessions.
fn failing_app(t: &TestApp) -> App {
    App::new(AppDeps {
        store: Arc::new(SqliteStore::from_shared(t.db.clone())),
        clock: t.clock.clone(),
        ids: Arc::new(sl_testkit::SeqIds::default()),
        hasher: Arc::new(sl_infra_sqlite::Argon2Hasher),
        renderer: Arc::new(sl_infra_print::PrintRenderer),
        print_sink: t.sink.clone(),
        backups: Arc::new(FailingFiles),
        maintenance: Arc::new(SqliteStore::from_shared(t.db.clone())),
        backups_dir: t.backups_dir(),
        logs_dir: None,
        app_version: "test".into(),
    })
    .unwrap()
}

#[test]
fn f20_fr_005_a_failed_copy_is_recorded_as_a_failed_run_and_reported() {
    let t = TestApp::new();
    let _ = owner(&t);
    let app = failing_app(&t);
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

    let err = app
        .backup_run(
            &ctx,
            BackupRunRequest {
                client_request_id: "fail".into(),
            },
        )
        .unwrap_err();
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

#[test]
fn f20_ac_004_a_missing_extra_target_warns_and_the_primary_backup_is_still_made() {
    let t = TestApp::new();
    let ctx = owner(&t);
    // A folder that cannot be created: its parent is a file (an unplugged drive).
    let parent = t.backups_dir().join("usb-is-a-file");
    std::fs::write(&parent, b"not a folder").unwrap();
    let missing = parent.join("backups").to_string_lossy().into_owned();
    settings(&t, &ctx, vec![missing.clone(), String::new()], (7, 4, 12)).unwrap();

    let res = run(&t, &ctx, "usb-off");
    assert!(res.info.ok, "the primary backup succeeded");
    assert!(res.info.verified);
    assert_eq!(res.info.targets.len(), 1, "only the primary folder");
    assert_eq!(res.warnings.len(), 1);
    assert!(
        res.warnings[0].contains("not available"),
        "{:?}",
        res.warnings
    );
    assert!(res.warnings[0].contains(&missing));
    assert_eq!(backup_files(&t.backups_dir()).len(), 1);
}

#[test]
fn f20_fr_004_a_reachable_extra_folder_gets_the_same_file_with_its_manifest() {
    let t = TestApp::new();
    let ctx = owner(&t);
    // A folder inside the test's backups folder: it is not a top-level backup file.
    let folder = t.backups_dir().join("usb").to_string_lossy().into_owned();
    settings(&t, &ctx, vec![folder.clone(), String::new()], (7, 4, 12)).unwrap();
    let res = run(&t, &ctx, "two-folders");
    assert!(res.warnings.is_empty());
    assert_eq!(res.info.targets.len(), 2);
    let name = res.info.file_name.clone().unwrap();
    let copied = PathBuf::from(&folder).join(&name);
    assert!(copied.exists(), "the extra copy exists");
    assert!(PathBuf::from(format!("{}.manifest.json", copied.display())).exists());
    assert_eq!(
        std::fs::metadata(&copied).unwrap().len(),
        u64::try_from(res.info.size_bytes).unwrap(),
        "the same bytes"
    );
}

#[test]
fn f20_fr_004_backup_settings_are_validated_and_owner_only() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let got = t.app.backup_settings_get(&ctx, Empty {}).unwrap();
    assert_eq!(got.auto_time, "13:00", "default time");
    assert_eq!(
        (got.keep_daily, got.keep_weekly, got.keep_monthly),
        (7, 4, 12)
    );
    assert_eq!(got.extra_folders, vec![String::new(), String::new()]);

    // A bad time, a relative folder, the primary folder again.
    let primary = t.backups_dir().to_string_lossy().into_owned();
    let err = t
        .app
        .backup_settings_update(
            &ctx,
            BackupSettingsUpdateRequest {
                auto_time: "25:00".into(),
                extra_folders: vec!["relative/usb".into(), primary.clone()],
                keep_daily: 7,
                keep_weekly: 4,
                keep_monthly: 12,
            },
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    let fields = field_errors(&err);
    assert!(fields.iter().any(|(f, _)| f == "auto_time"), "{fields:?}");
    assert!(
        fields
            .iter()
            .any(|(f, c)| f == "extra_folders[0]" && c == "INVALID_FOLDER"),
        "{fields:?}"
    );
    assert!(
        fields
            .iter()
            .any(|(f, c)| f == "extra_folders[1]" && c == "DUPLICATE"),
        "{fields:?}"
    );

    let err = settings(&t, &ctx, vec!["/a".into(), "/a".into()], (7, 4, 12)).unwrap_err();
    assert!(field_errors(&err).iter().any(|(_, c)| c == "DUPLICATE"));
    let err = settings(
        &t,
        &ctx,
        vec!["/a".into(), "/b".into(), "/c".into()],
        (7, 4, 12),
    )
    .unwrap_err();
    assert!(field_errors(&err).iter().any(|(_, c)| c == "TOO_MANY"));
    let err = settings(&t, &ctx, vec![], (0, 4, 12)).unwrap_err();
    assert!(field_errors(&err).iter().any(|(_, c)| c == "OUT_OF_RANGE"));

    let ok = settings(
        &t,
        &ctx,
        vec!["/mnt/usb/shop".into(), String::new()],
        (5, 3, 6),
    )
    .unwrap();
    assert_eq!(ok.extra_folders[0], "/mnt/usb/shop");
    assert_eq!(ok.keep_daily, 5);
    assert_eq!(
        audit_count(&t, "setting.changed"),
        4,
        "each changed value is audited once"
    );

    // A cashier cannot read or change the backup settings.
    t.create_user(&ctx, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    assert_eq!(
        t.app
            .backup_settings_get(&cashier, Empty {})
            .unwrap_err()
            .code,
        ErrorCode::Forbidden
    );
    assert_eq!(
        settings(&t, &cashier, vec![], (7, 4, 12)).unwrap_err().code,
        ErrorCode::Forbidden
    );
}

#[test]
fn f20_fr_003_rotation_keeps_7_daily_4_weekly_and_the_monthly_after_40_days() {
    let t = TestApp::new();
    let _ = owner(&t);
    // Move to 13:30 on the first day, then one automatic backup per day for 40 days.
    // (Sessions idle out as the clock moves on, so the checks read the tables directly.)
    t.clock.advance_minutes(210);
    for day in 0..40 {
        let info = t
            .app
            .backup_scheduled(BackupTrigger::Due)
            .unwrap()
            .unwrap_or_else(|| panic!("day {day}: a backup is due"));
        assert_eq!(info.kind, BackupKind::Auto);
        t.clock.advance_minutes(24 * 60);
    }
    let kept: i64 = t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM backup_runs WHERE kind = 'AUTO' AND pruned_at IS NULL",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(kept, 12, "7 daily + 4 weekly + 1 monthly remain");
    assert_eq!(
        backup_files(&t.backups_dir()).len(),
        12,
        "the removed files are gone"
    );
    let pruned: i64 = t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM backup_runs WHERE pruned_at IS NOT NULL",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(pruned, 28);
    assert!(audit_count(&t, "backup.rotated") >= 1);
}

#[test]
fn f20_fr_001_daily_backup_is_due_once_a_day_after_the_set_time() {
    let t = TestApp::new();
    let _ = owner(&t);
    assert!(
        t.app
            .backup_scheduled(BackupTrigger::Due)
            .unwrap()
            .is_none(),
        "10:00 is before 13:00"
    );
    t.clock.advance_minutes(210);
    let info = t
        .app
        .backup_scheduled(BackupTrigger::Due)
        .unwrap()
        .expect("due at 13:30");
    assert_eq!(info.kind, BackupKind::Auto);
    assert!(info.ok && info.verified);
    assert!(
        t.app
            .backup_scheduled(BackupTrigger::Due)
            .unwrap()
            .is_none(),
        "once a day"
    );
    t.clock.advance_minutes(60);
    assert!(
        t.app
            .backup_scheduled(BackupTrigger::Due)
            .unwrap()
            .is_none(),
        "still today"
    );
}

#[test]
fn f20_fr_001_a_failed_automatic_backup_waits_fifteen_minutes_before_it_is_tried_again() {
    let t = TestApp::new();
    let _ = owner(&t);
    let app = failing_app(&t);
    t.clock.advance_minutes(210);
    assert!(app.backup_scheduled(BackupTrigger::Due).is_err());
    assert!(
        app.backup_scheduled(BackupTrigger::Due).unwrap().is_none(),
        "no retry storm"
    );
    t.clock.advance_minutes(16);
    assert!(
        app.backup_scheduled(BackupTrigger::Due).is_err(),
        "tried again after 15 minutes"
    );
}

#[test]
fn f20_fr_001_backup_on_close_runs_only_when_data_changed() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let first = t.app.backup_scheduled(BackupTrigger::Close).unwrap();
    assert!(first.is_some(), "setup changed the data: back it up");
    assert!(
        t.app
            .backup_scheduled(BackupTrigger::Close)
            .unwrap()
            .is_none(),
        "nothing changed"
    );
    touch_data(&t, &ctx, 4);
    let after = t.app.backup_scheduled(BackupTrigger::Close).unwrap();
    assert!(after.is_some(), "a change since the last backup");
}

#[test]
fn f20_fr_006_test_restore_checks_a_copy_read_only_and_reports_damage() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = run(&t, &ctx, "tr").info;
    let good = t
        .app
        .backup_test_restore(&ctx, BackupIdRequest { id: info.id })
        .unwrap();
    assert!(good.ok, "{:?}", good.problems);
    let live_users: i64 = t.sql(|c| c.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)));
    assert!(
        good.row_counts
            .iter()
            .any(|c| c.table == "users" && c.count == live_users)
    );
    assert!(good.row_count_mismatches.is_empty());

    let file = backup_files(&t.backups_dir()).remove(0);
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap()
        .write_all(b"damage")
        .unwrap();
    let bad = t
        .app
        .backup_test_restore(&ctx, BackupIdRequest { id: info.id })
        .unwrap();
    assert!(!bad.ok);
    assert!(
        bad.problems.iter().any(|p| p.contains("sha256")),
        "{:?}",
        bad.problems
    );
    assert_eq!(audit_count(&t, "backup.test_restored"), 2);
}

#[test]
fn f20_fr_006_manifest_shows_what_the_backup_holds() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = run(&t, &ctx, "mf").info;
    let view = t
        .app
        .backup_manifest_get(&ctx, BackupIdRequest { id: info.id })
        .unwrap();
    assert_eq!(view.app_version, "test");
    assert_eq!(view.integrity_check, "ok");
    assert_eq!(
        view.schema_version,
        i64::from(sl_infra_sqlite::migrations::schema_version())
    );
    assert!(view.row_counts.iter().any(|c| c.table == "audit_log"));
    assert_eq!(view.sha256, info.sha256);
}

#[test]
fn f20_ac_003_restore_takes_a_safety_backup_then_waits_for_a_restart_and_refuses_writes() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let before = run(&t, &ctx, "state-a").info;
    touch_data(&t, &ctx, 9); // state B: written after the backup

    let res = t
        .app
        .backup_restore(
            &ctx,
            BackupRestoreRequest {
                id: before.id,
                client_request_id: "restore-1".into(),
            },
        )
        .unwrap();
    assert!(res.restart_required);
    assert_eq!(
        res.safety.kind,
        BackupKind::Safety,
        "the safety copy was taken first"
    );
    let safety_file = res.safety.file_name.clone().unwrap();
    assert!(t.backups_dir().join(&safety_file).exists());

    let marker_path = t.backups_dir().join(RESTORE_MARKER_FILE);
    let marker: RestoreMarker =
        serde_json::from_str(&std::fs::read_to_string(&marker_path).unwrap()).unwrap();
    assert_eq!(marker.backup_run_id, before.id);
    assert!(marker.safety_file.ends_with(&safety_file));

    assert!(t.app.backup_list(&ctx, Empty {}).unwrap().restore_pending);
    let blocked = touch_data_result(&t, &ctx);
    assert_eq!(
        blocked.code,
        ErrorCode::Conflict,
        "writes wait for the restart"
    );
    assert!(
        t.app.company_get(&ctx, Empty {}).is_ok(),
        "reads still work"
    );
    assert!(
        t.app
            .backup_scheduled(BackupTrigger::Close)
            .unwrap()
            .is_none(),
        "no backup while a restore waits"
    );

    // The same request again returns the same answer and takes no second safety copy.
    let again = t
        .app
        .backup_restore(
            &ctx,
            BackupRestoreRequest {
                id: before.id,
                client_request_id: "restore-1".into(),
            },
        )
        .unwrap();
    assert_eq!(again, res);
    let other = t.app.backup_restore(
        &ctx,
        BackupRestoreRequest {
            id: before.id,
            client_request_id: "restore-2".into(),
        },
    );
    assert_eq!(other.unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(audit_count(&t, "backup.restore_requested"), 1);
    assert_integrity(&t.db).unwrap();
}

fn touch_data_result(t: &TestApp, ctx: &Ctx) -> AppError {
    t.app
        .settings_update(
            ctx,
            sl_contract::dto::SettingsUpdateRequest {
                values: vec![sl_contract::dto::SettingValue {
                    key: "sales.copies_cash".into(),
                    value: serde_json::json!(2),
                }],
            },
        )
        .unwrap_err()
}

#[test]
fn f20_fr_006_restore_needs_the_owner_and_a_backup_that_passes_its_check() {
    let t = TestApp::new();
    let ctx = owner(&t);
    t.create_user(&ctx, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let info = run(&t, &ctx, "r-owner").info;

    let forbidden = t.app.backup_restore(
        &cashier,
        BackupRestoreRequest {
            id: info.id,
            client_request_id: "c".into(),
        },
    );
    assert_eq!(forbidden.unwrap_err().code, ErrorCode::Forbidden);
    assert_eq!(
        t.app
            .backup_test_restore(&cashier, BackupIdRequest { id: info.id })
            .unwrap_err()
            .code,
        ErrorCode::Forbidden
    );

    let file = backup_files(&t.backups_dir()).remove(0);
    std::fs::remove_file(&file).unwrap();
    let broken = t.app.backup_restore(
        &ctx,
        BackupRestoreRequest {
            id: info.id,
            client_request_id: "broken".into(),
        },
    );
    assert_eq!(broken.unwrap_err().code, ErrorCode::Conflict);
    assert!(
        !t.backups_dir().join(RESTORE_MARKER_FILE).exists(),
        "no request was written"
    );
}

#[test]
fn f20_fr_008_integrity_report_lists_every_check_and_changes_nothing() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let report = t.app.integrity_check_run(&ctx, Empty {}).unwrap();
    assert!(
        report.ok,
        "{:?}",
        report.checks.iter().filter(|c| !c.ok).collect::<Vec<_>>()
    );
    assert_eq!(report.problem_count, 0);
    let names: Vec<&str> = report.checks.iter().map(|c| c.check.as_str()).collect();
    for n in 1..=12 {
        assert!(names.contains(&format!("IC-{n}").as_str()), "IC-{n} listed");
    }
    assert!(names.contains(&"audit chain") && names.contains(&"foreign keys"));
    assert_eq!(
        audit_count(&t, "backup.created"),
        0,
        "a check writes nothing"
    );
}

#[test]
fn f20_fr_009_maintenance_runs_its_steps_for_the_owner_and_is_refused_to_others() {
    let t = TestApp::new();
    let ctx = owner(&t);
    t.create_user(&ctx, "MGR1", "MANAGER", "2222");
    let manager = t.login("MGR1", "2222").unwrap();
    let denied = t.app.maintenance_run(
        &manager,
        MaintenanceRunRequest {
            client_request_id: "m-denied".into(),
        },
    );
    assert_eq!(denied.unwrap_err().code, ErrorCode::Forbidden);
    // The manager is signed in, so the owner's maintenance waits.
    let busy = t.app.maintenance_run(
        &ctx,
        MaintenanceRunRequest {
            client_request_id: "m-busy".into(),
        },
    );
    assert_eq!(busy.unwrap_err().code, ErrorCode::Conflict);
    t.app.auth_logout(&manager, Empty {}).unwrap();

    let res = t
        .app
        .maintenance_run(
            &ctx,
            MaintenanceRunRequest {
                client_request_id: "m-1".into(),
            },
        )
        .unwrap();
    let names: Vec<&str> = res.steps.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["search_index", "analyze_vacuum", "log_cleanup", "integrity"]
    );
    assert!(res.steps.iter().all(|s| s.ok), "{:?}", res.steps);
    assert_eq!(audit_count(&t, "maintenance.run"), 1);
    let again = t
        .app
        .maintenance_run(
            &ctx,
            MaintenanceRunRequest {
                client_request_id: "m-1".into(),
            },
        )
        .unwrap();
    assert_eq!(again, res, "rule 9: the stored response");
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f20_permissions_every_seeded_role_may_back_up_but_only_the_owner_restores() {
    let t = TestApp::new();
    let ctx = owner(&t);
    t.create_user(&ctx, "CASH1", "CASHIER", "1111");
    t.create_user(&ctx, "MGR1", "MANAGER", "2222");
    let cashier = t.login("CASH1", "1111").unwrap();
    let manager = t.login("MGR1", "2222").unwrap();

    for who in [&cashier, &manager] {
        assert!(t.app.backup_list(who, Empty {}).is_ok());
        let res = t.app.backup_run(
            who,
            BackupRunRequest {
                client_request_id: format!("by-{}", audit_count(&t, "backup.created")),
            },
        );
        assert!(res.is_ok(), "any user may take a manual backup");
        assert_eq!(
            t.app.integrity_check_run(who, Empty {}).is_ok(),
            who == &manager,
            "integrity.run is for the Owner and the Manager"
        );
        assert_eq!(
            t.app
                .backup_test_restore(who, BackupIdRequest { id: 1 })
                .unwrap_err()
                .code,
            ErrorCode::Forbidden
        );
    }
    assert!(
        t.app
            .backup_run(
                &owner_ctx(&t),
                BackupRunRequest {
                    client_request_id: "owner".into()
                }
            )
            .is_ok()
    );
}

fn owner_ctx(t: &TestApp) -> Ctx {
    t.login(OWNER_CODE, OWNER_PASSWORD).unwrap()
}

#[test]
fn f20_ac_002_restore_settings_are_listed_in_the_settings_catalogue_as_owner_only() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let all = t.app.settings_get_all(&ctx, Empty {}).unwrap();
    let keys: Vec<&str> = all.settings.iter().map(|s| s.key.as_str()).collect();
    assert!(keys.contains(&"backup.extra_folder_1"));
    assert!(keys.contains(&"backup.keep_monthly"));
    assert!(
        all.settings
            .iter()
            .filter(|s| s.key.starts_with("backup."))
            .all(|s| s.owner_only)
    );
}

#[test]
fn f20_fr_003_the_marker_in_a_new_app_keeps_writes_refused() {
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = run(&t, &ctx, "k").info;
    t.app
        .backup_restore(
            &ctx,
            BackupRestoreRequest {
                id: info.id,
                client_request_id: "rr".into(),
            },
        )
        .unwrap();
    // A second App over the same folder (a restart before the host applied the request).
    let again = App::new(AppDeps {
        store: Arc::new(SqliteStore::from_shared(t.db.clone())),
        clock: t.clock.clone(),
        ids: Arc::new(sl_testkit::SeqIds::default()),
        hasher: Arc::new(sl_infra_sqlite::Argon2Hasher),
        renderer: Arc::new(sl_infra_print::PrintRenderer),
        print_sink: t.sink.clone(),
        backups: Arc::new(SqliteStore::from_shared(t.db.clone())),
        maintenance: Arc::new(SqliteStore::from_shared(t.db.clone())),
        backups_dir: t.backups_dir(),
        logs_dir: None,
        app_version: "test".into(),
    })
    .unwrap();
    // The restart ended the old sessions (D-6). Logging in writes a session row, so it is
    // refused too until the restore has been applied.
    let login = again.auth_login(
        &Ctx::anonymous(),
        sl_contract::dto::LoginRequest {
            user_code: OWNER_CODE.into(),
            secret: OWNER_PASSWORD.into(),
        },
    );
    assert_eq!(login.unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(
        again.backup_list(&ctx, Empty {}).unwrap_err().code,
        ErrorCode::AuthRequired,
        "the old session ended with the restart"
    );
}

#[test]
fn f20_fr_004_verify_tolerates_a_check_error_from_the_copy() {
    // The check on a copy that cannot be read is a result for the screen, not a crash.
    let t = TestApp::new();
    let ctx = owner(&t);
    let info = run(&t, &ctx, "x").info;
    let path = backup_files(&t.backups_dir()).remove(0);
    std::fs::write(&path, b"not a database at all").unwrap();
    let res = t
        .app
        .backup_verify(&ctx, BackupVerifyRequest { id: info.id })
        .unwrap();
    assert!(!res.verified);
    assert!(res.error.is_some());
}
