//! The F22 mapping: legacy extract → import plan (F22-FR-003, FR-004).
//!
//! [`build`] is pure. It cleans text and codes, converts money and quantities to
//! integers, drops and merges duplicates, and records every decision as an [`Issue`].
//! Nothing is written here. [`super::write`] stores the plan in one transaction.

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

/// One finding of the import (F22-FR-004).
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
    pub make: Option<String>,
    /// Category key (`name_key`), always present in [`Plan::categories`].
    pub category_key: String,
    pub bin_location: String,
    pub selling_price: i64,
    pub last_cost: i64,
    pub margin_bp: i64,
    pub discount_bp: i64,
    pub reorder_level: i64,
    pub preferred_supplier: Option<String>,
    pub fitments: Vec<FitmentPlan>,
    pub is_active: bool,
}

/// An opening customer item (F22 §4): `OPENING` for an amount owed, `OPENING_CREDIT`
/// for a credit.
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

/// A post-dated cheque in hand (F11, F22 §4).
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
    /// Σ opening items imported for this customer (cents).
    pub imported_open: i64,
    /// Legacy ledger balance: sales − receipts (cents). Information only.
    pub ledger: Option<i64>,
}

/// The whole import, decided but not yet written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub company_name: String,
    pub opening_date: String,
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
    /// Sales-rep codes without a dash: reported, not imported (no user accounts).
    pub reference_reps: Vec<String>,
    pub issues: Vec<Issue>,
    /// Σ open customer balances in the legacy file (cents), before any skip.
    pub legacy_open_total: i64,
    /// Σ open customer balances skipped because the customer is unknown (cents).
    pub open_skipped_total: i64,
    /// Σ pending post-dated cheques in the legacy file (cents).
    pub pdc_legacy_total: i64,
    /// Σ post-dated cheques imported (cents).
    pub pdc_imported_total: i64,
    /// Open customer items in the legacy file (flag 1, balance not 0).
    pub ar_open_rows: i64,
    /// Open customer items not imported (customer unknown or no valid date/amount).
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
}

/// Make the plan. `today` is the import date, used when a legacy date is unusable.
pub fn build(x: &Extract, today: DateYmd, company_name: &str) -> Plan {
    let mut b = Builder::new(today);
    b.customers(x);
    b.suppliers(x);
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
    issues: Vec<Issue>,
    customers: Vec<CustomerPlan>,
    customer_codes: BTreeMap<String, Option<i64>>,
    suppliers: Vec<SupplierPlan>,
    supplier_codes: BTreeSet<String>,
    mechanics: Vec<MechanicPlan>,
    reference_reps: Vec<String>,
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
    supplier_balances: BTreeMap<String, (i64, i64, bool)>,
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

impl Builder {
    fn new(today: DateYmd) -> Self {
        Self {
            today,
            issues: Vec::new(),
            customers: Vec::new(),
            customer_codes: BTreeMap::new(),
            suppliers: Vec::new(),
            supplier_codes: BTreeSet::new(),
            mechanics: Vec::new(),
            reference_reps: Vec::new(),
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
    /// issue is recorded).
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
        for c in &x.customers {
            let Some(code) = self.code("AR-MST.DAT", c.rec, "code", &c.code, CodeKind::Customer)
            else {
                continue;
            };
            if self.customer_codes.contains_key(&code) {
                self.issue(
                    Severity::Error,
                    "AR-MST.DAT",
                    Some(c.rec),
                    "code",
                    &code,
                    "duplicate customer code",
                    "record skipped; the first record is kept",
                );
                continue;
            }
            if c.flag.trim() != "1" {
                self.issue(
                    Severity::Info,
                    "AR-MST.DAT",
                    Some(c.rec),
                    "flag",
                    c.flag.trim(),
                    "record flag is not 1 (active)",
                    "imported as active",
                );
            }
            let mut name = self.text("AR-MST.DAT", c.rec, "name", &c.name);
            if name.is_empty() {
                name = code.clone();
                self.issue(
                    Severity::Warning,
                    "AR-MST.DAT",
                    Some(c.rec),
                    "name",
                    &code,
                    "customer name is blank",
                    "the code is used as the name; enter the name",
                );
            }
            let address = c.address.clone();
            let phone_raw = segment(&c.contact, 0, 15);
            let (mobile, phone) = split_mobile(&phone_raw);
            let credit_limit = match c.num1 {
                None => 0,
                Some(raw) => match cents(raw) {
                    Some(v) if v >= 0 => v,
                    _ => {
                        self.issue(
                            Severity::Warning,
                            "AR-MST.DAT",
                            Some(c.rec),
                            "credit_limit",
                            code.clone(),
                            "credit limit is negative or not a number",
                            "set to 0",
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
                address1: segment(&address, 0, 30),
                address2: segment(&address, 30, 60),
                address3: segment(&address, 60, 90),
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
        for s in &x.suppliers {
            let Some(code) = self.code("AP-MST.DAT", s.rec, "code", &s.code, CodeKind::Supplier)
            else {
                continue;
            };
            if self.supplier_codes.contains(&code) {
                self.issue(
                    Severity::Error,
                    "AP-MST.DAT",
                    Some(s.rec),
                    "code",
                    &code,
                    "duplicate supplier code",
                    "record skipped; the first record is kept",
                );
                continue;
            }
            let mut name = self.text("AP-MST.DAT", s.rec, "name", &s.name);
            if name.is_empty() {
                name = code.clone();
                self.issue(
                    Severity::Warning,
                    "AP-MST.DAT",
                    Some(s.rec),
                    "name",
                    &code,
                    "supplier name is blank",
                    "the code is used as the name; enter the name",
                );
            }
            let (mobile, phone) = split_mobile(&segment(&s.contact, 0, 15));
            let short: String = code.chars().take(8).collect();
            self.supplier_codes.insert(code.clone());
            self.suppliers.push(SupplierPlan {
                code,
                name,
                short_name: short,
                address1: segment(&s.address, 0, 30),
                address2: segment(&s.address, 30, 60),
                address3: segment(&s.address, 60, 90),
                mobile,
                phone,
            });
        }
    }

    /// Sales reps whose code has a dash are mechanics (SRS §5.2.1, F15). The rest are
    /// reported as references: the legacy file has no commission or login data.
    fn mechanics(&mut self, x: &Extract) {
        let mut codes = BTreeSet::new();
        for r in &x.sales_reps {
            if !r.code.contains('-') {
                self.reference_reps.push(r.code.trim().to_string());
                self.issue(
                    Severity::Info,
                    "SLSREP.DAT",
                    Some(r.rec),
                    "code",
                    r.code.trim(),
                    "sales rep code has no dash: not a mechanic; not a user",
                    "listed for reference only",
                );
                continue;
            }
            let Some(code) = self.code("SLSREP.DAT", r.rec, "code", &r.code, CodeKind::Mechanic)
            else {
                continue;
            };
            if !codes.insert(code.clone()) {
                self.issue(
                    Severity::Error,
                    "SLSREP.DAT",
                    Some(r.rec),
                    "code",
                    &code,
                    "duplicate mechanic code",
                    "record skipped",
                );
                continue;
            }
            let mut name = self.text("SLSREP.DAT", r.rec, "name", &r.name);
            if name.is_empty() {
                name = code.clone();
                self.issue(
                    Severity::Warning,
                    "SLSREP.DAT",
                    Some(r.rec),
                    "name",
                    &code,
                    "mechanic name is blank",
                    "the code is used as the name",
                );
            }
            self.issue(
                Severity::Info,
                "SLSREP.DAT",
                Some(r.rec),
                "commission",
                &code,
                "commission grid is not in the legacy extract",
                "no commission scheme; set it in mechanics (F15)",
            );
            self.mechanics.push(MechanicPlan {
                code,
                name,
                is_active: r.flag.trim() == "1",
            });
        }
    }

    /// Category list (SET-CAT.DAT). Duplicates by `name_key` are merged.
    fn categories(&mut self, x: &Extract) {
        for c in &x.categories {
            let name = self.text("SET-CAT.DAT", c.rec, "name", &c.name);
            let key = name_key(&name);
            if key.is_empty() {
                self.issue(
                    Severity::Warning,
                    "SET-CAT.DAT",
                    Some(c.rec),
                    "name",
                    c.name.trim(),
                    "category name is blank",
                    "record skipped",
                );
                continue;
            }
            if let Some(index) = self.category_index.get(&key).copied() {
                let kept = self.categories[index].name.clone();
                self.issue(
                    Severity::Info,
                    "SET-CAT.DAT",
                    Some(c.rec),
                    "name",
                    name,
                    "duplicate category (same name ignoring case, spaces and punctuation)",
                    format!("merged into `{kept}`"),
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
        for v in &x.vehicle_models {
            let brand = self.text("SET-VMOD.DAT", v.rec, "brand", &v.brand);
            let model = self.text("SET-VMOD.DAT", v.rec, "model", &v.model);
            if is_generic_brand(&name_key(&brand)) {
                self.issue(
                    Severity::Info,
                    "SET-VMOD.DAT",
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
                    "SET-VMOD.DAT",
                    Some(v.rec),
                    "brand",
                    format!("{brand} / {model}"),
                    "vehicle model without a brand or a model name",
                    "record skipped",
                );
                continue;
            }
            self.add_brand(brand.clone());
            self.add_model(&brand, model);
        }
    }

    fn items(&mut self, x: &Extract) {
        let supplier_codes = self.supplier_codes.clone();
        let mut seen_codes: BTreeMap<String, i64> = BTreeMap::new();
        let mut new_categories_reported: BTreeSet<String> = BTreeSet::new();

        for s in &x.stock {
            let file = "STOCK.DAT";
            let Some(code) = self.code(file, s.rec, "item_code", &s.item_code, CodeKind::Item)
            else {
                continue;
            };
            if let Some(first) = seen_codes.get(&code) {
                self.issue(
                    Severity::Error,
                    file,
                    Some(s.rec),
                    "item_code",
                    &code,
                    format!("duplicate item code (record {first} has the same code)"),
                    "record skipped; review both records",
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
            }
            let part_no = self.text(file, s.rec, "part_no", &s.part_no);
            if part_no.is_empty() {
                self.issue(
                    Severity::Info,
                    file,
                    Some(s.rec),
                    "part_no",
                    &code,
                    "part number is blank",
                    "left blank",
                );
            }

            let make = self.text(file, s.rec, "make", &s.make);
            let make = (!make.is_empty()).then_some(make);
            if let Some(make) = &make {
                let key = name_key(make);
                if !self.make_keys.contains(&key) {
                    self.issue(
                        Severity::Info,
                        file,
                        Some(s.rec),
                        "make",
                        make.clone(),
                        "make not in any list: created from the item",
                        "created",
                    );
                }
                self.add_make(make.clone());
            }

            let category_key =
                self.item_category(s.rec, &code, &s.category, &mut new_categories_reported);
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

    /// Category of an item. Unknown categories are created; blank ones go to
    /// [`UNCATEGORISED`]. Each new value is reported once.
    fn item_category(
        &mut self,
        rec: i64,
        code: &str,
        raw: &str,
        reported: &mut BTreeSet<String>,
    ) -> String {
        let cleaned = self.text("STOCK.DAT", rec, "category", raw);
        if cleaned.is_empty() {
            self.issue(
                Severity::Warning,
                "STOCK.DAT",
                Some(rec),
                "category",
                code,
                "category is blank",
                format!("placed in {UNCATEGORISED}"),
            );
            return self.ensure_category(UNCATEGORISED.to_string(), rec);
        }
        let key = name_key(&cleaned);
        if !self.category_index.contains_key(&key) && reported.insert(key.clone()) {
            self.issue(
                Severity::Warning,
                "STOCK.DAT",
                Some(rec),
                "category",
                cleaned.clone(),
                "category is not in the category list: created from the item",
                "created; check the spelling against the category list",
            );
        }
        self.ensure_category(cleaned, rec)
    }

    fn ensure_category(&mut self, name: String, _rec: i64) -> String {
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
            if !model.is_empty() && !brand.is_empty() {
                // A generic brand with a model: treated as universal, nothing more.
            } else if brand.is_empty() && !model.is_empty() {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(s.rec),
                    "vehicle_model",
                    code,
                    "vehicle model without a brand",
                    "item made universal",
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
        }
        self.add_model(&brand, model.clone());
        vec![FitmentPlan {
            brand: Some(brand_name),
            model: Some(model),
            universal: false,
        }]
    }

    /// A legacy money value to cents. Blank or negative values are reported.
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
            supplier,
            format!("supplier code of item {code} is not in the supplier master"),
            "preferred supplier left blank",
        );
        None
    }

    fn opening_items(&mut self, x: &Extract) {
        let periods: Periods = self.customer_codes.clone();
        for row in &x.customer_outstanding {
            let file = "AR-OS.DAT";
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
                    raw_code,
                    "open item has no balance",
                    "not imported",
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

            if !periods.contains_key(&code) {
                self.open_skipped_total += amount;
                self.ar_open_skipped += 1;
                self.issue(
                    Severity::Error,
                    file,
                    Some(row.rec),
                    "customer_code",
                    code,
                    format!(
                        "customer not in the customer master: open balance {} not imported",
                        money_text(amount)
                    ),
                    "not imported: add the customer, then enter the item by hand",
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

    fn cheques(&mut self, x: &Extract) {
        for c in &x.postdated_cheques {
            let file = "PD-CQ.DAT";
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
                    continue;
                }
            };
            self.pdc_legacy_total += amount;
            let skip = |b: &mut Self, field: &'static str, value: String, problem: &str| {
                b.issue(
                    Severity::Error,
                    file,
                    Some(rec),
                    field,
                    value,
                    problem,
                    "not imported: enter from the physical cheque",
                );
            };
            if c.status.trim() != "P" {
                skip(
                    self,
                    "status",
                    c.status.trim().to_string(),
                    "cheque is not pending",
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
                continue;
            };
            if !self.customer_codes.contains_key(&customer) {
                skip(
                    self,
                    "customer_code",
                    customer,
                    "customer not in the customer master",
                );
                continue;
            }
            let Some(due) = legacy_date(&c.due_date) else {
                skip(
                    self,
                    "due_date",
                    c.due_date.trim().to_string(),
                    "due date is not a valid date",
                );
                continue;
            };
            let bank_text = clean_text(&c.bank);
            if bank_text.is_empty() {
                skip(self, "bank", String::new(), "bank is blank");
                continue;
            }
            let (bank, branch) = split_bank(&bank_text);
            let cheque_no = clean_text(&c.cheque_no);
            if !cheque_no.chars().any(|ch| ch.is_ascii_digit()) || cheque_no == "0" {
                skip(
                    self,
                    "mode",
                    cheque_no.clone(),
                    "cheque number is not recorded",
                );
                continue;
            }
            if cheque_no.chars().count() > 20 {
                skip(
                    self,
                    "mode",
                    cheque_no,
                    "cheque number is longer than 20 characters",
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

    fn supplier_balances(&mut self, x: &Extract) {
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
            let raw = row.supplier_code.trim().to_string();
            let code = match normalise_code(&raw, CodeKind::Supplier) {
                Code::Valid { value, .. } => value,
                Code::Invalid(_) => raw,
            };
            let entry = self
                .supplier_balances
                .entry(code.clone())
                .or_insert((0, 0, false));
            entry.0 += 1;
            entry.1 += -amount;
            entry.2 = self.supplier_codes.contains(&code);
            if !self.supplier_codes.contains(&code) && entry.0 == 1 {
                self.issue(
                    Severity::Warning,
                    file,
                    Some(row.rec),
                    "supplier_code",
                    code,
                    "open supplier balance but the supplier is not in the supplier master",
                    "listed in the report only; add the supplier and confirm the balance",
                );
            }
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

        let supplier_balances = self
            .supplier_balances
            .into_iter()
            .map(|(code, (open_items, owed, _matched))| {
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

        table_counts.insert("items_imported".into(), self.items.len() as i64);

        Plan {
            company_name: company_name.to_string(),
            opening_date: self.today.format(),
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
            reference_reps: self.reference_reps,
            issues: self.issues,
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
