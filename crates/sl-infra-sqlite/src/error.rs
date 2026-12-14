//! Crate error type.

use thiserror::Error;

/// Errors from the SQLite layer (connection, migration, transaction).
#[derive(Debug, Error)]
pub enum Error {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),

    #[error("migration list error: {0}")]
    MigrationList(String),

    #[error("backup error: {0}")]
    Backup(#[from] sl_infra_backup::BackupError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serde_json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("time formatting error: {0}")]
    Time(#[from] time::error::Format),

    #[error("migration failed: {0}")]
    MigrationFailed(String),
}

/// Crate result alias.
pub type Result<T> = std::result::Result<T, Error>;
