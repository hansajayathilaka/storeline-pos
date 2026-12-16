//! Crate error type.

use thiserror::Error;

/// Errors from the SQLite layer (connection, migration, transaction).
#[derive(Debug, Error)]
pub enum Error {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("migration error: {0}")]
    Migration(#[from] rusqlite_migration::Error),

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

    #[error(
        "database schema version {found} is newer than this app supports ({supported}); \
         install the newer Storeline version"
    )]
    SchemaTooNew { found: i32, supported: i32 },

    #[error("database has tables but no schema version; it was not created by Storeline")]
    UnversionedDatabase,

    #[error("database was opened read-only")]
    ReadOnly,

    #[error("no reader connection became free in time")]
    ReaderPoolExhausted,

    /// The F22 import refused or could not read the source or the target.
    #[error("import: {0}")]
    Import(String),
}

/// Crate result alias.
pub type Result<T> = std::result::Result<T, Error>;
