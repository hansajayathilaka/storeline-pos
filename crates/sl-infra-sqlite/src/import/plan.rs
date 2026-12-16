//! The F22 mapping: legacy extract → import plan (F22-FR-003, FR-004).
//!
//! [`build`] is pure. It cleans text and codes, converts money and quantities to
//! integers, drops and merges duplicates, and records every decision in two lists:
//! [`Issue`]s (stored in `import_issues`) and [`Gap`]s (every removed, skipped,
//! auto-filled or unconfirmed record, written to the companion CSV). Nothing is written
//! here. [`super::write`] stores the plan in one transaction.
//!
//! The default is the clean go-live: masters only. Open customer items and pending
//! post-dated cheques are listed as gaps and not imported, unless
//! [`Options::include_opening`] is set.

use super::convert::{
    Code, basis_points, cents, clean_text, has_junk, legacy_date, normalise_code, short_code,
    thousandths,
};
use super::source::Extract;
use sl_domain::code::{CodeKind, name_key};
use sl_domain::date::DateYmd;
use std::collections::{BTreeMap, BTreeSet};

/// Days from the document date to the due date when the customer has no period.
pub const DEFAULT_PERIOD_DAYS: i64 = 30;

/// Category name for items whose legacy category is blank.
pub const UNCATEGORISED: &str = "UNCATEGORISED";

/// Make name for items whose legacy make is blank.
pub const UNKNOWN_MAKE: &str = "UNKNOWN";

/// Prefix of the placeholder code given to an item whose legacy code is blank.
pub const NO_CODE_PREFIX: &str = "NOCODE-";

/// Import options. The default is the clean go-live: masters only, no balances.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Import open customer items and pending post-dated cheques (`--include-opening`).
    pub include_opening: bool,
}

/// What the importer did with a record that the owner may need to act on.
pub mod outcome {
    /// Same cleaned code as an earlier record: the earlier one is kept.
    pub const REMOVED: &str = "Removed (duplicate)";
    /// Same name as an existing entry (ignoring case and punctuation): merged into it.
    pub const MERGED: &str = "Merged (same name)";
    /// Not in a reference list: created from a legacy record.
    pub const CREATED: &str = "Created";
    /// A placeholder or default was used.
    pub const AUTO_FILLED: &str = "Auto-filled";
    /// A negative, invalid or out-of-range value was set to 0.
    pub const SET_TO_ZERO: &str = "Set to 0";
    /// A legacy value of 0 that the owner must enter.
    pub const ZERO_VALUE: &str = "Imported at 0";
    /// A missing reference or contact detail, left blank.
    pub const LEFT_BLANK: &str = "Left blank";
    /// Imported as given, but the owner should check it.
    pub const CHECK: &str = "Imported (check)";
    /// Not imported (bad or missing data).
    pub const SKIPPED: &str = "Skipped";
    /// A balance not imported in the clean go-live (the default).
    pub const SKIPPED_CLEAN: &str = "Not imported (clean go-live)";
    /// A balance not imported because the customer or the cheque cannot be used.
    pub const SKIPPED_OPENING: &str = "Skipped (--include-opening)";
    /// A supplier balance: listed for the owner, never imported.
    pub const LISTED: &str = "Listed, not imported";
}

/// The kind of record a gap is about.
pub mod kind {
    pub const ITEM: &str = "Item";
    pub const CUSTOMER: &str = "Customer";
    pub const SUPPLIER: &str = "Supplier";
    pub const MECHANIC: &str = "Mechanic";
    pub const CATEGORY: &str = "Category";
    pub const MAKE: &str = "Make";
    pub const VEHICLE_BRAND: &str = "Vehicle brand";
    pub const VEHICLE_MODEL: &str = "Vehicle model";
    pub const OPEN_ITEM: &str = "Customer open item";
    pub const CHEQUE: &str = "Post-dated cheque";
    pub const SUPPLIER_BALANCE: &str = "Supplier balance";
}

/// Severity of an import issue (F22-FR-004). `ERROR` = the record was not imported;
/// `WARNING` = imported, but the owner should check it; `INFO` = a recorded change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    /// The value stored in `import_issues.severity`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warning => "WARNING",
            Self::Info => "INFO",
        }
    }
}

/// One finding of the import (F22-FR-004), stored in `import_issues`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    /// The legacy file the record came from (`STOCK.DAT`, `AR-OS.DAT`, ...).
    pub file: &'static str,
    pub record_no: Option<i64>,
    pub field: &'static str,
    /// A code, number or short text. Names are not repeated here.
    pub value: String,
    pub problem: String,
    pub action: String,
}

/// A record the owner may need to act on: removed, skipped, auto-filled, created,
/// merged, left blank or not imported. The companion CSV lists every gap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    /// What kind of record (see [`kind`]).
    pub kind: &'static str,
    /// What the importer did (see [`outcome`]).
    pub outcome: &'static str,
    /// The legacy file (`STOCK.DAT`, `supplier_list`, ...).
    pub file: &'static str,
    pub record_no: Option<i64>,
    /// The cleaned code or name of the record. No personal names.
    pub code: String,
    /// The field concerned.
    pub field: &'static str,
    pub reason: String,
    /// What the owner does about it.
    pub action: String,
}

impl Gap {
    /// True when the record is missing from the new database (removed, skipped or not
    /// imported), so the owner has to decide whether to enter it by hand.
    pub fn is_missing(&self) -> bool {
        matches!(
            self.outcome,
            outcome::REMOVED
                | outcome::SKIPPED
                | outcome::SKIPPED_CLEAN
                | outcome::SKIPPED_OPENING
                | outcome::LISTED
        )
    }
}

/// A named list entry (make, brand, bank) with its match key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamePlan {
    pub name: String,
    pub key: String,
}

/// A category with its short code (`categories.short_code`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryPlan {
    pub name: String,
    pub key: String,
    pub short_code: String,
}

/// A vehicle model under a brand. `vehicle_type` is `M` (motorcycle) or `T` (three-wheeler).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPlan {
    pub brand: String,
    pub brand_key: String,
    pub name: String,
    pub key: String,
    pub vehicle_type: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerPlan {
    pub code: String,
    pub name: String,
    pub address1: String,
    pub address2: String,
    pub address3: String,
    pub contact_person: String,
    pub mobile: String,
    pub phone: String,
    pub email: String,
    pub credit_limit: i64,
    /// The legacy period in days, when set. Opening items fall due after it.
    pub period_days: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierPlan {
    pub code: String,
    pub name: String,
    pub short_name: String,
    pub address1: String,
    pub address2: String,
    pub address3: String,
    pub mobile: String,
    pub phone: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MechanicPlan {
    pub code: String,
    pub name: String,
    pub is_active: bool,
}

/// A vehicle fitment: a brand (and optionally a model), or universal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FitmentPlan {
    pub brand: Option<String>,
    pub model: Option<String>,
    pub universal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPlan {
    pub rec: i64,
    pub code: String,
    pub part_no: String,
    pub description: String,
    /// `None` only if the make could not be used at all; blank makes become
    /// [`UNKNOWN_MAKE`].
    pub make: Option<String>,
    /// Category key (`name_key`), always present in [`Plan::categories`].
    pub category_key: String,
    pub bin_location: String,
    pub selling_price: i64,
    pub last_cost: i64,
    pub margin_bp: i64,
    pub discount_bp: i64,
    pub reorder_level: i64,
    /// `None` when the legacy supplier is blank or not in the supplier master.
    pub preferred_supplier: Option<String>,
    pub fitments: Vec<FitmentPlan>,
    pub is_active: bool,
}

/// An opening customer item (F22 §4): `OPENING` for an amount owed, `OPENING_CREDIT`
/// for a credit. Only in the plan with [`Options::include_opening`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningPlan {
    pub doc_type: &'static str,
    /// The legacy record number (`ar_entries.doc_id`).
    pub rec: i64,
    pub customer_code: String,
    pub business_date: String,
    pub due_date: Option<String>,
    pub doc_no: String,
    /// Signed cents: positive owed, negative credit.
    pub amount: i64,
}

/// A post-dated cheque in hand (F11, F22 §4). Only with [`Options::include_opening`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChequePlan {
    pub rec: i64,
    pub customer_code: String,
    pub bank: String,
    pub branch: String,
    pub cheque_no: String,
    pub cheque_date: String,
    pub amount: i64,
}

/// A supplier's open balance, listed for the owner to confirm (F22 §4). Not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplierBalance {
    pub code: String,
    pub name: Option<String>,
    pub open_items: i64,
    /// Cents owed to the supplier. Negative when the supplier owes the shop.
    pub owed: i64,
}

/// Reconciliation of one customer's open balance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerRecon {
    pub code: String,
    /// Σ open balances in the legacy outstanding file (cents).
    pub legacy_open: i64,
    /// Σ opening items imported for this customer (cents). Zero in the clean go-live.
    pub imported_open: i64,
    /// Legacy ledger balance: sales − receipts (cents). Information only.
    pub ledger: Option<i64>,
}

/// The whole import, decided but not yet written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub company_name: String,
    pub opening_date: String,
    /// Whether open items and cheques are imported (`--include-opening`).
    pub include_opening: bool,
    pub categories: Vec<CategoryPlan>,
    pub makes: Vec<NamePlan>,
    pub brands: Vec<NamePlan>,
    pub models: Vec<ModelPlan>,
    /// Bank names used by cheques. Existing banks are matched at write time.
    pub banks: Vec<NamePlan>,
    pub customers: Vec<CustomerPlan>,
    pub suppliers: Vec<SupplierPlan>,
    pub mechanics: Vec<MechanicPlan>,
    pub items: Vec<ItemPlan>,
    /// Pairs of item codes, each code sorted, each pair once.
    pub equivalents: Vec<(String, String)>,
    pub opening: Vec<OpeningPlan>,
    pub cheques: Vec<ChequePlan>,
    pub supplier_balances: Vec<SupplierBalance>,
    pub customer_recon: Vec<CustomerRecon>,
    pub issues: Vec<Issue>,
    /// Every missing, removed, skipped, merged, created or auto-filled record.
    pub gaps: Vec<Gap>,
    /// Σ customer open balances in the legacy file (cents), before any skip.
    pub legacy_open_total: i64,
    /// Σ open customer balances not imported (cents): unknown customer, or clean go-live.
    pub open_skipped_total: i64,
    /// Σ pending post-dated cheques in the legacy file (cents).
    pub pdc_legacy_total: i64,
    /// Σ post-dated cheques imported (cents).
    pub pdc_imported_total: i64,
    /// Open customer items in the legacy file (flag 1, balance not 0).
    pub ar_open_rows: i64,
    /// Open customer items not imported.
    pub ar_open_skipped: i64,
    /// Row counts of the source tables.
    pub table_counts: BTreeMap<String, i64>,
}

impl Plan {
    /// The number of issues with `severity`.
    pub fn issue_count(&self, severity: Severity) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == severity)
            .count()
    }

    /// The number of gaps of `kind` whose outcome is `outcome`.
    pub fn gap_count(&self, kind: &str, outcome: &str) -> usize {
        self.gaps
            .iter()
            .filter(|g| g.kind == kind && g.outcome == outcome)
            .count()
    }

    /// The number of gaps of `kind` that are missing from the new database.
    pub fn missing_count(&self, kind: &str) -> usize {
        self.gaps
            .iter()
            .filter(|g| g.kind == kind && g.is_missing())
            .count()
    }

    /// The number of gaps of `kind` that the owner should check (imported with a
    /// placeholder, default, merge or created value).
    pub fn check_count(&self, kind: &str) -> usize {
        self.gaps
            .iter()
            .filter(|g| g.kind == kind && !g.is_missing())
            .count()
    }
}

/// Make the plan. `today` is the import date, used when a legacy date is unusable.
pub fn build(x: &Extract, today: DateYmd, company_name: &str, options: Options) -> Plan {
    let mut b = Builder::new(today, options);
    b.customers(x);
    b.suppliers(x);
    b.supplier_extras(x);
    b.mechanics(x);
    b.categories(x);
    b.vehicle_lists(x);
    b.items(x);
    b.opening_items(x);
    b.cheques(x);
    b.supplier_balances(x);
    b.finish(company_name, x.table_counts.clone())
}

struct Builder {
    today: DateYmd,
    options: Options,
    issues: Vec<Issue>,
    gaps: Vec<Gap>,
    /// Spellings already reported as merged or created, so each is reported once.
    reported: BTreeSet<String>,
    customers: Vec<CustomerPlan>,
    customer_codes: BTreeMap<String, Option<i64>>,
    customer_rec: BTreeMap<String, i64>,
    suppliers: Vec<SupplierPlan>,
    supplier_codes: BTreeSet<String>,
    supplier_rec: BTreeMap<String, i64>,
    mechanics: Vec<MechanicPlan>,
    mechanic_codes: BTreeSet<String>,
    categories: Vec<CategoryPlan>,
    category_index: BTreeMap<String, usize>,
    short_codes: BTreeSet<String>,
    makes: Vec<NamePlan>,
    make_keys: BTreeSet<String>,
    brands: Vec<NamePlan>,
    brand_keys: BTreeSet<String>,
    models: Vec<ModelPlan>,
    model_keys: BTreeSet<(String, String)>,
    banks: Vec<NamePlan>,
    bank_keys: BTreeSet<String>,
    items: Vec<ItemPlan>,
    item_codes: BTreeSet<String>,
    equal_to: Vec<(String, String)>,
    opening: Vec<OpeningPlan>,
    cheques: Vec<ChequePlan>,
    supplier_balances: BTreeMap<String, (i64, i64)>,
    legacy_open_total: i64,
    open_skipped_total: i64,
    pdc_legacy_total: i64,
    pdc_imported_total: i64,
    legacy_open: BTreeMap<String, i64>,
    imported_open: BTreeMap<String, i64>,
    ledger: BTreeMap<String, i64>,
    ar_open_rows: i64,
    ar_open_skipped: i64,
}

/// The period, in days, of a customer code, for due dates.
type Periods = BTreeMap<String, Option<i64>>;

/// Brand names that mean "any vehicle": fitments with them are universal.
fn is_generic_brand(key: &str) -> bool {
    key == "none" || key.starts_with("allmodel")
}

/// Three-wheeler brands are recognised by their name (`THRE/WHEE`, `THREE WHEELER`).
fn vehicle_type_for(brand_key: &str) -> &'static str {
    if brand_key.contains("thre") { "T" } else { "M" }
}

/// Characters `start..end` of `s`, cleaned.
fn segment(s: &str, start: usize, end: usize) -> String {
    clean_text(&s.chars().skip(start).take(end - start).collect::<String>())
}

/// The name stored under `key` in a reference list, if any.
fn kept_name(list: &[NamePlan], key: &str) -> Option<String> {
    list.iter().find(|n| n.key == key).map(|n| n.name.clone())
}

impl Builder {
    fn new(today: DateYmd, options: Options) -> Self {
        Self {
            today,
            options,
            issues: Vec::new(),
            gaps: Vec::new(),
            reported: BTreeSet::new(),
            customers: Vec::new(),
            customer_codes: BTreeMap::new(),
            customer_rec: BTreeMap::new(),
            suppliers: Vec::new(),
            supplier_codes: BTreeSet::new(),
            supplier_rec: BTreeMap::new(),
            mechanics: Vec::new(),
            mechanic_codes: BTreeSet::new(),
            categories: Vec::new(),
            category_index: BTreeMap::new(),
            short_codes: BTreeSet::new(),
            makes: Vec::new(),
            make_keys: BTreeSet::new(),
            brands: Vec::new(),
            brand_keys: BTreeSet::new(),
            models: Vec::new(),
            model_keys: BTreeSet::new(),
            banks: Vec::new(),
            bank_keys: BTreeSet::new(),
            items: Vec::new(),
            item_codes: BTreeSet::new(),
            equal_to: Vec::new(),
            opening: Vec::new(),
            cheques: Vec::new(),
            supplier_balances: BTreeMap::new(),
            legacy_open_total: 0,
            open_skipped_total: 0,
            pdc_legacy_total: 0,
            pdc_imported_total: 0,
            legacy_open: BTreeMap::new(),
            imported_open: BTreeMap::new(),
            ledger: BTreeMap::new(),
            ar_open_rows: 0,
            ar_open_skipped: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn issue(
        &mut self,
        severity: Severity,
        file: &'static str,
        record_no: Option<i64>,
        field: &'static str,
        value: impl Into<String>,
        problem: impl Into<String>,
        action: impl Into<String>,
    ) {
        self.issues.push(Issue {
            severity,
            file,
            record_no,
            field,
            value: value.into(),
            problem: problem.into(),
            action: action.into(),
        });
    }

    /// Record a gap: a record the owner may need to act on.
    #[allow(clippy::too_many_arguments)]
    fn gap(
        &mut self,
        kind: &'static str,
        outcome: &'static str,
        file: &'static str,
        record_no: Option<i64>,
        code: &str,
        field: &'static str,
        reason: impl Into<String>,
        action: impl Into<String>,
    ) {
        self.gaps.push(Gap {
            kind,
            outcome,
            file,
            record_no,
            code: code.to_string(),
            field,
            reason: reason.into(),
            action: action.into(),
        });
    }

    /// True the first time `kind` + `raw` is seen, so a spelling is reported once.
    fn first_time(&mut self, label: &str, raw: &str) -> bool {
        self.reported.insert(format!("{label}:{raw}"))
    }

    /// Clean a free-text field, noting when junk characters were removed.
    fn text(&mut self, file: &'static str, rec: i64, field: &'static str, raw: &str) -> String {
        let cleaned = clean_text(raw);
        if has_junk(raw) {
            self.issue(
                Severity::Info,
                file,
                Some(rec),
                field,
                cleaned.clone(),
                "non-printable or box-drawing characters removed",
                "imported without them",
            );
        }
        cleaned
    }

    /// Normalise a code for `kind`. Returns `None` when it cannot be used (an ERROR
    /// issue is recorded; the caller records the gap).
    fn code(
        &mut self,
        file: &'static str,
        rec: i64,
        field: &'static str,
        raw: &str,
        kind: CodeKind,
    ) -> Option<String> {
        match normalise_code(raw, kind) {
            Code::Valid { value, changed } => {
                if changed {
                    self.issue(
                        Severity::Info,
                        file,
                        Some(rec),
                        field,
                        raw.trim(),
                        "code changed to the stored form (upper case, no junk, no `/`)",
                        format!("stored as `{value}`"),
                    );
                }
                Some(value)
            }
            Code::Invalid(reason) => {
                self.issue(
                    Severity::Error,
                    file,
                    Some(rec),
                    field,
                    raw.trim(),
                    format!("code cannot be used ({reason})"),
                    "record skipped",
                );
                None
            }
        }
    }

    fn customers(&mut self, x: &Extract) {
        let file = "AR-MST.DAT";
        for c in &x.customers {
            let Some(code) = self.code(file, c.rec, "code", &c.code, CodeKind::Customer) else {
                self.gap(
                    kind::CUSTOMER,
                    outcome::SKIPPED,
                    file,
                    Some(c.rec),
                    c.code.trim(),
                    "code",
                    "code cannot be used",
                    "not imported: give the customer a code and enter it by hand",
                );
                continue;
            };
            if let Some(first) = self.customer_rec.get(&code).copied() {
                self.issue(
                    Severity::Error,
                    file,
                    Some(c.rec),
                    "code",
                    &code,
                    "duplicate customer code",
                    "record removed; the first record is kept",
                );
                self.gap(
                    kind::CUSTOMER,
                    outcome::REMOVED,
                    file,
                    Some(c.rec),
                    &code,
                    "code",
                    format!("same code as record {first} (kept)"),
                    "removed from the import; copy any detail you need from this record by hand",
                );
                continue;
            }
            self.customer_rec.insert(code.clone(), c.rec);
            if c.flag.trim() != "1" {
                self.issue(
                    Severity::Info,
                    file,
                    Some(c.rec),
                    "flag",
                    c.flag.trim(),
                    "record flag is not 1 (active)",
                    "imported as active",
                );
            }
            let mut name = self.text(file, c.rec, "name", &c.name);
            if name.is_empty() {
                name = code.clone();
                self.issue(
                    Severity::Warning,
                    file,
                    Some(c.rec),
                    "name",
                    &code,
                    "customer name is blank",
                    "the code is used as the name; enter the name",
                );
                self.gap(
                    kind::CUSTOMER,
                    outcome::AUTO_FILLED,
                    file,
                    Some(c.rec),
                    &code,
                    "name",
                    "customer name is blank",
                    "the code is used as the name; enter the name",
                );
            }
            let address = c.address.clone();
            let phone_raw = segment(&c.contact, 0, 15);
            let (mobile, phone) = split_mobile(&phone_raw);
            let address1 = segment(&address, 0, 30);
            let address2 = segment(&address, 30, 60);
            let address3 = segment(&address, 60, 90);
            if mobile.is_empty() && phone.is_empty() {
                self.gap(
                    kind::CUSTOMER,
                    outcome::LEFT_BLANK,
                    file,
                    Some(c.rec),
                    &code,
                    "phone",
                    "no phone or mobile in the legacy record",
                    "enter the number when the customer gives it",
                );
            }
            if address1.is_empty() && address2.is_empty() && address3.is_empty() {
                self.gap(
                    kind::CUSTOMER,
                    outcome::LEFT_BLANK,
                    file,
                    Some(c.rec),
                    &code,
                    "address",
                    "no address in the legacy record",
                    "enter the address if the sale needs it",
                );
            }
            let credit_limit = match c.num1 {
                None => 0,
                Some(raw) => match cents(raw) {
                    Some(v) if v >= 0 => v,
                    _ => {
                        self.issue(
                            Severity::Warning,
                            file,
                            Some(c.rec),
                            "credit_limit",
                            code.clone(),
                            "credit limit is negative or not a number",
                            "set to 0",
                        );
                        self.gap(
                            kind::CUSTOMER,
                            outcome::SET_TO_ZERO,
                            file,
                            Some(c.rec),
                            &code,
                            "credit_limit",
                            "credit limit is negative or not a number",
                            "set to 0: enter the limit",
                        );
                        0
                    }
                },
            };
            if let (Some(sales), Some(receipts)) = (c.num4, c.num5)
                && let Some(balance) = cents(sales - receipts)
            {
                self.ledger.insert(code.clone(), balance);
            }
            let period = c.num2.map(|p| p.round() as i64).filter(|p| *p > 0);
            let plan = CustomerPlan {
                code: code.clone(),
                name,
                address1,
                address2,
                address3,
                contact_person: segment(&address, 90, 115),
                mobile,
                phone,
                email: segment(&c.contact, 30, 45),
                credit_limit,
                period_days: period,
            };
            self.customer_codes.insert(code, period);
            self.customers.push(plan);
        }
    }

    fn suppliers(&mut self, x: &Extract) {
        let file = "AP-MST.DAT";
        for s in &x.suppliers {
            let Some(code) = self.code(file, s.rec, "code", &s.code, CodeKind::Supplier) else {
                self.gap(
                    kind::SUPPLIER,
                    outcome::SKIPPED,
                    file,
                    Some(s.rec),
                    s.code.trim(),
                    "code",
                    "code cannot be used",
                    "not imported: give the supplier a code and enter it by hand",
                );
                continue;
            };
            if let Some(first) = self.supplier_rec.get(&code).copied() {
                self.issue(
                    Severity::Error,
                    file,
                    Some(s.rec),
                    "code",
                    &code,
                    "duplicate supplier code",
                    "record removed; the first record is kept",
                );
                self.gap(
                    kind::SUPPLIER,
                    outcome::REMOVED,
                    file,
                    Some(s.rec),
                    &code,
                    "code",
                    format!("same code as record {first} (kept)"),
                    "removed from the import; copy any detail you need from this record by hand",
                );
                continue;
            }
            self.supplier_rec.insert(code.clone(), s.rec);
            let mut name = self.text(file, s.rec, "name", &s.name);
            if name.is_empty() {
                name = code.clone();
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "name",
                    &code,
                    "supplier name is blank",
                    "the code is used as the name; enter the name",
                );
                self.gap(
                    kind::SUPPLIER,
                    outcome::AUTO_FILLED,
                    file,
                    Some(s.rec),
                    &code,
                    "name",
                    "supplier name is blank",
                    "the code is used as the name; enter the name",
                );
            }
            let (mobile, phone) = split_mobile(&segment(&s.contact, 0, 15));
            let address1 = segment(&s.address, 0, 30);
            let address2 = segment(&s.address, 30, 60);
            let address3 = segment(&s.address, 60, 90);
            if mobile.is_empty() && phone.is_empty() {
                self.gap(
                    kind::SUPPLIER,
                    outcome::LEFT_BLANK,
                    file,
                    Some(s.rec),
                    &code,
                    "phone",
                    "no phone or mobile in the legacy record",
                    "enter the number when known",
                );
            }
            if address1.is_empty() && address2.is_empty() && address3.is_empty() {
                self.gap(
                    kind::SUPPLIER,
                    outcome::LEFT_BLANK,
                    file,
                    Some(s.rec),
                    &code,
                    "address",
                    "no address in the legacy record",
                    "enter the address when known",
                );
            }
            let short: String = code.chars().take(8).collect();
            self.supplier_codes.insert(code.clone());
            self.suppliers.push(SupplierPlan {
                code,
                name,
                short_name: short,
                address1,
                address2,
                address3,
                mobile,
                phone,
            });
        }
    }

    /// Suppliers that the master lacks but that are known from other legacy lists:
    /// the supplier list (`supplier_list`, merged by code or name) and the supplier
    /// open items (created, so the balance can be confirmed and entered).
    fn supplier_extras(&mut self, x: &Extract) {
        let mut by_name: BTreeMap<String, String> = self
            .suppliers
            .iter()
            .filter(|s| !name_key(&s.name).is_empty())
            .map(|s| (name_key(&s.name), s.code.clone()))
            .collect();

        let list_file = "supplier_list";
        for row in &x.supplier_list {
            let Some(code) = self.code(list_file, row.rec, "code", &row.code, CodeKind::Supplier)
            else {
                self.gap(
                    kind::SUPPLIER,
                    outcome::SKIPPED,
                    list_file,
                    Some(row.rec),
                    row.code.trim(),
                    "code",
                    "code cannot be used",
                    "not imported: add the supplier by hand if you still use it",
                );
                continue;
            };
            if self.supplier_codes.contains(&code) {
                self.gap(
                    kind::SUPPLIER,
                    outcome::MERGED,
                    list_file,
                    Some(row.rec),
                    &code,
                    "code",
                    "already in the supplier master (same code)",
                    "kept as the master record",
                );
                continue;
            }
            let name = self.text(list_file, row.rec, "name", &row.name);
            let name_k = name_key(&name);
            if let Some(existing) = by_name.get(&name_k).cloned() {
                self.gap(
                    kind::SUPPLIER,
                    outcome::MERGED,
                    list_file,
                    Some(row.rec),
                    &code,
                    "name",
                    format!("same name as supplier {existing} (ignoring case and punctuation)"),
                    "kept as the master record",
                );
                continue;
            }
            let display = if name.is_empty() { code.clone() } else { name };
            self.gap(
                kind::SUPPLIER,
                outcome::CREATED,
                list_file,
                Some(row.rec),
                &code,
                "code",
                "not in the supplier master: created from the legacy supplier list (no balance, no contact details)",
                "check it is a real supplier you still use; delete it in suppliers if not",
            );
            if !name_k.is_empty() {
                by_name.insert(name_k, code.clone());
            }
            self.add_supplier(code, display);
        }

        for row in &x.supplier_outstanding {
            let file = "AP-OS.DAT";
            if row.flag.trim() != "1" {
                continue;
            }
            let Some(amount) = row.amount.and_then(cents) else {
                continue;
            };
            if amount == 0 {
                continue;
            }
            let code = match normalise_code(&row.supplier_code, CodeKind::Supplier) {
                Code::Valid { value, .. } => value,
                Code::Invalid(_) => {
                    self.gap(
                        kind::SUPPLIER_BALANCE,
                        outcome::SKIPPED,
                        file,
                        Some(row.rec),
                        row.supplier_code.trim(),
                        "supplier_code",
                        "supplier code cannot be used",
                        "not imported: check the supplier and enter the balance by hand",
                    );
                    continue;
                }
            };
            if self.supplier_codes.contains(&code) {
                continue;
            }
            self.gap(
                kind::SUPPLIER,
                outcome::CREATED,
                file,
                Some(row.rec),
                &code,
                "supplier_code",
                "open supplier balance but the code is not in the supplier master: created so the balance can be confirmed",
                "check the supplier name, confirm the balance, then enter it by hand",
            );
            self.add_supplier(code.clone(), code);
        }
    }

    fn add_supplier(&mut self, code: String, name: String) {
        let short: String = code.chars().take(8).collect();
        self.supplier_codes.insert(code.clone());
        self.supplier_rec.entry(code.clone()).or_insert(0);
        self.suppliers.push(SupplierPlan {
            code,
            name,
            short_name: short,
            address1: String::new(),
            address2: String::new(),
            address3: String::new(),
            mobile: String::new(),
            phone: String::new(),
        });
    }

    /// Every sales rep with a usable code is imported as a mechanic (no record is
    /// dropped for its code alone). Codes without a dash, inactive reps and blank names
    /// are imported and listed for the owner to check. No user accounts are created.
    fn mechanics(&mut self, x: &Extract) {
        let file = "SLSREP.DAT";
        for r in &x.sales_reps {
            let Some(code) = self.code(file, r.rec, "code", &r.code, CodeKind::Mechanic) else {
                self.gap(
                    kind::MECHANIC,
                    outcome::SKIPPED,
                    file,
                    Some(r.rec),
                    r.code.trim(),
                    "code",
                    "code is blank or cannot be used",
                    "not imported: add the mechanic in F15 if needed",
                );
                continue;
            };
            if !self.mechanic_codes.insert(code.clone()) {
                self.issue(
                    Severity::Error,
                    file,
                    Some(r.rec),
                    "code",
                    &code,
                    "duplicate mechanic code",
                    "record removed; the first record is kept",
                );
                self.gap(
                    kind::MECHANIC,
                    outcome::REMOVED,
                    file,
                    Some(r.rec),
                    &code,
                    "code",
                    "same code as an earlier sales rep (kept)",
                    "removed from the import",
                );
                continue;
            }
            let mut name = self.text(file, r.rec, "name", &r.name);
            if name.is_empty() {
                name = code.clone();
                self.issue(
                    Severity::Warning,
                    file,
                    Some(r.rec),
                    "name",
                    &code,
                    "mechanic name is blank",
                    "the code is used as the name",
                );
                self.gap(
                    kind::MECHANIC,
                    outcome::AUTO_FILLED,
                    file,
                    Some(r.rec),
                    &code,
                    "name",
                    "mechanic name is blank",
                    "the code is used as the name; enter the name in F15",
                );
            }
            let is_active = r.flag.trim() == "1";
            if !is_active {
                self.gap(
                    kind::MECHANIC,
                    outcome::CHECK,
                    file,
                    Some(r.rec),
                    &code,
                    "flag",
                    "sales rep flag is not 1 (inactive in the legacy system)",
                    "imported as inactive; set it active in F15 if still used",
                );
            }
            if !code.contains('-') {
                self.issue(
                    Severity::Info,
                    file,
                    Some(r.rec),
                    "code",
                    &code,
                    "sales rep code has no dash: imported as a mechanic because it may be one",
                    "check it is a mechanic or garage, not a salesperson",
                );
                self.gap(
                    kind::MECHANIC,
                    outcome::CHECK,
                    file,
                    Some(r.rec),
                    &code,
                    "code",
                    "code has no dash: imported as a mechanic, not confirmed",
                    "check it is a mechanic or garage; deactivate or delete it in F15 if not",
                );
            }
            self.issue(
                Severity::Info,
                file,
                Some(r.rec),
                "commission",
                &code,
                "commission grid is not in the legacy extract",
                "no commission scheme; set it in mechanics (F15)",
            );
            self.mechanics.push(MechanicPlan {
                code,
                name,
                is_active,
            });
        }
    }

    /// Category list (SET-CAT.DAT). Duplicates by `name_key` are merged.
    fn categories(&mut self, x: &Extract) {
        let file = "SET-CAT.DAT";
        for c in &x.categories {
            let name = self.text(file, c.rec, "name", &c.name);
            let key = name_key(&name);
            if key.is_empty() {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(c.rec),
                    "name",
                    c.name.trim(),
                    "category name is blank",
                    "record skipped",
                );
                self.gap(
                    kind::CATEGORY,
                    outcome::SKIPPED,
                    file,
                    Some(c.rec),
                    "",
                    "name",
                    "category name is blank",
                    "not imported; items in it are placed in UNCATEGORISED",
                );
                continue;
            }
            if let Some(index) = self.category_index.get(&key).copied() {
                let kept = self.categories[index].name.clone();
                self.issue(
                    Severity::Info,
                    file,
                    Some(c.rec),
                    "name",
                    name.clone(),
                    "duplicate category (same name ignoring case, spaces and punctuation)",
                    format!("merged into `{kept}`"),
                );
                self.gap(
                    kind::CATEGORY,
                    outcome::MERGED,
                    file,
                    Some(c.rec),
                    &name,
                    "name",
                    format!("same name as `{kept}` (ignoring case and punctuation)"),
                    "merged: the kept name is used",
                );
                continue;
            }
            self.add_category(name, key);
        }
    }

    fn add_category(&mut self, name: String, key: String) -> usize {
        let short = short_code(&name, &mut self.short_codes);
        self.categories.push(CategoryPlan {
            name,
            key: key.clone(),
            short_code: short,
        });
        let index = self.categories.len() - 1;
        self.category_index.insert(key, index);
        index
    }

    /// Makes from items: created once per key; a different spelling is merged and reported.
    fn add_make(&mut self, name: String) {
        let key = name_key(&name);
        if self.make_keys.insert(key.clone()) {
            self.makes.push(NamePlan { name, key });
        }
    }

    fn add_brand(&mut self, name: String) -> String {
        let key = name_key(&name);
        if self.brand_keys.insert(key.clone()) {
            self.brands.push(NamePlan {
                name: name.clone(),
                key: key.clone(),
            });
        }
        key
    }

    fn add_model(&mut self, brand: &str, name: String) -> Option<(String, String)> {
        let brand_key = name_key(brand);
        let key = name_key(&name);
        if key.is_empty() || brand_key.is_empty() {
            return None;
        }
        let pair = (brand_key.clone(), key.clone());
        if self.model_keys.insert(pair.clone()) {
            self.models.push(ModelPlan {
                brand: brand.to_string(),
                brand_key: brand_key.clone(),
                name,
                key,
                vehicle_type: vehicle_type_for(&brand_key),
            });
        }
        Some(pair)
    }

    fn add_bank(&mut self, name: String) {
        let key = name_key(&name);
        if !key.is_empty() && self.bank_keys.insert(key.clone()) {
            self.banks.push(NamePlan { name, key });
        }
    }

    /// Vehicle brands and models from SET-VMOD.DAT (the stock fields are added per item).
    fn vehicle_lists(&mut self, x: &Extract) {
        let file = "SET-VMOD.DAT";
        for v in &x.vehicle_models {
            let brand = self.text(file, v.rec, "brand", &v.brand);
            let model = self.text(file, v.rec, "model", &v.model);
            if is_generic_brand(&name_key(&brand)) {
                self.issue(
                    Severity::Info,
                    file,
                    Some(v.rec),
                    "brand",
                    brand,
                    "generic brand name (any vehicle)",
                    "not created as a brand; items with it are universal",
                );
                continue;
            }
            if brand.is_empty() || model.is_empty() {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(v.rec),
                    "brand",
                    format!("{brand} / {model}"),
                    "vehicle model without a brand or a model name",
                    "record skipped",
                );
                self.gap(
                    kind::VEHICLE_MODEL,
                    outcome::SKIPPED,
                    file,
                    Some(v.rec),
                    &format!("{brand} / {model}"),
                    "brand",
                    "vehicle model without a brand or a model name",
                    "not imported; items keep their own brand and model",
                );
                continue;
            }
            let brand_key = name_key(&brand);
            if let Some(kept) = kept_name(&self.brands, &brand_key)
                && kept != brand
            {
                self.gap(
                    kind::VEHICLE_BRAND,
                    outcome::MERGED,
                    file,
                    Some(v.rec),
                    &brand,
                    "brand",
                    format!("same name as `{kept}` (ignoring case and punctuation)"),
                    "merged: the kept name is used",
                );
            }
            self.add_brand(brand.clone());
            let model_pair = (brand_key.clone(), name_key(&model));
            if self.model_keys.contains(&model_pair) {
                self.gap(
                    kind::VEHICLE_MODEL,
                    outcome::MERGED,
                    file,
                    Some(v.rec),
                    &model,
                    "model",
                    format!("same brand and model as an earlier record (brand `{brand}`)"),
                    "merged: the first record is kept",
                );
            }
            self.add_model(&brand, model);
        }
    }

    fn items(&mut self, x: &Extract) {
        let supplier_codes = self.supplier_codes.clone();
        let mut seen_codes: BTreeMap<String, i64> = BTreeMap::new();

        for s in &x.stock {
            let file = "STOCK.DAT";
            let code = if clean_text(&s.item_code).is_empty() {
                let code = format!("{NO_CODE_PREFIX}{}", s.rec);
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "item_code",
                    &code,
                    "item code is blank",
                    format!("stored as `{code}`: rename it to the real code"),
                );
                self.gap(
                    kind::ITEM,
                    outcome::AUTO_FILLED,
                    file,
                    Some(s.rec),
                    &code,
                    "item_code",
                    "item code is blank",
                    "placeholder code used; rename the item to its real code (F04)",
                );
                code
            } else {
                let Some(code) = self.code(file, s.rec, "item_code", &s.item_code, CodeKind::Item)
                else {
                    self.gap(
                        kind::ITEM,
                        outcome::SKIPPED,
                        file,
                        Some(s.rec),
                        s.item_code.trim(),
                        "item_code",
                        "item code cannot be used",
                        "not imported: add the item by hand (F04)",
                    );
                    continue;
                };
                code
            };
            if let Some(first) = seen_codes.get(&code).copied() {
                self.issue(
                    Severity::Error,
                    file,
                    Some(s.rec),
                    "item_code",
                    &code,
                    format!("duplicate item code (record {first} has the same code)"),
                    "record removed; the first record is kept",
                );
                self.gap(
                    kind::ITEM,
                    outcome::REMOVED,
                    file,
                    Some(s.rec),
                    &code,
                    "item_code",
                    format!("same code as record {first} (kept)"),
                    "removed from the import; compare the two records and re-enter the right price if needed",
                );
                continue;
            }
            seen_codes.insert(code.clone(), s.rec);

            let mut description = self.text(file, s.rec, "description", &s.description);
            if description.is_empty() {
                description = code.clone();
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "description",
                    &code,
                    "description is blank",
                    "the item code is used; enter a description",
                );
                self.gap(
                    kind::ITEM,
                    outcome::AUTO_FILLED,
                    file,
                    Some(s.rec),
                    &code,
                    "description",
                    "description is blank",
                    "the item code is used as the description; enter one",
                );
            }
            if description.chars().count() > 80 {
                description = description.chars().take(80).collect();
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "description",
                    &code,
                    "description is longer than 80 characters",
                    "truncated to 80",
                );
                self.gap(
                    kind::ITEM,
                    outcome::CHECK,
                    file,
                    Some(s.rec),
                    &code,
                    "description",
                    "description is longer than 80 characters: cut to 80",
                    "check the description",
                );
            }
            // Blank part numbers and rack locations are normal: imported blank, not listed.
            let part_no = self.text(file, s.rec, "part_no", &s.part_no);

            let make = self.make(s.rec, &code, &s.make);

            let category_key = self.item_category(s.rec, &code, &s.category);
            let fitments = self.fitments(s, &code);

            let bin_location = self.text(file, s.rec, "rack", &s.rack).to_uppercase();
            let selling_price = self.money(
                file,
                s.rec,
                "selling_price",
                s.selling_price,
                &code,
                "imported as 0",
            );
            let last_cost = self.money(
                file,
                s.rec,
                "nett_price",
                s.nett_price,
                &code,
                "imported as 0",
            );
            if selling_price == 0 {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "selling_price",
                    &code,
                    "selling price is zero",
                    "imported as 0: set the price before selling",
                );
                if s.selling_price.and_then(cents) == Some(0) {
                    self.gap(
                        kind::ITEM,
                        outcome::ZERO_VALUE,
                        file,
                        Some(s.rec),
                        &code,
                        "selling_price",
                        "selling price is zero",
                        "set the selling price before selling",
                    );
                }
            }
            if last_cost == 0 {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "nett_price",
                    &code,
                    "cost (nett price) is zero",
                    "imported as 0: the first purchase sets the cost",
                );
                if s.nett_price.and_then(cents) == Some(0) {
                    self.gap(
                        kind::ITEM,
                        outcome::ZERO_VALUE,
                        file,
                        Some(s.rec),
                        &code,
                        "nett_price",
                        "cost (nett price) is zero",
                        "the first purchase sets the cost",
                    );
                }
            }
            if selling_price > 0 && last_cost > selling_price {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "selling_price",
                    &code,
                    "selling price is below the cost",
                    "imported as given: review",
                );
                self.gap(
                    kind::ITEM,
                    outcome::CHECK,
                    file,
                    Some(s.rec),
                    &code,
                    "selling_price",
                    "selling price is below the cost",
                    "imported as given: review the price",
                );
            }

            let margin_bp = self.bp(file, s.rec, "margin_pct", s.margin_pct, &code, 0, i64::MAX);
            let discount_bp = self.bp(
                file,
                s.rec,
                "discount_pct",
                s.discount_pct,
                &code,
                0,
                10_000,
            );

            let reorder_level = match s.reorder_level.and_then(thousandths) {
                Some(v) if v >= 0 => v,
                _ => {
                    if s.reorder_level.is_some_and(|v| v < 0.0) {
                        self.issue(
                            Severity::Warning,
                            file,
                            Some(s.rec),
                            "reorder_level",
                            &code,
                            "reorder level is negative",
                            "set to 0",
                        );
                        self.gap(
                            kind::ITEM,
                            outcome::SET_TO_ZERO,
                            file,
                            Some(s.rec),
                            &code,
                            "reorder_level",
                            "reorder level is negative",
                            "set to 0: enter the reorder level",
                        );
                    }
                    0
                }
            };

            let preferred_supplier =
                self.preferred_supplier(s.rec, &code, &s.supplier_code, &supplier_codes);

            self.item_codes.insert(code.clone());
            if let Code::Valid { value, .. } = normalise_code(&s.equal_to, CodeKind::Item)
                && !s.equal_to.trim().is_empty()
            {
                self.equal_to.push((code.clone(), value));
            }

            self.items.push(ItemPlan {
                rec: s.rec,
                code,
                part_no,
                description,
                make,
                category_key,
                bin_location,
                selling_price,
                last_cost,
                margin_bp,
                discount_bp,
                reorder_level,
                preferred_supplier,
                fitments,
                is_active: s.flag.trim() == "1",
            });
        }
    }

    /// The make of an item. A blank make becomes [`UNKNOWN_MAKE`]; a make found only
    /// on items is created; a different spelling of an existing make is merged.
    fn make(&mut self, rec: i64, code: &str, raw: &str) -> Option<String> {
        let file = "STOCK.DAT";
        let cleaned = self.text(file, rec, "make", raw);
        if cleaned.is_empty() {
            if !self.make_keys.contains(&name_key(UNKNOWN_MAKE)) {
                self.gap(
                    kind::MAKE,
                    outcome::AUTO_FILLED,
                    file,
                    None,
                    UNKNOWN_MAKE,
                    "make",
                    "placeholder make for items whose make is blank",
                    "rename it to the real make and set each item's make",
                );
            }
            self.gap(
                kind::ITEM,
                outcome::AUTO_FILLED,
                file,
                Some(rec),
                code,
                "make",
                "make is blank",
                format!("placed under the make `{UNKNOWN_MAKE}`: set the make (F04)"),
            );
            self.add_make(UNKNOWN_MAKE.to_string());
            return Some(UNKNOWN_MAKE.to_string());
        }
        let key = name_key(&cleaned);
        if let Some(kept) = kept_name(&self.makes, &key) {
            if kept != cleaned && self.first_time("make", &cleaned) {
                self.gap(
                    kind::MAKE,
                    outcome::MERGED,
                    file,
                    Some(rec),
                    &cleaned,
                    "make",
                    format!("same name as `{kept}` (ignoring case and punctuation)"),
                    "merged: the kept name is used",
                );
            }
        } else {
            self.issue(
                Severity::Info,
                file,
                Some(rec),
                "make",
                cleaned.clone(),
                "make not in any list: created from the item",
                "created",
            );
            self.gap(
                kind::MAKE,
                outcome::CREATED,
                file,
                Some(rec),
                &cleaned,
                "make",
                "make not in any list: created from the item",
                "check the spelling",
            );
        }
        self.add_make(cleaned.clone());
        Some(cleaned)
    }

    /// Category of an item. Unknown categories are created; blank ones go to
    /// [`UNCATEGORISED`]. Each new spelling is reported once.
    fn item_category(&mut self, rec: i64, code: &str, raw: &str) -> String {
        let file = "STOCK.DAT";
        let cleaned = self.text(file, rec, "category", raw);
        if cleaned.is_empty() {
            self.issue(
                Severity::Warning,
                file,
                Some(rec),
                "category",
                code,
                "category is blank",
                format!("placed in {UNCATEGORISED}"),
            );
            if !self.category_index.contains_key(&name_key(UNCATEGORISED)) {
                self.gap(
                    kind::CATEGORY,
                    outcome::AUTO_FILLED,
                    file,
                    None,
                    UNCATEGORISED,
                    "name",
                    "placeholder category for items whose category is blank",
                    "rename it and re-categorise the items",
                );
            }
            self.gap(
                kind::ITEM,
                outcome::AUTO_FILLED,
                file,
                Some(rec),
                code,
                "category",
                "category is blank",
                format!("placed in {UNCATEGORISED}: set the category (F04)"),
            );
            return self.ensure_category(UNCATEGORISED.to_string());
        }
        let key = name_key(&cleaned);
        if let Some(index) = self.category_index.get(&key).copied() {
            let kept = self.categories[index].name.clone();
            if kept != cleaned && self.first_time("category", &cleaned) {
                self.gap(
                    kind::CATEGORY,
                    outcome::MERGED,
                    file,
                    Some(rec),
                    &cleaned,
                    "category",
                    format!("item spelling differs from `{kept}`: merged"),
                    "merged: the kept name is used",
                );
            }
        } else if self.first_time("category-new", &key) {
            self.issue(
                Severity::Warning,
                file,
                Some(rec),
                "category",
                cleaned.clone(),
                "category is not in the category list: created from the item",
                "created; check the spelling against the category list",
            );
            self.gap(
                kind::CATEGORY,
                outcome::CREATED,
                file,
                Some(rec),
                &cleaned,
                "category",
                "category is not in the category list: created from the item",
                "check the spelling against the category list",
            );
        }
        self.ensure_category(cleaned)
    }

    fn ensure_category(&mut self, name: String) -> String {
        let key = name_key(&name);
        if !self.category_index.contains_key(&key) {
            self.add_category(name.clone(), key.clone());
        }
        key
    }

    /// Brand and model of an item become fitments. A blank or generic brand is
    /// universal. Unknown brands and models are created and reported.
    fn fitments(&mut self, s: &super::source::StockRow, code: &str) -> Vec<FitmentPlan> {
        let file = "STOCK.DAT";
        let brand = self.text(file, s.rec, "vehicle_brand", &s.vehicle_brand);
        let model = self.text(file, s.rec, "vehicle_model", &s.vehicle_model);
        if brand.is_empty() || is_generic_brand(&name_key(&brand)) {
            if brand.is_empty() && !model.is_empty() {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "vehicle_model",
                    code,
                    "vehicle model without a brand",
                    "item made universal",
                );
                self.gap(
                    kind::ITEM,
                    outcome::AUTO_FILLED,
                    file,
                    Some(s.rec),
                    code,
                    "vehicle_brand",
                    "vehicle model without a brand",
                    "item made universal; set the fitment (F04)",
                );
            }
            return vec![FitmentPlan {
                brand: None,
                model: None,
                universal: true,
            }];
        }
        let brand_key = name_key(&brand);
        if !self.brand_keys.contains(&brand_key) {
            self.issue(
                Severity::Info,
                file,
                Some(s.rec),
                "vehicle_brand",
                brand.clone(),
                "vehicle brand not in the vehicle list: created from the item",
                "created",
            );
            self.gap(
                kind::VEHICLE_BRAND,
                outcome::CREATED,
                file,
                Some(s.rec),
                &brand,
                "vehicle_brand",
                "vehicle brand not in the vehicle list: created from the item",
                "check the spelling",
            );
        } else if let Some(kept) = kept_name(&self.brands, &brand_key)
            && kept != brand
            && self.first_time("brand", &brand)
        {
            self.gap(
                kind::VEHICLE_BRAND,
                outcome::MERGED,
                file,
                Some(s.rec),
                &brand,
                "vehicle_brand",
                format!("same name as `{kept}` (ignoring case and punctuation)"),
                "merged: the kept name is used",
            );
        }
        let brand_name = brand.clone();
        self.add_brand(brand.clone());
        if model.is_empty() {
            return vec![FitmentPlan {
                brand: Some(brand_name),
                model: None,
                universal: false,
            }];
        }
        let exists = self
            .model_keys
            .contains(&(brand_key.clone(), name_key(&model)));
        if !exists {
            self.issue(
                Severity::Info,
                file,
                Some(s.rec),
                "vehicle_model",
                model.clone(),
                "vehicle model not in the vehicle list: created from the item",
                "created",
            );
            self.gap(
                kind::VEHICLE_MODEL,
                outcome::CREATED,
                file,
                Some(s.rec),
                &model,
                "vehicle_model",
                format!(
                    "vehicle model not in the vehicle list (brand `{brand}`): created from the item"
                ),
                "check the spelling",
            );
        }
        self.add_model(&brand, model.clone());
        vec![FitmentPlan {
            brand: Some(brand_name),
            model: Some(model),
            universal: false,
        }]
    }

    /// A legacy money value to cents. Blank or negative values are set to 0 and listed.
    fn money(
        &mut self,
        file: &'static str,
        rec: i64,
        field: &'static str,
        value: Option<f64>,
        code: &str,
        action: &str,
    ) -> i64 {
        match value {
            None => {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(rec),
                    field,
                    code,
                    "value is blank",
                    action.to_string(),
                );
                self.gap(
                    kind::ITEM,
                    outcome::SET_TO_ZERO,
                    file,
                    Some(rec),
                    code,
                    field,
                    "value is blank",
                    "set the value (F04)",
                );
                0
            }
            Some(v) => match cents(v) {
                Some(c) if c >= 0 => c,
                _ => {
                    self.issue(
                        Severity::Warning,
                        file,
                        Some(rec),
                        field,
                        format!("{v}"),
                        "value is negative or not a number",
                        action.to_string(),
                    );
                    self.gap(
                        kind::ITEM,
                        outcome::SET_TO_ZERO,
                        file,
                        Some(rec),
                        code,
                        field,
                        "value is negative or not a number",
                        "set to 0: enter the value (F04)",
                    );
                    0
                }
            },
        }
    }

    /// A legacy percentage to basis points, kept within `min..=max`.
    #[allow(clippy::too_many_arguments)]
    fn bp(
        &mut self,
        file: &'static str,
        rec: i64,
        field: &'static str,
        value: Option<f64>,
        code: &str,
        min: i64,
        max: i64,
    ) -> i64 {
        let Some(v) = value.and_then(basis_points) else {
            return 0;
        };
        if (min..=max).contains(&v) {
            v
        } else {
            self.issue(
                Severity::Warning,
                file,
                Some(rec),
                field,
                code,
                "percentage is out of range",
                "set to 0",
            );
            self.gap(
                kind::ITEM,
                outcome::SET_TO_ZERO,
                file,
                Some(rec),
                code,
                field,
                "percentage is out of range",
                "set to 0 (F04)",
            );
            0
        }
    }

    fn preferred_supplier(
        &mut self,
        rec: i64,
        code: &str,
        raw: &str,
        suppliers: &BTreeSet<String>,
    ) -> Option<String> {
        if raw.trim().is_empty() {
            self.gap(
                kind::ITEM,
                outcome::LEFT_BLANK,
                "STOCK.DAT",
                Some(rec),
                code,
                "supplier",
                "no supplier in the legacy record",
                "set the preferred supplier (F04)",
            );
            return None;
        }
        let supplier = match normalise_code(raw, CodeKind::Supplier) {
            Code::Valid { value, .. } => value,
            Code::Invalid(_) => raw.trim().to_string(),
        };
        if suppliers.contains(&supplier) {
            return Some(supplier);
        }
        self.issue(
            Severity::Warning,
            "STOCK.DAT",
            Some(rec),
            "supplier",
            supplier.clone(),
            format!("supplier code of item {code} is not in the supplier master"),
            "preferred supplier left blank",
        );
        self.gap(
            kind::ITEM,
            outcome::LEFT_BLANK,
            "STOCK.DAT",
            Some(rec),
            code,
            "supplier",
            format!("supplier `{supplier}` is not in the supplier master"),
            "preferred supplier left blank: set it (F04)",
        );
        None
    }

    /// Open customer items (AR-OS). Clean go-live: every open item is listed as a gap
    /// and not imported. With `--include-opening` they are imported and reconciled.
    fn opening_items(&mut self, x: &Extract) {
        let periods: Periods = self.customer_codes.clone();
        let file = "AR-OS.DAT";
        for row in &x.customer_outstanding {
            let flag = row.flag.trim();
            let balance = row.balance_due.and_then(cents);
            let raw_code = row.customer_code.trim().to_string();
            if flag != "1" {
                if balance.is_some_and(|b| b != 0) {
                    self.issue(
                        Severity::Warning,
                        file,
                        Some(row.rec),
                        "flag",
                        flag,
                        "settled item still carries a balance",
                        "not imported",
                    );
                }
                continue;
            }
            let Some(amount) = balance else {
                self.issue(
                    Severity::Error,
                    file,
                    Some(row.rec),
                    "balance_due",
                    raw_code.clone(),
                    "open item has no balance",
                    "not imported",
                );
                self.gap(
                    kind::OPEN_ITEM,
                    outcome::SKIPPED,
                    file,
                    Some(row.rec),
                    &raw_code,
                    "balance_due",
                    "open item has no balance",
                    "not imported: check the customer's account by hand",
                );
                continue;
            };
            if amount == 0 {
                self.issue(
                    Severity::Info,
                    file,
                    Some(row.rec),
                    "balance_due",
                    "0",
                    "open flag with a zero balance: treated as settled",
                    "not imported",
                );
                continue;
            }
            self.legacy_open_total += amount;
            self.ar_open_rows += 1;
            let code = match normalise_code(&raw_code, CodeKind::Customer) {
                Code::Valid { value, .. } => value,
                Code::Invalid(_) => raw_code.clone(),
            };
            *self.legacy_open.entry(code.clone()).or_default() += amount;

            if !self.options.include_opening {
                self.open_skipped_total += amount;
                self.ar_open_skipped += 1;
                let reason = if periods.contains_key(&code) {
                    format!(
                        "open balance {} not imported in the clean go-live",
                        money_text(amount)
                    )
                } else {
                    format!(
                        "open balance {} not imported; customer not in the customer master",
                        money_text(amount)
                    )
                };
                self.gap(
                    kind::OPEN_ITEM,
                    outcome::SKIPPED_CLEAN,
                    file,
                    Some(row.rec),
                    &code,
                    "balance_due",
                    reason,
                    "enter the customer's balance by hand (or rerun with --include-opening)",
                );
                continue;
            }

            if !periods.contains_key(&code) {
                self.open_skipped_total += amount;
                self.ar_open_skipped += 1;
                self.issue(
                    Severity::Error,
                    file,
                    Some(row.rec),
                    "customer_code",
                    code.clone(),
                    format!(
                        "customer not in the customer master: open balance {} not imported",
                        money_text(amount)
                    ),
                    "not imported: add the customer, then enter the item by hand",
                );
                self.gap(
                    kind::OPEN_ITEM,
                    outcome::SKIPPED_OPENING,
                    file,
                    Some(row.rec),
                    &code,
                    "customer_code",
                    format!(
                        "customer not in the customer master: open balance {} not imported",
                        money_text(amount)
                    ),
                    "add the customer, then enter the balance by hand",
                );
                continue;
            }
            let date = match legacy_date(&row.date) {
                Some(d) => d,
                None => {
                    self.issue(
                        Severity::Warning,
                        file,
                        Some(row.rec),
                        "date",
                        row.date.trim(),
                        "item date is not a valid date",
                        "set to the import date",
                    );
                    self.gap(
                        kind::OPEN_ITEM,
                        outcome::AUTO_FILLED,
                        file,
                        Some(row.rec),
                        &code,
                        "date",
                        "item date is not a valid date",
                        "set to the import date; check the date",
                    );
                    self.today
                }
            };
            let due = (amount > 0).then(|| {
                let days = periods
                    .get(&code)
                    .copied()
                    .flatten()
                    .unwrap_or(DEFAULT_PERIOD_DAYS);
                date.add_days(days).unwrap_or(date).format()
            });
            let mut doc_no = clean_text(&row.ref_no);
            if doc_no.is_empty() {
                doc_no = format!("OPEN-{}", row.rec);
                self.issue(
                    Severity::Warning,
                    file,
                    Some(row.rec),
                    "ref_no",
                    code.clone(),
                    "reference is blank",
                    format!("set to {doc_no}"),
                );
                self.gap(
                    kind::OPEN_ITEM,
                    outcome::AUTO_FILLED,
                    file,
                    Some(row.rec),
                    &code,
                    "ref_no",
                    "reference is blank",
                    format!("set to {doc_no}"),
                );
            }
            *self.imported_open.entry(code.clone()).or_default() += amount;
            self.opening.push(OpeningPlan {
                doc_type: if amount > 0 {
                    "OPENING"
                } else {
                    "OPENING_CREDIT"
                },
                rec: row.rec,
                customer_code: code,
                business_date: date.format(),
                due_date: due,
                doc_no,
                amount,
            });
        }
    }

    /// Post-dated cheques. Clean go-live: pending cheques are listed as gaps and not
    /// imported. With `--include-opening` they are imported when complete enough.
    fn cheques(&mut self, x: &Extract) {
        let file = "PD-CQ.DAT";
        for c in &x.postdated_cheques {
            let rec = c.rec;
            let amount = match c.amount.and_then(cents) {
                Some(a) if a > 0 => a,
                _ => {
                    self.issue(
                        Severity::Error,
                        file,
                        Some(rec),
                        "amount",
                        format!("{:?}", c.amount),
                        "amount is not a positive value",
                        "not imported: enter from the physical cheque",
                    );
                    self.gap(
                        kind::CHEQUE,
                        outcome::SKIPPED,
                        file,
                        Some(rec),
                        "",
                        "amount",
                        "amount is not a positive value",
                        "not imported: enter from the physical cheque",
                    );
                    continue;
                }
            };
            if c.status.trim() != "P" {
                self.skip_cheque(
                    rec,
                    "status",
                    c.status.trim().to_string(),
                    "cheque is not pending",
                    outcome::SKIPPED,
                );
                continue;
            }
            self.pdc_legacy_total += amount;
            let customer_text = c.customer_code.trim().to_string();
            if !self.options.include_opening {
                self.gap(
                    kind::CHEQUE,
                    outcome::SKIPPED_CLEAN,
                    file,
                    Some(rec),
                    &customer_text,
                    "cheque",
                    format!(
                        "pending cheque {} not imported in the clean go-live",
                        money_text(amount)
                    ),
                    "enter it by hand from the physical cheque (or rerun with --include-opening)",
                );
                continue;
            }
            let Some(customer) = self.code(
                file,
                rec,
                "customer_code",
                &c.customer_code,
                CodeKind::Customer,
            ) else {
                self.skip_cheque(
                    rec,
                    "customer_code",
                    customer_text,
                    "customer code cannot be used",
                    outcome::SKIPPED_OPENING,
                );
                continue;
            };
            if !self.customer_codes.contains_key(&customer) {
                self.skip_cheque(
                    rec,
                    "customer_code",
                    customer,
                    "customer not in the customer master",
                    outcome::SKIPPED_OPENING,
                );
                continue;
            }
            let Some(due) = legacy_date(&c.due_date) else {
                self.skip_cheque(
                    rec,
                    "due_date",
                    c.due_date.trim().to_string(),
                    "due date is not a valid date",
                    outcome::SKIPPED_OPENING,
                );
                continue;
            };
            let bank_text = clean_text(&c.bank);
            if bank_text.is_empty() {
                self.skip_cheque(
                    rec,
                    "bank",
                    String::new(),
                    "bank is blank",
                    outcome::SKIPPED_OPENING,
                );
                continue;
            }
            let (bank, branch) = split_bank(&bank_text);
            let cheque_no = clean_text(&c.cheque_no);
            if !cheque_no.chars().any(|ch| ch.is_ascii_digit()) || cheque_no == "0" {
                self.skip_cheque(
                    rec,
                    "mode",
                    cheque_no.clone(),
                    "cheque number is not recorded",
                    outcome::SKIPPED_OPENING,
                );
                continue;
            }
            if cheque_no.chars().count() > 20 {
                self.skip_cheque(
                    rec,
                    "mode",
                    cheque_no,
                    "cheque number is longer than 20 characters",
                    outcome::SKIPPED_OPENING,
                );
                continue;
            }
            if due.format() == "2001-01-01" {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(rec),
                    "due_date",
                    "2001-01-01",
                    "due date looks like a placeholder",
                    "imported as given: check the physical cheque",
                );
                self.gap(
                    kind::CHEQUE,
                    outcome::CHECK,
                    file,
                    Some(rec),
                    &customer,
                    "due_date",
                    "due date looks like a placeholder (2001-01-01)",
                    "imported as given: check the physical cheque",
                );
            }
            if branch == "-" {
                self.issue(
                    Severity::Info,
                    file,
                    Some(rec),
                    "bank",
                    bank_text.clone(),
                    "no branch in the legacy text",
                    "branch set to `-`: fill it from the cheque",
                );
                self.gap(
                    kind::CHEQUE,
                    outcome::CHECK,
                    file,
                    Some(rec),
                    &customer,
                    "branch",
                    "no branch in the legacy text",
                    "branch set to `-`: fill it from the cheque",
                );
            }
            self.add_bank(bank.clone());
            self.pdc_imported_total += amount;
            self.cheques.push(ChequePlan {
                rec,
                customer_code: customer,
                bank,
                branch,
                cheque_no,
                cheque_date: due.format(),
                amount,
            });
        }
    }

    /// A post-dated cheque that is not imported with `--include-opening`: an error issue
    /// and a gap.
    fn skip_cheque(
        &mut self,
        rec: i64,
        field: &'static str,
        value: String,
        problem: &str,
        outcome_text: &'static str,
    ) {
        let file = "PD-CQ.DAT";
        self.issue(
            Severity::Error,
            file,
            Some(rec),
            field,
            value.clone(),
            problem,
            "not imported: enter from the physical cheque",
        );
        self.gap(
            kind::CHEQUE,
            outcome_text,
            file,
            Some(rec),
            &value,
            field,
            problem,
            "not imported: enter from the physical cheque",
        );
    }

    fn supplier_balances(&mut self, x: &Extract) {
        for row in &x.supplier_outstanding {
            if row.flag.trim() != "1" {
                continue;
            }
            let Some(amount) = row.amount.and_then(cents) else {
                continue;
            };
            if amount == 0 {
                continue;
            }
            let raw = row.supplier_code.trim().to_string();
            let code = match normalise_code(&raw, CodeKind::Supplier) {
                Code::Valid { value, .. } => value,
                Code::Invalid(_) => raw,
            };
            let entry = self.supplier_balances.entry(code).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += -amount;
        }
    }

    fn finish(mut self, company_name: &str, mut table_counts: BTreeMap<String, i64>) -> Plan {
        // Equivalents: pairs of codes that both exist. Others are reported.
        let mut pairs = BTreeSet::new();
        for (code, other) in std::mem::take(&mut self.equal_to) {
            if other == code {
                continue;
            }
            if self.item_codes.contains(&other) {
                let (a, b) = if code < other {
                    (code, other)
                } else {
                    (other, code)
                };
                pairs.insert((a, b));
            } else {
                let rec = self.items.iter().find(|i| i.code == code).map(|i| i.rec);
                self.issue(
                    Severity::Info,
                    "STOCK.DAT",
                    rec,
                    "equal_to",
                    other,
                    "equivalent code is not an item in the import",
                    "not linked; kept in the report only",
                );
            }
        }

        let codes: BTreeSet<String> = self
            .legacy_open
            .keys()
            .chain(self.customer_codes.keys())
            .cloned()
            .collect();
        let customer_recon: Vec<CustomerRecon> = codes
            .into_iter()
            .map(|code| CustomerRecon {
                legacy_open: self.legacy_open.get(&code).copied().unwrap_or(0),
                imported_open: self.imported_open.get(&code).copied().unwrap_or(0),
                ledger: self.ledger.get(&code).copied(),
                code,
            })
            .collect();

        let supplier_balances: Vec<SupplierBalance> = self
            .supplier_balances
            .into_iter()
            .map(|(code, (open_items, owed))| {
                let name = self
                    .suppliers
                    .iter()
                    .find(|s| s.code == code)
                    .map(|s| s.name.clone());
                SupplierBalance {
                    code,
                    name,
                    open_items,
                    owed,
                }
            })
            .collect();
        for balance in &supplier_balances {
            let (reason, action) = if balance.owed >= 0 {
                (
                    format!("owed to the supplier {}", money_text(balance.owed)),
                    "confirm the balance with the supplier, then enter it by hand",
                )
            } else {
                (
                    format!("the supplier owes the shop {}", money_text(-balance.owed)),
                    "confirm the balance with the supplier, then enter it by hand",
                )
            };
            self.gaps.push(Gap {
                kind: kind::SUPPLIER_BALANCE,
                outcome: outcome::LISTED,
                file: "AP-OS.DAT",
                record_no: None,
                code: balance.code.clone(),
                field: "amount",
                reason,
                action: action.to_string(),
            });
        }

        table_counts.insert("items_imported".into(), self.items.len() as i64);

        Plan {
            company_name: company_name.to_string(),
            opening_date: self.today.format(),
            include_opening: self.options.include_opening,
            categories: self.categories,
            makes: self.makes,
            brands: self.brands,
            models: self.models,
            banks: self.banks,
            customers: self.customers,
            suppliers: self.suppliers,
            mechanics: self.mechanics,
            items: self.items,
            equivalents: pairs.into_iter().collect(),
            opening: self.opening,
            cheques: self.cheques,
            supplier_balances,
            customer_recon,
            issues: self.issues,
            gaps: self.gaps,
            legacy_open_total: self.legacy_open_total,
            open_skipped_total: self.open_skipped_total,
            pdc_legacy_total: self.pdc_legacy_total,
            pdc_imported_total: self.pdc_imported_total,
            ar_open_rows: self.ar_open_rows,
            ar_open_skipped: self.ar_open_skipped,
            table_counts,
        }
    }
}

/// Phone numbers starting `07` are mobiles (Sri Lankan mobile numbers); others are landlines.
fn split_mobile(phone: &str) -> (String, String) {
    if phone.starts_with("07") {
        (phone.to_string(), String::new())
    } else {
        (String::new(), phone.to_string())
    }
}

/// `Bank Branch` legacy text: the first word is the bank, the rest the branch.
fn split_bank(text: &str) -> (String, String) {
    match text.split_once(' ') {
        Some((bank, branch)) if !branch.trim().is_empty() => {
            (bank.to_string(), branch.trim().to_string())
        }
        _ => (text.to_string(), "-".to_string()),
    }
}

/// The match key of a name (`name_key`), as used for makes, brands and banks.
pub fn key_of(name: &str) -> String {
    name_key(name)
}

/// Cents as `Rs n.nn` for messages.
pub fn money_text(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("Rs {sign}{}.{:02}", abs / 100, abs % 100)
}
