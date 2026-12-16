//! Transaction boundary (backend plan §4.4).
//!
//! `SqliteStore` wraps a [`Db`] and implements the `sl-app` [`Store`] port:
//! `write_tx` runs the closure inside one `BEGIN IMMEDIATE` transaction on the
//! writer connection and commits only on `Ok` (rule 2); `read_tx` uses a
//! query-only reader. The repositories are [`crate::repo::SqlTx`]. The
//! inherent `write`/`read` methods give raw connection access to the CLI and
//! maintenance code.

use crate::db::Db;
use crate::error::Result;
use crate::repo::SqlTx;
use rusqlite::TransactionBehavior;
use rusqlite::{Connection, Transaction};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{
    BackupCheck, BackupCopy, BackupFiles, BackupInspection, DbMaintenance, ManifestSummary, Store,
    Tx,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Store facade: holds the database and provides read/write access.
pub struct SqliteStore {
    db: Arc<Db>,
}

impl SqliteStore {
    /// Wrap an existing [`Db`].
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db: Arc::new(db) }
    }

    /// Share a [`Db`] that something else (a test) also holds.
    #[must_use]
    pub fn from_shared(db: Arc<Db>) -> Self {
        Self { db }
    }

    /// Run `f` inside a single `BEGIN IMMEDIATE` transaction, committing on `Ok`
    /// and rolling back on `Err`.
    pub fn write<T>(&self, f: impl FnOnce(&mut SqliteWriteTx<'_>) -> Result<T>) -> Result<T> {
        let mut guard = self.db.writer_lock()?;
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut wtx = SqliteWriteTx { tx };
        match f(&mut wtx) {
            Ok(value) => {
                wtx.tx.commit()?;
                Ok(value)
            }
            Err(e) => {
                let _ = wtx.tx.rollback();
                Err(e)
            }
        }
    }

    /// Run a read-only closure against a reader connection.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        self.db.read(f)
    }

    /// Access the underlying [`Db`].
    #[must_use]
    pub fn db(&self) -> &Db {
        &self.db
    }
}

/// An open write transaction (repositories attach to this later).
pub struct SqliteWriteTx<'c> {
    tx: Transaction<'c>,
}

impl SqliteWriteTx<'_> {
    /// The underlying connection. `rusqlite`'s write methods take `&self`
    /// (interior mutability), so `&Connection` is sufficient inside a transaction.
    #[must_use]
    pub fn conn(&self) -> &Connection {
        &self.tx
    }
}

impl Store for SqliteStore {
    fn read_tx(&self, f: &mut dyn FnMut(&dyn Tx) -> AppResult<()>) -> AppResult<()> {
        let mut out = Ok(());
        self.db.read(|conn| {
            out = f(&SqlTx::new(conn));
            Ok(())
        })?;
        out
    }

    fn write_tx(&self, f: &mut dyn FnMut(&dyn Tx) -> AppResult<()>) -> AppResult<()> {
        let mut guard = self.db.writer_lock()?;
        let tx = guard
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(crate::repo::db_err)?;
        match f(&SqlTx::new(&tx)) {
            Ok(()) => tx.commit().map_err(crate::repo::db_err),
            Err(e) => {
                let _ = tx.rollback();
                Err(e)
            }
        }
    }
}

/// F20 file-level backup work on the live database (`sl-infra-backup`). Copies run on a
/// reader connection, so the shop keeps posting while a backup is taken.
impl BackupFiles for SqliteStore {
    fn copy_live(&self, dest: &Path, app_version: &str) -> AppResult<BackupCopy> {
        let manifest = self
            .db
            .read(|conn| {
                let version = crate::migrations::current_version(conn)?;
                Ok(sl_infra_backup::create_backup(
                    conn,
                    dest,
                    version,
                    version,
                    sl_infra_backup::BackupPace::Online,
                    app_version,
                )?)
            })
            .map_err(|e| AppError::internal(format!("the backup failed: {e}")))?;
        let size = std::fs::metadata(dest)
            .map_err(|e| AppError::internal(format!("the backup file is missing: {e}")))?
            .len();
        Ok(BackupCopy {
            sha256: manifest.sha256,
            size: i64::try_from(size).unwrap_or(i64::MAX),
        })
    }

    fn check_file(&self, path: &Path) -> AppResult<BackupCheck> {
        let Ok(meta) = std::fs::metadata(path) else {
            return Ok(BackupCheck {
                sha256: None,
                size: None,
                problem: Some("The backup file is missing".to_string()),
                manifest: None,
            });
        };
        let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
        let summary = |m: &sl_infra_backup::BackupManifest| ManifestSummary {
            schema_version: i64::from(m.to_schema_version),
            app_version: m.app_version.clone(),
            created_at: m.created_at.clone(),
            integrity_check: m.integrity_check.clone(),
            row_counts: m.row_counts.iter().map(|(t, n)| (t.clone(), *n)).collect(),
        };
        Ok(match sl_infra_backup::verify_backup(path) {
            Ok(manifest) => BackupCheck {
                sha256: Some(manifest.sha256.clone()),
                size: Some(size),
                problem: None,
                manifest: Some(summary(&manifest)),
            },
            Err(e) => BackupCheck {
                sha256: sl_infra_backup::sha256_file(path).ok(),
                size: Some(size),
                problem: Some(e.to_string()),
                manifest: sl_infra_backup::BackupManifest::read_sidecar(path)
                    .ok()
                    .flatten()
                    .map(|m| summary(&m)),
            },
        })
    }

    fn copy_to_folder(&self, backup: &Path, folder: &Path) -> AppResult<PathBuf> {
        sl_infra_backup::copy_backup_to_folder(backup, folder)
            .map_err(|e| AppError::internal(e.to_string()))
    }

    fn remove_files(&self, backup: &Path) -> AppResult<()> {
        sl_infra_backup::remove_backup_files(backup).map_err(|e| AppError::internal(e.to_string()))
    }

    fn inspect(&self, path: &Path) -> AppResult<BackupInspection> {
        let conn =
            rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|e| AppError::internal(format!("the backup cannot be opened: {e}")))?;
        let problems = crate::maintenance::check(&conn)
            .map_err(|e| AppError::internal(format!("the backup cannot be checked: {e}")))?;
        let version = crate::migrations::current_version(&conn)
            .map_err(|e| AppError::internal(e.to_string()))?;
        let counts =
            sl_infra_backup::row_counts(&conn).map_err(|e| AppError::internal(e.to_string()))?;
        Ok(BackupInspection {
            problems,
            row_counts: counts.into_iter().collect(),
            schema_version: i64::from(version),
        })
    }
}

/// Upkeep and diagnostics on the live database (F20-FR-008, FR-009).
impl DbMaintenance for SqliteStore {
    fn analyze_and_vacuum(&self) -> AppResult<()> {
        self.db
            .write(|conn| {
                conn.execute_batch("ANALYZE; VACUUM;")?;
                Ok(())
            })
            .map_err(|e| AppError::internal(format!("maintenance failed: {e}")))
    }

    fn rebuild_search_index(&self) -> AppResult<usize> {
        self.db
            .write(|conn| {
                let tx = conn.transaction()?;
                let rows = crate::fts::rebuild(&tx)?;
                tx.commit()?;
                Ok(rows)
            })
            .map_err(|e| AppError::internal(format!("the search index rebuild failed: {e}")))
    }

    fn integrity_problems(&self) -> AppResult<Vec<String>> {
        self.db
            .read(crate::maintenance::check)
            .map_err(|e| AppError::internal(format!("the integrity check failed: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_app::error::AppError;

    #[test]
    fn rule2_write_tx_rolls_back_on_error() {
        let store = SqliteStore::new(Db::open_in_memory().unwrap());
        let err = store
            .write_tx(&mut |tx| {
                tx.settings()
                    .upsert("sales.copies_cash", "3", "2026-12-15T00:00:00.000Z", 1)?;
                Err(AppError::conflict("boom"))
            })
            .unwrap_err();
        assert_eq!(err.message, "boom");
        let mut n = usize::MAX;
        store
            .read_tx(&mut |tx| {
                n = tx.settings().overrides()?.len();
                Ok(())
            })
            .unwrap();
        assert_eq!(n, 0);
    }
}
