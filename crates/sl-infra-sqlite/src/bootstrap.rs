//! Start-up bootstrap (backend plan §3.2).
//!
//! Open the database and read `user_version`, then:
//! - newer than this app knows → [`Error::SchemaTooNew`] (nothing touched);
//! - `0` with existing tables → [`Error::UnversionedDatabase`] (not ours);
//! - `0` and empty → migrate (new database, no backup);
//! - behind → take a verified pre-upgrade backup through `sl-infra-backup`
//!   (fast pace: nothing else is writing), migrate, run
//!   `PRAGMA foreign_key_check`, then record the `backup_runs` row and the
//!   `schema.migrated` audit row in one transaction. On any failure after the
//!   backup the file is restored and [`Error::MigrationFailed`] is returned
//!   (NFR-REL-006, F20-FR-010).

use crate::audit::{self, AuditRow};
use crate::db::apply_pragmas;
use crate::error::{Error, Result};
use crate::migrations;
use rusqlite::{Connection, TransactionBehavior};
use rusqlite_migration::{M, Migrations};
use sl_infra_backup::{BackupManifest, BackupPace, create_backup, now_utc_iso, restore_backup};
use std::path::Path;
use time::OffsetDateTime;

/// What a bootstrap run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootstrapReport {
    /// Schema version before the run.
    pub from_version: i32,
    /// Schema version after the run.
    pub to_version: i32,
    /// Whether a pre-upgrade backup was taken.
    pub backed_up: bool,
}

/// Bootstrap a database file, applying any pending migrations with the safety net
/// of a pre-upgrade backup (taken only when upgrading an existing database).
pub fn bootstrap(db_path: &Path, backups_dir: &Path, app_version: &str) -> Result<BootstrapReport> {
    bootstrap_with(db_path, backups_dir, app_version, migrations::MIGRATIONS)
}

fn bootstrap_with(
    db_path: &Path,
    backups_dir: &Path,
    app_version: &str,
    ms: &[M],
) -> Result<BootstrapReport> {
    let mut conn = Connection::open(db_path)?;
    apply_pragmas(&conn)?;

    let current = migrations::current_version(&conn)?;
    let target = ms.len() as i32;

    if current > target {
        return Err(Error::SchemaTooNew {
            found: current,
            supported: target,
        });
    }

    if current == target {
        return Ok(BootstrapReport {
            from_version: current,
            to_version: target,
            backed_up: false,
        });
    }

    // New database: just migrate, no backup. A version-0 file that already holds
    // objects was not created by Storeline; refuse rather than migrate over it.
    if current == 0 {
        let objects: i64 =
            conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        if objects > 0 {
            return Err(Error::UnversionedDatabase);
        }
        Migrations::from_slice(ms).to_latest(&mut conn)?;
        foreign_key_check(&conn)?;
        return Ok(BootstrapReport {
            from_version: 0,
            to_version: target,
            backed_up: false,
        });
    }

    // Existing database behind the latest schema: back up first. create_backup
    // fails unless the copy passes integrity_check, so nothing is migrated
    // without a verified backup.
    let pre_dir = backups_dir.join("pre-upgrade");
    std::fs::create_dir_all(&pre_dir)?;
    let backup_path = pre_dir.join(format!("shop_{current}_{target}_{}.db", now_compact()?));

    let manifest = create_backup(
        &conn,
        &backup_path,
        current,
        target,
        BackupPace::Fast,
        app_version,
    )?;

    let outcome = migrate_and_record(
        &mut conn,
        ms,
        &backup_path,
        &manifest,
        app_version,
        current,
        target,
    );

    match outcome {
        Ok(report) => Ok(report),
        Err(cause) => {
            drop(conn);
            if let Err(restore_err) = restore_backup(&backup_path, db_path) {
                return Err(Error::MigrationFailed(format!(
                    "{cause}; additionally failed to restore backup: {restore_err}"
                )));
            }
            Err(Error::MigrationFailed(cause.to_string()))
        }
    }
}

fn migrate_and_record(
    conn: &mut Connection,
    ms: &[M],
    backup_path: &Path,
    manifest: &BackupManifest,
    app_version: &str,
    from: i32,
    to: i32,
) -> Result<BootstrapReport> {
    Migrations::from_slice(ms).to_latest(conn)?;
    foreign_key_check(conn)?;
    record_post_migration(conn, backup_path, manifest, app_version, from, to)?;
    Ok(BootstrapReport {
        from_version: from,
        to_version: to,
        backed_up: true,
    })
}

fn foreign_key_check(conn: &Connection) -> Result<()> {
    let mut problems: Vec<String> = Vec::new();
    {
        let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            problems.push(format!(
                "table {} rowid {:?} parent {} fkid {}",
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(Error::MigrationFailed(format!(
            "foreign_key_check failed: {}",
            problems.join("; ")
        )))
    }
}

/// The `backup_runs` row and the `schema.migrated` audit row are one business
/// event, so they commit together (rule 2), stamped with the completion time.
fn record_post_migration(
    conn: &mut Connection,
    backup_path: &Path,
    manifest: &BackupManifest,
    app_version: &str,
    from: i32,
    to: i32,
) -> Result<()> {
    let size = i64::try_from(std::fs::metadata(backup_path)?.len()).unwrap_or(i64::MAX);
    let verified = i64::from(manifest.integrity_check == "ok");

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let finished_at = now_utc_iso();

    tx.execute(
        "INSERT INTO backup_runs
             (started_at, finished_at, kind, file_path, size, sha256, verified)
         VALUES (?1, ?2, 'PRE_UPGRADE', ?3, ?4, ?5, ?6)",
        rusqlite::params![
            manifest.created_at,
            finished_at,
            backup_path.to_string_lossy(),
            size,
            manifest.sha256,
            verified,
        ],
    )?;

    audit::insert(
        &tx,
        AuditRow {
            at: &finished_at,
            user_id: 1,
            approver_id: None,
            action: "schema.migrated",
            entity_type: Some("schema"),
            entity_id: None,
            entity_code: None,
            summary: Some(&format!("schema migrated from {from} to {to}")),
            diff_json: None,
            client: None,
            app_version: Some(app_version),
        },
    )?;

    tx.commit()?;
    Ok(())
}

fn now_compact() -> Result<String> {
    let fmt = time::macros::format_description!("[year][month][day]_[hour][minute]");
    Ok(OffsetDateTime::now_utc().format(&fmt)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrations::{MIGRATIONS, schema_version};

    fn seed_v1_legacy(db_path: &Path) {
        let conn = Connection::open(db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE legacy (x INTEGER);
             INSERT INTO legacy (x) VALUES (42);
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    fn user_version(conn: &Connection) -> i32 {
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    /// The failure happens *after* the migration transaction has committed
    /// (recording the backup run needs `backup_runs`, which this fake schema
    /// lacks), so only the restore can bring version 1 back.
    #[test]
    fn nfr_rel_006_failed_migration_restores_backup() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("shop.db");
        let backups = dir.path().join("backups");
        seed_v1_legacy(&db_path);

        let ms = [
            M::up("CREATE TABLE legacy (x INTEGER);"),
            M::up("CREATE TABLE added (y INTEGER); INSERT INTO added (y) VALUES (7);"),
        ];

        let result = bootstrap_with(&db_path, &backups, "0.1.0", &ms);
        assert!(
            matches!(result, Err(Error::MigrationFailed(ref m)) if m.contains("backup_runs")),
            "{result:?}"
        );

        // Restored: no WAL left over from the failed run, version 1, original
        // data, and no trace of migration 2.
        assert!(!dir.path().join("shop.db-wal").exists());
        let conn = Connection::open(&db_path).unwrap();
        assert_eq!(user_version(&conn), 1);
        assert!(!table_exists(&conn, "added"));
        let x: i64 = conn
            .query_row("SELECT x FROM legacy", [], |r| r.get(0))
            .unwrap();
        assert_eq!(x, 42);

        // A backup file (and its manifest) exist under backups/pre-upgrade.
        let files: Vec<_> = std::fs::read_dir(backups.join("pre-upgrade"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(files.iter().any(|f| f.ends_with(".db")));
        assert!(files.iter().any(|f| f.ends_with(".manifest.json")));
    }

    #[test]
    fn nfr_rel_006_upgrade_records_backup_run_and_audit_row() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("shop.db");
        let backups = dir.path().join("backups");
        let from = schema_version() - 3;
        {
            let mut conn = Connection::open(&db_path).unwrap();
            apply_pragmas(&conn).unwrap();
            Migrations::from_slice(&MIGRATIONS[..from as usize])
                .to_latest(&mut conn)
                .unwrap();
        }

        let report = bootstrap(&db_path, &backups, "0.1.0").unwrap();
        assert_eq!(
            report,
            BootstrapReport {
                from_version: from,
                to_version: schema_version(),
                backed_up: true
            }
        );

        let conn = Connection::open(&db_path).unwrap();
        assert_eq!(user_version(&conn), schema_version());

        let (kind, path, sha, verified, started, finished): (
            String,
            String,
            String,
            i64,
            String,
            String,
        ) = conn
            .query_row(
                "SELECT kind, file_path, sha256, verified, started_at, finished_at FROM backup_runs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert_eq!(kind, "PRE_UPGRADE");
        assert_eq!(verified, 1);
        assert_eq!(sl_infra_backup::sha256_file(Path::new(&path)).unwrap(), sha);
        assert!(started <= finished);
        assert_eq!(finished.len(), "2026-12-14T10:00:00.000Z".len());

        let (action, summary, at, hash_len): (String, String, String, i64) = conn
            .query_row(
                "SELECT action, summary, at, length(hash) FROM audit_log",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(action, "schema.migrated");
        assert_eq!(
            summary,
            format!("schema migrated from {from} to {}", schema_version())
        );
        assert_eq!(at, finished, "audit time is the completion time");
        assert_eq!(hash_len, 32);
        assert_eq!(audit::verify_chain(&conn).unwrap(), None);
    }

    #[test]
    fn new_file_database_migrates_without_backup() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("shop.db");
        let backups = dir.path().join("backups");

        let report = bootstrap(&db_path, &backups, "0.1.0").unwrap();
        assert_eq!(report.from_version, 0);
        assert_eq!(report.to_version, schema_version());
        assert!(!report.backed_up);
        assert!(!backups.exists(), "no backup for a new database");

        let conn = Connection::open(&db_path).unwrap();
        assert_eq!(user_version(&conn), schema_version());
        let runs: i64 = conn
            .query_row("SELECT count(*) FROM backup_runs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(runs, 0);
        drop(conn);

        // A second start is a no-op.
        let again = bootstrap(&db_path, &backups, "0.1.0").unwrap();
        assert!(!again.backed_up);
        assert_eq!(again.from_version, schema_version());
    }

    #[test]
    fn newer_user_version_is_refused_before_any_backup() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("shop.db");
        let backups = dir.path().join("backups");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("CREATE TABLE t (x INTEGER); PRAGMA user_version = 99;")
                .unwrap();
        }

        let result = bootstrap(&db_path, &backups, "0.1.0");
        assert!(
            matches!(result, Err(Error::SchemaTooNew { found: 99, supported }) if supported == schema_version()),
            "{result:?}"
        );
        assert!(!backups.exists(), "no backup taken");
        let conn = Connection::open(&db_path).unwrap();
        assert_eq!(user_version(&conn), 99);
    }

    #[test]
    fn unversioned_database_with_tables_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("other.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("CREATE TABLE someone_elses (x INTEGER);")
                .unwrap();
        }
        let result = bootstrap(&db_path, &dir.path().join("backups"), "0.1.0");
        assert!(
            matches!(result, Err(Error::UnversionedDatabase)),
            "{result:?}"
        );
        let conn = Connection::open(&db_path).unwrap();
        assert_eq!(user_version(&conn), 0);
        assert!(!table_exists(&conn, "users"));
    }
}
