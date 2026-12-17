//! Legacy master-data package (`sl-cli export-masters`): the masters of the legacy
//! extract as a Storeline seed file (`storeline-seed` v1), importable from the app's
//! Master import screen (owner only).
//!
//! The package holds masters only: categories, makes, vehicle brands and models,
//! countries, units, banks, suppliers, customers, mechanics, items with their
//! fitments and equivalents. No invoices, sales, GRNs, stock movements, open balances
//! or cheques (owner decision D5).
//!
//! The conversion is pure: it takes the [`Plan`] that [`super::plan::build`] makes
//! from the read-only extract. Values that the Storeline format cannot hold as they
//! are (a description longer than 80 characters, a negative price, a quantity that is
//! not whole for a whole unit, a fitment naming an unknown vehicle) are adjusted and
//! listed in [`ExportSummary::adjustments`]. A row is left out only when it cannot be
//! made valid at all, and is listed in [`ExportSummary::dropped`]. The finished file
//! is checked with `sl_app::seed::validate`, which must report nothing.

use crate::import::plan::Plan;
use sl_app::seed::{
    Bank, Category, Company, Customer, CustomerGroup, Fitment, Item, Mechanic, SeedFile, Supplier,
    Unit, VehicleModel, VehicleType,
};
use sl_domain::code::name_key;
use std::collections::{BTreeMap, BTreeSet};

/// The company name written into the package unless the caller gives another one.
pub const DEFAULT_COMPANY: &str = "Buddhika Motors";
/// Items carry no unit in the legacy file: pieces, a whole unit (spare parts).
pub const DEFAULT_UNIT: &str = "PCS";
/// Supplier payment terms are not in the legacy supplier master: the app default.
pub const DEFAULT_TERMS_DAYS: i64 = 30;
/// Mechanic commission rates are not in the legacy file; the owner sets them in the app.
pub const DEFAULT_COMMISSION_BP: i32 = 0;

const MAX_DESCRIPTION: usize = 80;
const MAX_CODE: usize = 20;
/// One thousandth of a unit; quantities are stored in thousandths.
const QTY_SCALE: i64 = 1000;

/// The reference lists the legacy file does not carry. The same values the seed
/// fixture uses, so that a new database has the usual units, countries and banks.
pub const DEFAULT_UNITS: &[(&str, &str, bool)] = &[
    ("PCS", "Pieces", false),
    ("SET", "Set", false),
    ("PAIR", "Pair", false),
    ("L", "Litre", true),
    ("M", "Metre", true),
    ("KG", "Kilogram", true),
    ("HR", "Hour", true),
];
pub const DEFAULT_COUNTRIES: &[&str] = &["China", "India", "Japan", "Sri Lanka", "Thailand"];
pub const DEFAULT_BANKS: &[(&str, &str)] = &[
    ("BOC", "Bank of Ceylon"),
    ("PEOPLES", "People's Bank"),
    ("COMBANK", "Commercial Bank of Ceylon"),
    ("HNB", "Hatton National Bank"),
    ("SAMPATH", "Sampath Bank"),
    ("SEYLAN", "Seylan Bank"),
    ("NTB", "Nations Trust Bank"),
    ("DFCC", "DFCC Bank"),
];

/// What the caller tells the export about the package.
#[derive(Debug, Clone, Copy)]
pub struct ExportOptions<'a> {
    pub company_name: &'a str,
    /// Written into the package's `generated_from` (a label, no personal data).
    pub generated_from: &'a str,
}

/// One value changed to fit the format, or one row left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adjustment {
    pub entity: &'static str,
    pub code: String,
    pub change: String,
}

/// The counts and the adjustments of one export.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportSummary {
    /// Rows written, per entity, in package order.
    pub counts: Vec<(&'static str, usize)>,
    /// Values changed to fit the format. The row is in the package.
    pub adjustments: Vec<Adjustment>,
    /// Rows left out. Only true duplicates and rows that cannot be made valid.
    pub dropped: Vec<Adjustment>,
}

impl ExportSummary {
    pub fn count(&self, entity: &str) -> usize {
        self.counts
            .iter()
            .find(|(e, _)| *e == entity)
            .map_or(0, |(_, n)| *n)
    }

    fn adjust(&mut self, entity: &'static str, code: &str, change: impl Into<String>) {
        self.adjustments.push(Adjustment {
            entity,
            code: code.to_string(),
            change: change.into(),
        });
    }

    fn drop_row(&mut self, entity: &'static str, code: &str, reason: impl Into<String>) {
        self.dropped.push(Adjustment {
            entity,
            code: code.to_string(),
            change: reason.into(),
        });
    }
}

/// The package and its summary.
#[derive(Debug, Clone)]
pub struct Export {
    pub file: SeedFile,
    pub summary: ExportSummary,
}

/// Convert a plan into a seed file. `Err` lists what the seed validation still
/// refuses; that is a defect of the conversion, so nothing is returned as a package.
pub fn to_package(plan: &Plan, options: &ExportOptions<'_>) -> Result<Export, Vec<String>> {
    let mut summary = ExportSummary::default();
    let company = Company {
        name: options.company_name.trim().to_string(),
        proprietor: String::new(),
        address1: String::new(),
        address2: String::new(),
        address3: String::new(),
        phone1: String::new(),
        phone2: String::new(),
        email: String::new(),
        br_no: String::new(),
        tax_reg_no: String::new(),
        tagline: String::new(),
        footer: String::new(),
    };

    let categories = categories(plan, &mut summary);
    let category_codes: BTreeMap<String, String> = plan
        .categories
        .iter()
        .map(|c| (c.key.clone(), c.short_code.clone()))
        .collect();
    let makes = names(&plan.makes);
    let brands = names(&plan.brands);
    let vehicle_models = vehicle_models(plan, &mut summary);
    let model_keys: BTreeSet<(String, String)> = vehicle_models
        .iter()
        .map(|m| (name_key(&m.brand), name_key(&m.name)))
        .collect();
    let units: Vec<Unit> = DEFAULT_UNITS
        .iter()
        .map(|(code, name, allows_decimal)| Unit {
            code: (*code).to_string(),
            name: (*name).to_string(),
            allows_decimal: *allows_decimal,
        })
        .collect();
    let countries: Vec<String> = DEFAULT_COUNTRIES.iter().map(|s| (*s).to_string()).collect();
    let banks = banks(plan, &mut summary);

    let suppliers = suppliers(plan, &mut summary);
    let supplier_codes: BTreeSet<&str> = suppliers.iter().map(|s| s.code.as_str()).collect();
    let customers = customers(plan, &mut summary);
    let mechanics = mechanics(plan, &mut summary);

    let makes_by_key: BTreeSet<String> = makes.iter().map(|m| name_key(m)).collect();
    let brand_keys: BTreeSet<String> = brands.iter().map(|b| name_key(b)).collect();
    let refs = Refs {
        category_codes: &category_codes,
        makes: &makes_by_key,
        brands: &brand_keys,
        models: &model_keys,
        suppliers: &supplier_codes,
    };
    let items = items(plan, &mut summary, &refs);

    summary.counts = vec![
        ("company", 1),
        ("categories", categories.len()),
        ("makes", makes.len()),
        ("vehicle_brands", brands.len()),
        ("vehicle_models", vehicle_models.len()),
        ("countries", countries.len()),
        ("units", units.len()),
        ("banks", banks.len()),
        ("suppliers", suppliers.len()),
        ("customers", customers.len()),
        ("mechanics", mechanics.len()),
        ("items", items.len()),
        (
            "fitments",
            items.iter().map(|i| i.fitments.len()).sum::<usize>(),
        ),
        (
            "equivalents",
            items.iter().map(|i| i.equivalents.len()).sum::<usize>(),
        ),
    ];

    let file = SeedFile {
        format: sl_app::seed::FORMAT.to_string(),
        version: sl_app::seed::VERSION,
        generated_from: options.generated_from.to_string(),
        company,
        categories,
        makes,
        vehicle_brands: brands,
        vehicle_models,
        countries,
        units,
        banks,
        suppliers,
        customers,
        mechanics,
        items,
        demo_users: Vec::new(),
    };
    let errors = sl_app::seed::validate(&file);
    if errors.is_empty() {
        Ok(Export { file, summary })
    } else {
        Err(errors)
    }
}

/// The package as compact JSON (UTF-8).
pub fn to_json(file: &SeedFile) -> Result<String, serde_json::Error> {
    serde_json::to_string(file)
}

fn names(list: &[super::plan::NamePlan]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    list.iter()
        .filter(|n| !n.name.trim().is_empty() && seen.insert(name_key(&n.name)))
        .map(|n| n.name.trim().to_string())
        .collect()
}

fn categories(plan: &Plan, summary: &mut ExportSummary) -> Vec<Category> {
    let mut out = Vec::new();
    let mut codes = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for c in &plan.categories {
        let name = c.name.trim();
        if name.is_empty() || !keys.insert(name_key(name)) || !codes.insert(c.short_code.clone()) {
            summary.drop_row("categories", &c.short_code, "duplicate or empty category");
            continue;
        }
        out.push(Category {
            short_code: c.short_code.clone(),
            name: name.to_string(),
            default_margin_bp: 0,
        });
    }
    out
}

fn banks(plan: &Plan, summary: &mut ExportSummary) -> Vec<Bank> {
    let mut out: Vec<Bank> = DEFAULT_BANKS
        .iter()
        .map(|(code, name)| Bank {
            code: (*code).to_string(),
            name: (*name).to_string(),
        })
        .collect();
    let known: BTreeSet<String> = out.iter().map(|b| name_key(&b.name)).collect();
    for b in &plan.banks {
        let name = b.name.trim();
        if name.is_empty() || known.contains(&name_key(name)) {
            continue;
        }
        let code = code_from(name);
        if out.iter().any(|x| x.code == code) {
            summary.drop_row("banks", name, "bank code already used");
            continue;
        }
        summary.adjust("banks", &code, "bank code made from the bank name");
        out.push(Bank {
            code,
            name: name.to_string(),
        });
    }
    out
}

fn vehicle_models(plan: &Plan, summary: &mut ExportSummary) -> Vec<VehicleModel> {
    let brands: BTreeSet<String> = plan.brands.iter().map(|b| name_key(&b.name)).collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for m in &plan.models {
        let name = m.name.trim();
        let key = (name_key(&m.brand), name_key(name));
        if name.is_empty() {
            summary.drop_row("vehicle_models", &m.brand, "model name is empty");
            continue;
        }
        if !brands.contains(&name_key(&m.brand)) {
            summary.drop_row("vehicle_models", name, "brand is not in the brand list");
            continue;
        }
        if !seen.insert(key) {
            continue;
        }
        out.push(VehicleModel {
            brand: m.brand.trim().to_string(),
            name: name.to_string(),
            short_code: truncate(name, MAX_CODE),
            vehicle_type: if m.vehicle_type == "T" {
                VehicleType::T
            } else {
                VehicleType::M
            },
        });
    }
    out
}

fn suppliers(plan: &Plan, summary: &mut ExportSummary) -> Vec<Supplier> {
    let mut out: Vec<Supplier> = Vec::new();
    for s in &plan.suppliers {
        if out.iter().any(|x| x.code == s.code) {
            summary.drop_row("suppliers", &s.code, "duplicate supplier code");
            continue;
        }
        let name = if s.name.trim().is_empty() {
            summary.adjust("suppliers", &s.code, "blank name replaced by the code");
            s.code.clone()
        } else {
            s.name.trim().to_string()
        };
        out.push(Supplier {
            code: s.code.clone(),
            short_name: truncate(s.short_name.trim(), MAX_CODE),
            name,
            city: String::new(),
            mobile: s.mobile.trim().to_string(),
            terms_days: DEFAULT_TERMS_DAYS,
            is_active: true,
            address1: s.address1.trim().to_string(),
            address2: s.address2.trim().to_string(),
            address3: s.address3.trim().to_string(),
            phone: s.phone.trim().to_string(),
        });
    }
    out
}

fn customers(plan: &Plan, summary: &mut ExportSummary) -> Vec<Customer> {
    let mut out: Vec<Customer> = Vec::new();
    for c in &plan.customers {
        if out.iter().any(|x| x.code == c.code) {
            summary.drop_row("customers", &c.code, "duplicate customer code");
            continue;
        }
        let name = if c.name.trim().is_empty() {
            summary.adjust("customers", &c.code, "blank name replaced by the code");
            c.code.clone()
        } else {
            c.name.trim().to_string()
        };
        let credit_limit = clamp_zero(
            "customers",
            &c.code,
            "credit limit",
            c.credit_limit,
            summary,
        );
        let credit_days = match c.period_days {
            Some(days) if days > 0 => days,
            _ => 0,
        };
        out.push(Customer {
            code: c.code.clone(),
            name,
            address1: c.address1.trim().to_string(),
            address2: c.address2.trim().to_string(),
            address3: c.address3.trim().to_string(),
            city: String::new(),
            mobile: c.mobile.trim().to_string(),
            phone: c.phone.trim().to_string(),
            group: CustomerGroup::Retail,
            credit_limit,
            credit_days,
            on_hold: false,
            is_active: true,
            contact_person: c.contact_person.trim().to_string(),
            email: c.email.trim().to_string(),
        });
    }
    out
}

fn mechanics(plan: &Plan, summary: &mut ExportSummary) -> Vec<Mechanic> {
    let mut out: Vec<Mechanic> = Vec::new();
    for m in &plan.mechanics {
        if out.iter().any(|x| x.code == m.code) {
            summary.drop_row("mechanics", &m.code, "duplicate mechanic code");
            continue;
        }
        let name = if m.name.trim().is_empty() {
            summary.adjust("mechanics", &m.code, "blank name replaced by the code");
            m.code.clone()
        } else {
            m.name.trim().to_string()
        };
        out.push(Mechanic {
            code: m.code.clone(),
            name,
            garage_name: String::new(),
            mobile: String::new(),
            commission_rate_bp: DEFAULT_COMMISSION_BP,
            is_active: m.is_active,
        });
    }
    out
}

/// The lists an item refers to.
struct Refs<'a> {
    /// Category key (`name_key`) to short code.
    category_codes: &'a BTreeMap<String, String>,
    makes: &'a BTreeSet<String>,
    brands: &'a BTreeSet<String>,
    models: &'a BTreeSet<(String, String)>,
    suppliers: &'a BTreeSet<&'a str>,
}

fn items(plan: &Plan, summary: &mut ExportSummary, refs: &Refs<'_>) -> Vec<Item> {
    let Refs {
        category_codes,
        makes,
        brands,
        models,
        suppliers,
    } = *refs;
    let mut out: Vec<Item> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for i in &plan.items {
        let code = i.code.clone();
        if index.contains_key(&code) {
            summary.drop_row("items", &code, "duplicate item code");
            continue;
        }
        let Some(category) = category_codes.get(&i.category_key) else {
            summary.drop_row("items", &code, "category is not in the category list");
            continue;
        };
        let description = description_of(i, summary);
        let make = match &i.make {
            Some(make) if makes.contains(&name_key(make)) => Some(make.trim().to_string()),
            Some(make) if !make.trim().is_empty() => {
                summary.adjust(
                    "items",
                    &code,
                    format!("make `{make}` not in the make list"),
                );
                None
            }
            _ => None,
        };
        let reorder_level = whole_units(&code, i.reorder_level, summary);
        let supplier = i
            .preferred_supplier
            .as_deref()
            .filter(|s| suppliers.contains(s))
            .map(str::to_string);
        if i.preferred_supplier.is_some() && supplier.is_none() {
            summary.adjust(
                "items",
                &code,
                "preferred supplier not in the supplier list",
            );
        }
        let fitments = fitments(i, &code, summary, brands, models);
        index.insert(code.clone(), out.len());
        out.push(Item {
            code,
            part_no: i.part_no.trim().to_string(),
            description,
            category: category.clone(),
            make,
            unit: DEFAULT_UNIT.to_string(),
            is_stock: true,
            bin_location: truncate(i.bin_location.trim(), 40),
            selling_price: clamp_zero("items", &i.code, "selling price", i.selling_price, summary),
            min_price: None,
            last_cost: clamp_zero("items", &i.code, "last cost", i.last_cost, summary),
            margin_bp: i.margin_bp,
            last_supplier_discount_bp: clamp_zero(
                "items",
                &i.code,
                "supplier discount",
                i.discount_bp,
                summary,
            ),
            reorder_level,
            reorder_qty: 0,
            preferred_supplier: supplier,
            barcodes: Vec::new(),
            fitments,
            equivalents: Vec::new(),
            is_active: i.is_active,
        });
    }

    // Equivalents: each pair once, on the first item of the pair.
    let codes: BTreeSet<String> = out.iter().map(|i| i.code.clone()).collect();
    for (a, b) in &plan.equivalents {
        if a == b || !codes.contains(a) || !codes.contains(b) {
            continue;
        }
        let at = index[a];
        if !out[at].equivalents.contains(b) {
            out[at].equivalents.push(b.clone());
        }
    }
    out
}

/// The description, cut to 80 characters; a blank one takes the part number or code.
fn description_of(item: &super::plan::ItemPlan, summary: &mut ExportSummary) -> String {
    let text = item.description.trim();
    let text = if text.is_empty() {
        let fallback = if item.part_no.trim().is_empty() {
            item.code.clone()
        } else {
            item.part_no.trim().to_string()
        };
        summary.adjust("items", &item.code, "blank description replaced");
        fallback
    } else {
        text.to_string()
    };
    if text.chars().count() > MAX_DESCRIPTION {
        summary.adjust("items", &item.code, "description cut to 80 characters");
        truncate(&text, MAX_DESCRIPTION)
    } else {
        text
    }
}

/// The fitments the format can hold. A brand that is not in the list is dropped, and
/// a model that is not under its brand is kept as a brand-only fitment.
fn fitments(
    item: &super::plan::ItemPlan,
    code: &str,
    summary: &mut ExportSummary,
    brands: &BTreeSet<String>,
    models: &BTreeSet<(String, String)>,
) -> Vec<Fitment> {
    let mut out: Vec<Fitment> = Vec::new();
    for f in &item.fitments {
        let fitment = if f.universal {
            Fitment {
                universal: true,
                brand: None,
                model: None,
            }
        } else if let Some(brand) = f.brand.as_deref().filter(|b| brands.contains(&name_key(b))) {
            let model = f
                .model
                .clone()
                .filter(|m| models.contains(&(name_key(brand), name_key(m))));
            if f.model.is_some() && model.is_none() {
                summary.adjust(
                    "items",
                    code,
                    "fitment model not in the model list; brand kept",
                );
            }
            Fitment {
                universal: false,
                brand: Some(brand.to_string()),
                model,
            }
        } else {
            summary.adjust(
                "items",
                code,
                "fitment brand not in the brand list; dropped",
            );
            continue;
        };
        if !out.iter().any(|x| {
            x.universal == fitment.universal && x.brand == fitment.brand && x.model == fitment.model
        }) {
            out.push(fitment);
        }
    }
    out
}

/// Quantities are thousandths. A whole unit holds whole quantities, so the level is
/// rounded to the nearest whole unit and never below zero.
fn whole_units(code: &str, value: i64, summary: &mut ExportSummary) -> i64 {
    let value = clamp_zero("items", code, "reorder level", value, summary);
    let rounded = (value + QTY_SCALE / 2) / QTY_SCALE * QTY_SCALE;
    if rounded != value {
        summary.adjust("items", code, "reorder level rounded to a whole unit");
    }
    rounded
}

/// Negative amounts are set to zero (reported).
fn clamp_zero(
    entity: &'static str,
    code: &str,
    what: &str,
    value: i64,
    summary: &mut ExportSummary,
) -> i64 {
    if value < 0 {
        summary.adjust(entity, code, format!("{what} below zero set to 0"));
        0
    } else {
        value
    }
}

/// A bank code from its name: upper-case letters and digits, at most 20 characters.
fn code_from(name: &str) -> String {
    let code: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(MAX_CODE)
        .collect();
    code
}

fn truncate(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Summary figures of the plan that the report shows next to the package counts.
pub fn gap_totals(plan: &Plan) -> BTreeMap<(String, String), usize> {
    let mut totals: BTreeMap<(String, String), usize> = BTreeMap::new();
    for g in &plan.gaps {
        *totals
            .entry((g.kind.to_string(), g.outcome.to_string()))
            .or_default() += 1;
    }
    totals
}
