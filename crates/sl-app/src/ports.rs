//! Ports: what the application needs from the outside world (backend plan §4.2).
//!
//! Infrastructure implements them (`sl-infra-sqlite` for [`Store`] and the
//! repositories, Argon2id for [`SecretHasher`]); tests plug in a fixed clock.
//! Every port is synchronous: services run on a blocking thread.

use crate::error::AppResult;
use sl_contract::dto::{
    AuditEntry, AuditFilter, CompanyProfile, DocumentPrinterMapEntry, LabelTemplate,
    PrinterProfile, RefEntry, RefKind, RefUsage,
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
    fn items(&self) -> &dyn ItemRepo;
    fn customers(&self) -> &dyn CustomerRepo;
    fn suppliers(&self) -> &dyn SupplierRepo;
    fn mechanics(&self) -> &dyn MechanicRepo;
    fn stock(&self) -> &dyn StockRepo;
    fn labels(&self) -> &dyn LabelRepo;
    fn print_log(&self) -> &dyn PrintLogRepo;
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

/// The outcome of a reference merge (F03-FR-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefMerge {
    /// References that now point at the target.
    pub moved: RefUsage,
    /// Source fitments dropped because the item already fits the target. They
    /// are not moved, so they are reported and written to the audit trail.
    pub duplicate_fitments_removed: i64,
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
    /// The entity the approval was issued for, when it was bound to one.
    pub bound_type: Option<String>,
    pub bound_id: Option<i64>,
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
    pub bound_type: Option<&'a str>,
    pub bound_id: Option<i64>,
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
    /// what moved and how many duplicate fitments were dropped instead. Items
    /// that move get a new `row_version`. The caller deactivates `source`.
    fn merge(
        &self,
        kind: RefKind,
        source: &RefId,
        target: &RefId,
        at: &str,
        by: i64,
    ) -> AppResult<RefMerge>;
}

// ── Items (F04) ───────────────────────────────────────────────────────────────

/// The full item master record, joined with the display names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRow {
    pub id: i64,
    pub code: String,
    pub part_no: Option<String>,
    pub description: String,
    pub make_id: Option<i64>,
    pub make_name: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub country_id: Option<i64>,
    pub unit: String,
    pub is_stock: bool,
    pub bin_location: Option<String>,
    pub selling_price: i64,
    pub min_price: Option<i64>,
    pub last_cost: i64,
    pub last_supplier_discount_bp: i64,
    pub margin_bp: i64,
    pub preferred_supplier_id: Option<i64>,
    pub reorder_level: i64,
    pub reorder_qty: i64,
    pub notes: Option<String>,
    pub is_sundry: bool,
    pub is_active: bool,
    pub row_version: i64,
    pub barcodes: Vec<String>,
    pub fitments: Vec<FitmentRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FitmentRow {
    pub vehicle_brand_id: Option<i64>,
    pub vehicle_brand_name: Option<String>,
    pub vehicle_model_id: Option<i64>,
    pub vehicle_model_name: Option<String>,
    pub is_universal: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FitmentInput {
    pub vehicle_brand_id: Option<i64>,
    pub vehicle_model_id: Option<i64>,
    pub is_universal: bool,
}

/// One row of `item_price_history`, with the changer's user code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceHistoryRow {
    pub id: i64,
    pub field: String,
    pub old_value: Option<i64>,
    pub new_value: Option<i64>,
    pub changed_at: String,
    pub changed_by: String,
    pub source: String,
}

/// A price-history row to append (F04-FR-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceHistoryRecord {
    pub field: String,
    pub old_value: Option<i64>,
    pub new_value: Option<i64>,
    pub source: String,
    pub at: String,
    pub by: i64,
}

/// A search hit, before cost gating is applied by the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSearchRow {
    pub id: i64,
    pub code: String,
    pub part_no: Option<String>,
    pub description: String,
    pub make: Option<String>,
    pub category: Option<String>,
    pub vehicles: Option<String>,
    pub bin_location: Option<String>,
    pub on_hand: i64,
    pub selling_price: i64,
    pub last_cost: i64,
    pub equivalents: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct ItemSearchQuery {
    pub query: Option<String>,
    pub category_id: Option<i64>,
    pub make_id: Option<i64>,
    pub vehicle_model_id: Option<i64>,
    pub vehicle_brand_id: Option<i64>,
    pub in_stock_only: bool,
    pub include_inactive: bool,
    pub limit: usize,
}

/// Validated, normalised values to write on create.
#[derive(Debug, Clone, Default)]
pub struct NewItem {
    pub code: String,
    pub part_no: Option<String>,
    pub description: String,
    pub make_id: Option<i64>,
    pub category_id: Option<i64>,
    pub country_id: Option<i64>,
    pub unit: String,
    pub is_stock: bool,
    pub bin_location: Option<String>,
    pub selling_price: i64,
    pub min_price: Option<i64>,
    pub last_cost: i64,
    pub margin_bp: i64,
    pub preferred_supplier_id: Option<i64>,
    pub reorder_level: i64,
    pub reorder_qty: i64,
    pub notes: Option<String>,
}

/// What an update changes; `None` = leave unchanged.
#[derive(Debug, Clone, Default)]
pub struct ItemPatch {
    pub code: Option<String>,
    pub part_no: Option<String>,
    pub description: Option<String>,
    pub make_id: Option<i64>,
    pub category_id: Option<i64>,
    pub country_id: Option<i64>,
    pub unit: Option<String>,
    pub is_stock: Option<bool>,
    pub bin_location: Option<String>,
    pub selling_price: Option<i64>,
    pub min_price: Option<i64>,
    pub last_cost: Option<i64>,
    pub margin_bp: Option<i64>,
    pub preferred_supplier_id: Option<i64>,
    pub reorder_level: Option<i64>,
    pub reorder_qty: Option<i64>,
    pub notes: Option<String>,
}

pub trait ItemRepo {
    fn get(&self, id: i64) -> AppResult<Option<ItemRow>>;
    fn find_by_code(&self, code: &str) -> AppResult<Option<ItemRow>>;
    fn find_id_by_barcode(&self, barcode: &str) -> AppResult<Option<i64>>;
    fn search(&self, q: &ItemSearchQuery) -> AppResult<Vec<ItemSearchRow>>;
    fn insert(&self, item: &NewItem, at: &str, by: i64) -> AppResult<i64>;
    fn update(&self, id: i64, patch: &ItemPatch, at: &str, by: i64) -> AppResult<()>;
    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()>;
    fn add_barcode(&self, item_id: i64, barcode: &str, kind: &str) -> AppResult<()>;
    fn set_fitments(&self, item_id: i64, fitments: &[FitmentInput]) -> AppResult<()>;
    /// Rebuild the `items_fts` row(s) of one item, in the current transaction.
    fn refresh_search(&self, item_id: i64) -> AppResult<()>;
    fn equivalents(&self, item_id: i64) -> AppResult<Vec<i64>>;
    fn price_history(&self, item_id: i64) -> AppResult<Vec<PriceHistoryRow>>;
    fn add_price_history(&self, item_id: i64, entry: &PriceHistoryRecord) -> AppResult<()>;
    /// Id of another item with the same part number + make, if any.
    fn duplicate_part_make(
        &self,
        part_no: &str,
        make_id: Option<i64>,
        exclude_id: Option<i64>,
    ) -> AppResult<Option<i64>>;
    fn barcode_owner(&self, barcode: &str) -> AppResult<Option<i64>>;
    /// Highest 2-digit sequence already used for `prefix` (a code prefix), +1.
    fn next_code_sequence(&self, prefix: &str) -> AppResult<u32>;
}

// ── Parties (F10 / F12 / F15) ─────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub address3: Option<String>,
    pub city: Option<String>,
    pub contact_person: Option<String>,
    pub mobile: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub nic_br_no: Option<String>,
    pub group: String,
    pub credit_limit: i64,
    pub credit_days: Option<i64>,
    pub on_hold: bool,
    pub notes: Option<String>,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, Default)]
pub struct CustomerPatch {
    pub name: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub address3: Option<String>,
    pub city: Option<String>,
    pub contact_person: Option<String>,
    pub mobile: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub nic_br_no: Option<String>,
    pub group: Option<String>,
    pub credit_limit: Option<i64>,
    pub credit_days: Option<i64>,
    pub on_hold: Option<bool>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

pub trait CustomerRepo {
    fn get(&self, id: i64) -> AppResult<Option<CustomerRow>>;
    fn find_by_code(&self, code: &str) -> AppResult<Option<CustomerRow>>;
    fn search(
        &self,
        query: &str,
        group: Option<&str>,
        include_inactive: bool,
        limit: usize,
    ) -> AppResult<Vec<CustomerRow>>;
    fn insert(&self, c: &CustomerRow, at: &str, by: i64) -> AppResult<i64>;
    fn update(&self, id: i64, patch: &CustomerPatch, at: &str, by: i64) -> AppResult<()>;
    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()>;
    fn mobile_owner(&self, mobile: &str) -> AppResult<Option<i64>>;
    /// The next `<letter>####` code for a customer whose name starts with
    /// `letter`.
    fn next_code(&self, first_letter: char) -> AppResult<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub short_name: String,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub address3: Option<String>,
    pub city: Option<String>,
    pub contact_person: Option<String>,
    pub mobile: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub terms_days: i64,
    pub bank_name: Option<String>,
    pub bank_account_no: Option<String>,
    pub notes: Option<String>,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, Default)]
pub struct SupplierPatch {
    pub name: Option<String>,
    pub short_name: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub address3: Option<String>,
    pub city: Option<String>,
    pub contact_person: Option<String>,
    pub mobile: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub terms_days: Option<i64>,
    pub bank_name: Option<String>,
    pub bank_account_no: Option<String>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

pub trait SupplierRepo {
    fn get(&self, id: i64) -> AppResult<Option<SupplierRow>>;
    fn find_by_code(&self, code: &str) -> AppResult<Option<SupplierRow>>;
    fn search(
        &self,
        query: &str,
        include_inactive: bool,
        limit: usize,
    ) -> AppResult<Vec<SupplierRow>>;
    fn insert(&self, s: &SupplierRow, at: &str, by: i64) -> AppResult<i64>;
    fn update(&self, id: i64, patch: &SupplierPatch, at: &str, by: i64) -> AppResult<()>;
    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()>;
    fn phone_owner(&self, phone: &str) -> AppResult<Option<i64>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MechanicRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub garage_name: Option<String>,
    pub area: Option<String>,
    pub mobile: Option<String>,
    pub nic: Option<String>,
    pub scheme_id: Option<i64>,
    pub commission_rate_bp: i64,
    pub customer_id: Option<i64>,
    pub notes: Option<String>,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, Default)]
pub struct MechanicPatch {
    pub name: Option<String>,
    pub garage_name: Option<String>,
    pub area: Option<String>,
    pub mobile: Option<String>,
    pub nic: Option<String>,
    pub scheme_id: Option<i64>,
    pub customer_id: Option<i64>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

pub trait MechanicRepo {
    fn get(&self, id: i64) -> AppResult<Option<MechanicRow>>;
    fn find_by_code(&self, code: &str) -> AppResult<Option<MechanicRow>>;
    fn search(
        &self,
        query: &str,
        include_inactive: bool,
        limit: usize,
    ) -> AppResult<Vec<MechanicRow>>;
    fn insert(&self, m: &MechanicRow, at: &str, by: i64) -> AppResult<i64>;
    fn update(&self, id: i64, patch: &MechanicPatch, at: &str, by: i64) -> AppResult<()>;
    fn set_active(&self, id: i64, active: bool, at: &str, by: i64) -> AppResult<()>;
}

// ── Stock (F05) ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockBalanceRow {
    pub item_id: i64,
    pub qty: i64,
    pub value: i64,
}

pub trait StockRepo {
    /// On-hand quantity and value of each item id; a missing id is `0`.
    fn on_hand(&self, item_ids: &[i64]) -> AppResult<Vec<StockBalanceRow>>;
}

// ── Labels (F14) and the print log (F19) ──────────────────────────────────────

/// Values to store for a new label template (built-in or copied).
#[derive(Debug, Clone)]
pub struct NewLabelTemplate<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub layout_json: &'a str,
    pub is_builtin: bool,
    pub is_default: bool,
}

/// Fields of a label template that may change (`None` = unchanged).
#[derive(Debug, Clone, Default)]
pub struct LabelTemplatePatch {
    pub name: Option<String>,
    pub layout_json: Option<String>,
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelJobRow {
    pub id: i64,
    pub created_at: String,
    pub user_id: i64,
    pub template_id: i64,
    pub template_name: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub start_position: i64,
    pub total_labels: i64,
    pub printed_at: Option<String>,
    pub printer_profile_id: Option<i64>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelJobLineRow {
    pub line_no: i64,
    pub item_id: i64,
    pub qty: i64,
    pub printed_values_json: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewLabelJob<'a> {
    pub template_id: i64,
    pub user_id: i64,
    pub source_type: &'a str,
    pub source_id: Option<i64>,
    pub start_position: i64,
    pub total_labels: i64,
    pub printer_profile_id: Option<i64>,
    pub at: &'a str,
}

#[derive(Debug, Clone)]
pub struct NewLabelJobLine<'a> {
    pub job_id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub qty: i64,
    pub printed_values_json: &'a str,
}

pub trait LabelRepo {
    fn templates(&self) -> AppResult<Vec<LabelTemplate>>;
    fn template_by_id(&self, id: i64) -> AppResult<Option<LabelTemplate>>;
    fn template_by_name(&self, name: &str) -> AppResult<Option<LabelTemplate>>;
    fn insert_template(&self, t: &NewLabelTemplate<'_>, at: &str, by: i64) -> AppResult<i64>;
    fn update_template(
        &self,
        id: i64,
        patch: &LabelTemplatePatch,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    fn insert_job(&self, job: &NewLabelJob<'_>) -> AppResult<i64>;
    fn insert_job_line(&self, line: &NewLabelJobLine<'_>) -> AppResult<()>;
    fn job(&self, id: i64) -> AppResult<Option<LabelJobRow>>;
    fn job_lines(&self, job_id: i64) -> AppResult<Vec<LabelJobLineRow>>;
    /// Marks the job `PRINTED`, saving the start position it was laid out from
    /// (a reprint uses it) and the printer, when one was chosen.
    fn mark_printed(
        &self,
        id: i64,
        at: &str,
        start_position: i64,
        printer_profile_id: Option<i64>,
    ) -> AppResult<()>;
    /// The next free position for a template (F14-FR-004); 1 when unused.
    fn next_position(&self, template_id: i64) -> AppResult<i64>;
    fn set_next_position(&self, template_id: i64, next: i64) -> AppResult<()>;
}

#[derive(Debug, Clone)]
pub struct NewPrintLog<'a> {
    pub doc_type: &'a str,
    pub doc_id: Option<i64>,
    pub template_id: Option<i64>,
    pub template_version: Option<i64>,
    pub printer_profile_id: Option<i64>,
    pub user_id: i64,
    pub copy_no: i64,
    pub is_reprint: bool,
    pub at: &'a str,
    pub status: &'a str,
    pub error: Option<&'a str>,
}

pub trait PrintLogRepo {
    fn insert(&self, entry: &NewPrintLog<'_>) -> AppResult<i64>;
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
