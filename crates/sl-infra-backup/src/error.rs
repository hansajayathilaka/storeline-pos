//! Error type for the backup crate.

use thiserror::Error;

/// Errors produced while backing up, verifying or restoring a database.
#[derive(Debug, Error)]
pub enum BackupError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("manifest (de)serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("integrity check failed: {0}")]
    IntegrityFailed(String),

    #[error("backup file sha256 mismatch: expected {expected}, got {actual}")]
    ShaMismatch { expected: String, actual: String },

    #[error("row count of `{table}` is {actual}, the manifest says {expected}")]
    RowCountMismatch {
        table: String,
        expected: i64,
        actual: i64,
    },

    #[error("backup has no manifest: {0}")]
    NoManifest(String),
}

/// Crate result alias.
pub type Result<T> = std::result::Result<T, BackupError>;
