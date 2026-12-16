//! F20 backup history and manual backup (F20-FR-001, FR-002, FR-005). Each backup is an
//! online SQLite copy with a manifest, recorded in `backup_runs`. Restore is not a
//! command in this build (F20-FR-006 is a CLI-only operation for now).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why a backup was taken (`backup_runs.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BackupKind {
    Auto,
    Manual,
    PreUpgrade,
    Safety,
}

/// One backup run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BackupInfo {
    pub id: i64,
    pub finished_at: String,
    /// No error is recorded on the run: its copy succeeded, and its latest verification
    /// (if any) passed.
    pub ok: bool,
    pub size_bytes: i64,
    pub kind: BackupKind,
    /// The backup file's name (no folder).
    pub file_name: Option<String>,
    pub sha256: Option<String>,
    /// The file was checked (integrity and SHA-256) and matched.
    pub verified: bool,
    pub error: Option<String>,
    /// Folders the backup was written to.
    pub targets: Vec<String>,
}

/// `backup_list`: the backup history, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupListResponse {
    pub backups: Vec<BackupInfo>,
}

/// `backup_run`: the new backup and any warning (for example a missing extra target).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BackupRunResponse {
    pub info: BackupInfo,
    pub warning: Option<String>,
}

/// `backup_verify`: the backup to check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupVerifyRequest {
    pub id: i64,
}
