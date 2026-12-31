//! Import of the master-data seed fixture (backend plan §5).
//!
//! The file is parsed and validated before anything is written. All rows are then
//! upserted by business key in one `BEGIN IMMEDIATE` transaction, together with
//! price history, the search index, the `import_runs` row and one audit row. A
//! second run of the same file changes no master row.
//!
//! No stock and no balances are imported (owner decision D5).

use crate::audit::{self, AuditRow};
use crate::db::Db;
use crate::error::{Error, Result};
use crate::{fts, secret};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Params, TransactionBehavior, params_from_iter};
use sha2::{Digest, Sha256};
use sl_app::seed::{self, EntityCount, SeedFile, SeedProfile, SeedReport};
use sl_domain::barcode::{BarcodeKind, classify, normalise_barcode};
use sl_domain::code::name_key;
use sl_infra_backup::now_utc_iso;
use std::collections::{BTreeMap, BTreeSet};

/// The reserved, non-login user that owns seeded rows.
const SYSTEM_USER: i64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error("the seed file is not valid:\n  {}", .0.join("\n  "))]
    Invalid(Vec<String>),
    #[error("the database already holds posted documents or stock movements; seeding is refused")]
    HasPostedDocuments,
    #[error("the demo profile creates users with known PINs; allow demo users explicitly")]
    DemoUsersNotAllowed,
    #[error("could not hash a PIN: {0}")]
    Hash(String),
    #[error(transparent)]
    Db(#[from] Error),
}

impl From<rusqlite::Error> for SeedError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e.into())
    }
}

type SeedResult<T> = std::result::Result<T, SeedError>;

#[derive(Debug, Clone, Copy)]
pub struct SeedOptions<'a> {
    pub profile: SeedProfile,
    pub allow_demo_users: bool,
    /// Do all the work, report it, then roll back.
    pub dry_run: bool,
    /// File name recorded in `import_runs` (not the full path).
    pub source_name: &'a str,
    pub app_version: &'a str,
    /// The user the run is recorded for (`import_runs.user_id`, the audit row).
    pub actor_user_id: i64,
    /// Audit action of the run (`seed.applied` for `sl-cli seed`, `masters.imported` for the UI).
    pub audit_action: &'static str,
    /// Audit client (`sl-cli`, or the UI client).
    pub client: Option<&'a str>,
    /// Keep the company details of an existing profile and take only its name from the file
    /// (the UI import must not blank the address and tax numbers the owner entered).
    pub keep_company_details: bool,
}

/// Validate and import a fixture into a migrated database.
pub fn apply(db: &Db, bytes: &[u8], options: SeedOptions<'_>) -> SeedResult<SeedReport> {
    let file = seed::parse(bytes).map_err(SeedError::Invalid)?;
    let sha256 = sha256_hex(bytes);

    let mut guard = db.writer_lock()?;
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let report = import_on(&tx, &file, &sha256, &options)?;

    // Dropping an uncommitted transaction rolls it back.
    if !options.dry_run {
        tx.commit()?;
    }
    Ok(report)
}

/// The SHA-256 of the file bytes, lower-case hex (`import_runs.source_hashes_json`).
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Import a validated fixture inside the caller's transaction (rule 2: the caller
/// commits or rolls back together with anything else it wrote). Nothing is committed
/// here. The caller must have validated `file` with [`seed::validate`].
pub fn import_on(
    conn: &Connection,
    file: &SeedFile,
    sha256: &str,
    options: &SeedOptions<'_>,
) -> SeedResult<SeedReport> {
    if options.profile == SeedProfile::Demo && !options.allow_demo_users {
        return Err(SeedError::DemoUsersNotAllowed);
    }
    let started_at = now_utc_iso();

    if has_posted_documents(conn)? {
        return Err(SeedError::HasPostedDocuments);
    }

    let mut import = Importer {
        conn,
        now: started_at.clone(),
        keep_company: options.keep_company_details,
        report: SeedReport {
            dry_run: options.dry_run,
            ..SeedReport::default()
        },
    };
    import.company(file)?;
    import.reference_lists(file)?;
    import.suppliers(file)?;
    import.customers(file)?;
    import.mechanics(file)?;
    import.items(file)?;
    if options.profile == SeedProfile::Demo {
        import.demo_users(file)?;
    }
    let report = import.report;

    fts::rebuild(conn)?;
    record_run(conn, &report, options, sha256, &started_at)?;
    Ok(report)
}

/// Whether the database holds a posted document or a stock movement (seeding is refused).
pub(crate) fn has_posted_documents(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sales_invoices WHERE status <> 'DRAFT')
             OR EXISTS (SELECT 1 FROM grns WHERE status <> 'DRAFT')
             OR EXISTS (SELECT 1 FROM stock_movements)",
        [],
        |r| r.get(0),
    )?)
}

fn record_run(
    conn: &Connection,
    report: &SeedReport,
    options: &SeedOptions<'_>,
    sha256: &str,
    started_at: &str,
) -> Result<()> {
    let counts: serde_json::Map<String, serde_json::Value> = report
        .rows
        .iter()
        .map(|r| {
            let value = serde_json::json!({
                "file": r.file,
                "inserted": r.inserted,
                "updated": r.updated,
                "unchanged": r.unchanged,
                "rejected": r.rejected,
            });
            (r.entity.to_string(), value)
        })
        .collect();
    let counts = serde_json::to_string(&counts)?;
    let hashes = serde_json::to_string(&BTreeMap::from([(options.source_name, sha256)]))?;
    let finished_at = now_utc_iso();

    conn.execute(
        "INSERT INTO import_runs
             (started_at, finished_at, source_path, source_hashes_json, mode, counts_json,
              status, user_id)
         VALUES (?1, ?2, ?3, ?4, 'SEED', ?5, 'OK', ?6)",
        rusqlite::params![
            started_at,
            finished_at,
            options.source_name,
            hashes,
            counts,
            options.actor_user_id
        ],
    )?;
    let run_id = conn.last_insert_rowid();
    for issue in &report.issues {
        conn.execute(
            "INSERT INTO import_issues (run_id, severity, file, problem, action)
             VALUES (?1, 'ERROR', ?2, ?3, 'SKIPPED')",
            rusqlite::params![run_id, options.source_name, issue],
        )?;
    }

    audit::insert(
        conn,
        AuditRow {
            at: &finished_at,
            user_id: options.actor_user_id,
            approver_id: None,
            action: options.audit_action,
            entity_type: Some("import_run"),
            entity_id: Some(run_id),
            entity_code: None,
            summary: Some(&format!("master data seeded from {}", options.source_name)),
            diff_json: Some(&counts),
            client: options.client,
            app_version: Some(options.app_version),
        },
    )?;
    Ok(())
}

/// What an upsert did to one row.
enum Change {
    Inserted,
    /// The values before the update, in column order.
    Updated(Vec<Value>),
    Unchanged,
}

/// Column names and the values the fixture wants them to have.
type Columns = Vec<(&'static str, Value)>;

fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

/// Empty text is stored as NULL.
fn optional_text(s: &str) -> Value {
    if s.is_empty() { Value::Null } else { text(s) }
}

fn int(v: i64) -> Value {
    Value::Integer(v)
}

fn flag(v: bool) -> Value {
    Value::Integer(i64::from(v))
}

fn optional_int(v: Option<i64>) -> Value {
    v.map_or(Value::Null, Value::Integer)
}

fn find_id(conn: &Connection, sql: &str, params: impl Params) -> Result<Option<i64>> {
    Ok(conn.query_row(sql, params, |r| r.get(0)).optional()?)
}

struct Importer<'a> {
    conn: &'a Connection,
    now: String,
    keep_company: bool,
    report: SeedReport,
}

impl Importer<'_> {
    fn counter(&mut self, entity: &'static str) -> &mut EntityCount {
        let index = match self.report.rows.iter().position(|r| r.entity == entity) {
            Some(index) => index,
            None => {
                self.report.rows.push(EntityCount {
                    entity,
                    ..EntityCount::default()
                });
                self.report.rows.len() - 1
            }
        };
        &mut self.report.rows[index]
    }

    fn tally(&mut self, entity: &'static str, change: &Change) {
        let count = self.counter(entity);
        count.file += 1;
        match change {
            Change::Inserted => count.inserted += 1,
            Change::Updated(_) => count.updated += 1,
            Change::Unchanged => count.unchanged += 1,
        }
    }

    fn reject(&mut self, entity: &'static str, issue: String) {
        let count = self.counter(entity);
        count.file += 1;
        count.rejected += 1;
        self.report.issues.push(issue);
    }

    /// Insert the row, or update it (bumping `row_version`) only when a value
    /// differs. `table` and the column names are compile-time constants.
    fn upsert(
        &mut self,
        table: &'static str,
        existing: Option<i64>,
        columns: &Columns,
    ) -> Result<(i64, Change)> {
        let names: Vec<&str> = columns.iter().map(|(name, _)| *name).collect();
        let mut values: Vec<Value> = columns.iter().map(|(_, v)| v.clone()).collect();

        let Some(id) = existing else {
            let marks = vec!["?"; names.len() + 2].join(", ");
            let sql = format!(
                "INSERT INTO {table} ({}, created_at, created_by) VALUES ({marks})",
                names.join(", ")
            );
            values.push(text(&self.now));
            values.push(int(SYSTEM_USER));
            self.conn.execute(&sql, params_from_iter(values))?;
            return Ok((self.conn.last_insert_rowid(), Change::Inserted));
        };

        let sql = format!("SELECT {} FROM {table} WHERE id = ?1", names.join(", "));
        let old: Vec<Value> = self
            .conn
            .query_row(&sql, [id], |r| (0..names.len()).map(|i| r.get(i)).collect())?;
        if old == values {
            return Ok((id, Change::Unchanged));
        }
        let assignments: Vec<String> = names.iter().map(|n| format!("{n} = ?")).collect();
        let sql = format!(
            "UPDATE {table} SET {}, updated_at = ?, updated_by = ?, row_version = row_version + 1
             WHERE id = ?",
            assignments.join(", ")
        );
        values.extend([text(&self.now), int(SYSTEM_USER), int(id)]);
        self.conn.execute(&sql, params_from_iter(values))?;
        Ok((id, Change::Updated(old)))
    }

    fn company(&mut self, file: &SeedFile) -> Result<()> {
        let c = &file.company;
        let mut values: Vec<Value> = [
            &c.name,
            &c.proprietor,
            &c.address1,
            &c.address2,
            &c.address3,
            &c.phone1,
            &c.phone2,
            &c.email,
            &c.br_no,
            &c.tax_reg_no,
            &c.tagline,
            &c.footer,
        ]
        .into_iter()
        .map(|s| optional_text(s))
        .collect();

        let old: Option<Vec<Value>> = self
            .conn
            .query_row(
                "SELECT name, proprietor, address1, address2, address3, phone1, phone2, email,
                        br_no, tax_reg_no, tagline, footer
                 FROM company_profile WHERE id = 1",
                [],
                |r| (0..values.len()).map(|i| r.get(i)).collect(),
            )
            .optional()?;
        // UI import: keep every stored detail except the name (see `SeedOptions`).
        if self.keep_company
            && let Some(old) = &old
        {
            for (value, kept) in values.iter_mut().zip(old).skip(1) {
                *value = kept.clone();
            }
        }
        let change = match old {
            None => {
                self.conn.execute(
                    "INSERT INTO company_profile
                         (id, name, proprietor, address1, address2, address3, phone1, phone2,
                          email, br_no, tax_reg_no, tagline, footer)
                     VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params_from_iter(values),
                )?;
                Change::Inserted
            }
            Some(old) if old == values => Change::Unchanged,
            Some(old) => {
                let mut params = values;
                params.extend([text(&self.now), int(SYSTEM_USER)]);
                self.conn.execute(
                    "UPDATE company_profile SET
                         name = ?, proprietor = ?, address1 = ?, address2 = ?, address3 = ?,
                         phone1 = ?, phone2 = ?, email = ?, br_no = ?, tax_reg_no = ?,
                         tagline = ?, footer = ?, updated_at = ?, updated_by = ?,
                         row_version = row_version + 1
                     WHERE id = 1",
                    params_from_iter(params),
                )?;
                Change::Updated(old)
            }
        };
        self.tally("company", &change);
        Ok(())
    }

    fn reference_lists(&mut self, file: &SeedFile) -> Result<()> {
        for x in &file.categories {
            let existing = find_id(
                self.conn,
                "SELECT id FROM categories WHERE short_code = ?1 OR name_key = ?2
                 ORDER BY short_code = ?1 DESC LIMIT 1",
                [&x.short_code, &name_key(&x.name)],
            )?;
            let columns = vec![
                ("short_code", text(&x.short_code)),
                ("name", text(&x.name)),
                ("name_key", text(&name_key(&x.name))),
                ("default_margin_bp", int(x.default_margin_bp.into())),
            ];
            let (_, change) = self.upsert("categories", existing, &columns)?;
            self.tally("categories", &change);
        }

        self.named_list("makes", "makes", &file.makes)?;
        self.named_list("vehicle_brands", "vehicle_brands", &file.vehicle_brands)?;

        for m in &file.vehicle_models {
            let brand = self.brand_id(&m.brand)?;
            let existing = find_id(
                self.conn,
                "SELECT id FROM vehicle_models WHERE brand_id = ?1 AND name_key = ?2",
                rusqlite::params![brand, name_key(&m.name)],
            )?;
            let columns = vec![
                ("brand_id", int(brand)),
                ("name", text(&m.name)),
                ("name_key", text(&name_key(&m.name))),
                ("short_code", text(&m.short_code)),
                ("vehicle_type", text(m.vehicle_type.as_str())),
            ];
            let (_, change) = self.upsert("vehicle_models", existing, &columns)?;
            self.tally("vehicle_models", &change);
        }

        for name in &file.countries {
            let existing = find_id(
                self.conn,
                "SELECT id FROM countries WHERE upper(name) = upper(?1)",
                [name],
            )?;
            let (_, change) = self.upsert("countries", existing, &vec![("name", text(name))])?;
            self.tally("countries", &change);
        }

        for u in &file.units {
            let old: Option<(String, bool)> = self
                .conn
                .query_row(
                    "SELECT name, allows_decimal FROM units WHERE code = ?1",
                    [&u.code],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let change = match &old {
                Some((name, decimal)) if *name == u.name && *decimal == u.allows_decimal => {
                    Change::Unchanged
                }
                _ => {
                    self.conn.execute(
                        "INSERT INTO units (code, name, allows_decimal) VALUES (?1, ?2, ?3)
                         ON CONFLICT (code) DO UPDATE
                         SET name = excluded.name, allows_decimal = excluded.allows_decimal",
                        rusqlite::params![u.code, u.name, u.allows_decimal],
                    )?;
                    if old.is_some() {
                        Change::Updated(Vec::new())
                    } else {
                        Change::Inserted
                    }
                }
            };
            self.tally("units", &change);
        }

        for b in &file.banks {
            let existing = find_id(self.conn, "SELECT id FROM banks WHERE code = ?1", [&b.code])?;
            let columns = vec![("code", text(&b.code)), ("name", text(&b.name))];
            let (_, change) = self.upsert("banks", existing, &columns)?;
            self.tally("banks", &change);
        }
        Ok(())
    }

    /// Lists that hold only a name, matched ignoring case and punctuation.
    fn named_list(
        &mut self,
        entity: &'static str,
        table: &'static str,
        names: &[String],
    ) -> Result<()> {
        for name in names {
            let key = name_key(name);
            let existing = find_id(
                self.conn,
                &format!("SELECT id FROM {table} WHERE name_key = ?1"),
                [&key],
            )?;
            let columns = vec![("name", text(name)), ("name_key", text(&key))];
            let (_, change) = self.upsert(table, existing, &columns)?;
            self.tally(entity, &change);
        }
        Ok(())
    }

    fn brand_id(&self, brand: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT id FROM vehicle_brands WHERE name_key = ?1",
            [name_key(brand)],
            |r| r.get(0),
        )?)
    }

    fn id_by_code(&self, table: &'static str, code: &str) -> Result<Option<i64>> {
        find_id(
            self.conn,
            &format!("SELECT id FROM {table} WHERE code = ?1"),
            [code],
        )
    }

    fn suppliers(&mut self, file: &SeedFile) -> Result<()> {
        for s in &file.suppliers {
            let existing = self.id_by_code("suppliers", &s.code)?;
            let columns = vec![
                ("code", text(&s.code)),
                ("name", text(&s.name)),
                ("short_name", text(&s.short_name)),
                ("city", optional_text(&s.city)),
                ("mobile", optional_text(&s.mobile)),
                ("terms_days", int(s.terms_days)),
                ("is_active", flag(s.is_active)),
                ("address1", optional_text(&s.address1)),
                ("address2", optional_text(&s.address2)),
                ("address3", optional_text(&s.address3)),
                ("phone", optional_text(&s.phone)),
            ];
            let (_, change) = self.upsert("suppliers", existing, &columns)?;
            self.tally("suppliers", &change);
        }
        Ok(())
    }

    /// F10-FR-005: an active customer with a balance or a held cheque (RECEIVED or PDC)
    /// cannot be made inactive, here as in `customers_deactivate`.
    fn customer_must_stay_active(&self, id: i64) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM customers WHERE id = ?1 AND is_active = 1)
                AND ((SELECT COALESCE(SUM(amount), 0) FROM ar_entries WHERE customer_id = ?1) <> 0
                     OR EXISTS (SELECT 1 FROM cheques
                                WHERE customer_id = ?1 AND direction = 'IN'
                                  AND status IN ('RECEIVED', 'PDC')))",
            [id],
            |r| r.get(0),
        )?)
    }

    fn customers(&mut self, file: &SeedFile) -> Result<()> {
        for c in &file.customers {
            let group: i64 = self.conn.query_row(
                "SELECT id FROM customer_groups WHERE code = ?1",
                [c.group.code()],
                |r| r.get(0),
            )?;
            let existing = self.id_by_code("customers", &c.code)?;
            if let Some(id) = existing
                && !c.is_active
                && self.customer_must_stay_active(id)?
            {
                self.reject(
                    "customers",
                    format!(
                        "customer {}: cannot be made inactive with a balance or a cheque not deposited yet; the row was skipped",
                        c.code
                    ),
                );
                continue;
            }
            let columns = vec![
                ("code", text(&c.code)),
                ("name", text(&c.name)),
                ("address1", optional_text(&c.address1)),
                ("address2", optional_text(&c.address2)),
                ("address3", optional_text(&c.address3)),
                ("city", optional_text(&c.city)),
                ("mobile", optional_text(&c.mobile)),
                ("phone", optional_text(&c.phone)),
                ("group_id", int(group)),
                ("credit_limit", int(c.credit_limit)),
                ("credit_days", int(c.credit_days)),
                ("on_hold", flag(c.on_hold)),
                ("is_active", flag(c.is_active)),
                ("contact_person", optional_text(&c.contact_person)),
                ("email", optional_text(&c.email)),
            ];
            let (_, change) = self.upsert("customers", existing, &columns)?;
            self.tally("customers", &change);
        }
        Ok(())
    }

    /// One flat scheme per distinct positive rate, with the F15 default base
    /// (net sales) and payable rule (on full payment).
    fn flat_scheme(&self, rate_bp: i32) -> Result<i64> {
        let existing = find_id(
            self.conn,
            "SELECT id FROM commission_schemes
             WHERE type = 'FLAT' AND base = 'SALES' AND include_non_stock = 0
               AND payable_on = 'FULL_PAYMENT' AND default_rate_bp = ?1
             ORDER BY id LIMIT 1",
            [rate_bp],
        )?;
        if let Some(id) = existing {
            return Ok(id);
        }
        let name = format!("Flat {}.{:02}%", rate_bp / 100, rate_bp % 100);
        self.conn.execute(
            "INSERT INTO commission_schemes (name, type, base, payable_on, default_rate_bp)
             VALUES (?1, 'FLAT', 'SALES', 'FULL_PAYMENT', ?2)",
            rusqlite::params![name, rate_bp],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    fn mechanics(&mut self, file: &SeedFile) -> Result<()> {
        let rates: BTreeSet<i32> = file
            .mechanics
            .iter()
            .map(|m| m.commission_rate_bp)
            .filter(|r| *r > 0)
            .collect();
        let mut schemes = BTreeMap::new();
        for rate in rates {
            let before: i64 =
                self.conn
                    .query_row("SELECT count(*) FROM commission_schemes", [], |r| r.get(0))?;
            let id = self.flat_scheme(rate)?;
            let after: i64 =
                self.conn
                    .query_row("SELECT count(*) FROM commission_schemes", [], |r| r.get(0))?;
            let change = if after > before {
                Change::Inserted
            } else {
                Change::Unchanged
            };
            self.tally("commission_schemes", &change);
            schemes.insert(rate, id);
        }

        for m in &file.mechanics {
            let existing = self.id_by_code("mechanics", &m.code)?;
            let columns = vec![
                ("code", text(&m.code)),
                ("name", text(&m.name)),
                ("garage_name", optional_text(&m.garage_name)),
                ("mobile", optional_text(&m.mobile)),
                (
                    "scheme_id",
                    optional_int(schemes.get(&m.commission_rate_bp).copied()),
                ),
                ("is_active", flag(m.is_active)),
            ];
            let (_, change) = self.upsert("mechanics", existing, &columns)?;
            self.tally("mechanics", &change);
        }
        Ok(())
    }

    fn items(&mut self, file: &SeedFile) -> Result<()> {
        let mut ids = BTreeMap::new();
        for item in &file.items {
            let category: i64 = self.conn.query_row(
                "SELECT id FROM categories WHERE short_code = ?1",
                [&item.category],
                |r| r.get(0),
            )?;
            let make = match &item.make {
                Some(make) => find_id(
                    self.conn,
                    "SELECT id FROM makes WHERE name_key = ?1",
                    [name_key(make)],
                )?,
                None => None,
            };
            let supplier = match &item.preferred_supplier {
                Some(code) => self.id_by_code("suppliers", code)?,
                None => None,
            };
            let columns = vec![
                ("code", text(&item.code)),
                ("part_no", optional_text(&item.part_no)),
                ("description", text(&item.description)),
                ("make_id", optional_int(make)),
                ("category_id", int(category)),
                ("unit", text(&item.unit)),
                ("is_stock", flag(item.is_stock)),
                ("bin_location", optional_text(&item.bin_location)),
                ("selling_price", int(item.selling_price)),
                ("min_price", optional_int(item.min_price)),
                ("last_cost", int(item.last_cost)),
                ("margin_bp", int(item.margin_bp)),
                (
                    "last_supplier_discount_bp",
                    int(item.last_supplier_discount_bp),
                ),
                ("preferred_supplier_id", optional_int(supplier)),
                ("reorder_level", int(item.reorder_level)),
                ("reorder_qty", int(item.reorder_qty)),
                ("is_active", flag(item.is_active)),
            ];
            let existing = self.id_by_code("items", &item.code)?;
            let (id, mut change) = self.upsert("items", existing, &columns)?;
            self.price_history(id, &columns, &change)?;

            let barcodes_changed = self.barcodes(id, &item.code, &item.barcodes)?;
            let fitments_changed = self.fitments(id, &item.fitments)?;
            // A change to the item's barcodes or fitments is a change to the item.
            if matches!(change, Change::Unchanged) && (barcodes_changed || fitments_changed) {
                self.conn.execute(
                    "UPDATE items SET updated_at = ?1, updated_by = ?2,
                            row_version = row_version + 1
                     WHERE id = ?3",
                    rusqlite::params![self.now, SYSTEM_USER, id],
                )?;
                change = Change::Updated(Vec::new());
            }
            self.tally("items", &change);
            ids.insert(item.code.as_str(), id);
        }
        self.equivalents(file, &ids)
    }

    /// `item_price_history` with source `IMPORT` for every price that the import
    /// sets or changes.
    fn price_history(&mut self, item: i64, columns: &Columns, change: &Change) -> Result<()> {
        const FIELDS: [(&str, &str); 4] = [
            ("selling_price", "SELLING_PRICE"),
            ("min_price", "MIN_PRICE"),
            ("last_cost", "LAST_COST"),
            ("margin_bp", "MARGIN"),
        ];
        for (column, field) in FIELDS {
            let Some(index) = columns.iter().position(|(name, _)| *name == column) else {
                continue;
            };
            let new = &columns[index].1;
            let old = match change {
                Change::Unchanged => continue,
                Change::Inserted if matches!(new, Value::Null | Value::Integer(0)) => continue,
                Change::Inserted => &Value::Null,
                Change::Updated(old) if old[index] == *new => continue,
                Change::Updated(old) => &old[index],
            };
            self.conn.execute(
                "INSERT INTO item_price_history
                     (item_id, changed_at, changed_by, field, old_value, new_value, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'IMPORT')",
                rusqlite::params![item, self.now, SYSTEM_USER, field, old, new],
            )?;
        }
        Ok(())
    }

    /// Add missing barcodes. Barcodes added later by users are kept.
    fn barcodes(&mut self, item: i64, code: &str, barcodes: &[String]) -> Result<bool> {
        let mut changed = false;
        for barcode in barcodes {
            let barcode = normalise_barcode(barcode);
            let owner = find_id(
                self.conn,
                "SELECT item_id FROM item_barcodes WHERE barcode = ?1",
                [&barcode],
            )?;
            match owner {
                Some(owner) if owner == item => self.tally("barcodes", &Change::Unchanged),
                Some(_) => self.reject(
                    "barcodes",
                    format!("item {code}: barcode {barcode} already belongs to another item"),
                ),
                None => {
                    let kind = match classify(&barcode) {
                        // `2…` is the in-store prefix of generated EAN-13 codes (F04-FR-004).
                        BarcodeKind::Ean13 if barcode.starts_with('2') => "INTERNAL",
                        BarcodeKind::Ean13 => "EAN13",
                        BarcodeKind::Upc => "UPC",
                        BarcodeKind::Code128 => "CODE128",
                    };
                    self.conn.execute(
                        "INSERT INTO item_barcodes (item_id, barcode, kind, is_primary)
                         VALUES (?1, ?2, ?3, NOT EXISTS
                                 (SELECT 1 FROM item_barcodes
                                  WHERE item_id = ?1 AND is_primary = 1))",
                        rusqlite::params![item, barcode, kind],
                    )?;
                    self.tally("barcodes", &Change::Inserted);
                    changed = true;
                }
            }
        }
        Ok(changed)
    }

    /// Make the item's fitments equal to the fixture's.
    fn fitments(&mut self, item: i64, fitments: &[seed::Fitment]) -> Result<bool> {
        let mut existing: Vec<(i64, Option<i64>, Option<i64>, bool)> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, vehicle_brand_id, vehicle_model_id, is_universal
                 FROM item_fitments WHERE item_id = ?1",
            )?;
            stmt.query_map([item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<std::result::Result<_, _>>()?
        };

        let mut changed = false;
        let mut seen = BTreeSet::new();
        for f in fitments {
            let brand = f.brand.as_deref().map(|b| self.brand_id(b)).transpose()?;
            let model = match (brand, &f.model) {
                (Some(brand), Some(model)) => find_id(
                    self.conn,
                    "SELECT id FROM vehicle_models WHERE brand_id = ?1 AND name_key = ?2",
                    rusqlite::params![brand, name_key(model)],
                )?,
                _ => None,
            };
            // A vehicle is stored once per item (migration 0044).
            if !seen.insert((brand, model, f.universal)) {
                continue;
            }
            let found = existing
                .iter()
                .position(|e| (e.1, e.2, e.3) == (brand, model, f.universal));
            if let Some(index) = found {
                existing.swap_remove(index);
                self.tally("fitments", &Change::Unchanged);
            } else {
                self.conn.execute(
                    "INSERT INTO item_fitments
                         (item_id, vehicle_brand_id, vehicle_model_id, is_universal)
                     VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![item, brand, model, f.universal],
                )?;
                self.tally("fitments", &Change::Inserted);
                changed = true;
            }
        }
        for (id, ..) in existing {
            self.conn
                .execute("DELETE FROM item_fitments WHERE id = ?1", [id])?;
            changed = true;
        }
        Ok(changed)
    }

    /// Each unordered pair once; `file` counts pairs, not the two mentions.
    fn equivalents(&mut self, file: &SeedFile, ids: &BTreeMap<&str, i64>) -> Result<()> {
        let mut pairs = BTreeSet::new();
        for item in &file.items {
            for other in &item.equivalents {
                if let (Some(a), Some(b)) = (ids.get(item.code.as_str()), ids.get(other.as_str())) {
                    pairs.insert((*a.min(b), *a.max(b)));
                }
            }
        }
        for (a, b) in pairs {
            let added = self.conn.execute(
                "INSERT INTO item_equivalents (item_id_a, item_id_b) VALUES (?1, ?2)
                 ON CONFLICT DO NOTHING",
                [a, b],
            )?;
            let change = if added == 0 {
                Change::Unchanged
            } else {
                Change::Inserted
            };
            self.tally("equivalents", &change);
        }
        Ok(())
    }

    /// Create missing demo users. An existing user is never touched, so no PIN or
    /// role of a real account can be reset by a seed run.
    fn demo_users(&mut self, file: &SeedFile) -> SeedResult<()> {
        for u in &file.demo_users {
            if self.id_by_code("users", &u.code)?.is_some() {
                self.tally("demo_users", &Change::Unchanged);
                continue;
            }
            let hash = secret::hash_secret(&u.pin).map_err(SeedError::Hash)?;
            let columns = vec![
                ("code", text(&u.code)),
                ("full_name", text(&u.full_name)),
                ("pin_hash", text(&hash)),
            ];
            let (id, change) = self.upsert("users", None, &columns)?;
            self.conn.execute(
                "INSERT INTO user_roles (user_id, role_id)
                 SELECT ?1, id FROM roles WHERE code = ?2",
                rusqlite::params![id, u.role.code()],
            )?;
            self.tally("demo_users", &change);
        }
        Ok(())
    }
}
