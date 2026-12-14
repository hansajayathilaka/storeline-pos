//! Start-up bootstrap (backend plan §3.2).
//!
//! Open the database, read `user_version`, take a pre-upgrade backup through
//! `sl-infra-backup` when the schema is being raised on an existing database,
//! migrate, run `PRAGMA foreign_key_check`, then record the backup and an audit
//! row. On any failure the backup file is restored and [`Error::MigrationFailed`]
//! is returned (NFR-REL-006, F20-FR-010).

use crate::audit::{self, AuditRow};
use crate::db::apply_pragmas;
use crate::error::{Error, Result};
use crate::migrations;
use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};
use sl_infra_backup::{create_backup, restore_backup};
use std::path::Path;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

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

    if current == target {
        return Ok(BootstrapReport {
            from_version: current,
            to_version: target,
            backed_up: false,
        });
    }

    // New database: just migrate, no backup.
    if current == 0 {
        Migrations::from_slice(ms).to_latest(&mut conn)?;
        foreign_key_check(&conn)?;
        return Ok(BootstrapReport {
            from_version: 0,
            to_version: target,
            backed_up: false,
        });
    }

    // Existing database behind the latest schema: back up first.
    let pre_dir = backups_dir.join("pre-upgrade");
    std::fs::create_dir_all(&pre_dir)?;
    let backup_path = pre_dir.join(format!("shop_{current}_{target}_{}.db", now_compact()?));

    let manifest = create_backup(&conn, &backup_path, current, target)?;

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
    manifest: &sl_infra_backup::BackupManifest,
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
                "table {} rowid {} parent {} fkid {}",
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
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

fn record_post_migration(
    conn: &Connection,
    backup_path: &Path,
    manifest: &sl_infra_backup::BackupManifest,
    app_version: &str,
    from: i32,
    to: i32,
) -> Result<()> {
    let finished_at = now_iso()?;
    let size = std::fs::metadata(backup_path)?.len() as i64;

    conn.execute(
        "INSERT INTO backup_runs
             (started_at, finished_at, kind, file_path, size, sha256, verified)
         VALUES (?1, ?2, 'PRE_UPGRADE', ?3, ?4, ?5, 1)",
        rusqlite::params![
            manifest.created_at,
            finished_at,
            backup_path.to_string_lossy(),
            size,
            manifest.sha256,
        ],
    )?;

    audit::insert(
        conn,
        AuditRow {
            at: &manifest.created_at,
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

    Ok(())
}

fn now_iso() -> Result<String> {
    Ok(OffsetDateTime::now_utc().format(&Rfc3339)?)
}

fn now_compact() -> Result<String> {
    let fmt = time::macros::format_description!("[year][month][day]_[hour][minute]");
    Ok(OffsetDateTime::now_utc().format(&fmt)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrations;

    #[test]
    fn nfr_rel_006_failed_migration_restores_backup() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("shop.db");
        let backups = dir.path().join("backups");

        // Simulate an existing shop database at schema version 1 with data.
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE legacy (x INTEGER);
                 INSERT INTO legacy (x) VALUES (42);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        // Version 2 fails on purpose.
        let failing = [
            M::up("CREATE TABLE legacy (x INTEGER);"),
            M::up("THIS IS NOT VALID SQL;"),
        ];

        let result = bootstrap_with(&db_path, &backups, "0.1.0", &failing);
        assert!(matches!(result, Err(Error::MigrationFailed(_))));

        // The pre-upgrade backup was taken and restored: data and version survive.
        let conn = Connection::open(&db_path).unwrap();
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let x: i64 = conn
            .query_row("SELECT x FROM legacy", [], |r| r.get(0))
            .unwrap();
        assert_eq!(x, 42);

        // A backup file (and its manifest) exist under backups/pre-upgrade.
        let pre = backups.join("pre-upgrade");
        let files: Vec<_> = std::fs::read_dir(&pre)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(files.iter().any(|f| f.ends_with(".db")));
        assert!(files.iter().any(|f| f.ends_with(".manifest.json")));
    }

    #[test]
    fn migrations_apply_on_empty_db() {
        let db = crate::db::Db::open_in_memory().unwrap();
        db.write(|conn| {
            assert_eq!(migrations::current_version(conn).unwrap(), 12);
            Ok(())
        })
        .unwrap();
    }
}
