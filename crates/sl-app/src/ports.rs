//! Ports: what the application needs from the outside world (backend plan §4.2).
//!
//! Infrastructure implements them (`sl-infra-sqlite` for [`Store`] and the
//! repositories, Argon2id for [`SecretHasher`]); tests plug in a fixed clock.
//! Every port is synchronous: services run on a blocking thread.

use crate::error::AppResult;
use sl_contract::dto::{
    AuditEntry, AuditFilter, CompanyProfile, DocumentPrinterMapEntry, PrinterProfile, RefEntry,
    RefKind, RefUsage,
};
use sl_domain::date::{DateYmd, Timestamp};

// ── Clock, ids, secrets ───────────────────────────────────────────────────────

/// Wall clock and business date (architecture §8).
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;

    /// Today's business date (Asia/Colombo calendar day).
    fn business_date(&self) -> DateYmd {
        self.now().colombo_date()
    }
}

/// The real clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now_utc()
    }
}

/// Source of unguessable bytes for session tokens, approval tokens and
/// recovery codes.
pub trait IdGen: Send + Sync {
    fn random_bytes(&self, n: usize) -> AppResult<Vec<u8>>;
}

/// One-way hashing of passwords, PINs and recovery codes (SEC-002: Argon2id).
pub trait SecretHasher: Send + Sync {
    fn hash(&self, secret: &str) -> AppResult<String>;
    fn verify(&self, secret: &str, stored: &str) -> bool;
}

// ── Store and transactions ────────────────────────────────────────────────────

/// The unit of work (rule 2). `write_tx` runs the closure in one
/// `BEGIN IMMEDIATE` transaction and commits only when it returns `Ok`;
/// `read_tx` runs it on a read-only connection.
///
/// Object-safe on purpose; use [`crate::App`]'s generic `read`/`write`
/// helpers, which return a value.
pub trait Store: Send + Sync {
    fn read_tx(&self, f: &mut dyn FnMut(&dyn Tx) -> AppResult<()>) -> AppResult<()>;
    fn write_tx(&self, f: &mut dyn FnMut(&dyn Tx) -> AppResult<()>) -> AppResult<()>;
}

/// Repositories bound to one transaction. Audit rows written through
/// [`Tx::audit`] commit or roll back with the change they describe (SEC-008).
/// Inside `read_tx` the connection is query-only, so a write fails.
pub trait Tx {
    fn schema_version(&self) -> AppResult<i64>;
    fn users(&self) -> &dyn UserRepo;
    fn roles(&self) -> &dyn RoleRepo;
    fn sessions(&self) -> &dyn SessionRepo;
    fn approvals(&self) -> &dyn ApprovalRepo;
    fn recovery(&self) -> &dyn RecoveryRepo;
    fn company(&self) -> &dyn CompanyRepo;
    fn settings(&self) -> &dyn SettingsRepo;
    fn series(&self) -> &dyn SeriesRepo;
    fn printers(&self) -> &dyn PrinterRepo;
    fn refdata(&self) -> &dyn RefRepo;
    fn audit(&self) -> &dyn AuditRepo;
    fn idempotency(&self) -> &dyn IdempotencyRepo;
}

// ── Users, roles, sessions ────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRow {
    pub id: i64,
    pub code: String,
    pub full_name: String,
    pub password_hash: Option<String>,
    pub pin_hash: Option<String>,
    pub is_system: bool,
    pub failed_attempts: i64,
    pub locked_until: Option<String>,
    pub default_printer_profile_id: Option<i64>,
    pub last_login_at: Option<String>,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct NewUser<'a> {
    pub code: &'a str,
    pub full_name: &'a str,
    pub password_hash: Option<&'a str>,
    pub pin_hash: Option<&'a str>,
    pub default_printer_profile_id: Option<i64>,
    pub at: &'a str,
    pub by: i64,
}

pub trait UserRepo {
    fn get(&self, id: i64) -> AppResult<Option<UserRow>>;
    fn find_by_code(&self, code: &str) -> AppResult<Option<UserRow>>;
    /// Login users (never the reserved SYSTEM user), by code.
    fn list(&self, include_inactive: bool) -> AppResult<Vec<UserRow>>;
    /// Active, non-system users holding the OWNER role (F01-BR-003).
    fn active_owner_ids(&self) -> AppResult<Vec<i64>>;
    fn insert(&self, user: &NewUser<'_>) -> AppResult<i64>;
    /// Master-data edit: bumps `row_version`.
    fn update_profile(
        &self,
        id: i64,
        full_name: &str,
        is_active: bool,
        default_printer_profile_id: Option<i64>,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    fn set_password_hash(&self, id: i64, hash: &str, at: &str, by: i64) -> AppResult<()>;
    fn set_pin_hash(&self, id: i64, hash: Option<&str>, at: &str, by: i64) -> AppResult<()>;
    /// Failed-attempt counter and lock (SEC-003). Not a master edit.
    fn set_lock_state(
        &self,
        id: i64,
        failed_attempts: i64,
        locked_until: Option<&str>,
    ) -> AppResult<()>;
    fn record_login(&self, id: i64, at: &str) -> AppResult<()>;
    fn role_codes(&self, id: i64) -> AppResult<Vec<String>>;
    fn set_roles(&self, id: i64, role_ids: &[i64]) -> AppResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub is_system: bool,
    pub allow_pin_login: bool,
    pub idle_minutes: i64,
    pub backdate_days: i64,
    pub is_active: bool,
    pub row_version: i64,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RoleFields<'a> {
    pub name: &'a str,
    pub allow_pin_login: bool,
    pub idle_minutes: i64,
    pub backdate_days: i64,
}

pub trait RoleRepo {
    fn list(&self) -> AppResult<Vec<RoleRow>>;
    fn by_code(&self, code: &str) -> AppResult<Option<RoleRow>>;
    /// Active roles of a user, with permissions.
    fn for_user(&self, user_id: i64) -> AppResult<Vec<RoleRow>>;
    fn insert(&self, code: &str, fields: &RoleFields<'_>, at: &str, by: i64) -> AppResult<i64>;
    fn update(&self, id: i64, fields: &RoleFields<'_>, at: &str, by: i64) -> AppResult<()>;
    fn set_permissions(&self, id: i64, permissions: &[String]) -> AppResult<()>;
}

/// Why a session ended (`sessions.end_reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Logout,
    Idle,
    Restart,
    Switch,
}

impl EndReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Logout => "LOGOUT",
            Self::Idle => "IDLE",
            Self::Restart => "RESTART",
            Self::Switch => "SWITCH",
        }
    }
}

/// Session rows keep the history; live sessions are held in memory
/// (backend plan D-6). Tokens are stored hashed.
pub trait SessionRepo {
    fn insert(&self, token: &str, user_id: i64, client: Option<&str>, at: &str) -> AppResult<i64>;
    fn touch(&self, id: i64, at: &str) -> AppResult<()>;
    fn end(&self, id: i64, at: &str, reason: EndReason) -> AppResult<()>;
    /// End every open session (start-up: `RESTART`). Returns how many.
    fn end_all_open(&self, at: &str, reason: EndReason) -> AppResult<usize>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRow {
    pub id: i64,
    pub action: String,
    pub approver_id: i64,
    pub requested_by: i64,
    pub expires_at: String,
    pub used_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewApproval<'a> {
    pub token: &'a str,
    pub action: &'a str,
    pub approver_id: i64,
    pub requested_by: i64,
    pub reason: &'a str,
    pub created_at: &'a str,
    pub expires_at: &'a str,
}

/// Supervisor approvals (F01-FR-007). Tokens are stored hashed.
pub trait ApprovalRepo {
    fn insert(&self, approval: &NewApproval<'_>) -> AppResult<i64>;
    fn find_by_token(&self, token: &str) -> AppResult<Option<ApprovalRow>>;
    /// Marks the approval used; `false` if it was already used.
    fn mark_used(
        &self,
        id: i64,
        at: &str,
        source_type: Option<&str>,
        source_id: Option<i64>,
    ) -> AppResult<bool>;
}

/// Owner recovery codes (F01-FR-010), stored as Argon2id hashes.
pub trait RecoveryRepo {
    fn insert(&self, code_hash: &str, at: &str) -> AppResult<i64>;
    /// The newest unused code: `(id, code_hash)`.
    fn latest_unused(&self) -> AppResult<Option<(i64, String)>>;
    /// Retire every unused code (a new one replaces them).
    fn mark_all_used(&self, at: &str) -> AppResult<()>;
}

// ── Company, settings, numbering, printers ────────────────────────────────────

pub trait CompanyRepo {
    /// `None` until the profile is first saved.
    fn get(&self) -> AppResult<Option<CompanyProfile>>;
    /// Insert or update the single row; bumps `row_version`.
    fn save(&self, profile: &CompanyProfile, at: &str, by: i64) -> AppResult<()>;
}

/// Overrides only; defaults live in the catalogue (backend plan D-4).
pub trait SettingsRepo {
    /// `(key, value_json)` for every stored override.
    fn overrides(&self) -> AppResult<Vec<(String, String)>>;
    fn upsert(&self, key: &str, value_json: &str, at: &str, by: i64) -> AppResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesRow {
    pub code: String,
    pub prefix: String,
    pub next_number: i64,
    pub padding: i64,
    pub yearly_reset: bool,
    pub last_reset_year: Option<i32>,
    pub row_version: i64,
}

pub trait SeriesRepo {
    fn list(&self) -> AppResult<Vec<SeriesRow>>;
    fn get(&self, code: &str) -> AppResult<Option<SeriesRow>>;
    /// Writes every column of `row` and bumps `row_version`.
    fn save(&self, row: &SeriesRow) -> AppResult<()>;
}

pub trait PrinterRepo {
    fn profiles(&self) -> AppResult<Vec<PrinterProfile>>;
    fn document_map(&self) -> AppResult<Vec<DocumentPrinterMapEntry>>;
}

// ── Reference lists ───────────────────────────────────────────────────────────

/// How an entry is addressed: by id, or by code for units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefId {
    Id(i64),
    Code(String),
}

/// Validated, normalised values to write (see `refdata` service).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefValues {
    pub name: String,
    pub name_key: String,
    pub code: Option<String>,
    pub parent_id: Option<i64>,
    pub default_margin_bp: Option<i32>,
    pub short_code: Option<String>,
    pub brand_id: Option<i64>,
    pub vehicle_type: Option<String>,
    pub allows_decimal: Option<bool>,
}

pub trait RefRepo {
    fn list(&self, kind: RefKind, include_inactive: bool) -> AppResult<Vec<RefEntry>>;
    fn get(&self, kind: RefKind, id: &RefId) -> AppResult<Option<RefEntry>>;
    fn insert(&self, kind: RefKind, values: &RefValues, at: &str, by: i64) -> AppResult<RefId>;
    /// Also refreshes the search rows of items that show the name.
    fn update(
        &self,
        kind: RefKind,
        id: &RefId,
        values: &RefValues,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    fn set_active(
        &self,
        kind: RefKind,
        id: &RefId,
        active: bool,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    fn delete(&self, kind: RefKind, id: &RefId) -> AppResult<()>;
    fn usage(&self, kind: RefKind, id: &RefId) -> AppResult<RefUsage>;
    /// Move every reference from `source` to `target` (F03-FR-004); returns
    /// what moved. Items that move get a new `row_version`. The caller
    /// deactivates `source`.
    fn merge(
        &self,
        kind: RefKind,
        source: &RefId,
        target: &RefId,
        at: &str,
        by: i64,
    ) -> AppResult<RefUsage>;
}

// ── Audit and idempotency ─────────────────────────────────────────────────────

/// One audit event (F21-FR-002). `diff_json` holds `{"field": [old, new]}`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditRecord {
    pub at: String,
    pub user_id: i64,
    pub approver_id: Option<i64>,
    pub action: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<i64>,
    pub entity_code: Option<String>,
    pub summary: Option<String>,
    pub diff_json: Option<String>,
    pub client: Option<String>,
    pub app_version: Option<String>,
}

/// `at` bounds for a search, as UTC ISO strings (`from` inclusive, `to` exclusive).
#[derive(Debug, Clone, Default)]
pub struct AuditQuery {
    pub filter: AuditFilter,
    pub at_from: Option<String>,
    pub at_to: Option<String>,
    pub limit: i64,
    pub offset: i64,
}

pub trait AuditRepo {
    /// Append one row to the hash chain (F21-FR-003).
    fn insert(&self, record: &AuditRecord) -> AppResult<i64>;
    /// Matching rows, newest first, and the total count.
    fn search(&self, query: &AuditQuery) -> AppResult<(Vec<AuditEntry>, i64)>;
    /// `(rows_checked, first_bad_id)`.
    fn verify_chain(&self) -> AppResult<(i64, Option<i64>)>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredResponse {
    pub command: String,
    pub user_id: i64,
    pub response_json: String,
}

/// Rule 9: a repeated `client_request_id` returns the first response.
pub trait IdempotencyRepo {
    fn get(&self, client_request_id: &str) -> AppResult<Option<StoredResponse>>;
    fn put(
        &self,
        client_request_id: &str,
        command: &str,
        user_id: i64,
        response_json: &str,
        at: &str,
    ) -> AppResult<()>;
}
