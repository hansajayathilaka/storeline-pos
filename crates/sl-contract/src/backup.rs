//! F20 backups, restore and maintenance: the backup history, backup runs, the restore
//! flow (manifest, test restore, restore), the backup settings, the integrity check and
//! maintenance. Every create-style command takes a `client_request_id` (rule 9).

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
    /// No error is recorded on the run, its file is still on disk, and its latest
    /// verification (if any) passed.
    pub ok: bool,
    pub size_bytes: i64,
    pub kind: BackupKind,
    /// The backup file's name (no folder).
    pub file_name: Option<String>,
    pub sha256: Option<String>,
    /// The file was checked (integrity, row counts and SHA-256) and matched.
    pub verified: bool,
    pub error: Option<String>,
    /// Folders the backup was written to (the primary folder first).
    pub targets: Vec<String>,
    /// Rotation removed the file (F20-FR-003). The run stays in the history.
    pub pruned: bool,
}

/// `backup_list`: the backup history, newest first, with the state the screen needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupListResponse {
    pub backups: Vec<BackupInfo>,
    /// The primary backup folder (`<data folder>/backups`).
    pub primary_folder: String,
    /// A restore was requested and waits for the next start (F20-FR-006). Writes are
    /// refused until then.
    pub restore_pending: bool,
}

/// `backup_run`: take a backup now (any signed-in user, F20-FR-005).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupRunRequest {
    pub client_request_id: String,
}

/// `backup_run`: the new backup and the warnings, for example a missing extra target
/// (F20-FR-004). The primary backup is made even when a target is missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BackupRunResponse {
    pub info: BackupInfo,
    pub warnings: Vec<String>,
}

/// `backup_verify`: the backup to check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupVerifyRequest {
    pub id: i64,
}

/// A request that names one backup (`backup_manifest_get`, `backup_test_restore`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupIdRequest {
    pub id: i64,
}

/// The row count of one table in a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RowCount {
    pub table: String,
    pub count: i64,
}

/// `backup_manifest_get`: what the backup holds, shown before a restore (F20-FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BackupManifestView {
    pub id: i64,
    pub file_name: Option<String>,
    pub created_at: String,
    /// The Storeline version that took the backup (empty for very old backups).
    pub app_version: String,
    pub schema_version: i64,
    pub sha256: Option<String>,
    pub size_bytes: i64,
    pub integrity_check: String,
    pub row_counts: Vec<RowCount>,
}

/// `backup_test_restore`: opens a backup read-only and checks it. The live database is
/// not touched (F20-FR-006).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BackupTestRestoreResponse {
    pub id: i64,
    /// Every check passed.
    pub ok: bool,
    /// Integrity, foreign-key, audit-chain and IC-1…IC-12 problems found in the copy.
    pub problems: Vec<String>,
    /// Row counts that differ from the manifest.
    pub row_count_mismatches: Vec<String>,
    pub row_counts: Vec<RowCount>,
    pub checked_at: String,
}

/// `backup_restore`: the restore is applied at the next start (the database file is
/// replaced before it is opened). Until then the shop cannot post, so nothing written
/// now is lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupRestoreRequest {
    pub id: i64,
    pub client_request_id: String,
}

/// `backup_restore`: the restore is waiting for a restart. `safety` is the copy of the
/// database taken just before the request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BackupRestoreResponse {
    pub restart_required: bool,
    pub backup: BackupInfo,
    pub safety: BackupInfo,
    pub message: String,
}

/// `backup_settings_get` / `backup_settings_update`: the backup settings (F20-FR-001,
/// FR-003, FR-004). Owner only. The primary folder is fixed; encryption is deferred.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct BackupSettings {
    /// Daily run time, `HH:MM` (Asia/Colombo).
    pub auto_time: String,
    pub primary_folder: String,
    /// Up to two extra folders. An empty string means not set.
    pub extra_folders: Vec<String>,
    pub keep_daily: i64,
    pub keep_weekly: i64,
    pub keep_monthly: i64,
}

/// `backup_settings_update`: the editable backup settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct BackupSettingsUpdateRequest {
    pub auto_time: String,
    pub extra_folders: Vec<String>,
    pub keep_daily: i64,
    pub keep_weekly: i64,
    pub keep_monthly: i64,
}

/// One integrity check (IC-1…IC-12, or a structural check) and what it found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct IntegrityCheckRow {
    /// `IC-1` … `IC-12`, `audit chain`, `foreign keys`, `sqlite integrity`, or `other`.
    pub check: String,
    pub ok: bool,
    /// The violations, one per line. Empty when `ok`.
    pub problems: Vec<String>,
}

/// `integrity_check_run`: the report. Nothing is changed (F20-FR-008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct IntegrityRunResponse {
    pub ok: bool,
    pub problem_count: i64,
    pub checks: Vec<IntegrityCheckRow>,
    pub ran_at: String,
}

/// `maintenance_run`: database upkeep (F20-FR-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct MaintenanceRunRequest {
    pub client_request_id: String,
}

/// One maintenance step and its outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct MaintenanceStep {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

/// `maintenance_run`: the steps that ran, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct MaintenanceRunResponse {
    pub steps: Vec<MaintenanceStep>,
    pub ran_at: String,
}

/// The restore request that waits in `backups/restore-pending.json` until the next start.
/// Written by the application, read and applied by the host before the database opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct RestoreMarker {
    /// Path of the backup to restore (as recorded in `backup_runs`).
    pub backup_file: String,
    pub backup_sha256: String,
    pub backup_run_id: i64,
    /// The safety copy taken before the request (same folder as the backups).
    pub safety_file: String,
    pub safety_sha256: String,
    pub safety_started_at: String,
    pub requested_at: String,
    pub requested_by: i64,
}

/// The file name of the restore marker in the primary backups folder.
pub const RESTORE_MARKER_FILE: &str = "restore-pending.json";
