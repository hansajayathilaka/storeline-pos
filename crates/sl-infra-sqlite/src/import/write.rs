//! Writes an import plan into a migrated, empty database in one transaction
//! (F22-FR-002, posting rule 2).
//!
//! Masters, opening receivables, post-dated cheques, the `import_runs` row, the issue
//! rows and one audit row commit together or not at all. Before the commit the stored
//! opening receivables are compared with the plan, customer by customer, so F22-AC-002
//! is checked on the database itself.

use super::plan::{Plan, Severity, key_of, money_text};
use crate::audit::{self, AuditRow};
use crate::db::Db;
use crate::error::{Error, Result};
use crate::fts;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::collections::{BTreeMap, HashMap};

/// The reserved, non-login user that owns imported rows (as in the seed import).
const SYSTEM_USER: i64 = 1;

/// Facts about this run that are stored with it.
#[derive(Debug, Clone)]
pub struct RunInfo<'a> {
    /// `TRIAL` or `FINAL`.
    pub mode: &'a str,
    pub started_at: String,
    pub finished_at: String,
    /// File names read, joined by `, `.
    pub source_names: String,
    /// SHA-256 of each source file, keyed by file name.
    pub hashes: BTreeMap<String, String>,
    pub app_version: &'a str,
}

/// What the write stored, read back from the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub run_id: i64,
    /// Rows now in each table, keyed by a short name.
    pub stored: BTreeMap<&'static str, i64>,
    /// Σ opening receivables stored (cents).
    pub opening_total: i64,
    /// Σ post-dated cheques stored (cents).
    pub cheques_total: i64,
}

/// Import the plan into `db` in one transaction.
///
/// Refuses a database that already holds master data, documents or receivables: the
/// import is run on a fresh database (F22-FR-002).
pub fn apply(db: &Db, plan: &Plan, run: &RunInfo<'_>) -> Result<Written> {
    let mut guard = db.writer_lock()?;
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_fresh(&tx)?;
    let now = run.started_at.clone();

    company(&tx, plan)?;
    let categories = insert_categories(&tx, plan, &now)?;
    let makes = insert_named(&tx, "makes", &plan.makes, &now)?;
    let brands = insert_named(&tx, "vehicle_brands", &plan.brands, &now)?;
    insert_models(&tx, plan, &now, &brands)?;
    let banks = insert_banks(&tx, plan, &now)?;
    let customers = insert_customers(&tx, plan, &now)?;
    let suppliers = insert_suppliers(&tx, plan, &now)?;
    insert_mechanics(&tx, plan, &now)?;
    let items = insert_items(&tx, plan, &now, &categories, &makes, &brands, &suppliers)?;
    insert_equivalents(&tx, plan, &items)?;
    fts::rebuild(&tx)?;
    insert_opening(&tx, plan, &now, &customers)?;
    insert_cheques(&tx, plan, &now, &customers, &banks)?;

    let stored = stored_counts(&tx)?;
    let (opening_total, cheques_total) = verify(&tx, plan)?;

    let counts = counts_json(plan, &stored)?;
    let hashes = serde_json::to_string(&run.hashes)?;
    tx.execute(
        "INSERT INTO import_runs
             (started_at, finished_at, source_path, source_hashes_json, mode, counts_json,
              status, user_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'OK', ?7)",
        params![
            run.started_at,
            run.finished_at,
            run.source_names,
            hashes,
            run.mode,
            counts,
            SYSTEM_USER
        ],
    )?;
    let run_id = tx.last_insert_rowid();
    for issue in &plan.issues {
        let action = issue.action.as_str();
        tx.execute(
            "INSERT INTO import_issues
                 (run_id, severity, file, record_no, field, value, problem, action)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                run_id,
                issue.severity.as_str(),
                issue.file,
                issue.record_no,
                issue.field,
                issue.value,
                issue.problem,
                action
            ],
        )?;
    }
    let summary = format!(
        "legacy extract imported ({}): {} items, {} customers, {} suppliers",
        run.mode,
        stored.get("items").copied().unwrap_or(0),
        stored.get("customers").copied().unwrap_or(0),
        stored.get("suppliers").copied().unwrap_or(0)
    );
    audit::insert(
        &tx,
        AuditRow {
            at: &run.finished_at,
            user_id: SYSTEM_USER,
            approver_id: None,
            action: "import.legacy_applied",
            entity_type: Some("import_run"),
            entity_id: Some(run_id),
            entity_code: None,
            summary: Some(&summary),
            diff_json: Some(&counts),
            client: Some("sl-cli"),
            app_version: Some(run.app_version),
        },
    )?;

    tx.commit()?;
    Ok(Written {
        run_id,
        stored,
        opening_total,
        cheques_total,
    })
}

/// Refuse a database that is not empty of master data and documents.
pub fn ensure_fresh(conn: &Connection) -> Result<()> {
    let busy: i64 = conn.query_row(
        "SELECT (SELECT count(*) FROM items WHERE is_sundry = 0)
              + (SELECT count(*) FROM customers)
              + (SELECT count(*) FROM suppliers)
              + (SELECT count(*) FROM mechanics)
              + (SELECT count(*) FROM categories)
              + (SELECT count(*) FROM ar_entries)
              + (SELECT count(*) FROM cheques)
              + (SELECT count(*) FROM sales_invoices WHERE status <> 'DRAFT')
              + (SELECT count(*) FROM grns WHERE status <> 'DRAFT')
              + (SELECT count(*) FROM stock_movements)",
        [],
        |r| r.get(0),
    )?;
    if busy > 0 {
        return Err(Error::Import(
            "the target already holds master data, documents or receivables; the import needs a new, empty database"
                .into(),
        ));
    }
    Ok(())
}

fn company(conn: &Connection, plan: &Plan) -> Result<()> {
    let exists: i64 = conn.query_row(
        "SELECT count(*) FROM company_profile WHERE id = 1",
        [],
        |r| r.get(0),
    )?;
    if exists == 0 {
        conn.execute(
            "INSERT INTO company_profile (id, name) VALUES (1, ?1)",
            [&plan.company_name],
        )?;
    } else {
        conn.execute(
            "UPDATE company_profile SET name = ?1 WHERE id = 1",
            [&plan.company_name],
        )?;
    }
    Ok(())
}

/// Categories: name, match key and short code. Returns key → id.
fn insert_categories(conn: &Connection, plan: &Plan, now: &str) -> Result<HashMap<String, i64>> {
    for c in &plan.categories {
        conn.execute(
            "INSERT INTO categories (name, name_key, short_code, created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![c.name, c.key, c.short_code, now, SYSTEM_USER],
        )?;
    }
    id_map(conn, "SELECT id, name_key FROM categories")
}

/// Makes and vehicle brands: a name and its match key. Returns key → id.
fn insert_named(
    conn: &Connection,
    table: &str,
    items: &[super::plan::NamePlan],
    now: &str,
) -> Result<HashMap<String, i64>> {
    for n in items {
        conn.execute(
            &format!("INSERT INTO {table} (name, name_key, created_at, created_by) VALUES (?1, ?2, ?3, ?4)"),
            params![n.name, n.key, now, SYSTEM_USER],
        )?;
    }
    id_map(conn, &format!("SELECT id, name_key FROM {table}"))
}

fn insert_models(
    conn: &Connection,
    plan: &Plan,
    now: &str,
    brands: &HashMap<String, i64>,
) -> Result<()> {
    for m in &plan.models {
        let brand = brands
            .get(&m.brand_key)
            .copied()
            .ok_or_else(|| Error::Import(format!("brand {} missing for a model", m.brand_key)))?;
        conn.execute(
            "INSERT INTO vehicle_models
                 (brand_id, name, name_key, vehicle_type, created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![brand, m.name, m.key, m.vehicle_type, now, SYSTEM_USER],
        )?;
    }
    Ok(())
}

/// Banks named in the post-dated cheques. An existing bank (by name or code) is used.
fn insert_banks(conn: &Connection, plan: &Plan, now: &str) -> Result<HashMap<String, i64>> {
    let mut ids = HashMap::new();
    for b in &plan.banks {
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM banks WHERE upper(name) = upper(?1) OR upper(code) = upper(?1)",
                [&b.name],
                |r| r.get(0),
            )
            .optional()?;
        let id = match existing {
            Some(id) => id,
            None => {
                let code = unique_bank_code(conn, &b.key)?;
                conn.execute(
                    "INSERT INTO banks (code, name, created_at, created_by) VALUES (?1, ?2, ?3, ?4)",
                    params![code, b.name, now, SYSTEM_USER],
                )?;
                conn.last_insert_rowid()
            }
        };
        ids.insert(b.key.clone(), id);
    }
    Ok(ids)
}

fn unique_bank_code(conn: &Connection, key: &str) -> Result<String> {
    let base: String = key.to_uppercase().chars().take(10).collect();
    let mut code = base.clone();
    let mut n = 2;
    loop {
        let taken: i64 =
            conn.query_row("SELECT count(*) FROM banks WHERE code = ?1", [&code], |r| {
                r.get(0)
            })?;
        if taken == 0 {
            return Ok(code);
        }
        code = format!(
            "{}{n}",
            base.chars()
                .take(10 - n.to_string().len())
                .collect::<String>()
        );
        n += 1;
    }
}

fn insert_customers(conn: &Connection, plan: &Plan, now: &str) -> Result<HashMap<String, i64>> {
    let group: i64 = conn.query_row(
        "SELECT id FROM customer_groups WHERE code = 'RETAIL'",
        [],
        |r| r.get(0),
    )?;
    for c in &plan.customers {
        conn.execute(
            "INSERT INTO customers
                 (code, name, address1, address2, address3, contact_person, mobile, phone,
                  email, group_id, credit_limit, credit_days, on_hold, created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0, ?13, ?14)",
            params![
                c.code,
                c.name,
                opt(&c.address1),
                opt(&c.address2),
                opt(&c.address3),
                opt(&c.contact_person),
                opt(&c.mobile),
                opt(&c.phone),
                opt(&c.email),
                group,
                c.credit_limit,
                c.period_days,
                now,
                SYSTEM_USER
            ],
        )?;
    }
    id_map(conn, "SELECT id, code FROM customers")
}

fn insert_suppliers(conn: &Connection, plan: &Plan, now: &str) -> Result<HashMap<String, i64>> {
    for s in &plan.suppliers {
        conn.execute(
            "INSERT INTO suppliers
                 (code, name, short_name, address1, address2, address3, mobile, phone,
                  terms_days, created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 30, ?9, ?10)",
            params![
                s.code,
                s.name,
                s.short_name,
                opt(&s.address1),
                opt(&s.address2),
                opt(&s.address3),
                opt(&s.mobile),
                opt(&s.phone),
                now,
                SYSTEM_USER
            ],
        )?;
    }
    id_map(conn, "SELECT id, code FROM suppliers")
}

fn insert_mechanics(conn: &Connection, plan: &Plan, now: &str) -> Result<()> {
    for m in &plan.mechanics {
        conn.execute(
            "INSERT INTO mechanics (code, name, created_at, created_by, is_active)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![m.code, m.name, now, SYSTEM_USER, i64::from(m.is_active)],
        )?;
    }
    Ok(())
}

/// Items, then their fitments. Returns item code → id.
fn insert_items(
    conn: &Connection,
    plan: &Plan,
    now: &str,
    categories: &HashMap<String, i64>,
    makes: &HashMap<String, i64>,
    brands: &HashMap<String, i64>,
    suppliers: &HashMap<String, i64>,
) -> Result<HashMap<String, i64>> {
    let models = model_ids(conn)?;
    let mut ids = HashMap::new();
    for item in &plan.items {
        let category = *categories
            .get(&item.category_key)
            .ok_or_else(|| Error::Import(format!("category missing for item {}", item.code)))?;
        let make = item
            .make
            .as_deref()
            .and_then(|m| makes.get(&key_of(m)).copied());
        let supplier = item
            .preferred_supplier
            .as_ref()
            .and_then(|s| suppliers.get(s).copied());
        conn.execute(
            "INSERT INTO items
                 (code, part_no, description, make_id, category_id, unit, is_stock, bin_location,
                  selling_price, last_cost, margin_bp, last_supplier_discount_bp,
                  preferred_supplier_id, reorder_level, reorder_qty, created_at, created_by,
                  is_active)
             VALUES (?1, ?2, ?3, ?4, ?5, 'PCS', 1, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0, ?13, ?14, ?15)",
            params![
                item.code,
                opt(&item.part_no),
                item.description,
                make,
                category,
                opt(&item.bin_location),
                item.selling_price,
                item.last_cost,
                item.margin_bp,
                item.discount_bp,
                supplier,
                item.reorder_level,
                now,
                SYSTEM_USER,
                i64::from(item.is_active)
            ],
        )?;
        let id = conn.last_insert_rowid();
        ids.insert(item.code.clone(), id);
        for f in &item.fitments {
            let brand = f
                .brand
                .as_deref()
                .and_then(|b| brands.get(&key_of(b)).copied());
            let model = match (f.brand.as_deref(), f.model.as_deref()) {
                (Some(b), Some(m)) => models.get(&(key_of(b), key_of(m))).copied(),
                _ => None,
            };
            conn.execute(
                "INSERT INTO item_fitments
                     (item_id, vehicle_brand_id, vehicle_model_id, is_universal)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, brand, model, i64::from(f.universal)],
            )?;
        }
    }
    Ok(ids)
}

/// `(brand key, model key)` → model id.
fn model_ids(conn: &Connection) -> Result<HashMap<(String, String), i64>> {
    let mut stmt = conn.prepare(
        "SELECT b.name_key, m.name_key, m.id FROM vehicle_models m
         JOIN vehicle_brands b ON b.id = m.brand_id",
    )?;
    let rows = stmt
        .query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?
        .collect::<std::result::Result<HashMap<(String, String), i64>, _>>()?;
    Ok(rows)
}

fn insert_equivalents(conn: &Connection, plan: &Plan, items: &HashMap<String, i64>) -> Result<()> {
    for (a, b) in &plan.equivalents {
        let (Some(&ia), Some(&ib)) = (items.get(a), items.get(b)) else {
            continue;
        };
        let (lo, hi) = if ia < ib { (ia, ib) } else { (ib, ia) };
        conn.execute(
            "INSERT INTO item_equivalents (item_id_a, item_id_b) VALUES (?1, ?2)",
            params![lo, hi],
        )?;
    }
    Ok(())
}

/// Opening customer items: `ar_entries` debits (with due dates) and credits.
fn insert_opening(
    conn: &Connection,
    plan: &Plan,
    now: &str,
    customers: &HashMap<String, i64>,
) -> Result<()> {
    for o in &plan.opening {
        let customer = *customers
            .get(&o.customer_code)
            .ok_or_else(|| Error::Import(format!("customer {} missing", o.customer_code)))?;
        conn.execute(
            "INSERT INTO ar_entries
                 (customer_id, business_date, due_date, doc_type, doc_id, doc_no, amount,
                  created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                customer,
                o.business_date,
                o.due_date,
                o.doc_type,
                o.rec,
                o.doc_no,
                o.amount,
                now,
                SYSTEM_USER
            ],
        )?;
    }
    Ok(())
}

/// Post-dated cheques in hand, each with its `PDC` history row.
fn insert_cheques(
    conn: &Connection,
    plan: &Plan,
    now: &str,
    customers: &HashMap<String, i64>,
    banks: &HashMap<String, i64>,
) -> Result<()> {
    for c in &plan.cheques {
        let customer = *customers
            .get(&c.customer_code)
            .ok_or_else(|| Error::Import(format!("customer {} missing", c.customer_code)))?;
        let bank = *banks
            .get(&key_of(&c.bank))
            .ok_or_else(|| Error::Import(format!("bank {} missing", c.bank)))?;
        let notes = format!("F22 import: PD-CQ record {}", c.rec);
        conn.execute(
            "INSERT INTO cheques
                 (direction, status, customer_id, bank_id, branch, cheque_no, cheque_date,
                  amount, source_type, notes, created_at, created_by)
             VALUES ('IN', 'PDC', ?1, ?2, ?3, ?4, ?5, ?6, 'OPENING', ?7, ?8, ?9)",
            params![
                customer,
                bank,
                c.branch,
                c.cheque_no,
                c.cheque_date,
                c.amount,
                notes,
                now,
                SYSTEM_USER
            ],
        )?;
        let id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO cheque_events (cheque_id, event, business_date, at, user_id)
             VALUES (?1, 'PDC', ?2, ?3, ?4)",
            params![id, plan.opening_date, now, SYSTEM_USER],
        )?;
    }
    Ok(())
}

fn stored_counts(conn: &Connection) -> Result<BTreeMap<&'static str, i64>> {
    let mut out = BTreeMap::new();
    for (key, table) in [
        ("categories", "categories"),
        ("makes", "makes"),
        ("vehicle_brands", "vehicle_brands"),
        ("vehicle_models", "vehicle_models"),
        ("banks", "banks"),
        ("customers", "customers"),
        ("suppliers", "suppliers"),
        ("mechanics", "mechanics"),
        ("items", "items"),
        ("item_fitments", "item_fitments"),
        ("item_equivalents", "item_equivalents"),
        ("opening_items", "ar_entries"),
        ("cheques", "cheques"),
    ] {
        // The SUNDRY item is seeded by the migrations and is not imported data.
        let filter = if table == "items" {
            " WHERE is_sundry = 0"
        } else {
            ""
        };
        let n: i64 = conn.query_row(&format!("SELECT count(*) FROM {table}{filter}"), [], |r| {
            r.get(0)
        })?;
        out.insert(key, n);
    }
    Ok(out)
}

/// Read the opening receivables and cheques back and compare them with the plan.
/// Any difference aborts the import (F22-AC-002).
fn verify(conn: &Connection, plan: &Plan) -> Result<(i64, i64)> {
    let mut stored: BTreeMap<String, i64> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT c.code, SUM(e.amount) FROM ar_entries e
         JOIN customers c ON c.id = e.customer_id
         WHERE e.doc_type IN ('OPENING', 'OPENING_CREDIT')
         GROUP BY c.code",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (code, sum) = row?;
        stored.insert(code, sum);
    }
    let mut expected: BTreeMap<String, i64> = BTreeMap::new();
    for o in &plan.opening {
        *expected.entry(o.customer_code.clone()).or_default() += o.amount;
    }
    let mut mismatches = Vec::new();
    let codes: std::collections::BTreeSet<String> =
        expected.keys().chain(stored.keys()).cloned().collect();
    for code in &codes {
        let want = expected.get(code).copied().unwrap_or(0);
        let have = stored.get(code).copied().unwrap_or(0);
        if want != have {
            mismatches.push(format!("{code}: plan {want} stored {have}"));
        }
    }
    if !mismatches.is_empty() {
        return Err(Error::Import(format!(
            "stored opening receivables differ from the plan for {} customer(s): {}",
            mismatches.len(),
            mismatches.join("; ")
        )));
    }
    let opening_total: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM ar_entries WHERE doc_type IN ('OPENING', 'OPENING_CREDIT')",
        [],
        |r| r.get(0),
    )?;
    let cheques_total: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM cheques WHERE source_type = 'OPENING'",
        [],
        |r| r.get(0),
    )?;
    if opening_total != plan.opening.iter().map(|o| o.amount).sum::<i64>() {
        return Err(Error::Import(
            "stored opening total differs from the plan".into(),
        ));
    }
    if cheques_total != plan.cheques.iter().map(|c| c.amount).sum::<i64>() {
        return Err(Error::Import(
            "stored cheque total differs from the plan".into(),
        ));
    }
    Ok((opening_total, cheques_total))
}

fn counts_json(plan: &Plan, stored: &BTreeMap<&'static str, i64>) -> Result<String> {
    let read: serde_json::Map<String, serde_json::Value> = plan
        .table_counts
        .iter()
        .map(|(k, v)| (k.clone(), serde_json::json!(v)))
        .collect();
    let mut issues = BTreeMap::new();
    for sev in [Severity::Error, Severity::Warning, Severity::Info] {
        issues.insert(sev.as_str(), plan.issue_count(sev));
    }
    let value = serde_json::json!({
        "read": read,
        "stored": stored,
        "issues": issues,
        "opening_legacy_total_cents": plan.legacy_open_total,
        "opening_skipped_cents": plan.open_skipped_total,
        "opening_imported_cents": plan.opening.iter().map(|o| o.amount).sum::<i64>(),
        "pdc_legacy_total_cents": plan.pdc_legacy_total,
        "pdc_imported_cents": plan.pdc_imported_total,
        "money_text": money_text(plan.legacy_open_total),
        "include_opening": plan.include_opening,
        "gaps_missing": plan.gaps.iter().filter(|g| g.is_missing()).count(),
        "gaps_to_check": plan.gaps.iter().filter(|g| !g.is_missing()).count(),
    });
    Ok(serde_json::to_string(&value)?)
}

fn id_map(conn: &Connection, sql: &str) -> Result<HashMap<String, i64>> {
    let mut stmt = conn.prepare(sql)?;
    let map = stmt
        .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(0)?)))?
        .collect::<std::result::Result<HashMap<_, _>, _>>()?;
    Ok(map)
}

/// Empty text is stored as NULL.
fn opt(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}
