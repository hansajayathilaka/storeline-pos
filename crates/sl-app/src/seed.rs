//! The master-data seed fixture (backend plan §5): its model, validation and the
//! reconciliation report of an import.
//!
//! This module is pure. Writing the rows is `sl-infra-sqlite::seed`. The file is
//! produced by `ui/scripts/export-seed.ts` and described by
//! `fixtures/seed/schema.json`.

use serde::{Deserialize, Serialize};
use sl_domain::auth::SecretPolicy;
use sl_domain::barcode::{ean13_check_digit, normalise_barcode};
use sl_domain::code::{BusinessCode, CodeKind, name_key};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT: &str = "storeline-seed";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SeedFile {
    pub format: String,
    pub version: u32,
    pub generated_from: String,
    pub company: Company,
    pub categories: Vec<Category>,
    pub makes: Vec<String>,
    pub vehicle_brands: Vec<String>,
    pub vehicle_models: Vec<VehicleModel>,
    pub countries: Vec<String>,
    pub units: Vec<Unit>,
    pub banks: Vec<Bank>,
    pub suppliers: Vec<Supplier>,
    pub customers: Vec<Customer>,
    pub mechanics: Vec<Mechanic>,
    pub items: Vec<Item>,
    pub demo_users: Vec<DemoUser>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Company {
    pub name: String,
    pub proprietor: String,
    pub address1: String,
    pub address2: String,
    pub address3: String,
    pub phone1: String,
    pub phone2: String,
    pub email: String,
    pub br_no: String,
    pub tax_reg_no: String,
    pub tagline: String,
    pub footer: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Category {
    pub short_code: String,
    pub name: String,
    pub default_margin_bp: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum VehicleType {
    M,
    T,
}

impl VehicleType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::M => "M",
            Self::T => "T",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleModel {
    pub brand: String,
    pub name: String,
    pub short_code: String,
    pub vehicle_type: VehicleType,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub code: String,
    pub name: String,
    pub allows_decimal: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bank {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Supplier {
    pub code: String,
    pub name: String,
    pub short_name: String,
    pub city: String,
    pub mobile: String,
    pub terms_days: i64,
    pub is_active: bool,
    /// Optional (format v1, added with the master import): may be left out.
    #[serde(default)]
    pub address1: String,
    #[serde(default)]
    pub address2: String,
    #[serde(default)]
    pub address3: String,
    #[serde(default)]
    pub phone: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CustomerGroup {
    Retail,
    Mechanic,
    Trade,
    Other,
}

impl CustomerGroup {
    /// `customer_groups.code`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Retail => "RETAIL",
            Self::Mechanic => "MECHANIC",
            Self::Trade => "TRADE",
            Self::Other => "OTHER",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Customer {
    pub code: String,
    pub name: String,
    pub address1: String,
    pub address2: String,
    pub address3: String,
    pub city: String,
    pub mobile: String,
    pub phone: String,
    pub group: CustomerGroup,
    pub credit_limit: i64,
    pub credit_days: i64,
    pub on_hold: bool,
    pub is_active: bool,
    /// Optional (format v1, added with the master import): may be left out.
    #[serde(default)]
    pub contact_person: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Mechanic {
    pub code: String,
    pub name: String,
    pub garage_name: String,
    pub mobile: String,
    pub commission_rate_bp: i32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fitment {
    #[serde(default)]
    pub universal: bool,
    #[serde(default)]
    pub brand: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub code: String,
    pub part_no: String,
    pub description: String,
    /// Category short code.
    pub category: String,
    pub make: Option<String>,
    /// Unit code.
    pub unit: String,
    pub is_stock: bool,
    pub bin_location: String,
    pub selling_price: i64,
    pub min_price: Option<i64>,
    pub last_cost: i64,
    pub margin_bp: i64,
    pub last_supplier_discount_bp: i64,
    pub reorder_level: i64,
    pub reorder_qty: i64,
    /// Supplier code.
    pub preferred_supplier: Option<String>,
    pub barcodes: Vec<String>,
    pub fitments: Vec<Fitment>,
    /// Item codes.
    pub equivalents: Vec<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum DemoRole {
    Owner,
    Manager,
    Cashier,
    Storekeeper,
    Accountant,
}

impl DemoRole {
    /// `roles.code`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Owner => "OWNER",
            Self::Manager => "MANAGER",
            Self::Cashier => "CASHIER",
            Self::Storekeeper => "STOREKEEPER",
            Self::Accountant => "ACCOUNTANT",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DemoUser {
    pub code: String,
    pub full_name: String,
    pub role: DemoRole,
    pub pin: String,
}

/// Which parts of the fixture are imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeedProfile {
    /// Master data only.
    #[default]
    Base,
    /// Master data and the demo users (needs explicit permission).
    Demo,
}

/// Reconciliation of one entity: every file row lands in exactly one outcome.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntityCount {
    pub entity: &'static str,
    pub file: u64,
    pub inserted: u64,
    pub updated: u64,
    pub unchanged: u64,
    pub rejected: u64,
}

/// The result of an import (or of a dry run).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedReport {
    pub rows: Vec<EntityCount>,
    /// One line per rejected row.
    pub issues: Vec<String>,
    pub dry_run: bool,
}

impl SeedReport {
    pub fn count(&self, entity: &str) -> Option<&EntityCount> {
        self.rows.iter().find(|r| r.entity == entity)
    }
}

/// Parse and validate a fixture. Nothing may be written unless this succeeds.
///
/// Returns every validation problem found. A syntax or shape error (unknown
/// field, wrong type) stops the parser, so only the first one of those is
/// reported.
pub fn parse(bytes: &[u8]) -> Result<SeedFile, Vec<String>> {
    let file: SeedFile = serde_json::from_slice(bytes).map_err(|e| vec![e.to_string()])?;
    let errors = validate(&file);
    if errors.is_empty() {
        Ok(file)
    } else {
        Err(errors)
    }
}

/// Collects problems so that one run reports all of them.
#[derive(Default)]
struct Checks {
    errors: Vec<String>,
}

impl Checks {
    fn require(&mut self, ok: bool, message: impl FnOnce() -> String) {
        if !ok {
            self.errors.push(message());
        }
    }

    fn text(&mut self, what: &str, value: &str) {
        self.require(!value.trim().is_empty(), || format!("{what} is empty"));
    }

    /// A business code that is already in its stored (normalised) form.
    fn code(&mut self, kind: CodeKind, what: &str, value: &str) {
        let ok = BusinessCode::parse(kind, value).is_ok_and(|c| c.as_str() == value);
        self.require(ok, || format!("{what} `{value}` is not a valid code"));
    }

    fn non_negative(&mut self, what: &str, value: i64) {
        self.require(value >= 0, || format!("{what} is negative ({value})"));
    }

    /// Collect the keys of a list, reporting duplicates.
    fn unique<'a>(
        &mut self,
        what: &str,
        keys: impl IntoIterator<Item = &'a str>,
        normalise: fn(&str) -> String,
    ) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        for key in keys {
            self.require(seen.insert(normalise(key)), || {
                format!("duplicate {what} `{key}`")
            });
        }
        seen
    }
}

fn exact(s: &str) -> String {
    s.to_string()
}

/// Every problem in a parsed fixture (empty when it can be imported).
pub fn validate(file: &SeedFile) -> Vec<String> {
    let mut c = Checks::default();
    c.require(file.format == FORMAT, || {
        format!("format `{}` is not `{FORMAT}`", file.format)
    });
    c.require(file.version == VERSION, || {
        format!("version {} is not supported", file.version)
    });
    c.text("company.name", &file.company.name);

    let categories = c.unique(
        "category short_code",
        file.categories.iter().map(|x| x.short_code.as_str()),
        exact,
    );
    c.unique(
        "category name",
        file.categories.iter().map(|x| x.name.as_str()),
        name_key,
    );
    for x in &file.categories {
        c.code(CodeKind::General, "category short_code", &x.short_code);
        c.text("category name", &x.name);
        c.non_negative("category default_margin_bp", x.default_margin_bp.into());
    }

    let makes = c.unique("make", file.makes.iter().map(String::as_str), name_key);
    let brands = c.unique(
        "vehicle brand",
        file.vehicle_brands.iter().map(String::as_str),
        name_key,
    );
    c.unique(
        "country",
        file.countries.iter().map(String::as_str),
        name_key,
    );
    for name in file.makes.iter().chain(&file.vehicle_brands) {
        c.text("make or vehicle brand", name);
    }
    for name in &file.countries {
        c.text("country", name);
    }

    let mut models = BTreeSet::new();
    for m in &file.vehicle_models {
        c.require(brands.contains(&name_key(&m.brand)), || {
            format!("vehicle model `{}`: unknown brand `{}`", m.name, m.brand)
        });
        c.require(
            models.insert((name_key(&m.brand), name_key(&m.name))),
            || format!("duplicate vehicle model `{} {}`", m.brand, m.name),
        );
        c.text("vehicle model name", &m.name);
    }

    c.unique("unit", file.units.iter().map(|x| x.code.as_str()), exact);
    let units: BTreeMap<&str, bool> = file
        .units
        .iter()
        .map(|u| (u.code.as_str(), u.allows_decimal))
        .collect();
    c.unique("bank", file.banks.iter().map(|x| x.code.as_str()), exact);
    for b in &file.banks {
        c.code(CodeKind::General, "bank code", &b.code);
        c.text("bank name", &b.name);
    }

    let suppliers = c.unique(
        "supplier code",
        file.suppliers.iter().map(|x| x.code.as_str()),
        exact,
    );
    for s in &file.suppliers {
        c.code(CodeKind::Supplier, "supplier code", &s.code);
        c.text("supplier name", &s.name);
        c.non_negative("supplier terms_days", s.terms_days);
    }

    c.unique(
        "customer code",
        file.customers.iter().map(|x| x.code.as_str()),
        exact,
    );
    for x in &file.customers {
        c.code(CodeKind::Customer, "customer code", &x.code);
        c.text("customer name", &x.name);
        c.non_negative("customer credit_limit", x.credit_limit);
        c.non_negative("customer credit_days", x.credit_days);
    }

    c.unique(
        "mechanic code",
        file.mechanics.iter().map(|x| x.code.as_str()),
        exact,
    );
    for m in &file.mechanics {
        c.code(CodeKind::Mechanic, "mechanic code", &m.code);
        c.text("mechanic name", &m.name);
        c.require((0..=10_000).contains(&m.commission_rate_bp), || {
            format!("mechanic {}: commission_rate_bp out of range", m.code)
        });
    }

    let item_codes = c.unique(
        "item code",
        file.items.iter().map(|x| x.code.as_str()),
        exact,
    );
    c.unique(
        "barcode",
        file.items
            .iter()
            .flat_map(|i| i.barcodes.iter().map(String::as_str)),
        normalise_barcode,
    );
    for i in &file.items {
        let at = format!("item {}", i.code);
        c.code(CodeKind::Item, "item code", &i.code);
        c.text(&format!("{at} description"), &i.description);
        c.require(i.description.chars().count() <= 80, || {
            format!("{at}: description is longer than 80 characters")
        });
        c.require(categories.contains(&i.category), || {
            format!("{at}: unknown category `{}`", i.category)
        });
        if let Some(make) = &i.make {
            c.require(makes.contains(&name_key(make)), || {
                format!("{at}: unknown make `{make}`")
            });
        }
        match units.get(i.unit.as_str()) {
            None => c.require(false, || format!("{at}: unknown unit `{}`", i.unit)),
            Some(false) => c.require(
                i.reorder_level % 1000 == 0 && i.reorder_qty % 1000 == 0,
                || format!("{at}: decimal quantity for a whole unit"),
            ),
            Some(true) => {}
        }
        if let Some(supplier) = &i.preferred_supplier {
            c.require(suppliers.contains(supplier), || {
                format!("{at}: unknown supplier `{supplier}`")
            });
        }
        for (field, value) in [
            ("selling_price", i.selling_price),
            ("last_cost", i.last_cost),
            ("reorder_level", i.reorder_level),
            ("reorder_qty", i.reorder_qty),
            ("last_supplier_discount_bp", i.last_supplier_discount_bp),
        ] {
            c.non_negative(&format!("{at} {field}"), value);
        }
        if let Some(min) = i.min_price {
            c.require((0..=i.selling_price).contains(&min), || {
                format!("{at}: min_price must be between 0 and selling_price")
            });
        }
        for barcode in &i.barcodes {
            c.require(barcode_is_valid(barcode), || {
                format!("{at}: barcode `{barcode}` is not valid")
            });
        }
        for f in &i.fitments {
            match (f.universal, &f.brand, &f.model) {
                (true, None, None) => {}
                (false, Some(brand), model) => {
                    c.require(brands.contains(&name_key(brand)), || {
                        format!("{at}: unknown vehicle brand `{brand}`")
                    });
                    if let Some(model) = model {
                        c.require(models.contains(&(name_key(brand), name_key(model))), || {
                            format!("{at}: unknown vehicle model `{brand} {model}`")
                        });
                    }
                }
                _ => c.require(false, || {
                    format!("{at}: a fitment is either universal or names a brand")
                }),
            }
        }
        for other in &i.equivalents {
            c.require(other != &i.code && item_codes.contains(other), || {
                format!("{at}: unknown equivalent `{other}`")
            });
        }
    }

    c.unique(
        "demo user code",
        file.demo_users.iter().map(|x| x.code.as_str()),
        exact,
    );
    for u in &file.demo_users {
        c.code(CodeKind::User, "demo user code", &u.code);
        c.text("demo user full_name", &u.full_name);
        c.require(SecretPolicy::validate_pin(&u.pin, &u.code).is_ok(), || {
            format!("demo user {}: PIN breaks the PIN policy", u.code)
        });
    }

    c.errors
}

/// Printable ASCII; a 13-digit code must carry a correct EAN-13 check digit.
fn barcode_is_valid(code: &str) -> bool {
    if code.is_empty() || !code.bytes().all(|b| b.is_ascii_graphic()) {
        return false;
    }
    let digits: Vec<u8> = code
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    if code.len() == 13 && digits.len() == 13 {
        return ean13_check_digit(&digits[..12]) == digits[12];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const FIXTURE: &str = include_str!("../../../fixtures/seed/storeline-seed.v1.json");
    const SCHEMA: &str = include_str!("../../../fixtures/seed/schema.json");

    fn fixture_value() -> Value {
        serde_json::from_str(FIXTURE).unwrap()
    }

    fn errors_of(value: &Value) -> Vec<String> {
        parse(value.to_string().as_bytes()).unwrap_err()
    }

    #[test]
    fn committed_fixture_is_valid() {
        let file = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(file.items.len(), 120);
        assert_eq!(file.customers.len(), 25);
        assert_eq!(file.suppliers.len(), 15);
        assert_eq!(file.mechanics.len(), 8);
        assert_eq!(file.categories.len(), 17);
        assert_eq!(file.makes.len(), 16);
        assert_eq!(file.vehicle_brands.len(), 4);
        assert_eq!(file.vehicle_models.len(), 13);
        assert_eq!(file.units.len(), 7);
        assert_eq!(file.banks.len(), 8);
    }

    #[test]
    fn committed_fixture_holds_fictional_phone_numbers_only() {
        let file = parse(FIXTURE.as_bytes()).unwrap();
        let phones = [&file.company.phone1, &file.company.phone2]
            .into_iter()
            .chain(file.suppliers.iter().map(|s| &s.mobile))
            .chain(file.customers.iter().flat_map(|c| [&c.mobile, &c.phone]))
            .chain(file.mechanics.iter().map(|m| &m.mobile));
        for phone in phones.filter(|p| !p.is_empty()) {
            let parts: Vec<&str> = phone.split(' ').collect();
            assert!(
                parts.len() == 3 && parts[0].starts_with('0') && parts[1] == "555",
                "{phone}"
            );
        }
    }

    #[test]
    fn unknown_field_is_refused() {
        let mut value = fixture_value();
        value["items"][0]["surprise"] = json!(1);
        assert!(errors_of(&value)[0].contains("surprise"));
    }

    #[test]
    fn every_problem_is_reported() {
        let mut value = fixture_value();
        value["items"][0]["category"] = json!("NOPE");
        value["items"][1]["unit"] = json!("BOX");
        value["customers"][0]["code"] = json!("lower");
        value["suppliers"][1]["code"] = json!("S001");
        value["items"][2]["barcodes"] = json!(["4791000000001"]);
        let errors = errors_of(&value).join("\n");
        for needle in [
            "unknown category `NOPE`",
            "unknown unit `BOX`",
            "`lower` is not a valid code",
            "duplicate supplier code `S001`",
            "barcode `4791000000001` is not valid",
        ] {
            assert!(errors.contains(needle), "{needle} missing in:\n{errors}");
        }
    }

    /// `schema.json` and the serde model must name the same fields.
    #[test]
    fn schema_lists_every_fixture_field() {
        fn walk(schema: &Value, root: &Value, value: &Value, path: &str) {
            if let Some(name) = schema.get("$ref").and_then(Value::as_str) {
                let def = root
                    .pointer(name.trim_start_matches('#'))
                    .unwrap_or_else(|| panic!("{name}"));
                return walk(def, root, value, path);
            }
            match value {
                Value::Object(map) => {
                    let props = schema["properties"]
                        .as_object()
                        .unwrap_or_else(|| panic!("{path}: no properties"));
                    assert_eq!(schema["additionalProperties"], json!(false), "{path}");
                    for (key, child) in map {
                        let sub = props
                            .get(key)
                            .unwrap_or_else(|| panic!("{path}.{key} is not in the schema"));
                        walk(sub, root, child, &format!("{path}.{key}"));
                    }
                    for key in schema["required"].as_array().into_iter().flatten() {
                        let key = key.as_str().unwrap();
                        assert!(map.contains_key(key), "{path}.{key} is required");
                    }
                }
                Value::Array(list) => {
                    for child in list {
                        walk(&schema["items"], root, child, &format!("{path}[]"));
                    }
                }
                _ => {}
            }
        }
        let schema: Value = serde_json::from_str(SCHEMA).unwrap();
        walk(&schema, &schema, &fixture_value(), "$");
    }
}
