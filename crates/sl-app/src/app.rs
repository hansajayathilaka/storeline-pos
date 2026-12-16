//! The application facade. Every command is a method on [`App`] with the same
//! name (`App::users_list(&ctx, req)`), so adapters can be generated from the
//! command list (backend plan §4.2).

use crate::ctx::{Ctx, SessionStore};
use crate::error::{AppError, AppResult};
use crate::ports::{
    AuditRecord, BackupFiles, Clock, DbMaintenance, EndReason, IdGen, SecretHasher, Store, Tx,
};
use crate::render::{PrintSink, Renderer};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sl_contract::backup::RESTORE_MARKER_FILE;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The reserved, non-login user that owns migrations, seeds and jobs (D-5).
pub const SYSTEM_USER_ID: i64 = 1;

/// Wiring for [`App::new`].
pub struct AppDeps {
    pub store: Arc<dyn Store>,
    pub clock: Arc<dyn Clock>,
    pub ids: Arc<dyn IdGen>,
    pub hasher: Arc<dyn SecretHasher>,
    pub renderer: Arc<dyn Renderer>,
    pub print_sink: Arc<dyn PrintSink>,
    /// Online copies, verification and the folder backups are written to (F20).
    pub backups: Arc<dyn BackupFiles>,
    /// Upkeep and diagnostics on the live database (F20-FR-008, FR-009).
    pub maintenance: Arc<dyn DbMaintenance>,
    /// The primary backup folder (`<data folder>/backups`).
    pub backups_dir: PathBuf,
    /// The folder of the rolling log files, pruned by maintenance (F20-FR-009). `None`
    /// when the host keeps no log files.
    pub logs_dir: Option<PathBuf>,
    pub app_version: String,
}

pub struct App {
    pub(crate) store: Arc<dyn Store>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) ids: Arc<dyn IdGen>,
    pub(crate) hasher: Arc<dyn SecretHasher>,
    pub(crate) renderer: Arc<dyn Renderer>,
    pub(crate) print_sink: Arc<dyn PrintSink>,
    pub(crate) backups: Arc<dyn BackupFiles>,
    pub(crate) maintenance: Arc<dyn DbMaintenance>,
    pub(crate) backups_dir: PathBuf,
    pub(crate) logs_dir: Option<PathBuf>,
    pub(crate) sessions: SessionStore,
    pub(crate) dummy_hash: std::sync::OnceLock<String>,
    pub(crate) app_version: String,
    /// A restore was requested and waits for the next start (F20-FR-006). While it is
    /// set, no write is accepted, so nothing entered now is lost when the database file
    /// is replaced.
    pub(crate) restore_pending: AtomicBool,
}

impl App {
    /// Build the app. Sessions left open by a previous run end with `RESTART`
    /// (backend plan D-6: live sessions are in memory only).
    pub fn new(deps: AppDeps) -> AppResult<Self> {
        let app = Self {
            store: deps.store,
            clock: deps.clock,
            ids: deps.ids,
            hasher: deps.hasher,
            renderer: deps.renderer,
            print_sink: deps.print_sink,
            backups: deps.backups,
            maintenance: deps.maintenance,
            backups_dir: deps.backups_dir,
            logs_dir: deps.logs_dir,
            sessions: SessionStore::default(),
            dummy_hash: std::sync::OnceLock::new(),
            app_version: deps.app_version,
            restore_pending: AtomicBool::new(false),
        };
        let at = app.now_iso();
        app.write(|tx| tx.sessions().end_all_open(&at, EndReason::Restart))?;
        // A marker left by a restore request that has not been applied yet keeps writes
        // refused from now on (the host applies it before it opens the database).
        let pending = app.backups_dir.join(RESTORE_MARKER_FILE).exists();
        app.restore_pending.store(pending, Ordering::SeqCst);
        Ok(app)
    }

    pub fn app_version(&self) -> &str {
        &self.app_version
    }

    /// Run `f` on a read-only connection.
    pub fn read<T>(&self, f: impl FnOnce(&dyn Tx) -> AppResult<T>) -> AppResult<T> {
        let mut f = Some(f);
        let mut out = None;
        self.store.read_tx(&mut |tx| {
            let f = f
                .take()
                .ok_or_else(|| AppError::internal("read closure called twice"))?;
            out = Some(f(tx)?);
            Ok(())
        })?;
        out.ok_or_else(|| AppError::internal("read closure not called"))
    }

    /// Run `f` in one write transaction (rule 2); commits only on `Ok`. Refused while a
    /// restore waits for the next start (F20-FR-006).
    pub fn write<T>(&self, f: impl FnOnce(&dyn Tx) -> AppResult<T>) -> AppResult<T> {
        if self.restore_pending.load(Ordering::SeqCst) {
            return Err(AppError::conflict(
                "A backup restore is waiting. Close and reopen Storeline to finish it; changes made now would be lost",
            ));
        }
        let mut f = Some(f);
        let mut out = None;
        self.store.write_tx(&mut |tx| {
            let f = f
                .take()
                .ok_or_else(|| AppError::internal("write closure called twice"))?;
            out = Some(f(tx)?);
            Ok(())
        })?;
        out.ok_or_else(|| AppError::internal("write closure not called"))
    }

    pub(crate) fn now_iso(&self) -> String {
        self.clock.now().to_iso8601()
    }

    /// An audit record stamped with the time, client and app version.
    pub(crate) fn audit_record(
        &self,
        ctx: &Ctx,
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
            client: ctx.client.clone(),
            app_version: Some(self.app_version.clone()),
        }
    }

    /// `n` random bytes as lower-case hex (session and approval tokens).
    pub(crate) fn random_hex(&self, n: usize) -> AppResult<String> {
        let bytes = self.ids.random_bytes(n)?;
        Ok(bytes.iter().fold(String::with_capacity(n * 2), |mut s, b| {
            use std::fmt::Write;
            let _ = write!(s, "{b:02x}");
            s
        }))
    }
}

/// Rule 9: run `f` once per `client_request_id`; a repeat returns the stored
/// response. A key reused for another command or user is a `CONFLICT`.
pub(crate) fn idempotent<T: Serialize + DeserializeOwned>(
    tx: &dyn Tx,
    client_request_id: &str,
    command: &str,
    user_id: i64,
    at: &str,
    f: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    let key = client_request_id.trim();
    if key.is_empty() || key.len() > 64 {
        return Err(AppError::invalid(
            "client_request_id",
            "REQUIRED",
            "A request id of 1 to 64 characters is required",
        ));
    }
    if let Some(stored) = tx.idempotency().get(key)? {
        if stored.command != command || stored.user_id != user_id {
            return Err(AppError::conflict(
                "This request id was already used for another request",
            ));
        }
        return Ok(serde_json::from_str(&stored.response_json)?);
    }
    let response = f()?;
    let json = serde_json::to_string(&response)?;
    tx.idempotency().put(key, command, user_id, &json, at)?;
    Ok(response)
}

/// `{"field": [old, new]}` for every changed field (F21-FR-001).
#[derive(Debug, Default)]
pub(crate) struct Diff(serde_json::Map<String, serde_json::Value>);

impl Diff {
    pub(crate) fn field<T: Serialize + PartialEq>(&mut self, name: &str, old: &T, new: &T) {
        if old != new {
            self.0.insert(
                name.to_string(),
                serde_json::json!([
                    serde_json::to_value(old).ok(),
                    serde_json::to_value(new).ok()
                ]),
            );
        }
    }

    /// Record a value that has no "before" (create) or no "after" (delete).
    pub(crate) fn set<T: Serialize>(&mut self, name: &str, value: &T) {
        self.0.insert(
            name.to_string(),
            serde_json::to_value(value).unwrap_or(serde_json::Value::Null),
        );
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn to_json(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| serde_json::Value::Object(self.0.clone()).to_string())
    }
}
