//! F20 backups, restore and maintenance (F20-FR-001…FR-009).
//!
//! - **Backup:** an online SQLite copy with its manifest (`sl-infra-backup`, reached through
//!   [`BackupFiles`]). The primary folder is `<data>/backups`; up to two extra folders
//!   (USB, network or synced folders) get a copy of the same file. A missing extra folder
//!   is a warning; the primary copy is still made (F20-FR-004).
//! - **Verify:** `integrity_check`, row counts and SHA-256 against the manifest (FR-002).
//! - **Rotation:** automatic backups keep 7 daily, 4 weekly and 12 monthly (FR-003). The
//!   rule is `sl_domain::backup_retention`.
//! - **Restore (Owner):** the backup is checked, a safety copy of the live database is taken,
//!   and a restore request is written as `restore-pending.json`. Writes are refused until
//!   the host applies the request at the next start, before it opens the database
//!   (F20-FR-006). See `docs/03-features/F20-backup-maintenance/README.md`.
//! - **Scheduled:** [`App::backup_scheduled`] takes the daily automatic backup at the set time
//!   and on app close when data changed. The host calls it from a timer and at close.
//! - **Integrity and maintenance:** on demand; nothing posted is changed (FR-008, FR-009).

use crate::app::{App, SYSTEM_USER_ID};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{AuditRecord, BackupRunRow, NewBackupRun};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sl_contract::backup::{RESTORE_MARKER_FILE, RestoreMarker};
use sl_contract::common::Empty;
use sl_contract::dto::{
    BackupIdRequest, BackupInfo, BackupKind, BackupListResponse, BackupManifestView,
    BackupRestoreRequest, BackupRestoreResponse, BackupRunRequest, BackupRunResponse,
    BackupSettings, BackupSettingsUpdateRequest, BackupTestRestoreResponse, BackupVerifyRequest,
    IntegrityCheckRow, IntegrityRunResponse, MaintenanceRunRequest, MaintenanceRunResponse,
    MaintenanceStep, RowCount, SettingValue, SettingsUpdateRequest,
};
use sl_contract::permissions::{
    BACKUP_RESTORE, BACKUP_RUN, INTEGRITY_RUN, MAINTENANCE_RUN, SETTINGS_OWNER_ONLY,
};
use sl_domain::backup_retention::{self, RetentionPolicy, Snapshot};
use sl_domain::date::{DateYmd, Timestamp};
use sl_domain::settings::{SettingKey, SettingValue as DomainValue, is_valid_folder};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

/// Automatic backups that failed are not retried for this long (no retry storm).
const RETRY_AFTER_FAILURE_MINUTES: i64 = 15;

/// Rolling log files older than this are removed by maintenance (F20-FR-009).
const LOG_RETENTION_DAYS: u64 = 30;

/// Why a backup is taken on the scheduler's behalf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupTrigger {
    /// The timer (and start-up): the daily automatic backup, once the set time has passed.
    Due,
    /// The app is closing: a backup when data changed since the last good backup.
    Close,
}

fn kind_of(text: &str) -> BackupKind {
    match text {
        "AUTO" => BackupKind::Auto,
        "PRE_UPGRADE" => BackupKind::PreUpgrade,
        "SAFETY" => BackupKind::Safety,
        _ => BackupKind::Manual,
    }
}

fn kind_text(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Auto => "AUTO",
        BackupKind::Manual => "MANUAL",
        BackupKind::PreUpgrade => "PRE_UPGRADE",
        BackupKind::Safety => "SAFETY",
    }
}

fn file_name_of(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
}

fn targets_of(row: &BackupRunRow) -> Vec<String> {
    row.targets_json
        .as_deref()
        .and_then(|j| serde_json::from_str::<Vec<String>>(j).ok())
        .unwrap_or_default()
}

/// The DTO of a `backup_runs` row. A run with an error is not `ok`.
pub(crate) fn info_of(row: &BackupRunRow) -> BackupInfo {
    BackupInfo {
        id: row.id,
        finished_at: row
            .finished_at
            .clone()
            .unwrap_or_else(|| row.started_at.clone()),
        ok: row.error.is_none() && row.file_path.is_some(),
        size_bytes: row.size.unwrap_or(0),
        kind: kind_of(&row.kind),
        file_name: row.file_path.as_deref().and_then(file_name_of),
        sha256: row.sha256.clone(),
        verified: row.verified,
        error: row.error.clone(),
        targets: targets_of(row),
        pruned: row.pruned_at.is_some(),
    }
}

/// `shop_YYYYMMDD_HHMM.bmbak` (`stamp` is Colombo time, F20-FR-001). A second backup in
/// the same minute gets `_2`, `_3`, … so no backup file is ever overwritten.
fn free_file_name(dir: &Path, stamp: &str) -> AppResult<String> {
    for n in 1..100u32 {
        let name = if n == 1 {
            format!("shop_{stamp}.bmbak")
        } else {
            format!("shop_{stamp}_{n}.bmbak")
        };
        if !dir.join(&name).exists() {
            return Ok(name);
        }
    }
    Err(AppError::internal(
        "too many backups in one minute; wait a minute and try again",
    ))
}

/// The backup settings as the services read them (F20-FR-001, FR-003, FR-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BackupConfig {
    pub auto_time: String,
    pub extra: Vec<String>,
    pub keep_daily: i64,
    pub keep_weekly: i64,
    pub keep_monthly: i64,
}

impl BackupConfig {
    /// Minutes after local midnight of the daily backup (`HH:MM`; 13:00 if unreadable).
    pub(crate) fn auto_minutes(&self) -> i64 {
        let mut parts = self.auto_time.split(':');
        let h = parts.next().and_then(|h| h.parse::<i64>().ok());
        let m = parts.next().and_then(|m| m.parse::<i64>().ok());
        match (h, m) {
            (Some(h), Some(m)) => h * 60 + m,
            _ => 13 * 60,
        }
    }

    /// The extra folders that take a copy: non-empty, distinct, and not the primary folder.
    fn extra_folders(&self, primary: &Path) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = Vec::new();
        for text in &self.extra {
            let t = text.trim();
            if t.is_empty() {
                continue;
            }
            let path = PathBuf::from(t);
            if path != primary && !folders.contains(&path) {
                folders.push(path);
            }
        }
        folders
    }

    pub(crate) fn policy(&self) -> RetentionPolicy {
        RetentionPolicy {
            daily: u32::try_from(self.keep_daily).unwrap_or(0),
            weekly: u32::try_from(self.keep_weekly).unwrap_or(0),
            monthly: u32::try_from(self.keep_monthly).unwrap_or(0),
        }
    }
}

/// The Colombo day a run was finished, when its time reads back.
fn finished_day(row: &BackupRunRow) -> Option<DateYmd> {
    let at = row.finished_at.as_deref()?;
    Timestamp::from_iso8601(at)
        .ok()
        .map(Timestamp::colombo_date)
}

/// A `client_request_id` (rule 9): 1 to 64 characters after trimming.
fn request_key(raw: &str) -> AppResult<String> {
    let key = raw.trim();
    if key.is_empty() || key.len() > 64 {
        return Err(AppError::invalid(
            "client_request_id",
            "REQUIRED",
            "A request id of 1 to 64 characters is required",
        ));
    }
    Ok(key.to_string())
}

/// A backup that was just taken: its run, the file and any warnings.
struct Taken {
    info: BackupInfo,
    path: PathBuf,
    warnings: Vec<String>,
}

/// The integrity check a problem belongs to (`IC-5`, `audit chain`, …).
fn integrity_group(problem: &str) -> String {
    if let Some(rest) = problem.strip_prefix("IC-") {
        let number = rest.split(':').next().unwrap_or("");
        if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) {
            return format!("IC-{number}");
        }
    }
    if problem.starts_with("audit:") {
        "audit chain".to_string()
    } else if problem.starts_with("foreign key:") {
        "foreign keys".to_string()
    } else if problem.starts_with("integrity_check:") {
        "sqlite integrity".to_string()
    } else {
        "other".to_string()
    }
}

/// Remove rolling log files older than `days` (maintenance, F20-FR-009). Returns how many.
fn prune_logs(dir: &Path, days: u64) -> AppResult<usize> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => {
            return Err(AppError::internal(format!(
                "cannot read the log folder: {e}"
            )));
        }
    };
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(days * 24 * 60 * 60));
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.contains(".log") {
            continue;
        }
        let old = match (cutoff, entry.metadata().and_then(|m| m.modified())) {
            (Some(cutoff), Ok(modified)) => modified < cutoff,
            _ => false,
        };
        if old && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

impl App {
    /// The backup settings, read from the catalogue and the overrides.
    pub(crate) fn backup_config(&self) -> AppResult<BackupConfig> {
        let overrides = self.read(|tx| tx.settings().overrides())?;
        let values = crate::settings::current_values(&overrides);
        let text = |key: &str| {
            values
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let int = |key: &str| values.get(key).and_then(|v| v.as_i64()).unwrap_or(0);
        Ok(BackupConfig {
            auto_time: text("backup.auto_time"),
            extra: vec![text("backup.extra_folder_1"), text("backup.extra_folder_2")],
            keep_daily: int("backup.keep_daily"),
            keep_weekly: int("backup.keep_weekly"),
            keep_monthly: int("backup.keep_monthly"),
        })
    }

    /// An audit record written by the system or the scheduler (no session).
    fn system_record(
        &self,
        client: Option<String>,
        user_id: i64,
        action: &str,
        entity_type: &str,
    ) -> AuditRecord {
        AuditRecord {
            at: self.now_iso(),
            user_id,
            approver_id: None,
            action: action.to_string(),
            entity_type: Some(entity_type.to_string()),
            entity_id: None,
            entity_code: None,
            summary: None,
            diff_json: None,
            client,
            app_version: Some(self.app_version.clone()),
        }
    }

    /// The stored response of a repeated `client_request_id` (rule 9), if any.
    fn replayed<T: DeserializeOwned>(
        &self,
        key: &str,
        command: &str,
        user_id: i64,
    ) -> AppResult<Option<T>> {
        self.read(|tx| match tx.idempotency().get(key)? {
            None => Ok(None),
            Some(stored) => {
                if stored.command != command || stored.user_id != user_id {
                    return Err(AppError::conflict(
                        "This request id was already used for another request",
                    ));
                }
                Ok(Some(serde_json::from_str(&stored.response_json)?))
            }
        })
    }

    /// Store the response of a create-style command under its request id (rule 9).
    fn remember<T: Serialize>(
        &self,
        key: &str,
        command: &str,
        user_id: i64,
        response: &T,
    ) -> AppResult<()> {
        let json = serde_json::to_string(response)?;
        let at = self.now_iso();
        self.write(|tx| tx.idempotency().put(key, command, user_id, &json, &at))
    }

    /// The one backup routine behind manual, safety and automatic backups: an online copy
    /// into the primary folder, a copy to each reachable extra folder, a verification of
    /// the primary copy and one `backup_runs` row with its audit row. A failed copy is
    /// recorded as a failed run and returned as an error.
    fn take_backup(
        &self,
        kind: BackupKind,
        user_id: i64,
        client: Option<String>,
        summary: &str,
    ) -> AppResult<Taken> {
        let started = self.now_iso();
        let stamp = self.clock.now().colombo_file_stamp();
        std::fs::create_dir_all(&self.backups_dir)
            .map_err(|e| AppError::internal(format!("cannot create the backups folder: {e}")))?;
        let file_name = free_file_name(&self.backups_dir, &stamp)?;
        let dest = self.backups_dir.join(&file_name);
        // Read before the copy: the copy holds at least everything up to this id.
        let audit_seq = self.read(|tx| tx.audit().max_id())?;
        let config = self.backup_config()?;
        let primary = self.backups_dir.to_string_lossy().into_owned();

        match self.backups.copy_live(&dest, &self.app_version) {
            Ok(copy) => {
                let mut targets = vec![primary];
                let mut warnings = Vec::new();
                for folder in config.extra_folders(&self.backups_dir) {
                    match self.backups.copy_to_folder(&dest, &folder) {
                        Ok(_) => targets.push(folder.to_string_lossy().into_owned()),
                        Err(e) => warnings.push(format!(
                            "The backup folder {} is not available, so the backup was not copied there ({}). The primary backup was saved.",
                            folder.display(),
                            e.message
                        )),
                    }
                }
                // Verify the copy (F20-FR-002). A failed check is recorded, not an error.
                let check = self.backups.check_file(&dest)?;
                let verified = check.problem.is_none();
                let finished = self.now_iso();
                let path = dest.to_string_lossy().into_owned();
                let targets_json = serde_json::to_string(&targets)?;
                let mut audit_summary = summary.to_string();
                if !warnings.is_empty() {
                    audit_summary = format!("{audit_summary}; {}", warnings.join("; "));
                }
                let id = self.write(|tx| {
                    let id = tx.backups().insert(&NewBackupRun {
                        started_at: &started,
                        finished_at: Some(&finished),
                        kind: kind_text(kind),
                        file_path: Some(&path),
                        size: Some(copy.size),
                        sha256: Some(&copy.sha256),
                        targets_json: Some(&targets_json),
                        verified,
                        error: check.problem.as_deref(),
                        audit_seq: Some(audit_seq),
                    })?;
                    let mut rec =
                        self.system_record(client.clone(), user_id, "backup.created", "backup_run");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(file_name.clone());
                    rec.summary = Some(audit_summary.clone());
                    tx.audit().insert(&rec)?;
                    Ok(id)
                })?;
                let row = self
                    .read(|tx| tx.backups().get(id))?
                    .ok_or_else(|| AppError::internal("the new backup run is missing"))?;
                Ok(Taken {
                    info: info_of(&row),
                    path: dest,
                    warnings,
                })
            }
            Err(e) => {
                let finished = self.now_iso();
                let message = e.message.clone();
                let targets_json = serde_json::to_string(&[primary])?;
                self.write(|tx| {
                    tx.backups().insert(&NewBackupRun {
                        started_at: &started,
                        finished_at: Some(&finished),
                        kind: kind_text(kind),
                        file_path: None,
                        size: None,
                        sha256: None,
                        targets_json: Some(&targets_json),
                        verified: false,
                        error: Some(&message),
                        audit_seq: None,
                    })?;
                    let mut rec =
                        self.system_record(client.clone(), user_id, "backup.failed", "backup_run");
                    rec.summary = Some(message.clone());
                    tx.audit().insert(&rec)?;
                    Ok(())
                })?;
                Err(e)
            }
        }
    }

    /// F20-FR-003 rotation: remove the automatic backups the retention rule no longer keeps,
    /// from every folder they were written to. Returns how many backups were removed. A file
    /// that cannot be removed stays on the list and is tried again next time.
    fn rotate(&self, config: &BackupConfig) -> AppResult<usize> {
        let runs = self.read(|tx| tx.backups().list())?;
        let today = self.clock.now().colombo_date();
        let candidates: Vec<&BackupRunRow> = runs
            .iter()
            .filter(|r| {
                r.kind == "AUTO"
                    && r.error.is_none()
                    && r.file_path.is_some()
                    && r.pruned_at.is_none()
            })
            .collect();
        let snapshots: Vec<Snapshot> = candidates
            .iter()
            .filter_map(|r| finished_day(r).map(|day| Snapshot { id: r.id, day }))
            .collect();
        let keep = backup_retention::keep_ids(&snapshots, today, config.policy());
        let mut removed_ids = Vec::new();
        for run in candidates
            .iter()
            .filter(|r| snapshots.iter().any(|s| s.id == r.id) && !keep.contains(&r.id))
        {
            let Some(file) = run.file_path.as_deref().and_then(file_name_of) else {
                continue;
            };
            let mut all_removed = true;
            for folder in targets_of(run) {
                if self
                    .backups
                    .remove_files(&PathBuf::from(folder).join(&file))
                    .is_err()
                {
                    all_removed = false;
                }
            }
            if all_removed {
                removed_ids.push((run.id, file));
            }
        }
        if removed_ids.is_empty() {
            return Ok(0);
        }
        let at = self.now_iso();
        self.write(|tx| {
            for (id, _) in &removed_ids {
                tx.backups().set_pruned(*id, &at)?;
            }
            let names: Vec<&str> = removed_ids.iter().map(|(_, n)| n.as_str()).collect();
            let mut rec = self.system_record(
                Some("scheduler".to_string()),
                SYSTEM_USER_ID,
                "backup.rotated",
                "backup_run",
            );
            rec.summary = Some(format!(
                "rotation removed {} automatic backup(s): {}",
                names.len(),
                names.join(", ")
            ));
            tx.audit().insert(&rec)?;
            Ok(())
        })?;
        Ok(removed_ids.len())
    }

    /// F20 `backup_list`: every backup run, newest first, with the primary folder and
    /// whether a restore is waiting.
    pub fn backup_list(&self, ctx: &Ctx, _req: Empty) -> AppResult<BackupListResponse> {
        self.authorize(ctx, Some(BACKUP_RUN))?;
        let backups = self.read(|tx| Ok(tx.backups().list()?.iter().map(info_of).collect()))?;
        Ok(BackupListResponse {
            backups,
            primary_folder: self.backups_dir.to_string_lossy().into_owned(),
            restore_pending: self.restore_pending.load(Ordering::SeqCst),
        })
    }

    /// F20-FR-005 `backup_run`: a manual backup now (any signed-in user). The copy runs
    /// outside the write transaction, so the shop keeps posting. A repeated
    /// `client_request_id` returns the first response (rule 9).
    pub fn backup_run(&self, ctx: &Ctx, req: BackupRunRequest) -> AppResult<BackupRunResponse> {
        let actor = self.authorize(ctx, Some(BACKUP_RUN))?;
        let key = request_key(&req.client_request_id)?;
        if let Some(done) = self.replayed::<BackupRunResponse>(&key, "backup_run", actor.user_id)? {
            return Ok(done);
        }
        let taken = self.take_backup(
            BackupKind::Manual,
            actor.user_id,
            ctx.client.clone(),
            "manual backup",
        )?;
        let response = BackupRunResponse {
            info: taken.info,
            warnings: taken.warnings,
        };
        self.remember(&key, "backup_run", actor.user_id, &response)?;
        Ok(response)
    }

    /// F20-FR-001/FR-003 scheduled backups, called by the host at start-up, on a timer and
    /// at close. No session is needed; the audit rows name the scheduler. Returns the backup
    /// taken, or `None` when none was due.
    ///
    /// - [`BackupTrigger::Due`]: the daily automatic backup, once the set time has passed and
    ///   no automatic backup succeeded today. A failed automatic backup waits 15 minutes.
    /// - [`BackupTrigger::Close`]: a backup when the audit log has moved since the last good
    ///   backup (data changed).
    ///
    /// Rotation runs after each automatic backup. While a restore waits, nothing is taken.
    pub fn backup_scheduled(&self, trigger: BackupTrigger) -> AppResult<Option<BackupInfo>> {
        if self.restore_pending.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let config = self.backup_config()?;
        let now = self.clock.now();
        let today = now.colombo_date();
        let runs = self.read(|tx| tx.backups().list())?;
        let auto: Vec<&BackupRunRow> = runs.iter().filter(|r| r.kind == "AUTO").collect();
        let due = match trigger {
            BackupTrigger::Due => {
                let good_today = auto.iter().any(|r| {
                    r.error.is_none() && r.file_path.is_some() && finished_day(r) == Some(today)
                });
                let recent_failure = auto.iter().any(|r| {
                    r.error.is_some()
                        && r.finished_at
                            .as_deref()
                            .and_then(|s| Timestamp::from_iso8601(s).ok())
                            .is_some_and(|t| {
                                let since = now.minutes_since(t);
                                (0..=RETRY_AFTER_FAILURE_MINUTES).contains(&since)
                            })
                });
                now.colombo_minute_of_day() >= config.auto_minutes()
                    && !good_today
                    && !recent_failure
            }
            BackupTrigger::Close => {
                let since = runs.iter().find_map(|r| r.audit_seq).unwrap_or(0);
                self.read(|tx| tx.audit().data_changes_since(since))? > 0
            }
        };
        if !due {
            return Ok(None);
        }
        let summary = match trigger {
            BackupTrigger::Due => "automatic backup",
            BackupTrigger::Close => "backup on close (data changed)",
        };
        let taken = self.take_backup(
            BackupKind::Auto,
            SYSTEM_USER_ID,
            Some("scheduler".to_string()),
            summary,
        )?;
        if taken.info.ok {
            self.rotate(&config)?;
        }
        Ok(Some(taken.info))
    }

    /// F20-FR-002 `backup_verify`: checks a backup file against its manifest (SHA-256, the
    /// integrity check and the row counts). The result is stored on the run and returned;
    /// a failed check is a result, not an error.
    pub fn backup_verify(&self, ctx: &Ctx, req: BackupVerifyRequest) -> AppResult<BackupInfo> {
        let actor = self.authorize(ctx, Some(BACKUP_RUN))?;
        let row = self.backup_row(req.id)?;
        let (verified, error) = match row.file_path.as_deref() {
            None => (
                false,
                Some("The backup has no file: it failed when it was taken".to_string()),
            ),
            Some(recorded) => {
                let check = self
                    .backups
                    .check_file(&self.resolve_backup_path(recorded))?;
                (check.problem.is_none(), check.problem)
            }
        };
        let name = row.file_path.as_deref().and_then(file_name_of);
        self.write(|tx| {
            tx.backups()
                .record_verify(row.id, verified, error.as_deref())?;
            let mut rec = self.system_record(
                ctx.client.clone(),
                actor.user_id,
                "backup.verified",
                "backup_run",
            );
            rec.entity_id = Some(row.id);
            rec.entity_code = name.clone();
            rec.summary = Some(match &error {
                None => "verified".to_string(),
                Some(problem) => format!("verification failed: {problem}"),
            });
            tx.audit().insert(&rec)?;
            Ok(())
        })?;
        let row = self.backup_row(req.id)?;
        Ok(info_of(&row))
    }

    /// F20-FR-006 `backup_manifest_get` (Owner): what a backup holds, shown before a restore.
    /// Read only.
    pub fn backup_manifest_get(
        &self,
        ctx: &Ctx,
        req: BackupIdRequest,
    ) -> AppResult<BackupManifestView> {
        self.authorize(ctx, Some(BACKUP_RESTORE))?;
        let row = self.backup_row(req.id)?;
        let recorded = row.file_path.as_deref().ok_or_else(|| {
            AppError::conflict("This backup has no file: it failed when it was taken")
        })?;
        let check = self
            .backups
            .check_file(&self.resolve_backup_path(recorded))?;
        let manifest = check.manifest.ok_or_else(|| {
            AppError::conflict(
                check
                    .problem
                    .unwrap_or_else(|| "This backup has no manifest".into()),
            )
        })?;
        Ok(BackupManifestView {
            id: row.id,
            file_name: row.file_path.as_deref().and_then(file_name_of),
            created_at: manifest.created_at,
            app_version: manifest.app_version,
            schema_version: manifest.schema_version,
            sha256: check.sha256.or(row.sha256),
            size_bytes: check.size.or(row.size).unwrap_or(0),
            integrity_check: manifest.integrity_check,
            row_counts: manifest
                .row_counts
                .into_iter()
                .map(|(table, count)| RowCount { table, count })
                .collect(),
        })
    }

    /// F20-FR-006 `backup_test_restore` (Owner): opens the backup read-only and runs every
    /// check on the copy (integrity, foreign keys, audit chain, IC-1…IC-12, row counts). The
    /// live database is not touched.
    pub fn backup_test_restore(
        &self,
        ctx: &Ctx,
        req: BackupIdRequest,
    ) -> AppResult<BackupTestRestoreResponse> {
        let actor = self.authorize(ctx, Some(BACKUP_RESTORE))?;
        let row = self.backup_row(req.id)?;
        let checked_at = self.now_iso();
        let Some(recorded) = row.file_path.as_deref() else {
            return Ok(BackupTestRestoreResponse {
                id: row.id,
                ok: false,
                problems: vec!["The backup has no file: it failed when it was taken".into()],
                row_count_mismatches: Vec::new(),
                row_counts: Vec::new(),
                checked_at,
            });
        };
        let path = self.resolve_backup_path(recorded);
        let check = self.backups.check_file(&path)?;
        let mut problems = Vec::new();
        let mut row_counts = Vec::new();
        match self.backups.inspect(&path) {
            Ok(inspection) => {
                problems.extend(inspection.problems);
                row_counts = inspection
                    .row_counts
                    .into_iter()
                    .map(|(table, count)| RowCount { table, count })
                    .collect();
            }
            Err(e) => problems.push(e.message),
        }
        if let Some(problem) = &check.problem
            && !problems.contains(problem)
        {
            problems.push(problem.clone());
        }
        let mismatches = match &check.manifest {
            Some(manifest) => manifest
                .row_counts
                .iter()
                .filter_map(|(table, expected)| {
                    let actual = row_counts
                        .iter()
                        .find(|c| &c.table == table)
                        .map_or(-1, |c| c.count);
                    (actual != *expected).then(|| {
                        format!("{table}: the manifest says {expected}, the copy has {actual}")
                    })
                })
                .collect(),
            None => Vec::new(),
        };
        problems.extend(mismatches.iter().cloned());
        let ok = problems.is_empty();
        self.write(|tx| {
            let mut rec = self.system_record(
                ctx.client.clone(),
                actor.user_id,
                "backup.test_restored",
                "backup_run",
            );
            rec.entity_id = Some(row.id);
            rec.entity_code = row.file_path.as_deref().and_then(file_name_of);
            rec.summary = Some(if ok {
                "test restore passed".to_string()
            } else {
                format!("test restore found {} problem(s)", problems.len())
            });
            tx.audit().insert(&rec)?;
            Ok(())
        })?;
        Ok(BackupTestRestoreResponse {
            id: row.id,
            ok,
            problems,
            row_count_mismatches: mismatches,
            row_counts,
            checked_at,
        })
    }

    /// F20-FR-006 `backup_restore` (Owner): the backup is checked (SHA-256, integrity, row
    /// counts, schema version), a safety copy of the live database is taken, and the restore
    /// request is written to `backups/restore-pending.json`. From then on writes are refused.
    /// The host applies the request at the next start, before it opens the database, and
    /// the shop reopens on the restored data. Nothing else changes until then.
    pub fn backup_restore(
        &self,
        ctx: &Ctx,
        req: BackupRestoreRequest,
    ) -> AppResult<BackupRestoreResponse> {
        let actor = self.authorize(ctx, Some(BACKUP_RESTORE))?;
        let key = request_key(&req.client_request_id)?;
        if let Some(done) =
            self.replayed::<BackupRestoreResponse>(&key, "backup_restore", actor.user_id)?
        {
            return Ok(done);
        }
        if self.restore_pending.load(Ordering::SeqCst) {
            return Err(AppError::conflict(
                "A restore is already waiting. Close and reopen Storeline to finish it",
            ));
        }
        let row = self.backup_row(req.id)?;
        let recorded = row.file_path.clone().ok_or_else(|| {
            AppError::conflict("This backup has no file: it failed when it was taken")
        })?;
        let backup_path = self.resolve_backup_path(&recorded);
        let check = self.backups.check_file(&backup_path)?;
        if let Some(problem) = check.problem.clone() {
            return Err(AppError::conflict(format!(
                "This backup did not pass its check ({problem}). Choose another backup"
            )));
        }
        let manifest = check.manifest.clone().ok_or_else(|| {
            AppError::conflict("This backup has no manifest and cannot be restored")
        })?;
        let current = self.read(|tx| tx.schema_version())?;
        if manifest.schema_version > current {
            return Err(AppError::conflict(
                "This backup was made by a newer version of Storeline and cannot be restored here",
            ));
        }

        // The safety copy comes first: restoring it returns the state before this request.
        let safety = self.take_backup(
            BackupKind::Safety,
            actor.user_id,
            ctx.client.clone(),
            "safety copy before restore",
        )?;
        let marker = RestoreMarker {
            backup_file: recorded.clone(),
            backup_sha256: check.sha256.clone().unwrap_or_default(),
            backup_run_id: row.id,
            safety_file: safety.path.to_string_lossy().into_owned(),
            safety_sha256: safety.info.sha256.clone().unwrap_or_default(),
            safety_started_at: safety.info.finished_at.clone(),
            requested_at: self.now_iso(),
            requested_by: actor.user_id,
        };
        let marker_path = self.backups_dir.join(RESTORE_MARKER_FILE);
        let json = serde_json::to_string_pretty(&marker)?;
        let temp = self.backups_dir.join(format!("{RESTORE_MARKER_FILE}.tmp"));
        std::fs::write(&temp, json)
            .and_then(|()| std::fs::rename(&temp, &marker_path))
            .map_err(|e| AppError::internal(format!("cannot write the restore request: {e}")))?;

        let response = BackupRestoreResponse {
            restart_required: true,
            backup: info_of(&row),
            safety: safety.info.clone(),
            message: "The restore starts when Storeline is closed and reopened. Changes made after this point are not kept.".to_string(),
        };
        let recorded_result = self.write(|tx| {
            let mut rec = self.system_record(
                ctx.client.clone(),
                actor.user_id,
                "backup.restore_requested",
                "backup_run",
            );
            rec.entity_id = Some(row.id);
            rec.entity_code = row.file_path.as_deref().and_then(file_name_of);
            rec.summary = Some(format!(
                "restore requested; safety copy {}",
                safety.info.file_name.clone().unwrap_or_default()
            ));
            tx.audit().insert(&rec)?;
            tx.idempotency().put(
                &key,
                "backup_restore",
                actor.user_id,
                &serde_json::to_string(&response)?,
                &self.now_iso(),
            )
        });
        if let Err(e) = recorded_result {
            let _ = std::fs::remove_file(&marker_path);
            return Err(e);
        }
        self.restore_pending.store(true, Ordering::SeqCst);
        Ok(response)
    }

    /// F20-FR-001/FR-004 `backup_settings_get` (Owner).
    pub fn backup_settings_get(&self, ctx: &Ctx, _req: Empty) -> AppResult<BackupSettings> {
        self.authorize(ctx, Some(SETTINGS_OWNER_ONLY))?;
        self.backup_settings_view()
    }

    fn backup_settings_view(&self) -> AppResult<BackupSettings> {
        let config = self.backup_config()?;
        Ok(BackupSettings {
            auto_time: config.auto_time.clone(),
            primary_folder: self.backups_dir.to_string_lossy().into_owned(),
            extra_folders: vec![config.extra[0].clone(), config.extra[1].clone()],
            keep_daily: config.keep_daily,
            keep_weekly: config.keep_weekly,
            keep_monthly: config.keep_monthly,
        })
    }

    /// F20 `backup_settings_update` (Owner): the daily time, up to two extra folders and the
    /// rotation counts. Each change is validated and audited like any setting (F02).
    /// Encryption is deferred (F20-FR-007).
    pub fn backup_settings_update(
        &self,
        ctx: &Ctx,
        req: BackupSettingsUpdateRequest,
    ) -> AppResult<BackupSettings> {
        self.authorize(ctx, Some(SETTINGS_OWNER_ONLY))?;
        let mut errors = Vec::new();
        let field = |name: &str, code: &str, message: &str| sl_contract::dto::FieldError {
            field: name.to_string(),
            line_no: None,
            code: code.to_string(),
            message: message.to_string(),
        };
        if SettingKey::BackupAutoTime
            .spec()
            .validate(DomainValue::Str(&req.auto_time))
            .is_err()
        {
            errors.push(field(
                "auto_time",
                "INVALID_TIME",
                "Use the daily backup time as HH:MM (24-hour)",
            ));
        }
        if req.extra_folders.len() > 2 {
            errors.push(field(
                "extra_folders",
                "TOO_MANY",
                "At most two extra backup folders",
            ));
        }
        let primary = self.backups_dir.to_string_lossy().into_owned();
        let mut seen: Vec<String> = Vec::new();
        for (i, folder) in req.extra_folders.iter().enumerate() {
            let name = format!("extra_folders[{i}]");
            let t = folder.trim();
            if !is_valid_folder(t) {
                errors.push(field(
                    &name,
                    "INVALID_FOLDER",
                    "Use the full path of the folder",
                ));
            } else if !t.is_empty() {
                if t == primary {
                    errors.push(field(
                        &name,
                        "DUPLICATE",
                        "That is the primary backup folder",
                    ));
                } else if seen.iter().any(|s| s == t) {
                    errors.push(field(&name, "DUPLICATE", "That folder is already a target"));
                }
                seen.push(t.to_string());
            }
        }
        if req.keep_daily < 1 {
            errors.push(field(
                "keep_daily",
                "OUT_OF_RANGE",
                "Keep at least one daily backup",
            ));
        }
        if !(0..=52).contains(&req.keep_weekly) {
            errors.push(field(
                "keep_weekly",
                "OUT_OF_RANGE",
                "Keep between 0 and 52 weekly backups",
            ));
        }
        if !(0..=36).contains(&req.keep_monthly) {
            errors.push(field(
                "keep_monthly",
                "OUT_OF_RANGE",
                "Keep between 0 and 36 monthly backups",
            ));
        }
        if !errors.is_empty() {
            return Err(AppError::fields(errors));
        }
        let mut extra = req.extra_folders.clone();
        extra.resize(2, String::new());
        let values = vec![
            SettingValue {
                key: SettingKey::BackupAutoTime.key().to_string(),
                value: serde_json::json!(req.auto_time),
            },
            SettingValue {
                key: SettingKey::BackupExtraFolder1.key().to_string(),
                value: serde_json::json!(extra[0].trim()),
            },
            SettingValue {
                key: SettingKey::BackupExtraFolder2.key().to_string(),
                value: serde_json::json!(extra[1].trim()),
            },
            SettingValue {
                key: SettingKey::BackupKeepDaily.key().to_string(),
                value: serde_json::json!(req.keep_daily),
            },
            SettingValue {
                key: SettingKey::BackupKeepWeekly.key().to_string(),
                value: serde_json::json!(req.keep_weekly),
            },
            SettingValue {
                key: SettingKey::BackupKeepMonthly.key().to_string(),
                value: serde_json::json!(req.keep_monthly),
            },
        ];
        // The settings service validates every value against the catalogue and audits
        // each change (F02-FR-003/006).
        self.settings_update(ctx, SettingsUpdateRequest { values })?;
        self.backup_settings_view()
    }

    /// F20-FR-008 `integrity_check_run`: IC-1…IC-12, the audit hash chain, foreign keys and
    /// SQLite `integrity_check`, grouped per check. Reports only; nothing is changed.
    pub fn integrity_check_run(&self, ctx: &Ctx, _req: Empty) -> AppResult<IntegrityRunResponse> {
        self.authorize(ctx, Some(INTEGRITY_RUN))?;
        let problems = self.maintenance.integrity_problems()?;
        Ok(integrity_report(&problems, self.now_iso()))
    }

    /// F20-FR-009 `maintenance_run` (Owner): the search index rebuild, `ANALYZE`, `VACUUM`,
    /// log clean-up and a quick integrity check. It runs only when no other user is signed
    /// in. A repeated `client_request_id` returns the first response (rule 9).
    pub fn maintenance_run(
        &self,
        ctx: &Ctx,
        req: MaintenanceRunRequest,
    ) -> AppResult<MaintenanceRunResponse> {
        let actor = self.authorize(ctx, Some(MAINTENANCE_RUN))?;
        let key = request_key(&req.client_request_id)?;
        if let Some(done) =
            self.replayed::<MaintenanceRunResponse>(&key, "maintenance_run", actor.user_id)?
        {
            return Ok(done);
        }
        let others = self.read(|tx| tx.sessions().count_open_except(actor.user_id))?;
        if others > 0 {
            return Err(AppError::conflict(
                "Other users are signed in. Run maintenance when everyone else has signed out",
            ));
        }
        let mut steps = Vec::new();
        steps.push(match self.maintenance.rebuild_search_index() {
            Ok(n) => MaintenanceStep {
                name: "search_index".into(),
                ok: true,
                detail: format!("{n} item(s) indexed"),
            },
            Err(e) => MaintenanceStep {
                name: "search_index".into(),
                ok: false,
                detail: e.message,
            },
        });
        steps.push(match self.maintenance.analyze_and_vacuum() {
            Ok(()) => MaintenanceStep {
                name: "analyze_vacuum".into(),
                ok: true,
                detail: "statistics updated and the file compacted".into(),
            },
            Err(e) => MaintenanceStep {
                name: "analyze_vacuum".into(),
                ok: false,
                detail: e.message,
            },
        });
        steps.push(match &self.logs_dir {
            None => MaintenanceStep {
                name: "log_cleanup".into(),
                ok: true,
                detail: "no log folder is configured".into(),
            },
            Some(dir) => match prune_logs(dir, LOG_RETENTION_DAYS) {
                Ok(n) => MaintenanceStep {
                    name: "log_cleanup".into(),
                    ok: true,
                    detail: format!("{n} log file(s) older than {LOG_RETENTION_DAYS} days removed"),
                },
                Err(e) => MaintenanceStep {
                    name: "log_cleanup".into(),
                    ok: false,
                    detail: e.message,
                },
            },
        });
        let problems = self.maintenance.integrity_problems()?;
        steps.push(MaintenanceStep {
            name: "integrity".into(),
            ok: problems.is_empty(),
            detail: if problems.is_empty() {
                "every check holds".into()
            } else {
                format!("{} problem(s): see the integrity report", problems.len())
            },
        });

        let ran_at = self.now_iso();
        let response = MaintenanceRunResponse {
            steps: steps.clone(),
            ran_at: ran_at.clone(),
        };
        let summary = steps
            .iter()
            .map(|s| format!("{}: {}", s.name, s.detail))
            .collect::<Vec<_>>()
            .join("; ");
        let json = serde_json::to_string(&response)?;
        self.write(|tx| {
            let mut rec = self.system_record(
                ctx.client.clone(),
                actor.user_id,
                "maintenance.run",
                "maintenance",
            );
            rec.summary = Some(summary.clone());
            tx.audit().insert(&rec)?;
            tx.idempotency()
                .put(&key, "maintenance_run", actor.user_id, &json, &ran_at)
        })?;
        Ok(response)
    }

    /// The backup run with `id`, or `NOT_FOUND`.
    fn backup_row(&self, id: i64) -> AppResult<BackupRunRow> {
        self.read(|tx| tx.backups().get(id))?
            .ok_or_else(|| AppError::not_found("That backup no longer exists"))
    }

    /// The recorded path of a backup, or the same file name in the backups folder when
    /// the data folder has moved since the backup was taken.
    fn resolve_backup_path(&self, recorded: &str) -> PathBuf {
        let path = PathBuf::from(recorded);
        if path.exists() {
            return path;
        }
        match file_name_of(recorded) {
            Some(name) => self.backups_dir.join(name),
            None => path,
        }
    }
}

/// Group the problems by check and report every check (IC-1…IC-12 and the three structural
/// checks), plus `other` when a problem matches none of them.
fn integrity_report(problems: &[String], ran_at: String) -> IntegrityRunResponse {
    let mut names: Vec<String> = (1..=12).map(|n| format!("IC-{n}")).collect();
    names.extend(["audit chain", "foreign keys", "sqlite integrity"].map(String::from));
    let mut checks: Vec<IntegrityCheckRow> = names
        .iter()
        .map(|name| IntegrityCheckRow {
            check: name.clone(),
            ok: true,
            problems: Vec::new(),
        })
        .collect();
    for problem in problems {
        let group = integrity_group(problem);
        match checks.iter_mut().find(|c| c.check == group) {
            Some(row) => {
                row.problems.push(problem.clone());
                row.ok = false;
            }
            None => checks.push(IntegrityCheckRow {
                check: "other".to_string(),
                ok: false,
                problems: vec![problem.clone()],
            }),
        }
    }
    let problem_count = i64::try_from(problems.len()).unwrap_or(i64::MAX);
    IntegrityRunResponse {
        ok: problems.is_empty(),
        problem_count,
        checks,
        ran_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f20_fr_002_problems_are_grouped_by_their_check() {
        let report = integrity_report(
            &[
                "IC-1: item 3 balance 4 != movement sum 5".to_string(),
                "audit: hash chain is broken at row 9".to_string(),
                "foreign key: table x rowid Some(1) has no parent in y".to_string(),
                "weird thing".to_string(),
            ],
            "2026-12-15T00:00:00.000Z".to_string(),
        );
        assert!(!report.ok);
        assert_eq!(report.problem_count, 4);
        let get = |name: &str| report.checks.iter().find(|c| c.check == name).unwrap();
        assert_eq!(get("IC-1").problems.len(), 1);
        assert!(!get("IC-1").ok);
        assert!(get("IC-2").ok);
        assert_eq!(get("audit chain").problems.len(), 1);
        assert_eq!(get("foreign keys").problems.len(), 1);
        assert_eq!(get("other").problems, vec!["weird thing".to_string()]);
    }

    #[test]
    fn f20_fr_004_extra_folders_skip_empty_duplicates_and_the_primary() {
        let config = BackupConfig {
            auto_time: "13:00".into(),
            extra: vec!["/mnt/usb".into(), "/mnt/usb".into()],
            keep_daily: 7,
            keep_weekly: 4,
            keep_monthly: 12,
        };
        assert_eq!(
            config.extra_folders(Path::new("/data/backups")),
            vec![PathBuf::from("/mnt/usb")]
        );
        let primary = BackupConfig {
            extra: vec!["/data/backups".into(), String::new()],
            ..config.clone()
        };
        assert!(primary.extra_folders(Path::new("/data/backups")).is_empty());
    }

    #[test]
    fn f20_fr_001_auto_time_reads_hh_mm() {
        let mut config = BackupConfig {
            auto_time: "13:00".into(),
            extra: vec![String::new(), String::new()],
            keep_daily: 7,
            keep_weekly: 4,
            keep_monthly: 12,
        };
        assert_eq!(config.auto_minutes(), 13 * 60);
        config.auto_time = "garbage".into();
        assert_eq!(config.auto_minutes(), 13 * 60);
    }
}
