//! F20 backups (F20-FR-001, FR-002, FR-005): the backup history, a manual backup and a
//! verification of a backup file. A backup is an online SQLite copy with a manifest
//! (`sl-infra-backup`, reached through [`BackupFiles`]). Each run is one `backup_runs`
//! row and one audit row. Restore is not a command here (F20-FR-006 is CLI-only).

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{BackupRunRow, NewBackupRun};
use sl_contract::common::Empty;
use sl_contract::dto::BackupKind;
use sl_contract::dto::{BackupInfo, BackupListResponse, BackupRunResponse, BackupVerifyRequest};
use sl_contract::permissions::BACKUP_RUN;
use std::path::{Path, PathBuf};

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

/// The DTO of a `backup_runs` row. A run with an error is not `ok`.
pub(crate) fn info_of(row: &BackupRunRow) -> BackupInfo {
    let targets = row
        .targets_json
        .as_deref()
        .and_then(|j| serde_json::from_str::<Vec<String>>(j).ok())
        .unwrap_or_default();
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
        targets,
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

impl App {
    /// F20 `backup_list`: every backup run, newest first.
    pub fn backup_list(&self, ctx: &Ctx, _req: Empty) -> AppResult<BackupListResponse> {
        self.authorize(ctx, Some(BACKUP_RUN))?;
        self.read(|tx| {
            Ok(BackupListResponse {
                backups: tx.backups().list()?.iter().map(info_of).collect(),
            })
        })
    }

    /// F20-FR-005 `backup_run`: an online copy of the live database into the backups
    /// folder, with its manifest. The copy runs outside the write transaction, so the
    /// shop keeps posting; the run row and its audit row commit together. A failed copy
    /// is recorded as a failed run and returned as an error.
    pub fn backup_run(&self, ctx: &Ctx, _req: Empty) -> AppResult<BackupRunResponse> {
        let actor = self.authorize(ctx, Some(BACKUP_RUN))?;
        let started = self.now_iso();
        let stamp = self.clock.now().colombo_file_stamp();
        std::fs::create_dir_all(&self.backups_dir)
            .map_err(|e| AppError::internal(format!("cannot create the backups folder: {e}")))?;
        let file_name = free_file_name(&self.backups_dir, &stamp)?;
        let dest = self.backups_dir.join(&file_name);
        let targets_json =
            serde_json::to_string(&[self.backups_dir.to_string_lossy().into_owned()])?;

        match self.backups.copy_live(&dest) {
            Ok(copy) => {
                let finished = self.now_iso();
                let path = dest.to_string_lossy().into_owned();
                let id = self.write(|tx| {
                    let id = tx.backups().insert(&NewBackupRun {
                        started_at: &started,
                        finished_at: Some(&finished),
                        kind: kind_text(BackupKind::Manual),
                        file_path: Some(&path),
                        size: Some(copy.size),
                        sha256: Some(&copy.sha256),
                        targets_json: Some(&targets_json),
                        verified: true,
                        error: None,
                    })?;
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "backup.created", "backup_run");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(file_name.clone());
                    rec.summary = Some("manual backup".to_string());
                    tx.audit().insert(&rec)?;
                    Ok(id)
                })?;
                let row = self
                    .read(|tx| tx.backups().get(id))?
                    .ok_or_else(|| AppError::internal("the new backup run is missing"))?;
                Ok(BackupRunResponse {
                    info: info_of(&row),
                    warning: None,
                })
            }
            Err(e) => {
                let finished = self.now_iso();
                let message = e.message.clone();
                self.write(|tx| {
                    tx.backups().insert(&NewBackupRun {
                        started_at: &started,
                        finished_at: Some(&finished),
                        kind: kind_text(BackupKind::Manual),
                        file_path: None,
                        size: None,
                        sha256: None,
                        targets_json: Some(&targets_json),
                        verified: false,
                        error: Some(&message),
                    })?;
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "backup.failed", "backup_run");
                    rec.summary = Some(message.clone());
                    tx.audit().insert(&rec)?;
                    Ok(())
                })?;
                Err(e)
            }
        }
    }

    /// F20-FR-002 `backup_verify`: checks a backup file against its manifest (SHA-256) and
    /// runs `integrity_check` on it. The result is stored on the run and returned; a failed
    /// check is a result, not an error.
    pub fn backup_verify(&self, ctx: &Ctx, req: BackupVerifyRequest) -> AppResult<BackupInfo> {
        let actor = self.authorize(ctx, Some(BACKUP_RUN))?;
        let row = self
            .read(|tx| tx.backups().get(req.id))?
            .ok_or_else(|| AppError::not_found("That backup no longer exists"))?;
        let (verified, error) = match row.file_path.as_deref() {
            None => (
                false,
                Some("The backup has no file: it failed when it was taken".to_string()),
            ),
            Some(recorded) => {
                let path = self.resolve_backup_path(recorded);
                let check = self.backups.check_file(&path)?;
                match check.problem {
                    None => (true, None),
                    Some(problem) => (false, Some(problem)),
                }
            }
        };
        let name = row.file_path.as_deref().and_then(file_name_of);
        self.write(|tx| {
            tx.backups()
                .record_verify(row.id, verified, error.as_deref())?;
            let mut rec = self.audit_record(ctx, actor.user_id, "backup.verified", "backup_run");
            rec.entity_id = Some(row.id);
            rec.entity_code = name.clone();
            rec.summary = Some(match &error {
                None => "verified".to_string(),
                Some(problem) => format!("verification failed: {problem}"),
            });
            tx.audit().insert(&rec)?;
            Ok(())
        })?;
        let row = self
            .read(|tx| tx.backups().get(req.id))?
            .ok_or_else(|| AppError::internal("the backup run is missing"))?;
        Ok(info_of(&row))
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
