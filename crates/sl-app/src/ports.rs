//! Ports: what the application needs from the outside world (backend plan §4.2).
//!
//! Infrastructure implements them (`sl-infra-sqlite` for [`Store`] and the
//! repositories, Argon2id for [`SecretHasher`]); tests plug in a fixed clock.
//! Every port is synchronous: services run on a blocking thread.

use crate::error::AppResult;
use sl_contract::dto::{
    AuditEntry, AuditFilter, CompanyProfile, DocumentPrinterMapEntry, DocumentTemplate,
    LabelTemplate, PrintLogEntry, PrinterProfile, RefEntry, RefKind, RefUsage,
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
    fn document_templates(&self) -> &dyn DocumentTemplateRepo;
    fn audit(&self) -> &dyn AuditRepo;
    fn idempotency(&self) -> &dyn IdempotencyRepo;
    fn gl(&self) -> &dyn GlRepo;
    fn stock_docs(&self) -> &dyn StockDocRepo;
    fn purchasing(&self) -> &dyn PurchasingRepo;
    fn cheques(&self) -> &dyn ChequeRepo;
    fn payables(&self) -> &dyn PayablesRepo;
    fn tax(&self) -> &dyn TaxRepo;
    fn recurring(&self) -> &dyn RecurringRepo;
    fn sales(&self) -> &dyn SalesRepo;
    fn returns(&self) -> &dyn ReturnsRepo;
    fn receivables(&self) -> &dyn ReceivablesRepo;
    fn commission(&self) -> &dyn CommissionRepo;
    fn reports(&self) -> &dyn ReportRepo;
    fn quotations(&self) -> &dyn QuotationRepo;
    fn insurance(&self) -> &dyn InsuranceRepo;
    fn cash_ups(&self) -> &dyn CashUpRepo;
    fn backups(&self) -> &dyn BackupRepo;
    fn master_import(&self) -> &dyn MasterImportRepo;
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
    /// Open sessions of users other than `user_id` (maintenance waits until the shop is idle).
    fn count_open_except(&self, user_id: i64) -> AppResult<i64>;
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
    fn profile(&self, id: i64) -> AppResult<Option<PrinterProfile>>;
    fn insert_profile(&self, p: &NewPrinterProfile<'_>) -> AppResult<i64>;
    fn update_profile(&self, id: i64, p: &NewPrinterProfile<'_>) -> AppResult<()>;
    fn document_map(&self) -> AppResult<Vec<DocumentPrinterMapEntry>>;
    /// The mapping for one user (`Some`) or the shop-wide default (`None`).
    fn map_entry(
        &self,
        doc_type: &str,
        user_id: Option<i64>,
    ) -> AppResult<Option<DocumentPrinterMapEntry>>;
    /// Replace the mapping; a missing printer removes it.
    fn set_map(
        &self,
        doc_type: &str,
        user_id: Option<i64>,
        printer_profile_id: Option<i64>,
        copies: i64,
    ) -> AppResult<()>;
}

/// A printer profile to write (F02-FR-004).
#[derive(Debug, Clone)]
pub struct NewPrinterProfile<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub os_printer_name: Option<&'a str>,
    pub columns: Option<i64>,
    pub lines_per_page: Option<i64>,
    pub condensed: bool,
    pub cut_paper: bool,
    pub drawer_kick: bool,
    pub is_active: bool,
    pub at: &'a str,
    pub by: i64,
}

/// A document template version to write (F19-FR-007).
#[derive(Debug, Clone)]
pub struct NewDocumentTemplate<'a> {
    pub doc_type: &'a str,
    pub printer_kind: &'a str,
    pub name: &'a str,
    pub version: i64,
    /// The validated source, as stored JSON.
    pub source_json: &'a str,
    pub is_builtin: bool,
    pub is_default: bool,
    pub at: &'a str,
    pub by: i64,
}

/// Document templates (F19-FR-003/007). Rows are never edited: a change is a new
/// version row, so the print log can name the version that printed.
pub trait DocumentTemplateRepo {
    fn list(&self) -> AppResult<Vec<DocumentTemplate>>;
    fn get(&self, id: i64) -> AppResult<Option<DocumentTemplate>>;
    /// The default template for a document type and printer kind.
    fn default_for(
        &self,
        doc_type: &str,
        printer_kind: &str,
    ) -> AppResult<Option<DocumentTemplate>>;
    /// The highest version of a template family, if any.
    fn latest_of(
        &self,
        doc_type: &str,
        printer_kind: &str,
        name: &str,
    ) -> AppResult<Option<DocumentTemplate>>;
    fn insert(&self, t: &NewDocumentTemplate<'_>) -> AppResult<i64>;
    /// Clear the default flag on every template of this type and printer kind.
    fn clear_defaults(&self, doc_type: &str, printer_kind: &str) -> AppResult<()>;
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
    /// Give every fitment of `model_id` the brand `brand_id` and refresh their
    /// search rows (F03-BR-004); returns the number of fitments changed.
    fn rebrand_model_fitments(&self, model_id: i64, brand_id: i64) -> AppResult<i64>;
    /// Drop single-model fitments of a brand on items that also fit all its models
    /// (F04-BR-006). Returns the number removed.
    fn remove_covered_fitments(&self, brand_id: i64) -> AppResult<i64>;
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
    /// The default tax code (F17-FR-004).
    pub tax_code_id: Option<i64>,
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
    /// `MANUAL`, `GRN`, `BULK`, `IMPORT` or `COUNT` (migration 0006).
    pub source: String,
    /// The document that changed the price (a GRN id for `GRN`).
    pub source_id: Option<i64>,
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
    pub tax_code_id: Option<i64>,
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
    /// Set the make to none; `make_id` is then `None`.
    pub clear_make: bool,
    /// Something outside the item row changed (vehicles): raise `row_version`
    /// even when no column does.
    pub touch: bool,
    pub category_id: Option<i64>,
    pub country_id: Option<i64>,
    pub tax_code_id: Option<i64>,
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
    /// F13-FR-010 / BR-005: the purchase terms a posted GRN sets on the item. The
    /// selling price is written only when `selling_price` is given (update_price).
    fn set_purchase_terms(
        &self,
        item_id: i64,
        terms: &PurchaseTerms,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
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
    /// `REGISTERED`, `UNREGISTERED` or `EXEMPT` (F17-FR-004).
    pub tax_status: String,
    pub tax_no: Option<String>,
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
    /// Tax status and tax number, both set together (F17-FR-004).
    pub tax: Option<(String, Option<String>)>,
}

pub trait CustomerRepo {
    fn get(&self, id: i64) -> AppResult<Option<CustomerRow>>;
    /// Sets the tax status and tax number (F17-FR-004).
    fn set_tax_status(
        &self,
        id: i64,
        tax_status: &str,
        tax_no: Option<&str>,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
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
    /// `REGISTERED`, `UNREGISTERED` or `EXEMPT` (F17-FR-004).
    pub tax_status: String,
    pub tax_no: Option<String>,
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
    /// Tax status and tax number, both set together (F17-FR-004).
    pub tax: Option<(String, Option<String>)>,
}

pub trait SupplierRepo {
    fn get(&self, id: i64) -> AppResult<Option<SupplierRow>>;
    /// Sets the tax status and tax number (F17-FR-004).
    fn set_tax_status(
        &self,
        id: i64,
        tax_status: &str,
        tax_no: Option<&str>,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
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

/// On-hand quantity (thousandths) and FIFO value (cents) of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockBalanceRow {
    pub item_id: i64,
    pub qty: i64,
    pub value: i64,
}

/// The balance of one item (`stock_balances`). `value` is `value_e4` rounded to
/// cents; `value_e4` is the exact value in cents × 10⁴ (F05-BR-001, IC-9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceRow {
    pub item_id: i64,
    pub qty: i64,
    pub value: i64,
    pub value_e4: i64,
    pub last_in_date: Option<String>,
    pub last_out_date: Option<String>,
}

impl BalanceRow {
    /// An item with no balance row yet: zero quantity and value.
    #[must_use]
    pub fn empty(item_id: i64) -> Self {
        Self {
            item_id,
            qty: 0,
            value: 0,
            value_e4: 0,
            last_in_date: None,
            last_out_date: None,
        }
    }
}

/// One `stock_movements` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementRow {
    pub id: i64,
    pub item_id: i64,
    pub business_date: String,
    pub kind: String,
    pub qty: i64,
    pub unit_cost: i64,
    pub total_cost: i64,
    pub settlement_cost: i64,
    pub unit_price: Option<i64>,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub source_line_id: Option<i64>,
    pub party_name: Option<String>,
    pub user_id: i64,
    pub reversal_of_id: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct NewMovement<'a> {
    pub item_id: i64,
    pub business_date: &'a str,
    pub kind: &'a str,
    pub qty: i64,
    pub unit_cost: i64,
    pub total_cost: i64,
    pub settlement_cost: i64,
    pub unit_price: Option<i64>,
    pub source_type: &'a str,
    pub source_id: Option<i64>,
    pub source_line_id: Option<i64>,
    pub party_name: Option<&'a str>,
    pub user_id: i64,
    pub reversal_of_id: Option<i64>,
    pub created_at: &'a str,
}

/// One FIFO cost layer (`cost_layers`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerRow {
    pub id: i64,
    pub item_id: i64,
    pub business_date: String,
    pub source_movement_id: i64,
    pub unit_cost: i64,
    pub qty_in: i64,
    pub qty_remaining: i64,
}

#[derive(Debug, Clone)]
pub struct NewLayer<'a> {
    pub item_id: i64,
    pub business_date: &'a str,
    pub source_movement_id: i64,
    pub unit_cost: i64,
    pub qty_in: i64,
}

/// One consumption of a movement from a layer, or an unfunded part (`layer_id`
/// NULL). `unit_cost_e4` is `unit_cost × 10⁴`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsumptionRow {
    pub id: i64,
    pub movement_id: i64,
    pub layer_id: Option<i64>,
    pub qty: i64,
    pub unit_cost: i64,
    pub unit_cost_e4: i64,
    pub is_unfunded: bool,
    pub settled_by_layer_id: Option<i64>,
    pub settled_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewConsumption {
    pub movement_id: i64,
    pub layer_id: Option<i64>,
    pub qty: i64,
    pub unit_cost: i64,
    pub is_unfunded: bool,
}

/// An unfunded consumption with quantity still waiting for an inbound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfundedRow {
    pub consumption_id: i64,
    pub movement_id: i64,
    pub item_id: i64,
    /// Business date of the issue that left the stock unfunded.
    pub business_date: String,
    pub qty: i64,
    pub settled_qty: i64,
    /// Provisional cost (the item's last cost when the issue was posted).
    pub unit_cost: i64,
}

impl UnfundedRow {
    #[must_use]
    pub fn outstanding(&self) -> i64 {
        self.qty - self.settled_qty
    }
}

#[derive(Debug, Clone)]
pub struct NewSettlement<'a> {
    pub consumption_id: i64,
    pub inbound_movement_id: i64,
    pub layer_id: i64,
    pub qty: i64,
    pub provisional_unit_cost: i64,
    pub actual_unit_cost: i64,
    pub created_at: &'a str,
}

/// Which items a valuation covers (F05-FR-015).
#[derive(Debug, Clone, Default)]
pub struct ValuationFilter {
    pub category_id: Option<i64>,
    pub make_id: Option<i64>,
    pub include_zero: bool,
}

/// One item of a valuation as at a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValuationRow {
    pub item_id: i64,
    pub code: String,
    pub description: String,
    pub unit: String,
    pub qty: i64,
    pub value: i64,
}

/// A stock-count scope (F05-FR-020). `None` / empty = not limited by it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CountScopeFilter {
    pub category_id: Option<i64>,
    pub make_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub bin_from: Option<String>,
    pub bin_to: Option<String>,
    pub item_ids: Vec<i64>,
}

/// A stock item in a count scope, with its current quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeItemRow {
    pub item_id: i64,
    pub bin_location: Option<String>,
    pub qty: i64,
}

pub trait StockRepo {
    /// On-hand quantity and value of each item id; a missing id is `0`.
    fn on_hand(&self, item_ids: &[i64]) -> AppResult<Vec<StockBalanceRow>>;
    /// The balance of an item; [`BalanceRow::empty`] when there is no row.
    fn balance(&self, item_id: i64) -> AppResult<BalanceRow>;
    /// Insert or replace the balance row of an item.
    fn save_balance(&self, b: &BalanceRow) -> AppResult<()>;

    fn insert_movement(&self, m: &NewMovement<'_>) -> AppResult<i64>;
    fn movement(&self, id: i64) -> AppResult<Option<MovementRow>>;
    /// Every movement of an item, in posting order (id).
    fn item_movements(&self, item_id: i64) -> AppResult<Vec<MovementRow>>;
    /// Whether a REVERSAL already mirrors this movement.
    fn has_reversal(&self, movement_id: i64) -> AppResult<bool>;
    /// Whether the item has a movement of this type (`OPENING` once per item).
    fn has_movement_kind(&self, item_id: i64, kind: &str) -> AppResult<bool>;

    fn insert_layer(&self, l: &NewLayer<'_>) -> AppResult<i64>;
    fn layer(&self, id: i64) -> AppResult<Option<LayerRow>>;
    /// Layers with quantity left, oldest first (date, then id).
    fn open_layers(&self, item_id: i64) -> AppResult<Vec<LayerRow>>;
    fn set_layer_remaining(&self, id: i64, remaining: i64) -> AppResult<()>;

    fn insert_consumption(&self, c: &NewConsumption) -> AppResult<i64>;
    fn consumptions_of(&self, movement_id: i64) -> AppResult<Vec<ConsumptionRow>>;
    /// Unfunded consumptions of an item that still have quantity to settle,
    /// oldest first (date, then consumption id).
    fn unfunded_outstanding(&self, item_id: i64) -> AppResult<Vec<UnfundedRow>>;
    /// Mark an unfunded consumption as fully settled (both columns together).
    fn settle_consumption(&self, consumption_id: i64, layer_id: i64, at: &str) -> AppResult<()>;
    fn insert_settlement(&self, s: &NewSettlement<'_>) -> AppResult<i64>;

    /// Quantity and cents value of every stock item at a date (movements dated on or
    /// before `as_of`), filtered; sorted by item code.
    fn valuation(&self, as_of: &str, filter: &ValuationFilter) -> AppResult<Vec<ValuationRow>>;
    /// The stock items in a count scope with their current quantity.
    fn scope_items(&self, scope: &CountScopeFilter) -> AppResult<Vec<ScopeItemRow>>;
    /// Violations of the stock and inventory-control checks (IC-1…IC-8).
    fn stock_violations(&self) -> AppResult<Vec<String>>;
}

// ── Stock counts and adjustments (F05 §7) ─────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountRow {
    pub id: i64,
    pub number: Option<String>,
    pub mode: String,
    pub status: String,
    pub business_date: String,
    pub scope_json: String,
    pub zero_uncounted: bool,
    pub note: Option<String>,
    pub snapshot_at: String,
    pub created_at: String,
    pub created_by: i64,
    pub posted_at: Option<String>,
    pub posted_by: Option<i64>,
    pub cancelled_at: Option<String>,
    pub cancelled_by: Option<i64>,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct NewCount<'a> {
    pub mode: &'a str,
    pub business_date: &'a str,
    pub scope_json: &'a str,
    pub note: Option<&'a str>,
    pub snapshot_at: &'a str,
    pub created_at: &'a str,
    pub created_by: i64,
}

/// One line of a count with the item's display fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountLineRow {
    pub id: i64,
    pub count_id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub bin_location: Option<String>,
    pub unit: String,
    pub last_cost: i64,
    pub system_qty: i64,
    pub counted_qty: Option<i64>,
    pub unit_cost: Option<i64>,
    pub counted_by: Option<i64>,
    pub counted_at: Option<String>,
    pub note: Option<String>,
    pub approval_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewCountLine<'a> {
    pub count_id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub system_qty: i64,
    pub note: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjustmentRow {
    pub id: i64,
    pub number: Option<String>,
    pub reason: String,
    pub status: String,
    pub business_date: String,
    pub note: Option<String>,
    pub created_at: String,
    pub created_by: i64,
    pub updated_at: String,
    pub updated_by: i64,
    pub posted_at: Option<String>,
    pub posted_by: Option<i64>,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct NewAdjustment<'a> {
    pub reason: &'a str,
    pub business_date: &'a str,
    pub note: Option<&'a str>,
    pub at: &'a str,
    pub by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjustmentLineRow {
    pub id: i64,
    pub adjustment_id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    pub is_stock: bool,
    pub last_cost: i64,
    pub qty: i64,
    pub unit_cost: Option<i64>,
    pub note: Option<String>,
    pub stock_movement_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewAdjustmentLine<'a> {
    pub line_no: i64,
    pub item_id: i64,
    pub qty: i64,
    pub unit_cost: Option<i64>,
    pub note: Option<&'a str>,
}

/// Count sessions and stock adjustment documents.
pub trait StockDocRepo {
    fn insert_count(&self, c: &NewCount<'_>) -> AppResult<i64>;
    fn count(&self, id: i64) -> AppResult<Option<CountRow>>;
    /// Newest first; `status` (a stored status word) filters when given.
    fn counts(&self, status: Option<&str>, limit: i64) -> AppResult<Vec<CountRow>>;
    /// Writes every mutable column of the header and bumps `row_version`.
    fn save_count(&self, c: &CountRow) -> AppResult<()>;
    fn insert_count_line(&self, l: &NewCountLine<'_>) -> AppResult<i64>;
    fn count_lines(&self, count_id: i64) -> AppResult<Vec<CountLineRow>>;
    fn count_line(&self, id: i64) -> AppResult<Option<CountLineRow>>;
    /// Writes the entry columns of a line (counted qty, cost, who and when, approval).
    fn save_count_line(&self, l: &CountLineRow) -> AppResult<()>;

    fn insert_adjustment(&self, a: &NewAdjustment<'_>) -> AppResult<i64>;
    fn adjustment(&self, id: i64) -> AppResult<Option<AdjustmentRow>>;
    fn save_adjustment(&self, a: &AdjustmentRow) -> AppResult<()>;
    fn adjustment_lines(&self, adjustment_id: i64) -> AppResult<Vec<AdjustmentLineRow>>;
    /// Replaces the lines of a draft adjustment.
    fn replace_adjustment_lines(
        &self,
        adjustment_id: i64,
        lines: &[NewAdjustmentLine<'_>],
    ) -> AppResult<()>;
    fn set_adjustment_line_movement(&self, line_id: i64, movement_id: i64) -> AppResult<()>;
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
    /// Bumps `version` (the name or the layout changed; F14 §6 versioning).
    pub bump_version: bool,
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
    /// The start position asked for at creation (F14-FR-004); `None` uses the sheet state.
    pub requested_start_position: Option<i64>,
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
    pub requested_start_position: Option<i64>,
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
    /// Newest first, optionally for one document.
    fn list(
        &self,
        doc_type: Option<&str>,
        doc_id: Option<i64>,
        limit: i64,
    ) -> AppResult<Vec<PrintLogEntry>>;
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
    /// The highest audit row id, or 0 when the log is empty.
    fn max_id(&self) -> AppResult<i64>;
    /// Rows after `id` that record a change to the shop's data: every row except the
    /// backup and maintenance rows, which the scheduler itself writes (F20 backup on close).
    fn data_changes_since(&self, id: i64) -> AppResult<i64>;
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

// ── General ledger (F16) ──────────────────────────────────────────────────────

/// One account of the chart (F16-FR-001). `has_postings` is computed by the
/// read, so the UI can show why an account cannot change type or be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub sub_type: String,
    pub parent_id: Option<i64>,
    pub is_control: bool,
    pub control_kind: Option<String>,
    pub is_cash: bool,
    pub is_bank: bool,
    pub allow_manual: bool,
    pub is_active: bool,
    pub has_postings: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct NewAccount<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub account_type: &'a str,
    pub sub_type: &'a str,
    pub parent_id: Option<i64>,
    pub allow_manual: bool,
    pub is_cash: bool,
    pub is_bank: bool,
}

/// The full set of editable account fields, written as one row.
#[derive(Debug, Clone)]
pub struct AccountFields<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub account_type: &'a str,
    pub sub_type: &'a str,
    pub parent_id: Option<i64>,
    pub allow_manual: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostingMapRow {
    pub event_key: String,
    pub qualifier: Option<String>,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalYearRow {
    pub id: i64,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodRow {
    pub id: i64,
    pub fiscal_year_id: i64,
    pub period_no: i64,
    pub start_date: String,
    pub end_date: String,
    pub status: String,
    pub closed_at: Option<String>,
    pub closed_by: Option<i64>,
    pub reopened_at: Option<String>,
    pub reopen_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewPeriod<'a> {
    pub fiscal_year_id: i64,
    pub period_no: i64,
    pub start_date: &'a str,
    pub end_date: &'a str,
}

#[derive(Debug, Clone)]
pub struct NewEntry<'a> {
    pub number: &'a str,
    pub business_date: &'a str,
    pub period_id: i64,
    pub source_type: &'a str,
    pub source_id: Option<i64>,
    pub narration: &'a str,
    pub reversal_of_id: Option<i64>,
    pub created_by: i64,
    pub created_at: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRow {
    pub id: i64,
    pub number: String,
    pub business_date: String,
    pub period_id: i64,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub narration: String,
    pub status: String,
    pub reversal_of_id: Option<i64>,
    pub created_by: i64,
    pub created_at: String,
}

/// A scheduled automatic reversal of a manual journal entry (F16-FR-023, migration 0042).
#[derive(Debug, Clone)]
pub struct ScheduledReversalRow {
    pub id: i64,
    pub entry_id: i64,
    pub reversal_date: String,
    /// `PENDING`, `DONE` (reversed on the date) or `CANCELLED` (reversed by hand first).
    pub status: String,
    pub reversal_entry_id: Option<i64>,
    pub scheduled_by: i64,
    pub scheduled_at: String,
    pub settled_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewLine<'a> {
    pub entry_id: i64,
    pub line_no: i64,
    pub account_id: i64,
    pub debit: i64,
    pub credit: i64,
    pub description: Option<&'a str>,
    /// `(party_type, party_id)`, both or neither.
    pub party: Option<(&'a str, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineRow {
    pub line_no: i64,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
    pub debit: i64,
    pub credit: i64,
    pub description: Option<String>,
    pub party_type: Option<String>,
    pub party_id: Option<i64>,
    pub cleared_date: Option<String>,
}

/// A journal line joined to its entry, for account history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    pub entry_id: i64,
    pub entry_number: String,
    pub business_date: String,
    pub narration: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub entry_status: String,
    pub description: Option<String>,
    pub debit: i64,
    pub credit: i64,
}

/// Σ debit and Σ credit of one account over a date range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountSums {
    pub account_id: i64,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankAccountRow {
    pub id: i64,
    pub name: String,
    pub bank_id: Option<i64>,
    pub bank_name: Option<String>,
    pub branch: Option<String>,
    pub account_no: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub next_cheque_no: Option<i64>,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct BankAccountFields<'a> {
    pub name: &'a str,
    pub bank_id: Option<i64>,
    pub branch: Option<&'a str>,
    pub account_no: &'a str,
    pub next_cheque_no: Option<i64>,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashAccountRow {
    pub id: i64,
    pub name: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct NewVoucher<'a> {
    pub number: &'a str,
    pub kind: &'a str,
    pub method: Option<&'a str>,
    pub business_date: &'a str,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub to_cash_account_id: Option<i64>,
    pub to_bank_account_id: Option<i64>,
    pub cheque_no: Option<&'a str>,
    pub payee: Option<&'a str>,
    pub narration: &'a str,
    pub total: i64,
    pub created_by: i64,
    pub created_at: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherRow {
    pub id: i64,
    pub number: String,
    pub kind: String,
    pub method: Option<String>,
    pub business_date: String,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub to_cash_account_id: Option<i64>,
    pub to_bank_account_id: Option<i64>,
    pub cheque_no: Option<String>,
    pub payee: Option<String>,
    pub narration: String,
    pub total: i64,
    pub status: String,
    pub journal_entry_id: Option<i64>,
    pub created_by: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherLineRow {
    pub line_no: i64,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
    pub description: Option<String>,
    pub amount: i64,
}

/// One `bank_reconciliations` row with its bank account (F16-FR-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecRow {
    pub id: i64,
    pub bank_account_id: i64,
    pub bank_account_name: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub statement_date: String,
    pub statement_balance: i64,
    pub book_balance: i64,
    pub expected_balance: i64,
    pub difference: i64,
    pub difference_reason: Option<String>,
    pub status: String,
    pub cleared_count: i64,
    pub finished_at: Option<String>,
    pub cancelled_at: Option<String>,
    pub created_at: String,
    pub created_by: i64,
}

/// A new DRAFT reconciliation.
#[derive(Debug, Clone)]
pub struct NewRec<'a> {
    pub bank_account_id: i64,
    pub statement_date: &'a str,
    pub statement_balance: i64,
    pub book_balance: i64,
    pub at: &'a str,
    pub by: i64,
}

/// The finish fields of a reconciliation (`DRAFT` → `FINISHED`).
#[derive(Debug, Clone)]
pub struct RecFinish<'a> {
    pub id: i64,
    pub book_balance: i64,
    pub expected_balance: i64,
    pub difference: i64,
    pub difference_reason: Option<&'a str>,
    pub cleared_count: i64,
    pub at: &'a str,
    pub by: i64,
}

/// A journal line of a bank GL account, joined to its entry: a line a reconciliation lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankLineRow {
    pub line_id: i64,
    pub account_id: i64,
    pub entry_id: i64,
    pub entry_number: String,
    pub business_date: String,
    pub narration: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub description: Option<String>,
    pub debit: i64,
    pub credit: i64,
    pub cleared_date: Option<String>,
    pub reconciliation_id: Option<i64>,
}

/// A draft item: a listed line and whether it is ticked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecItemRow {
    pub line: BankLineRow,
    pub cleared: bool,
}

pub trait GlRepo {
    // Chart of accounts
    fn accounts(
        &self,
        include_inactive: bool,
        account_type: Option<&str>,
    ) -> AppResult<Vec<AccountRow>>;
    fn account(&self, id: i64) -> AppResult<Option<AccountRow>>;
    fn account_by_code(&self, code: &str) -> AppResult<Option<AccountRow>>;
    fn insert_account(&self, a: &NewAccount<'_>, at: &str, by: i64) -> AppResult<i64>;
    /// Writes the fields and bumps `row_version`.
    fn update_account(
        &self,
        id: i64,
        fields: &AccountFields<'_>,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    /// Whether the account is named by a posting-map key or an active bank or
    /// cash account (deactivating it would break posting).
    fn account_is_referenced(&self, id: i64) -> AppResult<bool>;
    /// The lowest unused account code in `from..=to` (four digits), if any.
    fn next_free_code(&self, from: u32, to: u32) -> AppResult<Option<String>>;

    // Posting map (F16-FR-002)
    fn posting_map(&self) -> AppResult<Vec<PostingMapRow>>;
    /// The account of the exact `(key, qualifier)` mapping, if any.
    fn posting_account(&self, key: &str, qualifier: Option<&str>) -> AppResult<Option<i64>>;
    fn upsert_posting_map(
        &self,
        key: &str,
        qualifier: Option<&str>,
        account_id: i64,
        at: &str,
        by: i64,
    ) -> AppResult<()>;

    // Fiscal years and periods (F16-FR-040/041)
    fn fiscal_years(&self) -> AppResult<Vec<FiscalYearRow>>;
    fn fiscal_year_for_date(&self, date: &str) -> AppResult<Option<FiscalYearRow>>;
    fn insert_fiscal_year(
        &self,
        name: &str,
        start_date: &str,
        end_date: &str,
        at: &str,
        by: i64,
    ) -> AppResult<i64>;
    fn periods_of(&self, fiscal_year_id: i64) -> AppResult<Vec<PeriodRow>>;
    fn period(&self, id: i64) -> AppResult<Option<PeriodRow>>;
    fn period_for_date(&self, date: &str) -> AppResult<Option<PeriodRow>>;
    fn insert_period(&self, p: &NewPeriod<'_>, at: &str, by: i64) -> AppResult<i64>;
    fn close_period(&self, id: i64, at: &str, by: i64) -> AppResult<()>;
    fn reopen_period(&self, id: i64, reason: &str, at: &str, by: i64) -> AppResult<()>;
    /// Lock a fiscal year after its year-end close (F16-FR-042). The database refuses it
    /// unless every period is closed.
    fn lock_fiscal_year(&self, id: i64, at: &str, by: i64) -> AppResult<()>;

    // Journal (F16 §8)
    fn insert_entry(&self, e: &NewEntry<'_>) -> AppResult<i64>;
    fn insert_line(&self, line: &NewLine<'_>) -> AppResult<i64>;
    /// The one allowed change to a posted entry: POSTED → REVERSED.
    fn mark_entry_reversed(&self, id: i64) -> AppResult<()>;
    /// Schedule the automatic reversal of a journal entry (F16-FR-023), PENDING.
    fn insert_scheduled_reversal(
        &self,
        entry_id: i64,
        reversal_date: &str,
        at: &str,
        by: i64,
    ) -> AppResult<i64>;
    /// The scheduled reversal of an entry, if one was set.
    fn scheduled_reversal_of(&self, entry_id: i64) -> AppResult<Option<ScheduledReversalRow>>;
    /// PENDING reversals dated on or before `as_of`, earliest first.
    fn due_scheduled_reversals(&self, as_of: &str) -> AppResult<Vec<ScheduledReversalRow>>;
    /// Settle a PENDING reversal: DONE with its reversing entry, or CANCELLED.
    fn settle_scheduled_reversal(
        &self,
        id: i64,
        status: &str,
        reversal_entry_id: Option<i64>,
        at: &str,
    ) -> AppResult<()>;
    fn entry(&self, id: i64) -> AppResult<Option<EntryRow>>;
    fn entry_lines(&self, entry_id: i64) -> AppResult<Vec<LineRow>>;
    /// Entries dated in `[from, to]` (either bound optional), oldest first, and
    /// the total count.
    fn entries_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        source_type: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<EntryRow>, i64)>;
    /// Vouchers of `kind` (either optional) dated in `[from, to]`, newest first, and the total.
    fn vouchers_between(
        &self,
        kind: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<VoucherRow>, i64)>;
    /// Σ debit and Σ credit per account for entries dated in `[from, to]`.
    fn account_sums(&self, from: Option<&str>, to: Option<&str>) -> AppResult<Vec<AccountSums>>;
    /// As `account_sums`, but leaves out the year-end closing entries (source `YEAR_CLOSE`),
    /// so a closed year's profit and loss is not zeroed by its own closing (F16-FR-051).
    fn account_sums_without_closing(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<AccountSums>>;
    /// Lines of one account dated in `[from, to]`, oldest first.
    fn ledger_lines(
        &self,
        account_id: i64,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<LedgerRow>>;
    /// Entries (any date) whose lines do not balance (IC-5), counted.
    fn unbalanced_entries(&self) -> AppResult<i64>;
    /// Draft sales invoices and GRNs dated in `[from, to]` (F16-FR-041).
    fn draft_documents_between(&self, from: &str, to: &str) -> AppResult<i64>;
    /// Bank lines in `[from, to]` not yet cleared, per bank account:
    /// `(gl_account_id, gl_account_code, count)`.
    fn uncleared_bank_lines_between(
        &self,
        from: &str,
        to: &str,
    ) -> AppResult<Vec<(i64, String, i64)>>;

    // Vouchers (F16-FR-020..022)
    fn insert_voucher(&self, v: &NewVoucher<'_>) -> AppResult<i64>;
    fn insert_voucher_line(
        &self,
        voucher_id: i64,
        line_no: i64,
        account_id: i64,
        description: Option<&str>,
        amount: i64,
    ) -> AppResult<()>;
    /// Links the voucher to its journal entry (set once, after posting).
    fn link_voucher_entry(&self, voucher_id: i64, entry_id: i64) -> AppResult<()>;
    fn mark_voucher_reversed(&self, id: i64) -> AppResult<()>;
    fn voucher(&self, id: i64) -> AppResult<Option<VoucherRow>>;
    fn voucher_lines(&self, voucher_id: i64) -> AppResult<Vec<VoucherLineRow>>;

    // Bank and cash accounts (F16-FR-003)
    fn bank_accounts(&self, include_inactive: bool) -> AppResult<Vec<BankAccountRow>>;
    fn bank_account(&self, id: i64) -> AppResult<Option<BankAccountRow>>;
    fn insert_bank_account(
        &self,
        gl_account_id: i64,
        f: &BankAccountFields<'_>,
        at: &str,
        by: i64,
    ) -> AppResult<i64>;
    fn update_bank_account(
        &self,
        id: i64,
        f: &BankAccountFields<'_>,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    fn cash_accounts(&self, include_inactive: bool) -> AppResult<Vec<CashAccountRow>>;
    fn cash_account(&self, id: i64) -> AppResult<Option<CashAccountRow>>;
    fn insert_cash_account(
        &self,
        gl_account_id: i64,
        name: &str,
        at: &str,
        by: i64,
    ) -> AppResult<i64>;
    fn update_cash_account(
        &self,
        id: i64,
        name: &str,
        is_active: bool,
        at: &str,
        by: i64,
    ) -> AppResult<()>;

    // Bank reconciliation (F16-FR-032). Writes run in the caller's transaction; the database
    // guards (migration 0033) refuse a change to a finished reconciliation or a cleared line.
    fn rec_insert(&self, r: &NewRec<'_>) -> AppResult<i64>;
    fn rec(&self, id: i64) -> AppResult<Option<RecRow>>;
    /// Reconciliations, newest statement first. `bank_account_id` and `status` filter when given.
    fn recs(&self, bank_account_id: Option<i64>, status: Option<&str>) -> AppResult<Vec<RecRow>>;
    /// The statement date of the latest finished reconciliation of an account.
    fn rec_last_finished_date(&self, bank_account_id: i64) -> AppResult<Option<String>>;
    fn rec_set_finished(&self, f: &RecFinish<'_>) -> AppResult<()>;
    fn rec_set_cancelled(&self, id: i64, at: &str, by: i64) -> AppResult<()>;
    /// Inserts or updates the draft item of a line (its tick).
    fn rec_item_set(&self, rec_id: i64, line_id: i64, cleared: bool) -> AppResult<()>;
    fn rec_items(&self, rec_id: i64) -> AppResult<Vec<RecItemRow>>;
    /// Uncleared lines of one GL account, dated on or before `to`, oldest first.
    fn uncleared_account_lines(&self, account_id: i64, to: &str) -> AppResult<Vec<BankLineRow>>;
    /// Every line of one GL account dated in `[from, to]` (either bound optional), oldest first,
    /// with its clearing (cash and bank books, F16-FR-030).
    fn account_lines_between(
        &self,
        account_id: i64,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<BankLineRow>>;
    fn journal_line(&self, line_id: i64) -> AppResult<Option<BankLineRow>>;
    /// The first line of an entry that posts to `account_id`, if any.
    fn entry_line_for_account(&self, entry_id: i64, account_id: i64) -> AppResult<Option<i64>>;
    /// Sets the cleared date and reconciliation of a line, once (migration 0033).
    fn line_mark_cleared(&self, line_id: i64, rec_id: i64, cleared_date: &str) -> AppResult<()>;
    /// Cheques (id, status) that a bank line of this source clears: a deposit's cheques, or
    /// the cheque of a supplier or commission payment.
    fn source_cheques(&self, source_type: &str, source_id: i64) -> AppResult<Vec<(i64, String)>>;
}

// ── Purchasing: GRN, purchase returns, payables (F13, F12 §6) ─────────────────

/// The purchase terms a posted GRN writes on its item (F13-BR-005, F13-FR-005).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseTerms {
    pub last_cost: i64,
    pub last_supplier_id: i64,
    pub last_supplier_price: i64,
    pub last_supplier_discount_bp: i64,
    pub margin_bp: i64,
    pub selling_price: Option<i64>,
}

/// One `grns` row (F13 §6). Posted and reversed GRNs are changed only by the
/// status fields of a reversal (migration 0013 guards).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrnRow {
    pub id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub supplier_invoice_date: Option<String>,
    pub supplier_invoice_total: Option<i64>,
    pub payment_type: String,
    pub gross: i64,
    pub discount_total: i64,
    pub net_total: i64,
    pub extra_cost_total: i64,
    pub tax_total: i64,
    pub grand_total: i64,
    pub notes: Option<String>,
    pub journal_entry_id: Option<i64>,
    pub reversal_journal_entry_id: Option<i64>,
    pub reversed_at: Option<String>,
    pub reversed_by: Option<i64>,
    pub reversal_reason: Option<String>,
    pub posted_at: Option<String>,
    pub posted_by: Option<i64>,
    pub printed_count: i64,
    pub client_request_id: Option<String>,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone)]
pub struct NewGrn<'a> {
    pub business_date: &'a str,
    pub supplier_id: i64,
    pub supplier_name: &'a str,
    pub supplier_invoice_no: &'a str,
    pub payment_type: &'a str,
    pub client_request_id: Option<&'a str>,
    pub at: &'a str,
    pub by: i64,
}

/// One `grn_lines` row with its item, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrnLineRow {
    pub id: i64,
    pub grn_id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    pub qty: i64,
    pub supplier_price: i64,
    pub discount_bp: i64,
    pub unit_cost: i64,
    pub landed_unit_cost: i64,
    pub margin_bp: i64,
    pub selling_price: i64,
    pub update_price: bool,
    pub previous_selling_price: Option<i64>,
    pub value: i64,
    pub label_qty: i64,
    pub extra_cost_share: i64,
    pub stock_movement_id: Option<i64>,
    /// The item's last cost now (before a posting changes it).
    pub last_cost: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGrnLine {
    pub line_no: i64,
    pub item_id: i64,
    pub qty: i64,
    pub supplier_price: i64,
    pub discount_bp: i64,
    pub unit_cost: i64,
    pub landed_unit_cost: i64,
    pub margin_bp: i64,
    pub selling_price: i64,
    pub update_price: bool,
    pub previous_selling_price: Option<i64>,
    pub value: i64,
    pub label_qty: i64,
    pub extra_cost_share: i64,
    /// The tax code of the line (F17), `None` when it carries no tax.
    pub tax_code_id: Option<i64>,
    /// The tax of the line (F17). Recoverable tax is claimed; the rest is in `value`.
    pub tax_amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrnExtraCostRow {
    pub id: i64,
    pub grn_id: i64,
    pub description: String,
    pub amount: i64,
    pub payable_to: String,
    pub payee_supplier_id: Option<i64>,
    pub gl_account_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGrnExtraCost {
    pub description: String,
    pub amount: i64,
    pub payable_to: String,
    pub payee_supplier_id: Option<i64>,
    pub gl_account_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct GrnSearch {
    pub query: Option<String>,
    pub supplier_id: Option<i64>,
    pub status: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrnSummaryRow {
    pub id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub grand_total: i64,
    pub line_count: i64,
}

/// One line of the GRN register (F13 §3.4), joined to its GRN and item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrnRegisterRow {
    pub grn_id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub item_code: String,
    pub item_description: String,
    pub qty: i64,
    pub supplier_price: i64,
    pub discount_bp: i64,
    pub margin_bp: i64,
    pub selling_price: i64,
    pub unit_cost: i64,
    pub value: i64,
}

/// One payables open item (`ap_entries`, append-only). Positive = owed to the
/// supplier; negative = owed by the supplier (F12 §6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApEntryRow {
    pub id: i64,
    pub supplier_id: i64,
    pub business_date: String,
    /// Due date of an owed item (F12-BR-002); `None` for a settling item.
    pub due_date: Option<String>,
    pub doc_type: String,
    pub doc_id: i64,
    pub doc_no: String,
    pub supplier_invoice_no: Option<String>,
    pub amount: i64,
    /// Net settled so far (cents): owed-side − settle-side allocations. Open = amount − allocated.
    pub allocated: i64,
}

#[derive(Debug, Clone)]
pub struct NewApEntry<'a> {
    pub supplier_id: i64,
    pub business_date: &'a str,
    /// Required for an owed item (amount > 0), absent for a settling item.
    pub due_date: Option<&'a str>,
    pub doc_type: &'a str,
    pub doc_id: i64,
    pub doc_no: &'a str,
    pub supplier_invoice_no: Option<&'a str>,
    pub amount: i64,
    pub at: &'a str,
    pub by: i64,
}

/// One `purchase_returns` row (F13 §6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseReturnRow {
    pub id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub original_grn_id: Option<i64>,
    pub reason: String,
    pub refund_type: String,
    pub total: i64,
    pub journal_entry_id: Option<i64>,
    pub notes: Option<String>,
    pub printed_count: i64,
    pub created_at: String,
    pub created_by: i64,
    pub updated_at: String,
    pub updated_by: i64,
    pub posted_at: Option<String>,
    pub posted_by: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewPurchaseReturn<'a> {
    pub business_date: &'a str,
    pub supplier_id: i64,
    pub supplier_name: &'a str,
    pub original_grn_id: Option<i64>,
    pub refund_type: &'a str,
    pub client_request_id: Option<&'a str>,
    pub at: &'a str,
    pub by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseReturnLineRow {
    pub id: i64,
    pub return_id: i64,
    pub line_no: i64,
    pub grn_line_id: Option<i64>,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub unit: String,
    pub qty: i64,
    pub unit_cost: i64,
    pub value: i64,
    pub stock_movement_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPurchaseReturnLine {
    pub line_no: i64,
    pub grn_line_id: Option<i64>,
    pub item_id: i64,
    pub qty: i64,
    pub unit_cost: i64,
    pub value: i64,
}

/// Purchasing persistence (F13 §6, F12 §6). Every write runs inside the caller's
/// transaction. Posted rows are never changed except by the reversal fields of a
/// GRN (migration 0013 guards).
pub trait PurchasingRepo {
    fn insert_grn(&self, g: &NewGrn<'_>) -> AppResult<i64>;
    fn grn(&self, id: i64) -> AppResult<Option<GrnRow>>;
    fn save_grn(&self, g: &GrnRow) -> AppResult<()>;
    fn grn_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>>;
    fn replace_grn_lines(&self, grn_id: i64, lines: &[NewGrnLine]) -> AppResult<()>;
    fn grn_lines(&self, grn_id: i64) -> AppResult<Vec<GrnLineRow>>;
    fn grn_line(&self, id: i64) -> AppResult<Option<GrnLineRow>>;
    fn set_grn_line_movement(&self, line_id: i64, movement_id: i64) -> AppResult<()>;
    fn replace_grn_extra_costs(&self, grn_id: i64, costs: &[NewGrnExtraCost]) -> AppResult<()>;
    fn grn_extra_costs(&self, grn_id: i64) -> AppResult<Vec<GrnExtraCostRow>>;
    fn search_grns(&self, q: &GrnSearch) -> AppResult<Vec<GrnSummaryRow>>;
    fn grn_register(
        &self,
        from: &str,
        to: &str,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<GrnRegisterRow>>;
    /// Number of a POSTED GRN (not reversed) with this supplier invoice number, other
    /// than `exclude_grn_id` (F13-AC-006).
    fn duplicate_invoice(
        &self,
        supplier_id: i64,
        invoice_no: &str,
        exclude_grn_id: i64,
    ) -> AppResult<Option<String>>;
    /// Any payment allocation against the GRN's own open items.
    fn grn_has_allocations(&self, grn_id: i64) -> AppResult<bool>;
    /// Any layer of the GRN's stock has been consumed (sold or returned).
    fn grn_stock_sold(&self, grn_id: i64) -> AppResult<bool>;
    /// Thousandths already returned by POSTED purchase returns of a GRN line.
    fn returned_qty(&self, grn_line_id: i64) -> AppResult<i64>;
    fn insert_ap_entry(&self, e: &NewApEntry<'_>) -> AppResult<i64>;
    fn ap_entries(&self, supplier_id: i64) -> AppResult<Vec<ApEntryRow>>;
    /// Σ open amounts of a supplier (owed to the supplier when positive).
    fn ap_balance(&self, supplier_id: i64) -> AppResult<i64>;
    fn insert_purchase_return(&self, r: &NewPurchaseReturn<'_>) -> AppResult<i64>;
    fn purchase_return(&self, id: i64) -> AppResult<Option<PurchaseReturnRow>>;
    fn save_purchase_return(&self, r: &PurchaseReturnRow) -> AppResult<()>;
    fn replace_return_lines(
        &self,
        return_id: i64,
        lines: &[NewPurchaseReturnLine],
    ) -> AppResult<()>;
    fn return_lines(&self, return_id: i64) -> AppResult<Vec<PurchaseReturnLineRow>>;
    fn set_return_line_movement(&self, line_id: i64, movement_id: i64) -> AppResult<()>;
    /// Records the tax code and tax of a purchase-return line (F17-BR-003).
    fn set_return_line_tax(
        &self,
        line_id: i64,
        tax_code_id: Option<i64>,
        tax_amount: i64,
    ) -> AppResult<()>;
    /// Last supplier price of the item and its category's default margin (F13-FR-003).
    fn purchase_defaults(&self, item_id: i64) -> AppResult<PurchaseDefaults>;
    /// Payables open items written by a GRN (its goods credit and its supplier extra costs).
    fn grn_ap_entries(&self, grn_id: i64) -> AppResult<Vec<ApEntryRow>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PurchaseDefaults {
    pub last_supplier_price: Option<i64>,
    pub category_margin_bp: Option<i64>,
}

// ── Counter sales (F06), receivables ledger (F10), cheques (F11) ────────────

/// A counter-sale invoice header (`sales_invoices`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesInvoiceRow {
    pub id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_address: Option<String>,
    pub customer_phone: Option<String>,
    pub salesperson_user_id: i64,
    pub mechanic_id: Option<i64>,
    pub vehicle_no: Option<String>,
    pub notes: Option<String>,
    pub gross: i64,
    pub line_discount_total: i64,
    pub invoice_discount: i64,
    pub tax_total: i64,
    pub rounding: i64,
    pub net_total: i64,
    pub paid_total: i64,
    pub on_account: i64,
    pub change_given: i64,
    pub cost_total: Option<i64>,
    pub posted_at: Option<String>,
    pub posted_by: Option<i64>,
    pub printed_count: i64,
    pub void_reason: Option<String>,
    pub voided_by: Option<i64>,
    pub voided_at: Option<String>,
    pub approval_id: Option<i64>,
    pub client_request_id: Option<String>,
    pub journal_entry_id: Option<i64>,
    pub void_journal_entry_id: Option<i64>,
    pub created_at: String,
    pub created_by: i64,
}

/// A new DRAFT invoice header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSalesInvoice<'a> {
    pub business_date: &'a str,
    pub customer_id: Option<i64>,
    pub salesperson_user_id: i64,
    pub at: &'a str,
    pub by: i64,
}

/// A sales invoice line (`sales_invoice_lines`), joined with its item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesLineRow {
    pub id: i64,
    pub invoice_id: i64,
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub description: String,
    pub is_stock: bool,
    pub qty: i64,
    pub unit: String,
    pub unit_price: i64,
    pub discount_bp: i64,
    pub discount_amount: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub cost_amount: Option<i64>,
    pub stock_movement_id: Option<i64>,
    pub approval_id: Option<i64>,
    pub price_reason: Option<String>,
    /// The item's category, for the revenue posting key (`SALE.REVENUE[category]`).
    pub category_id: Option<i64>,
    /// Last cost of the item (for the price floor and the cost estimate).
    pub last_cost: i64,
    /// The item's default tax code (F17-FR-004), used when the line is taxed.
    pub item_tax_code_id: Option<i64>,
    /// The tax code the line was posted with (F17); `None` when it carries no tax.
    pub tax_code_id: Option<i64>,
    /// The tax of the line as posted (F17).
    pub tax_amount: i64,
}

/// A line to write. Pricing is already computed by the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSalesLine {
    pub line_no: i64,
    pub item_id: i64,
    pub description: String,
    pub qty: i64,
    pub unit_price: i64,
    pub discount_bp: i64,
    pub discount_amount: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub price_reason: Option<String>,
    pub approval_id: Option<i64>,
}

/// A tender (`sales_tenders`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesTenderRow {
    pub id: i64,
    pub invoice_id: i64,
    pub kind: String,
    pub amount: i64,
    pub cheque_id: Option<i64>,
    pub reference: Option<String>,
    pub bank_id: Option<i64>,
    pub branch: Option<String>,
    pub cheque_no: Option<String>,
    pub cheque_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSalesTender<'a> {
    pub kind: &'a str,
    pub amount: i64,
    pub reference: Option<&'a str>,
    /// The cheque record of a cheque tender, written before the tenders on posting.
    pub cheque_id: Option<i64>,
    pub bank_id: Option<i64>,
    pub branch: Option<&'a str>,
    pub cheque_no: Option<&'a str>,
    pub cheque_date: Option<&'a str>,
}

/// Search criteria of `sales_invoice_search` (all optional, combined).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SalesSearch {
    pub number: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub customer_id: Option<i64>,
    pub amount_min: Option<i64>,
    pub amount_max: Option<i64>,
    pub status: Option<String>,
    pub limit: i64,
}

/// One day's money and counts (`sales_day_summary`), for every user or one user.
/// Invoices are counted by salesperson; returns and receipts by the user who posted
/// them. Only posted documents count.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SalesDayTotals {
    pub invoice_count: i64,
    pub gross: i64,
    pub net: i64,
    pub cash_sales: i64,
    pub credit_sales: i64,
    pub change_given: i64,
    pub cheques: i64,
    pub card: i64,
    /// Net value of posted sales returns.
    pub returns_net: i64,
    /// Refunds paid in cash on posted returns (`refund_method = CASH`).
    pub cash_refunds: i64,
    /// Receipts on account, all tenders.
    pub receipts_total: i64,
    /// Cash part of the receipts on account.
    pub cash_receipts: i64,
}

/// A cheque record (`cheques`, F11 §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChequeRow {
    pub id: i64,
    pub direction: String,
    pub status: String,
    pub customer_id: Option<i64>,
    pub bank_id: i64,
    pub branch: String,
    pub cheque_no: String,
    pub cheque_date: String,
    pub amount: i64,
    pub source_type: String,
    pub source_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCheque<'a> {
    pub status: &'a str,
    pub customer_id: Option<i64>,
    pub bank_id: i64,
    pub branch: &'a str,
    pub cheque_no: &'a str,
    pub cheque_date: &'a str,
    pub amount: i64,
    pub source_type: &'a str,
    pub source_id: Option<i64>,
    pub at: &'a str,
    pub by: i64,
}

/// Counter sales, their tenders and cheques (F06 §6, F11 §7). Writes run inside
/// the caller's transaction. The receivables ledger is [`ReceivablesRepo`].
pub trait SalesRepo {
    /// The reserved Sundry item for typed non-stock lines (F04).
    fn sundry_item_id(&self) -> AppResult<i64>;
    /// Whether a unit of measure takes decimal quantities.
    fn unit_allows_decimal(&self, unit: &str) -> AppResult<bool>;
    /// The default discount of a customer group, in basis points.
    fn group_discount_bp(&self, group_code: &str) -> AppResult<i64>;

    fn insert_invoice(&self, h: &NewSalesInvoice<'_>) -> AppResult<i64>;
    fn invoice(&self, id: i64) -> AppResult<Option<SalesInvoiceRow>>;
    /// Writes every mutable header column. Posted rows are protected by triggers.
    fn save_invoice(&self, h: &SalesInvoiceRow) -> AppResult<()>;
    /// Deletes a DRAFT invoice with its lines and tenders.
    fn delete_draft(&self, id: i64) -> AppResult<()>;
    fn list_drafts(&self, user_id: Option<i64>) -> AppResult<Vec<SalesInvoiceRow>>;
    fn search_invoices(&self, q: &SalesSearch) -> AppResult<Vec<SalesInvoiceRow>>;
    fn line_count(&self, invoice_id: i64) -> AppResult<i64>;

    /// Replaces the lines of a DRAFT invoice.
    fn replace_lines(&self, invoice_id: i64, lines: &[NewSalesLine]) -> AppResult<()>;
    fn lines(&self, invoice_id: i64) -> AppResult<Vec<SalesLineRow>>;
    /// Records the stock movement and FIFO cost of a posted line.
    fn set_line_posting(
        &self,
        line_id: i64,
        movement_id: Option<i64>,
        cost_amount: Option<i64>,
        approval_id: Option<i64>,
    ) -> AppResult<()>;
    /// Records the tax code and tax amount of a line as posted (F17-BR-001).
    fn set_line_tax(
        &self,
        line_id: i64,
        tax_code_id: Option<i64>,
        tax_amount: i64,
    ) -> AppResult<()>;

    /// Replaces the tenders of a DRAFT invoice.
    fn replace_tenders(&self, invoice_id: i64, tenders: &[NewSalesTender<'_>]) -> AppResult<()>;
    fn tenders(&self, invoice_id: i64) -> AppResult<Vec<SalesTenderRow>>;

    fn insert_cheque(&self, c: &NewCheque<'_>) -> AppResult<i64>;
    fn cheque(&self, id: i64) -> AppResult<Option<ChequeRow>>;
    fn set_cheque_status(&self, id: i64, status: &str, at: &str, by: i64) -> AppResult<()>;
    /// Cheques with the same bank and number, other than `exclude_id` (F11-FR-002).
    fn duplicate_cheques(&self, bank_id: i64, cheque_no: &str, exclude_id: i64) -> AppResult<i64>;

    /// One invoice line by id (F07 returns, F06 void).
    fn line(&self, id: i64) -> AppResult<Option<SalesLineRow>>;

    /// `sales_day_summary` totals for a business date (F06-FR-040). `user_id` limits
    /// invoices to one salesperson and returns and receipts to one poster.
    fn day_totals(&self, business_date: &str, user_id: Option<i64>) -> AppResult<SalesDayTotals>;
}

// ── Sales returns (F07 §6) ────────────────────────────────────────────────────

/// A sales return header (`sales_returns`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesReturnRow {
    pub id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub original_invoice_id: Option<i64>,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub reason_code: Option<String>,
    pub reason_note: Option<String>,
    pub refund_method: String,
    pub refund_amount: i64,
    pub net_total: i64,
    pub cost_total: i64,
    pub exchange_invoice_id: Option<i64>,
    pub approval_id: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub posted_at: Option<String>,
    pub posted_by: Option<i64>,
    pub created_at: String,
    pub created_by: i64,
    pub updated_at: Option<String>,
    pub updated_by: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSalesReturn<'a> {
    pub business_date: &'a str,
    pub original_invoice_id: Option<i64>,
    pub customer_id: Option<i64>,
    pub customer_name: Option<&'a str>,
    pub refund_method: &'a str,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// A return line (`sales_return_lines`), joined with its item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesReturnLineRow {
    pub id: i64,
    pub return_id: i64,
    pub line_no: i64,
    pub original_line_id: Option<i64>,
    pub item_id: i64,
    pub item_code: String,
    pub description: String,
    pub is_stock: bool,
    pub qty: i64,
    pub unit_price: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub condition: String,
    pub unit_cost: i64,
    pub cost_amount: i64,
    pub stock_movement_id: Option<i64>,
    pub write_off_movement_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSalesReturnLine {
    pub line_no: i64,
    pub original_line_id: Option<i64>,
    pub item_id: i64,
    pub description: String,
    pub is_stock: bool,
    pub qty: i64,
    pub unit_price: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub condition: String,
    pub unit_cost: i64,
    pub cost_amount: i64,
}

/// Search criteria of `sales_return_search` (all optional, combined).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SalesReturnSearch {
    pub number: Option<String>,
    pub invoice_id: Option<i64>,
    pub customer_id: Option<i64>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub status: Option<String>,
    pub limit: i64,
}

/// Sales returns (F07 §6). Writes run inside the caller's transaction; posted rows
/// are protected by the triggers of migration 0023.
pub trait ReturnsRepo {
    fn insert_return(&self, r: &NewSalesReturn<'_>) -> AppResult<i64>;
    fn sales_return(&self, id: i64) -> AppResult<Option<SalesReturnRow>>;
    fn sales_return_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>>;
    fn save_sales_return(&self, r: &SalesReturnRow) -> AppResult<()>;
    fn replace_return_lines(&self, return_id: i64, lines: &[NewSalesReturnLine]) -> AppResult<()>;
    fn return_lines(&self, return_id: i64) -> AppResult<Vec<SalesReturnLineRow>>;
    fn set_return_line_postings(
        &self,
        line_id: i64,
        stock_movement_id: Option<i64>,
        write_off_movement_id: Option<i64>,
    ) -> AppResult<()>;
    /// Records the tax code and tax of a return line (F17-BR-003).
    fn set_return_line_tax(
        &self,
        line_id: i64,
        tax_code_id: Option<i64>,
        tax_amount: i64,
    ) -> AppResult<()>;
    /// Quantity (thousandths) already returned on an invoice line by POSTED returns
    /// other than `exclude_return_id`.
    fn returned_qty(&self, original_line_id: i64, exclude_return_id: i64) -> AppResult<i64>;
    /// Number of POSTED returns of an invoice.
    fn posted_returns_of_invoice(&self, invoice_id: i64) -> AppResult<i64>;
    fn search_sales_returns(&self, q: &SalesReturnSearch) -> AppResult<Vec<SalesReturnRow>>;
    /// Number of the invoice of a return, for display.
    fn invoice_number(&self, invoice_id: i64) -> AppResult<Option<String>>;
}

// ── Receivables ledger and receipts (F10 §6) ──────────────────────────────────

/// One entry of the receivables ledger (`ar_entries`). A debit item is positive; a
/// credit item (return, receipt) is negative.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArEntryRow {
    pub id: i64,
    pub customer_id: i64,
    pub business_date: String,
    pub due_date: Option<String>,
    pub doc_type: String,
    pub doc_id: i64,
    pub doc_no: String,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewArEntry<'a> {
    pub customer_id: i64,
    pub business_date: &'a str,
    pub due_date: Option<&'a str>,
    pub doc_type: &'a str,
    pub doc_id: i64,
    pub doc_no: &'a str,
    pub amount: i64,
    pub at: &'a str,
    pub by: i64,
}

/// An allocation between one debit item and one credit item (`ar_allocations`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArAllocationRow {
    pub id: i64,
    pub debit_entry_id: i64,
    pub credit_entry_id: i64,
    pub amount: i64,
    pub discount_amount: i64,
    pub source_type: String,
    pub source_id: i64,
    pub business_date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewArAllocation<'a> {
    pub debit_entry_id: i64,
    pub credit_entry_id: i64,
    pub amount: i64,
    pub discount_amount: i64,
    pub source_type: &'a str,
    pub source_id: i64,
    pub business_date: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// An entry with its open amount (`amount − debit side + credit side`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArOpenRow {
    pub entry: ArEntryRow,
    pub open_amount: i64,
}

/// A receipt header (`receipts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptRow {
    pub id: i64,
    pub number: String,
    pub status: String,
    pub business_date: String,
    pub customer_id: i64,
    pub customer_name: String,
    pub tender_total: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
    pub settlement_discount: i64,
    pub notes: Option<String>,
    pub journal_entry_id: Option<i64>,
    pub reversal_journal_entry_id: Option<i64>,
    pub reversal_reason: Option<String>,
    pub reversed_at: Option<String>,
    pub reversed_by: Option<i64>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub posted_at: String,
    pub posted_by: i64,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReceipt<'a> {
    pub number: &'a str,
    pub business_date: &'a str,
    pub customer_id: i64,
    pub customer_name: &'a str,
    pub tender_total: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
    pub settlement_discount: i64,
    pub notes: Option<&'a str>,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// A receipt tender (`receipt_tenders`), with its cheque when it is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptTenderRow {
    pub id: i64,
    pub receipt_id: i64,
    pub kind: String,
    pub amount: i64,
    pub reference: Option<String>,
    pub cheque_id: Option<i64>,
    pub cheque_no: Option<String>,
    pub cheque_date: Option<String>,
    pub cheque_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReceiptTender<'a> {
    pub kind: &'a str,
    pub amount: i64,
    pub reference: Option<&'a str>,
    pub cheque_id: Option<i64>,
}

/// Receivables ledger and receipts (F10 §6). Writes run inside the caller's
/// transaction; posted rows are protected by the triggers of migration 0023.
pub trait ReceivablesRepo {
    fn insert_entry(&self, e: &NewArEntry<'_>) -> AppResult<i64>;
    fn entry(&self, id: i64) -> AppResult<Option<ArEntryRow>>;
    fn entry_for_doc(&self, doc_type: &str, doc_id: i64) -> AppResult<Option<ArEntryRow>>;
    /// Every entry of a customer, oldest first, with its open amount.
    fn customer_entries(&self, customer_id: i64) -> AppResult<Vec<ArOpenRow>>;
    /// Every entry with a non-zero open amount, oldest first (ageing).
    fn all_open_entries(&self) -> AppResult<Vec<ArOpenRow>>;
    /// Customers with at least one entry.
    fn customers_with_entries(&self) -> AppResult<Vec<i64>>;
    /// Σ amounts of a customer's entries (F10-BR-001): the balance.
    fn balance(&self, customer_id: i64) -> AppResult<i64>;
    /// Σ amounts of entries dated on or before `as_of`.
    fn balance_as_of(&self, customer_id: i64, as_of: &str) -> AppResult<i64>;
    /// Σ of the receivables control account (GL control kind AR), debit − credit.
    fn control_balance(&self) -> AppResult<i64>;
    fn insert_allocation(&self, a: &NewArAllocation<'_>) -> AppResult<i64>;
    /// Every allocation touching the entry, on either side.
    fn allocations_of(&self, entry_id: i64) -> AppResult<Vec<ArAllocationRow>>;
    /// Net allocated amount on an entry (debit side + credit side).
    fn allocated_on(&self, entry_id: i64) -> AppResult<i64>;

    fn insert_receipt(&self, r: &NewReceipt<'_>) -> AppResult<i64>;
    fn receipt(&self, id: i64) -> AppResult<Option<ReceiptRow>>;
    fn save_receipt(&self, r: &ReceiptRow) -> AppResult<()>;
    fn set_receipt_journal(&self, id: i64, journal_entry_id: i64) -> AppResult<()>;
    fn insert_receipt_tender(&self, receipt_id: i64, t: &NewReceiptTender<'_>) -> AppResult<i64>;
    fn receipt_tenders(&self, receipt_id: i64) -> AppResult<Vec<ReceiptTenderRow>>;
    /// The allocations a receipt made (source RECEIPT), oldest first.
    fn receipt_allocations(&self, receipt_id: i64) -> AppResult<Vec<ArAllocationRow>>;

    /// The newest posted invoice of a customer (customer card, F10-FR-004).
    fn last_posted_invoice(&self, customer_id: i64) -> AppResult<Option<CardDocRow>>;
    /// The newest posted receipt of a customer (customer card, F10-FR-004).
    fn last_posted_receipt(&self, customer_id: i64) -> AppResult<Option<CardDocRow>>;
    /// The items a customer has bought on posted invoices, most recent first.
    fn customer_items_bought(&self, customer_id: i64, limit: i64) -> AppResult<Vec<CardItemRow>>;

    /// Insert a customer note header (F10-FR-030). The ledger and journal links are set
    /// later, in the same transaction, by [`ReceivablesRepo::save_customer_note`].
    fn insert_customer_note(&self, n: &NewCustomerNote<'_>) -> AppResult<i64>;
    fn customer_note(&self, id: i64) -> AppResult<Option<CustomerNoteRow>>;
    /// Save the header's ledger and journal links (set once) and the print count.
    fn save_customer_note(&self, n: &CustomerNoteRow) -> AppResult<()>;
    fn insert_customer_note_line(
        &self,
        note_id: i64,
        l: &NewCustomerNoteLine<'_>,
    ) -> AppResult<i64>;
    fn customer_note_lines(&self, note_id: i64) -> AppResult<Vec<CustomerNoteLineRow>>;
    /// Σ of the allocations a customer note made (source CUSTOMER_NOTE).
    fn customer_note_allocated(&self, note_id: i64) -> AppResult<i64>;
}

/// A document a card points at (customer or supplier card): number, date and total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDocRow {
    pub id: i64,
    pub number: String,
    pub business_date: String,
    pub total: i64,
}

/// An item summarised on a card: quantity, the last price and date, and the number of
/// documents it appears on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardItemRow {
    pub item_id: i64,
    pub item_code: String,
    pub description: String,
    pub qty: i64,
    pub last_unit_price: i64,
    pub last_date: String,
    pub times: i64,
}

/// A customer note header to insert (`customer_notes`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCustomerNote<'a> {
    pub number: &'a str,
    pub kind: &'a str,
    pub source: &'a str,
    pub business_date: &'a str,
    pub customer_id: i64,
    pub customer_name: &'a str,
    pub reason: &'a str,
    pub total: i64,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// A customer note header (`customer_notes`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerNoteRow {
    pub id: i64,
    pub number: String,
    pub kind: String,
    pub source: String,
    pub business_date: String,
    pub customer_id: i64,
    pub customer_name: String,
    pub reason: String,
    pub total: i64,
    pub ar_entry_id: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCustomerNoteLine<'a> {
    pub line_no: i64,
    pub debit_entry_id: Option<i64>,
    pub description: &'a str,
    pub gl_account_id: i64,
    pub amount: i64,
}

/// A customer note line with the invoice number it settles and the account code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerNoteLineRow {
    pub line_no: i64,
    pub debit_entry_id: Option<i64>,
    pub doc_no: Option<String>,
    pub description: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub amount: i64,
}

// ── F11 cheques, bank deposits and cheque history (slice 14) ──────────────────

/// One cheque with the names its party and bank carry (`cheques`, F11 §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChequeRecord {
    pub id: i64,
    pub direction: String,
    pub status: String,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub supplier_id: Option<i64>,
    pub supplier_name: Option<String>,
    pub payee: Option<String>,
    pub bank_id: i64,
    pub bank_name: String,
    pub branch: String,
    pub cheque_no: String,
    pub cheque_date: String,
    pub amount: i64,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub deposit_id: Option<i64>,
    pub cleared_date: Option<String>,
    pub return_reason: Option<String>,
    pub charges: i64,
    pub notes: Option<String>,
    pub created_at: String,
    pub row_version: i64,
}

/// Filters of a cheque search. `None` = no filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChequeSearch {
    pub direction: Option<String>,
    pub status: Option<String>,
    pub customer_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub deposit_id: Option<i64>,
    /// Matches the cheque number (prefix).
    pub cheque_no: Option<String>,
    pub limit: i64,
}

/// A cheque issued to a supplier (direction OUT, status ISSUED) (F11-FR-008).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewIssuedCheque<'a> {
    /// The supplier paid (F12); `None` for a commission cheque (F15), whose payee is the mechanic.
    pub supplier_id: Option<i64>,
    /// `SUPPLIER_PAYMENT` or `COMMISSION_PAYMENT`.
    pub source_type: &'a str,
    pub payee: &'a str,
    pub bank_id: i64,
    pub bank_account_id: i64,
    pub branch: &'a str,
    pub cheque_no: &'a str,
    pub cheque_date: &'a str,
    pub amount: i64,
    pub source_id: Option<i64>,
    pub at: &'a str,
    pub by: i64,
}

/// A status change of one cheque with the fields it sets (F11 §3). Fields that are `None`
/// keep their stored value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChequeStateUpdate<'a> {
    pub id: i64,
    pub status: &'a str,
    /// Set on a deposit; keeps the old value when `None`.
    pub deposit_id: Option<i64>,
    /// Set on a deposit or an issue; keeps the old value when `None`.
    pub bank_account_id: Option<i64>,
    pub cleared_date: Option<&'a str>,
    pub return_reason: Option<&'a str>,
    /// Set on a return; keeps the old value when `None`.
    pub charges: Option<i64>,
    pub at: &'a str,
    pub by: i64,
}

/// One row of the cheque history (`cheque_events`, F11 §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChequeEventRow {
    pub id: i64,
    pub cheque_id: i64,
    pub event: String,
    pub business_date: String,
    pub at: String,
    pub user_id: i64,
    pub deposit_id: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub ar_entry_id: Option<i64>,
    pub return_reason: Option<String>,
    pub charges: i64,
    pub recovered: Option<bool>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewChequeEvent<'a> {
    pub cheque_id: i64,
    pub event: &'a str,
    pub business_date: &'a str,
    pub at: &'a str,
    pub by: i64,
    pub deposit_id: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub ar_entry_id: Option<i64>,
    pub return_reason: Option<&'a str>,
    pub charges: i64,
    pub recovered: Option<bool>,
    pub reason: Option<&'a str>,
}

/// A bank deposit slip (`bank_deposits`, F11-FR-004). A draft has no number yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankDepositRow {
    pub id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub bank_account_id: i64,
    pub bank_account_name: String,
    pub cash_account_id: Option<i64>,
    pub cheque_total: i64,
    pub cash_total: i64,
    pub approval_id: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub notes: Option<String>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub posted_at: Option<String>,
    pub posted_by: Option<i64>,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBankDeposit<'a> {
    pub business_date: &'a str,
    pub bank_account_id: i64,
    pub cash_account_id: Option<i64>,
    pub cheque_total: i64,
    pub cash_total: i64,
    pub notes: Option<&'a str>,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// The posting of a draft deposit: its number, journal and approval (F11-FR-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankDepositPosting<'a> {
    pub id: i64,
    pub number: &'a str,
    pub journal_entry_id: i64,
    pub approval_id: Option<i64>,
    pub at: &'a str,
    pub by: i64,
}

/// Cheques, bank deposits and the cheque history (F11 §6/§7). Writes run inside the
/// caller's transaction; the triggers of migration 0024 keep posted rows final.
pub trait ChequeRepo {
    fn insert_issued_cheque(&self, c: &NewIssuedCheque<'_>) -> AppResult<i64>;
    fn cheque_record(&self, id: i64) -> AppResult<Option<ChequeRecord>>;
    /// The cheque written for a source document (for example a payment voucher, F16-FR-020):
    /// `(cheque id, status)`.
    fn cheque_for_source(
        &self,
        source_type: &str,
        source_id: i64,
    ) -> AppResult<Option<(i64, String)>>;
    fn search_cheques(&self, q: &ChequeSearch) -> AppResult<Vec<ChequeRecord>>;
    fn set_cheque_state(&self, u: &ChequeStateUpdate<'_>) -> AppResult<()>;
    /// Links a cheque to the bank reconciliation that cleared it (F16-FR-032).
    fn set_cheque_reconciliation(&self, id: i64, reconciliation_id: i64) -> AppResult<()>;
    /// A cheque (not cancelled) with this bank, number and amount, other than `exclude_id`.
    fn duplicate_cheque(
        &self,
        bank_id: i64,
        cheque_no: &str,
        amount: i64,
        exclude_id: i64,
    ) -> AppResult<Option<i64>>;
    fn insert_cheque_event(&self, e: &NewChequeEvent<'_>) -> AppResult<i64>;
    fn cheque_events(&self, cheque_id: i64) -> AppResult<Vec<ChequeEventRow>>;

    fn insert_deposit(&self, d: &NewBankDeposit<'_>) -> AppResult<i64>;
    fn insert_deposit_cheque(&self, deposit_id: i64, cheque_id: i64) -> AppResult<()>;
    fn deposit(&self, id: i64) -> AppResult<Option<BankDepositRow>>;
    fn deposit_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>>;
    fn deposit_cheque_ids(&self, deposit_id: i64) -> AppResult<Vec<i64>>;
    fn post_deposit(&self, p: &BankDepositPosting<'_>) -> AppResult<()>;
    fn set_deposit_printed(&self, id: i64, printed_count: i64) -> AppResult<()>;
    /// Deposits of a bank account dated on or after `from`, oldest first (the deposit register).
    fn deposits_since(&self, bank_account_id: i64, from: &str) -> AppResult<Vec<BankDepositRow>>;
}

// ── F12 payables: ledger, payments, bills and notes (slice 14) ───────────────

/// `ap_allocations`: one owed item linked to one settling item of one supplier (F12-FR-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApAllocationRow {
    pub id: i64,
    pub owed_entry_id: i64,
    pub settle_entry_id: i64,
    pub amount: i64,
    pub source_type: String,
    pub source_id: i64,
    pub business_date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewApAllocation<'a> {
    pub owed_entry_id: i64,
    pub settle_entry_id: i64,
    pub amount: i64,
    pub source_type: &'a str,
    pub source_id: i64,
    pub business_date: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// A supplier payment header (`supplier_payments`, F12-FR-020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierPaymentRow {
    pub id: i64,
    pub number: String,
    pub status: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub method: String,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub cheque_id: Option<i64>,
    pub amount: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
    pub ledger_entry_id: Option<i64>,
    pub reversal_entry_id: Option<i64>,
    pub notes: Option<String>,
    pub journal_entry_id: Option<i64>,
    pub reversal_journal_entry_id: Option<i64>,
    pub reversal_reason: Option<String>,
    pub reversed_at: Option<String>,
    pub reversed_by: Option<i64>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub posted_at: String,
    pub posted_by: i64,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSupplierPayment<'a> {
    pub number: &'a str,
    pub business_date: &'a str,
    pub supplier_id: i64,
    pub supplier_name: &'a str,
    pub method: &'a str,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub cheque_id: Option<i64>,
    pub amount: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
    pub notes: Option<&'a str>,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// A supplier bill header (`supplier_bills`, F12 §6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierBillRow {
    pub id: i64,
    pub number: String,
    pub business_date: String,
    pub due_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub total: i64,
    pub ap_entry_id: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub notes: Option<String>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSupplierBill<'a> {
    pub number: &'a str,
    pub business_date: &'a str,
    pub due_date: &'a str,
    pub supplier_id: i64,
    pub supplier_name: &'a str,
    pub supplier_invoice_no: &'a str,
    pub total: i64,
    pub notes: Option<&'a str>,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierBillLineRow {
    pub id: i64,
    pub bill_id: i64,
    pub line_no: i64,
    pub description: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSupplierLine<'a> {
    pub line_no: i64,
    /// The supplier invoice a credit note line applies to (F12-FR-030); `None` otherwise.
    pub owed_entry_id: Option<i64>,
    pub description: &'a str,
    pub gl_account_id: i64,
    pub amount: i64,
}

/// A supplier credit or debit note header (`supplier_notes`, F12-FR-030/031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierNoteRow {
    pub id: i64,
    pub number: String,
    pub kind: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub reason: String,
    pub total: i64,
    pub ap_entry_id: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSupplierNote<'a> {
    pub number: &'a str,
    pub kind: &'a str,
    pub business_date: &'a str,
    pub supplier_id: i64,
    pub supplier_name: &'a str,
    pub reason: &'a str,
    pub total: i64,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierNoteLineRow {
    pub id: i64,
    pub note_id: i64,
    pub line_no: i64,
    pub owed_entry_id: Option<i64>,
    pub description: String,
    pub gl_account_id: i64,
    pub gl_account_code: String,
    pub amount: i64,
}

/// Payables ledger writes and reads, payments, bills and notes (F12 §6). Writes run
/// inside the caller's transaction; the triggers of migration 0024 keep posted rows final.
pub trait PayablesRepo {
    fn insert_ap_item(&self, e: &NewApEntry<'_>) -> AppResult<i64>;
    fn ap_item(&self, id: i64) -> AppResult<Option<ApEntryRow>>;
    /// Every item of a supplier, oldest first, with its open amount in `allocated`.
    fn supplier_items(&self, supplier_id: i64) -> AppResult<Vec<ApEntryRow>>;
    /// Every item with a non-zero open amount, oldest first (open items and ageing).
    fn all_open_items(&self) -> AppResult<Vec<ApEntryRow>>;
    /// Suppliers with at least one item.
    fn suppliers_with_items(&self) -> AppResult<Vec<i64>>;
    /// Σ amounts of a supplier's items (F12-BR-001): the balance.
    fn supplier_balance(&self, supplier_id: i64) -> AppResult<i64>;
    /// Σ of the payables control account (control kind AP), credit − debit.
    fn ap_control_balance(&self) -> AppResult<i64>;
    fn insert_ap_allocation(&self, a: &NewApAllocation<'_>) -> AppResult<i64>;
    fn ap_allocations_of(&self, item_id: i64) -> AppResult<Vec<ApAllocationRow>>;
    fn ap_allocations_by_source(
        &self,
        source_type: &str,
        source_id: i64,
    ) -> AppResult<Vec<ApAllocationRow>>;

    fn insert_payment(&self, p: &NewSupplierPayment<'_>) -> AppResult<i64>;
    fn payment(&self, id: i64) -> AppResult<Option<SupplierPaymentRow>>;
    fn payment_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>>;
    fn save_payment(&self, p: &SupplierPaymentRow) -> AppResult<()>;
    /// Every payment of a supplier, oldest first (the supplier ledger).
    fn payments_of_supplier(&self, supplier_id: i64) -> AppResult<Vec<SupplierPaymentRow>>;
    /// The payment that issued this cheque, if any.
    fn payment_of_cheque(&self, cheque_id: i64) -> AppResult<Option<i64>>;

    fn insert_bill(&self, b: &NewSupplierBill<'_>) -> AppResult<i64>;
    fn bill(&self, id: i64) -> AppResult<Option<SupplierBillRow>>;
    fn bill_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>>;
    fn save_bill(&self, b: &SupplierBillRow) -> AppResult<()>;
    fn insert_bill_line(&self, bill_id: i64, l: &NewSupplierLine<'_>) -> AppResult<i64>;
    fn bill_lines(&self, bill_id: i64) -> AppResult<Vec<SupplierBillLineRow>>;
    /// Number of a supplier bill with this invoice number (F12-FR-012), if any.
    fn bill_for_invoice(&self, supplier_id: i64, invoice_no: &str) -> AppResult<Option<String>>;

    fn insert_note(&self, n: &NewSupplierNote<'_>) -> AppResult<i64>;
    fn note(&self, id: i64) -> AppResult<Option<SupplierNoteRow>>;
    fn note_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>>;
    fn save_note(&self, n: &SupplierNoteRow) -> AppResult<()>;
    fn insert_note_line(&self, note_id: i64, l: &NewSupplierLine<'_>) -> AppResult<i64>;
    fn note_lines(&self, note_id: i64) -> AppResult<Vec<SupplierNoteLineRow>>;
    /// The newest posted GRN of a supplier (supplier card, F12-FR-002).
    fn supplier_last_grn(&self, supplier_id: i64) -> AppResult<Option<CardDocRow>>;
    /// The newest posted payment of a supplier (supplier card, F12-FR-002).
    fn supplier_last_payment(&self, supplier_id: i64) -> AppResult<Option<CardDocRow>>;
    /// The items a supplier has supplied on posted GRNs, most recent first.
    fn supplier_items_supplied(&self, supplier_id: i64, limit: i64) -> AppResult<Vec<CardItemRow>>;
}

// ── Commission (F15) ──────────────────────────────────────────────────────────

/// One `commission_schemes` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeRow {
    pub id: i64,
    pub name: String,
    pub scheme_type: String,
    pub base: String,
    pub include_non_stock: bool,
    pub payable_on: String,
    pub default_rate_bp: i64,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct SchemeWrite<'a> {
    pub name: &'a str,
    pub scheme_type: &'a str,
    pub base: &'a str,
    pub include_non_stock: bool,
    pub payable_on: &'a str,
    pub default_rate_bp: i64,
    pub is_active: bool,
}

/// One `commission_rules` row. Exactly one of the three ids is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRow {
    pub id: i64,
    pub scheme_id: i64,
    pub category_id: Option<i64>,
    pub make_id: Option<i64>,
    pub item_id: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleWrite {
    pub category_id: Option<i64>,
    pub make_id: Option<i64>,
    pub item_id: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

/// One `commission_tiers` row (F15-FR-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierRow {
    pub id: i64,
    pub scheme_id: i64,
    pub from_amount: i64,
    pub to_amount: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierWrite {
    pub from_amount: i64,
    pub to_amount: Option<i64>,
    pub rate_bp: i64,
    pub fixed_amount: i64,
}

/// One `commission_entries` row (append-only; only status and the payment and journal links move).
/// A `TIER_ADJUST` row has no invoice and names its `tier_month`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionEntryRow {
    pub id: i64,
    pub mechanic_id: i64,
    pub scheme_id: i64,
    pub invoice_id: Option<i64>,
    pub tier_month: Option<String>,
    pub kind: String,
    pub source_type: String,
    pub source_id: i64,
    pub doc_no: String,
    pub business_date: String,
    pub base_amount: i64,
    pub amount: i64,
    pub status: String,
    pub payment_id: Option<i64>,
    pub paid_at: Option<String>,
    pub journal_entry_id: Option<i64>,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone)]
pub struct NewCommissionEntry<'a> {
    pub mechanic_id: i64,
    pub scheme_id: i64,
    pub invoice_id: Option<i64>,
    pub tier_month: Option<&'a str>,
    pub kind: &'a str,
    pub source_type: &'a str,
    pub source_id: i64,
    pub doc_no: &'a str,
    pub business_date: &'a str,
    pub base_amount: i64,
    pub amount: i64,
    pub status: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// One `commission_payments` row (CP-).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentRow {
    pub id: i64,
    pub number: String,
    pub business_date: String,
    pub mechanic_id: i64,
    pub amount: i64,
    pub method: String,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub cheque_id: Option<i64>,
    pub entry_count: i64,
    pub journal_entry_id: Option<i64>,
    pub notes: Option<String>,
    pub client_request_id: String,
    pub printed_count: i64,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone)]
pub struct NewPayment<'a> {
    pub number: &'a str,
    pub business_date: &'a str,
    pub mechanic_id: i64,
    pub amount: i64,
    pub method: &'a str,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub cheque_id: Option<i64>,
    pub entry_count: i64,
    pub notes: Option<&'a str>,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// One `commission_payment_reversals` row: the reversal of a CP- payment (F15-FR-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReversalRow {
    pub id: i64,
    pub payment_id: i64,
    pub business_date: String,
    pub reason: String,
    pub journal_entry_id: Option<i64>,
    pub created_at: String,
    pub created_by: i64,
}

#[derive(Debug, Clone)]
pub struct NewReversal<'a> {
    pub payment_id: i64,
    pub business_date: &'a str,
    pub reason: &'a str,
    pub journal_entry_id: Option<i64>,
    pub client_request_id: &'a str,
    pub at: &'a str,
    pub by: i64,
}

/// Commission schemes, rules, tiers, entries and payments (F15 §6).
pub trait CommissionRepo {
    fn scheme(&self, id: i64) -> AppResult<Option<SchemeRow>>;
    fn schemes(&self, include_inactive: bool) -> AppResult<Vec<SchemeRow>>;
    fn insert_scheme(&self, s: &SchemeWrite<'_>, at: &str, by: i64) -> AppResult<i64>;
    fn update_scheme(&self, id: i64, s: &SchemeWrite<'_>, at: &str, by: i64) -> AppResult<()>;
    fn rules(&self, scheme_id: i64) -> AppResult<Vec<RuleRow>>;
    fn replace_rules(&self, scheme_id: i64, rules: &[RuleWrite]) -> AppResult<()>;
    /// The bands of a TIERED scheme, lowest first.
    fn tiers(&self, scheme_id: i64) -> AppResult<Vec<TierRow>>;
    fn replace_tiers(&self, scheme_id: i64, tiers: &[TierWrite]) -> AppResult<()>;

    fn insert_entry(&self, e: &NewCommissionEntry<'_>) -> AppResult<i64>;
    fn entry(&self, id: i64) -> AppResult<Option<CommissionEntryRow>>;
    /// Every entry of an invoice, in posting order.
    fn entries_of_invoice(&self, invoice_id: i64) -> AppResult<Vec<CommissionEntryRow>>;
    /// Entries with a business date in `[from, to]` (both optional), in posting order.
    fn entries_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<CommissionEntryRow>>;
    /// Every entry of one mechanic, in posting order.
    fn entries_of_mechanic(&self, mechanic_id: i64) -> AppResult<Vec<CommissionEntryRow>>;
    /// Payable and unpaid entries of one mechanic.
    fn payable_entries(&self, mechanic_id: i64) -> AppResult<Vec<CommissionEntryRow>>;
    fn set_status(&self, id: i64, status: &str) -> AppResult<()>;
    fn mark_paid(&self, id: i64, payment_id: i64, paid_at: &str) -> AppResult<()>;
    /// Releases a paid entry of a reversed payment: payable again, payment link cleared.
    /// Only allowed once a reversal lists the entry (the 0035 triggers).
    fn release_paid(&self, id: i64) -> AppResult<()>;
    fn set_entry_journal(&self, id: i64, journal_entry_id: i64) -> AppResult<()>;
    /// Invoices of a customer that still have unpaid commission (for the payable sync).
    fn open_invoices_of_customer(&self, customer_id: i64) -> AppResult<Vec<i64>>;
    /// Net sales value of the posted returns of an invoice, not counting one return.
    fn posted_return_value(&self, invoice_id: i64, exclude_return_id: i64) -> AppResult<i64>;

    fn insert_payment(&self, p: &NewPayment<'_>) -> AppResult<i64>;
    fn payment(&self, id: i64) -> AppResult<Option<PaymentRow>>;
    fn payment_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>>;
    fn payment_entries(&self, payment_id: i64) -> AppResult<Vec<CommissionEntryRow>>;
    fn set_payment_journal(&self, id: i64, journal_entry_id: i64) -> AppResult<()>;
    fn set_payment_printed(&self, id: i64, printed_count: i64) -> AppResult<()>;
    /// The reversal of a payment, if it has one.
    fn payment_reversal(&self, payment_id: i64) -> AppResult<Option<ReversalRow>>;
    fn insert_reversal(&self, r: &NewReversal<'_>) -> AppResult<i64>;
    fn insert_reversal_entry(&self, reversal_id: i64, entry_id: i64) -> AppResult<()>;
}

// ---- F17 tax engine ----

/// A tax code (F17-FR-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxCodeRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    /// `STANDARD`, `ZERO_RATED`, `EXEMPT` or `OUT_OF_SCOPE`.
    pub kind: String,
    pub output_account_id: Option<i64>,
    pub input_account_id: Option<i64>,
    pub recoverable: bool,
    pub is_active: bool,
}

/// A tax code to insert, or the fields of one to update (`code` and `kind` stay fixed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxCodeWrite<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
    pub output_account_id: Option<i64>,
    pub input_account_id: Option<i64>,
    pub recoverable: bool,
    pub is_active: bool,
}

/// One tax line of a document, written when the document posts (F17 §6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDocumentTaxLine<'a> {
    pub doc_type: &'a str,
    pub doc_id: i64,
    pub doc_line_id: Option<i64>,
    pub direction: &'a str,
    pub tax_code_id: i64,
    pub business_date: &'a str,
    pub rate_bp: i64,
    pub recoverable: bool,
    /// `INCLUSIVE` or `EXCLUSIVE`: the basis the document was priced on.
    pub price_basis: &'a str,
    /// Negative on a reversal.
    pub taxable: i64,
    pub tax: i64,
    pub at: &'a str,
}

/// A stored document tax line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentTaxLineRow {
    pub id: i64,
    pub doc_type: String,
    pub doc_id: i64,
    pub doc_line_id: Option<i64>,
    pub direction: String,
    pub tax_code_id: i64,
    pub business_date: String,
    pub rate_bp: i64,
    pub recoverable: bool,
    pub price_basis: String,
    pub taxable: i64,
    pub tax: i64,
}

pub trait TaxRepo {
    fn codes(&self, include_inactive: bool) -> AppResult<Vec<TaxCodeRow>>;
    fn code(&self, id: i64) -> AppResult<Option<TaxCodeRow>>;
    fn code_by_code(&self, code: &str) -> AppResult<Option<TaxCodeRow>>;
    fn insert_code(&self, c: &TaxCodeWrite<'_>, at: &str, by: i64) -> AppResult<i64>;
    fn update_code(&self, id: i64, c: &TaxCodeWrite<'_>, at: &str, by: i64) -> AppResult<()>;
    /// `(effective_from, rate_bp)` of a code, in no particular order.
    fn rates(&self, code_id: i64) -> AppResult<Vec<(String, i64)>>;
    fn insert_rate(
        &self,
        code_id: i64,
        effective_from: &str,
        rate_bp: i64,
        at: &str,
        by: i64,
    ) -> AppResult<i64>;
    fn insert_document_line(&self, l: &NewDocumentTaxLine<'_>) -> AppResult<i64>;
    fn document_lines(&self, doc_type: &str, doc_id: i64) -> AppResult<Vec<DocumentTaxLineRow>>;
    /// Lines of one direction with a business date in `[from, to]` (both optional).
    fn lines_between(
        &self,
        direction: &str,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<DocumentTaxLineRow>>;
}

// ── F18 reports and dashboard (slice 5) ───────────────────────────────────────

/// One day's posted sales, in cents (F18-FR-001). `scope` limits the rows to one
/// salesperson (the cashier's own day). Voided invoices are not counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DaySalesTotals {
    pub invoice_count: i64,
    pub net_total: i64,
    /// Cash tenders taken, before change.
    pub cash_tendered: i64,
    pub change_given: i64,
    /// Balances put on account (`on_account`).
    pub on_account: i64,
    pub cheques: i64,
    pub card: i64,
    /// Cost of the goods sold (`cost_total`, FIFO).
    pub cost_total: i64,
}

/// One day's posted sales returns: net value, cost of the goods returned and the
/// cash refunded (F07). `user` limits to the user who posted them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DayReturnsTotals {
    pub net_total: i64,
    pub cost_total: i64,
    pub cash_refunds: i64,
}

/// One day's posted receipts (F10): money received, and the cash part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DayReceiptsTotals {
    pub total: i64,
    pub cash: i64,
}

/// A register line (F18 invoice register), with the names the report shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceRegisterRow {
    pub id: i64,
    pub number: Option<String>,
    pub status: String,
    pub business_date: String,
    pub customer_name: Option<String>,
    pub salesperson_name: String,
    pub mechanic_name: Option<String>,
    pub net_total: i64,
    pub paid_total: i64,
    pub on_account: i64,
}

/// Filters of the invoice register. `None` = not limited by it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceRegisterFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub customer_id: Option<i64>,
    pub salesperson_user_id: Option<i64>,
    pub mechanic_id: Option<i64>,
    /// `POSTED` or `VOID`; `None` = both.
    pub status: Option<String>,
    /// Matched against the invoice number and the customer name.
    pub query: Option<String>,
}

/// Stock on hand and reorder level of one active stock item (F18-AC-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReorderLevelRow {
    pub item_id: i64,
    /// Thousandths.
    pub on_hand: i64,
    /// Thousandths; `items.reorder_level`.
    pub reorder_level: i64,
}

/// The latest backup run that finished (F20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupStamp {
    pub finished_at: String,
    pub verified: bool,
}

/// A saved report view (F18-FR-005) as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportPresetRow {
    pub id: i64,
    pub user_id: i64,
    pub report_id: String,
    pub name: String,
    pub filters_json: String,
}

#[derive(Debug, Clone, Copy)]
pub struct NewReportPreset<'a> {
    pub user_id: i64,
    pub report_id: &'a str,
    pub name: &'a str,
    pub filters_json: &'a str,
    pub at: &'a str,
}

/// Filters of the sales movement query (sales invoice lines less sales return lines).
/// Dates are `YYYY-MM-DD` and inclusive; `None` = not limited by it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SalesMovementFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub category_id: Option<i64>,
    pub make_id: Option<i64>,
    pub vehicle_model_id: Option<i64>,
    /// The item's preferred supplier.
    pub preferred_supplier_id: Option<i64>,
    pub customer_id: Option<i64>,
    pub salesperson_user_id: Option<i64>,
}

/// One sales line, or one sales return line with its quantity, amount and cost negated
/// (F18 sales reports, F18-AC-004). Quantities are thousandths, money is cents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesMovementRow {
    pub is_return: bool,
    /// The sales invoice, or the sales return.
    pub doc_id: i64,
    /// The invoice number, or the return number.
    pub doc_no: Option<String>,
    /// The date of the invoice or the return.
    pub business_date: String,
    /// The invoice the sale belongs to; for a return, its original invoice.
    pub invoice_id: Option<i64>,
    pub invoice_no: Option<String>,
    pub invoice_date: Option<String>,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub category_name: Option<String>,
    pub make_name: Option<String>,
    pub qty: i64,
    pub amount: i64,
    pub cost: i64,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub salesperson_user_id: Option<i64>,
    pub salesperson_name: Option<String>,
}

/// A posted sales return (F07) with its original invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportSalesReturnRow {
    pub id: i64,
    pub number: Option<String>,
    pub business_date: String,
    pub original_invoice_no: Option<String>,
    pub customer_name: Option<String>,
    /// The value returned, cents.
    pub net_total: i64,
    /// `WRONG_PART`, `DEFECTIVE`, `NOT_NEEDED`, `WARRANTY` or `OTHER`.
    pub reason_code: Option<String>,
}

/// One posted GRN line (F13) with its item and supplier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrnLineReportRow {
    pub line_id: i64,
    pub grn_id: i64,
    pub grn_no: Option<String>,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub supplier_invoice_no: String,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub category_name: Option<String>,
    pub make_name: Option<String>,
    /// Thousandths.
    pub qty: i64,
    pub supplier_price: i64,
    pub discount_bp: i64,
    pub margin_bp: i64,
    pub selling_price: i64,
    pub previous_selling_price: Option<i64>,
    pub update_price: bool,
    /// Cost per unit, cents.
    pub unit_cost: i64,
    /// Net value of the line before tax, cents.
    pub value: i64,
}

/// One posted purchase return line (F13-BR-006) with its supplier and item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportPurchaseReturnRow {
    pub return_id: i64,
    pub return_no: Option<String>,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub reason: String,
    /// The return total, cents.
    pub total: i64,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    pub category_name: Option<String>,
    pub make_name: Option<String>,
    /// Thousandths, positive.
    pub qty: i64,
    /// Cents, positive.
    pub value: i64,
}

/// Filters of the quotation list (F08). Dates are inclusive `YYYY-MM-DD`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuotationReportFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    /// `DRAFT`, `ISSUED`, `CONVERTED` or `CANCELLED`.
    pub status: Option<String>,
    /// Number or customer name contains this text.
    pub query: Option<String>,
}

/// One line of the current revision of a quotation (F08).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotationReportRow {
    pub quotation_id: i64,
    pub number: Option<String>,
    pub business_date: String,
    pub customer_name: Option<String>,
    pub status: String,
    pub item_code: Option<String>,
    pub description: String,
    /// Thousandths.
    pub qty: i64,
    /// Net unit price, cents.
    pub net_unit_price: i64,
    /// Line amount, cents.
    pub amount: i64,
}

/// Filters of the insurance bill list (F09). Dates are inclusive `YYYY-MM-DD`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InsuranceReportFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub salesperson_user_id: Option<i64>,
    /// `DRAFT`, `ISSUED` or `CANCELLED`.
    pub status: Option<String>,
    /// The insurer name contains this text.
    pub insurer: Option<String>,
}

/// One insurance claim bill of the current revision (F09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsuranceBillReportRow {
    pub bill_id: i64,
    pub number: Option<String>,
    pub business_date: String,
    pub status: String,
    pub insurer_name: Option<String>,
    pub claim_no: Option<String>,
    pub vehicle_no: Option<String>,
    /// Net total, cents.
    pub net_total: i64,
}

/// A sales line that was sold below the cost floor under an approval (F06-FR-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceOverrideRow {
    pub invoice_id: i64,
    pub invoice_no: Option<String>,
    pub business_date: String,
    pub item_code: String,
    pub item_description: String,
    /// Thousandths.
    pub qty: i64,
    /// Net unit price given, cents.
    pub net_unit_price: i64,
    /// Cost of the line, cents (the floor the price was checked against).
    pub cost_amount: i64,
    pub approver_name: Option<String>,
    pub reason: String,
    /// The user who asked for the approval (the cashier).
    pub requested_by: i64,
}

/// A selling price or cost change from a posted GRN, with the item's cost before it
/// (the previous purchase of the item, when there was one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrnPriceChangeRow {
    pub item_id: i64,
    pub grn_id: i64,
    pub grn_no: Option<String>,
    pub business_date: String,
    pub item_code: String,
    pub item_description: String,
    pub previous_unit_cost: Option<i64>,
    pub unit_cost: i64,
    pub previous_selling_price: Option<i64>,
    pub selling_price: i64,
    pub selling_updated: bool,
}

/// A manual edit of an item's selling price or cost (F04 §6), one row per edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualPriceChangeRow {
    pub item_id: i64,
    pub changed_at: String,
    pub item_code: String,
    pub item_description: String,
    pub old_selling_price: Option<i64>,
    pub new_selling_price: Option<i64>,
    pub old_cost: Option<i64>,
    pub new_cost: Option<i64>,
}

/// Read-only queries for F18 reports and the dashboard, plus the preset store.
/// Implemented by `sl-infra-sqlite`; every figure is computed in SQL, not in the adapter.
pub trait ReportRepo {
    /// Posted sales of one business date (`user` limits to one salesperson).
    fn day_sales(&self, date: &str, user: Option<i64>) -> AppResult<DaySalesTotals>;
    /// Posted sales returns of one business date.
    fn day_returns(&self, date: &str, user: Option<i64>) -> AppResult<DayReturnsTotals>;
    /// Posted receipts of one business date.
    fn day_receipts(&self, date: &str, user: Option<i64>) -> AppResult<DayReceiptsTotals>;
    fn invoice_register(
        &self,
        filter: &InvoiceRegisterFilter,
    ) -> AppResult<Vec<InvoiceRegisterRow>>;
    /// Every active stock item with its on-hand quantity and reorder level.
    fn reorder_levels(&self) -> AppResult<Vec<ReorderLevelRow>>;
    /// Cheques received and not yet cleared, returned or closed: (due on or before
    /// `on_or_before`, due before `overdue_before`).
    fn cheques_due(&self, on_or_before: &str, overdue_before: &str) -> AppResult<(i64, i64)>;
    /// The latest backup run that finished.
    fn last_backup(&self) -> AppResult<Option<BackupStamp>>;
    /// Violations of every integrity check (IC-1 to IC-12).
    fn integrity_violations(&self) -> AppResult<Vec<String>>;
    /// Parked sales drafts and GRN drafts (`user` limits to one user).
    fn draft_counts(&self, user: Option<i64>) -> AppResult<(i64, i64)>;

    fn insert_preset(&self, p: &NewReportPreset<'_>) -> AppResult<i64>;
    /// Every preset of one user, oldest first.
    fn presets_of(&self, user_id: i64) -> AppResult<Vec<ReportPresetRow>>;

    // ── F18 batch A: sales and purchasing reports (set-based row sources) ──

    /// Posted sales lines and posted sales return lines, signed, in date order.
    fn sales_movements(&self, f: &SalesMovementFilter) -> AppResult<Vec<SalesMovementRow>>;
    /// Posted sales returns, in date order.
    fn sales_returns(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        reason: Option<&str>,
    ) -> AppResult<Vec<ReportSalesReturnRow>>;
    /// Quotation lines of the current revision (F08), newest first.
    fn quotation_lines(&self, f: &QuotationReportFilter) -> AppResult<Vec<QuotationReportRow>>;
    /// Insurance bills of the current revision (F09), newest first.
    fn insurance_bills(&self, f: &InsuranceReportFilter) -> AppResult<Vec<InsuranceBillReportRow>>;
    /// Lines of posted invoices sold under a price-below-cost approval (`action`).
    fn price_overrides(
        &self,
        action: &str,
        from: Option<&str>,
        to: Option<&str>,
        requested_by: Option<i64>,
    ) -> AppResult<Vec<PriceOverrideRow>>;
    /// Lines of posted GRNs, in date order, limited to one supplier when given.
    fn grn_lines(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<GrnLineReportRow>>;
    /// Lines of posted purchase returns, in date order, limited to one supplier when given.
    fn purchase_return_lines(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<ReportPurchaseReturnRow>>;
    /// GRN lines whose cost changed from the item's previous purchase, or whose selling
    /// price was updated with the GRN.
    fn grn_price_changes(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<GrnPriceChangeRow>>;
    /// Manual selling price and cost edits of items, one row per edit.
    fn manual_price_changes(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<ManualPriceChangeRow>>;

    // ── F18 batch B: stock, customer, supplier and mechanic reports ──

    /// The latest posted sale date of each item on or before `as_of` (sale movements).
    fn last_sale_dates(&self, as_of: &str) -> AppResult<Vec<(i64, String)>>;
    /// Posted stock adjustment lines in a period, limited to one reason when given.
    fn adjustment_lines(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        reason: Option<&str>,
    ) -> AppResult<Vec<AdjustmentReportRow>>;
    /// The latest posted stock count, if any.
    fn latest_posted_count(&self) -> AppResult<Option<i64>>;
    /// Every posted stock count, newest first: (id, number, business date).
    fn posted_counts(&self) -> AppResult<Vec<(i64, Option<String>, String)>>;
    /// Receipts in a period (posted and reversed), newest first.
    fn receipts_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        customer_id: Option<i64>,
    ) -> AppResult<Vec<ReceiptReportRow>>;
    /// Supplier payments in a period (posted and reversed), newest first.
    fn payments_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<PaymentReportRow>>;
    /// Posted sales net of posted returns, per mechanic of the invoice, in a period.
    fn sales_by_mechanic(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<MechanicSalesRow>>;
    // ── F18 batch C: accounts and system reports (set-based row sources) ──

    /// Every journal line dated in `[from, to]` (either bound optional), in entry order.
    fn journal_lines_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<DayBookLineRow>>;
    /// Lines of one bank account not yet cleared, dated on or before `to`, oldest first.
    fn uncleared_bank_lines(&self, account_id: i64, to: &str) -> AppResult<Vec<LedgerRow>>;
    /// Every import run, newest first, with the user and the number of issues.
    fn import_runs(&self) -> AppResult<Vec<ImportRunRow>>;
}

/// One journal line of the day book, joined to its entry and its account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayBookLineRow {
    pub entry_id: i64,
    pub entry_number: String,
    pub business_date: String,
    pub entry_status: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub narration: String,
    pub line_no: i64,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
    pub description: Option<String>,
    pub debit: i64,
    pub credit: i64,
}

/// One import run (F22) with the user who ran it and its issue count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRunRow {
    pub id: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub mode: String,
    pub status: String,
    pub source_path: Option<String>,
    pub counts_json: Option<String>,
    pub user_name: Option<String>,
    pub issue_count: i64,
}

/// One posted stock adjustment line (F18 stock adjustments register).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjustmentReportRow {
    pub adjustment_id: i64,
    pub number: Option<String>,
    pub business_date: String,
    pub reason: String,
    pub item_id: i64,
    pub item_code: String,
    pub item_description: String,
    /// Thousandths, signed (positive = gain).
    pub qty: i64,
    /// Cents, signed like the quantity.
    pub value: i64,
    pub note: Option<String>,
}

/// One receipt header (F10 receipts register).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptReportRow {
    pub id: i64,
    pub number: String,
    pub status: String,
    pub business_date: String,
    pub customer_id: i64,
    pub customer_name: String,
    pub tender_total: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
    pub settlement_discount: i64,
}

/// One supplier payment header (F12 payments register).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentReportRow {
    pub id: i64,
    pub number: String,
    pub status: String,
    pub business_date: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub method: String,
    pub amount: i64,
    pub allocated_total: i64,
    pub advance_amount: i64,
}

/// Net sales of one mechanic (F15 sales by mechanic).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MechanicSalesRow {
    /// `None` for invoices with no mechanic.
    pub mechanic_id: Option<i64>,
    pub mechanic_name: Option<String>,
    /// Invoices with at least one line in the period.
    pub invoices: i64,
    /// Net sales, cents (lines less posted returns).
    pub amount: i64,
    /// Net FIFO cost, cents.
    pub cost: i64,
}

// ── F08 quotations and F09 insurance claim bills ─────────────────────────────

/// One priced line of a quotation or insurance bill, before it is stored.
/// Money is cents, quantities are thousandths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricedLine {
    pub line_no: i64,
    /// `None` for a typed sundry line (F06 convention).
    pub item_id: Option<i64>,
    pub item_code: Option<String>,
    pub description: String,
    pub unit: Option<String>,
    pub qty: i64,
    pub unit_price: i64,
    pub discount_bp: i64,
    pub discount_amount: i64,
    pub net_unit_price: i64,
    pub amount: i64,
    pub price_reason: Option<String>,
}

/// A stored line (`quotation_lines` or `insurance_bill_lines`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLine {
    pub id: i64,
    /// The quotation or bill the line belongs to.
    pub parent_id: i64,
    /// Quantity already put on invoices (quotations only; 0 for bills).
    pub converted_qty: i64,
    pub line: PricedLine,
}

/// A quotation header (`quotations`). The row is written whole by
/// [`QuotationRepo::save_quotation`]; the migration guards refuse changes to an issued
/// row except its status, cancel, supersede and print fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotationRow {
    pub id: i64,
    pub number: Option<String>,
    /// `QUOTE` or `PROFORMA`.
    pub kind: String,
    pub revision: i64,
    /// `DRAFT`, `ISSUED`, `CONVERTED` or `CANCELLED` (EXPIRED is derived).
    pub status: String,
    pub business_date: String,
    pub valid_until: String,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_address: Option<String>,
    pub customer_phone: Option<String>,
    pub salesperson_user_id: i64,
    pub mechanic_id: Option<i64>,
    pub gross: i64,
    pub discount: i64,
    pub net_total: i64,
    pub notes: Option<String>,
    pub superseded_by: Option<i64>,
    pub cancel_reason: Option<String>,
    pub cancelled_at: Option<String>,
    pub cancelled_by: Option<i64>,
    pub issued_at: Option<String>,
    pub issued_by: Option<i64>,
    pub printed_count: i64,
    pub created_at: String,
    pub created_by: i64,
    pub updated_at: Option<String>,
    pub updated_by: Option<i64>,
    pub row_version: i64,
}

/// Filters of `quotation_list`. `today` decides EXPIRED.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotationSearch {
    pub query: Option<String>,
    /// Effective status: `DRAFT`, `ISSUED`, `EXPIRED`, `CONVERTED` or `CANCELLED`.
    pub status: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub customer_id: Option<i64>,
    pub min_amount: Option<i64>,
    pub max_amount: Option<i64>,
    pub today: String,
    pub limit: i64,
}

/// Quotations and their conversion links (F08 §6).
pub trait QuotationRepo {
    /// Inserts a header; the returned id is the new row's.
    fn insert_quotation(&self, q: &QuotationRow) -> AppResult<i64>;
    fn quotation(&self, id: i64) -> AppResult<Option<QuotationRow>>;
    /// The latest revision of a number.
    fn quotation_by_number(&self, number: &str) -> AppResult<Option<QuotationRow>>;
    /// Writes every header column. Issued rows are protected by triggers.
    fn save_quotation(&self, q: &QuotationRow) -> AppResult<()>;
    /// Deletes a DRAFT quotation with its lines.
    fn delete_draft(&self, id: i64) -> AppResult<()>;
    /// A given revision of a number (issuing a revision marks the one before it).
    fn quotation_at_revision(&self, number: &str, revision: i64)
    -> AppResult<Option<QuotationRow>>;
    /// The highest revision stored for a number.
    fn max_revision(&self, number: &str) -> AppResult<i64>;
    /// Latest revision of each number only.
    fn search(&self, q: &QuotationSearch) -> AppResult<Vec<QuotationRow>>;
    /// Replaces the lines of a DRAFT quotation.
    fn replace_lines(&self, quotation_id: i64, lines: &[PricedLine]) -> AppResult<()>;
    fn lines(&self, quotation_id: i64) -> AppResult<Vec<StoredLine>>;
    fn set_converted_qty(&self, line_id: i64, converted_qty: i64) -> AppResult<()>;
    /// Invoice ids this quotation was converted to, oldest first.
    fn invoice_ids(&self, quotation_id: i64) -> AppResult<Vec<i64>>;
    /// Records that `qty` of a line is on an invoice DRAFT (F08-FR-004).
    fn insert_link(
        &self,
        quotation_id: i64,
        line_id: i64,
        invoice_id: i64,
        qty: i64,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    /// Undoes the links of an invoice draft that is being discarded: the converted
    /// quantities go back and the links are removed. A posted invoice is never passed.
    fn release_invoice_links(&self, invoice_id: i64) -> AppResult<Vec<i64>>;
}

/// An insurance claim bill header (`insurance_bills`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsuranceBillRow {
    pub id: i64,
    pub number: Option<String>,
    pub revision: i64,
    /// `DRAFT`, `ISSUED` or `CANCELLED`.
    pub status: String,
    pub business_date: String,
    pub customer_id: Option<i64>,
    pub claimant_name: Option<String>,
    pub claimant_address: Option<String>,
    pub claimant_phone: Option<String>,
    pub insurer_name: Option<String>,
    pub policy_no: Option<String>,
    pub claim_no: Option<String>,
    pub vehicle_no: Option<String>,
    pub vehicle_model: Option<String>,
    pub salesperson_user_id: i64,
    pub gross: i64,
    pub discount: i64,
    pub net_total: i64,
    pub notes: Option<String>,
    pub superseded_by: Option<i64>,
    pub cancel_reason: Option<String>,
    pub cancelled_at: Option<String>,
    pub cancelled_by: Option<i64>,
    pub issued_at: Option<String>,
    pub issued_by: Option<i64>,
    pub printed_count: i64,
    pub created_at: String,
    pub created_by: i64,
    pub updated_at: Option<String>,
    pub updated_by: Option<i64>,
    pub row_version: i64,
}

/// Filters of `insurance_bill_search`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsuranceSearch {
    pub query: Option<String>,
    pub insurer_name: Option<String>,
    pub customer_id: Option<i64>,
    pub salesperson_user_id: Option<i64>,
    pub status: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: i64,
}

/// Insurance claim bills and their invoice links (F09 §4).
pub trait InsuranceRepo {
    fn insert_bill(&self, b: &InsuranceBillRow) -> AppResult<i64>;
    fn bill(&self, id: i64) -> AppResult<Option<InsuranceBillRow>>;
    /// Writes every header column. Issued rows are protected by triggers.
    fn save_bill(&self, b: &InsuranceBillRow) -> AppResult<()>;
    fn bill_at_revision(&self, number: &str, revision: i64) -> AppResult<Option<InsuranceBillRow>>;
    fn max_revision(&self, number: &str) -> AppResult<i64>;
    /// Latest revision of each number only.
    fn search(&self, q: &InsuranceSearch) -> AppResult<Vec<InsuranceBillRow>>;
    fn replace_lines(&self, bill_id: i64, lines: &[PricedLine]) -> AppResult<()>;
    fn lines(&self, bill_id: i64) -> AppResult<Vec<StoredLine>>;
    fn invoice_ids(&self, bill_id: i64) -> AppResult<Vec<i64>>;
    fn insert_link(&self, bill_id: i64, invoice_id: i64, at: &str, by: i64) -> AppResult<()>;
}

// ── F06 cash-up (F06-FR-041) ─────────────────────────────────────────────────

/// A posted cash-up (`cash_ups`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashUpRow {
    pub id: i64,
    pub business_date: String,
    pub user_id: i64,
    pub expected_cash: i64,
    pub counted_cash: i64,
    pub difference: i64,
    pub denominations_json: String,
    pub note: Option<String>,
    pub approved_by: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub client_request_id: String,
    pub posted_at: String,
    pub posted_by: i64,
}

/// A cash-up to insert. Rows are append-only (migration 0031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCashUp<'a> {
    pub business_date: &'a str,
    pub user_id: i64,
    pub expected_cash: i64,
    pub counted_cash: i64,
    pub difference: i64,
    pub denominations_json: &'a str,
    pub note: Option<&'a str>,
    pub approval_id: Option<i64>,
    pub approved_by: Option<i64>,
    pub journal_entry_id: Option<i64>,
    pub client_request_id: &'a str,
    pub posted_at: &'a str,
    pub posted_by: i64,
}

pub trait CashUpRepo {
    /// The posted cash-up of one user for one business day, if any.
    fn find(&self, business_date: &str, user_id: i64) -> AppResult<Option<CashUpRow>>;
    /// Insert a posted cash-up; returns its id.
    fn insert(&self, row: &NewCashUp<'_>) -> AppResult<i64>;
}

// ── F20 backups (F20-FR-001..005) ────────────────────────────────────────────

/// A `backup_runs` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRunRow {
    pub id: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub kind: String,
    pub file_path: Option<String>,
    pub size: Option<i64>,
    pub sha256: Option<String>,
    pub targets_json: Option<String>,
    pub verified: bool,
    pub error: Option<String>,
    /// Highest `audit_log` id the copy holds (`None` for a failed run).
    pub audit_seq: Option<i64>,
    /// When rotation removed the file.
    pub pruned_at: Option<String>,
}

/// A `backup_runs` row to insert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBackupRun<'a> {
    pub started_at: &'a str,
    pub finished_at: Option<&'a str>,
    pub kind: &'a str,
    pub file_path: Option<&'a str>,
    pub size: Option<i64>,
    pub sha256: Option<&'a str>,
    pub targets_json: Option<&'a str>,
    pub verified: bool,
    pub error: Option<&'a str>,
    pub audit_seq: Option<i64>,
}

// ── Master-data package import (F22, UI) ──────────────────────────────────────

/// Who and how a master-data package is imported (recorded in `import_runs` and the audit log).
#[derive(Debug, Clone, Copy)]
pub struct MasterImportRun<'a> {
    /// The file name shown in the import history (not a path).
    pub source_name: &'a str,
    pub actor_user_id: i64,
    pub client: Option<&'a str>,
    pub app_version: &'a str,
}

/// The package import of `sl-infra-sqlite::seed`, inside the caller's transaction.
pub trait MasterImportRepo {
    /// Whether the database holds a posted document or a stock movement (the import is refused).
    fn posted_documents_exist(&self) -> AppResult<bool>;
    /// Import a validated package: `bytes` is the file as read (hashed for the run record),
    /// `file` the parsed package. Writes inside the caller's transaction; the caller commits
    /// or rolls back. Returns the reconciliation (one count per entity).
    fn import_masters(
        &self,
        bytes: &[u8],
        file: &crate::seed::SeedFile,
        run: &MasterImportRun<'_>,
    ) -> AppResult<crate::seed::SeedReport>;
}

pub trait BackupRepo {
    /// Every backup run, newest first.
    fn list(&self) -> AppResult<Vec<BackupRunRow>>;
    fn get(&self, id: i64) -> AppResult<Option<BackupRunRow>>;
    fn insert(&self, row: &NewBackupRun<'_>) -> AppResult<i64>;
    /// Set the verification result of a run.
    fn record_verify(&self, id: i64, verified: bool, error: Option<&str>) -> AppResult<()>;
    /// Record that rotation removed the run's files (the run stays in the history).
    fn set_pruned(&self, id: i64, at: &str) -> AppResult<()>;
}

/// The result of an online copy of the live database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupCopy {
    /// SHA-256 of the copy, hex.
    pub sha256: String,
    /// Size of the copy in bytes.
    pub size: i64,
}

/// What a backup's manifest says (F20-FR-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestSummary {
    pub schema_version: i64,
    pub app_version: String,
    pub created_at: String,
    pub integrity_check: String,
    /// Rows per counted table, sorted by table name.
    pub row_counts: Vec<(String, i64)>,
}

/// The result of checking a backup file. `problem` is `None` when the file matches its
/// manifest, passes `PRAGMA integrity_check` and its row counts match the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupCheck {
    pub sha256: Option<String>,
    pub size: Option<i64>,
    pub problem: Option<String>,
    pub manifest: Option<ManifestSummary>,
}

/// A read-only look inside a backup file (test restore, F20-FR-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInspection {
    /// Every problem the checks found in the copy (empty when it is sound).
    pub problems: Vec<String>,
    /// Rows per counted table, sorted by table name.
    pub row_counts: Vec<(String, i64)>,
    pub schema_version: i64,
}

/// File-level backup work that needs the live database or the file system. The SQLite
/// adapter implements it (rule 1: `sl-app` does not depend on `sl-infra-backup`).
pub trait BackupFiles: Send + Sync {
    /// Online copy of the live database into a new file at `dest`, with its manifest
    /// (which records `app_version`). The copy is checked before it is reported; a failed
    /// copy is removed and returns an error.
    fn copy_live(&self, dest: &std::path::Path, app_version: &str) -> AppResult<BackupCopy>;
    /// Check a backup file: its SHA-256 against its manifest, `integrity_check` and the row
    /// counts.
    fn check_file(&self, path: &std::path::Path) -> AppResult<BackupCheck>;
    /// Copy a checked backup (with its manifest) into `folder`. Returns the new file.
    fn copy_to_folder(
        &self,
        backup: &std::path::Path,
        folder: &std::path::Path,
    ) -> AppResult<std::path::PathBuf>;
    /// Delete a backup file and its manifest. A missing file is not an error.
    fn remove_files(&self, backup: &std::path::Path) -> AppResult<()>;
    /// Open a backup read-only and run every check on the copy (test restore).
    fn inspect(&self, path: &std::path::Path) -> AppResult<BackupInspection>;
}

/// Database upkeep and diagnostics on the live database (F20-FR-008, FR-009). The SQLite
/// adapter implements it.
pub trait DbMaintenance: Send + Sync {
    /// `ANALYZE`, then `VACUUM`. Runs outside any transaction.
    fn analyze_and_vacuum(&self) -> AppResult<()>;
    /// Rebuild the item search index from the item tables. Returns the rows written.
    fn rebuild_search_index(&self) -> AppResult<usize>;
    /// Every problem of the live database: IC-1…IC-12, the audit hash chain, foreign keys
    /// and SQLite `integrity_check`. Each problem starts with its check name. Changes
    /// nothing.
    fn integrity_problems(&self) -> AppResult<Vec<String>>;
}

// ── F16-FR-024 recurring voucher templates (slice 18) ─────────────────────────

/// A recurring voucher template row (`recurring_voucher_templates`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurringTemplateRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub method: String,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub payee: Option<String>,
    pub day_of_month: i64,
    pub start_period: String,
    pub end_period: Option<String>,
    pub is_active: bool,
    pub row_version: i64,
}

/// The fields of a template to insert or update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurringTemplateWrite<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
    pub method: &'a str,
    pub cash_account_id: Option<i64>,
    pub bank_account_id: Option<i64>,
    pub payee: Option<&'a str>,
    pub day_of_month: i64,
    pub start_period: &'a str,
    pub end_period: Option<&'a str>,
    pub is_active: bool,
}

/// One line of a template, with its account's code and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurringLineRow {
    pub line_no: i64,
    pub account_id: i64,
    pub account_code: String,
    pub account_name: String,
    pub description: Option<String>,
    pub amount: i64,
}

/// One line to store (`line_no` is its position).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurringLineWrite<'a> {
    pub account_id: i64,
    pub description: Option<&'a str>,
    pub amount: i64,
}

/// A due month of a template: a draft, posted voucher or skipped month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurringInstanceRow {
    pub id: i64,
    pub template_id: i64,
    pub template_code: String,
    pub template_name: String,
    pub period: String,
    pub due_date: String,
    pub status: String,
    pub gl_voucher_id: Option<i64>,
    pub voucher_number: Option<String>,
    pub skip_reason: Option<String>,
    pub decided_at: Option<String>,
}

/// Recurring voucher templates, their lines and their due months (F16-FR-024).
pub trait RecurringRepo {
    fn templates(&self) -> AppResult<Vec<RecurringTemplateRow>>;
    fn template(&self, id: i64) -> AppResult<Option<RecurringTemplateRow>>;
    fn template_by_code(&self, code: &str) -> AppResult<Option<RecurringTemplateRow>>;
    fn insert_template(&self, t: &RecurringTemplateWrite<'_>, at: &str, by: i64) -> AppResult<i64>;
    fn update_template(
        &self,
        id: i64,
        t: &RecurringTemplateWrite<'_>,
        at: &str,
        by: i64,
    ) -> AppResult<()>;
    /// Replaces the lines of a template (positions are `line_no`).
    fn replace_lines(&self, template_id: i64, lines: &[RecurringLineWrite<'_>]) -> AppResult<()>;
    fn lines(&self, template_id: i64) -> AppResult<Vec<RecurringLineRow>>;
    /// Inserts a draft for the period unless one exists; `true` when it inserted one.
    fn insert_instance_if_absent(
        &self,
        template_id: i64,
        period: &str,
        due_date: &str,
        at: &str,
        by: i64,
    ) -> AppResult<bool>;
    fn instance(&self, id: i64) -> AppResult<Option<RecurringInstanceRow>>;
    /// Due months, filtered by status and template when given, newest due date first.
    fn instances(
        &self,
        status: Option<&str>,
        template_id: Option<i64>,
    ) -> AppResult<Vec<RecurringInstanceRow>>;
    fn mark_instance_posted(&self, id: i64, voucher_id: i64, at: &str, by: i64) -> AppResult<()>;
    fn mark_instance_skipped(&self, id: i64, reason: &str, at: &str, by: i64) -> AppResult<()>;
}
