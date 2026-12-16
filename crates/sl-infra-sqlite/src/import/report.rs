//! The reconciliation report of an import (F22-FR-005) and its companion CSV of gaps.
//!
//! The Markdown report shows counts read against counts imported, what is missing and
//! why, the duplicates removed, the balances that were not imported, and every issue.
//! The CSV lists every removed, skipped, auto-filled, created, merged or unconfirmed
//! record with its reason and the action for the owner.
//!
//! Both hold business data (codes, amounts, issue values). Write them only to a local
//! folder; never commit or paste them.

use super::plan::{Gap, Plan, Severity, kind, money_text, outcome};
use super::write::Written;
use std::collections::BTreeMap;
use std::fmt::Write;

/// Facts about the run that the report prints.
pub struct ReportContext<'a> {
    pub mode: &'a str,
    pub dry_run: bool,
    pub source_names: &'a str,
    /// Source hashes before and after the read; `None` when not taken.
    pub hashes_before: &'a BTreeMap<String, String>,
    pub hashes_after: &'a BTreeMap<String, String>,
    pub target: Option<&'a str>,
    pub written: Option<&'a Written>,
    pub app_version: &'a str,
    /// File name of the companion CSV, when one is written.
    pub gaps_file: Option<&'a str>,
}

/// Render the report as Markdown.
pub fn render(plan: &Plan, ctx: &ReportContext<'_>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Storeline data import report");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- Mode: {}{}",
        ctx.mode,
        if ctx.dry_run {
            " (dry run: nothing written)"
        } else {
            ""
        }
    );
    let _ = writeln!(
        out,
        "- Balances: {}",
        if plan.include_opening {
            "IMPORTED (--include-opening): open customer items and pending cheques"
        } else {
            "NOT imported (clean go-live): open customer items and pending cheques are listed for entry by hand"
        }
    );
    let _ = writeln!(out, "- Company: {}", plan.company_name);
    let _ = writeln!(out, "- Opening date (import date): {}", plan.opening_date);
    let _ = writeln!(out, "- Source files: {}", ctx.source_names);
    let unchanged = ctx.hashes_before == ctx.hashes_after && !ctx.hashes_before.is_empty();
    let _ = writeln!(
        out,
        "- Source unchanged (SHA-256 before and after): {}",
        if unchanged { "yes" } else { "NO" }
    );
    for (name, hash) in ctx.hashes_before {
        let _ = writeln!(out, "  - {name}: {hash}");
    }
    if let Some(target) = ctx.target {
        let _ = writeln!(out, "- Target database: {target}");
    }
    if let Some(gaps) = ctx.gaps_file {
        let _ = writeln!(
            out,
            "- Missing-pieces list (CSV, one row per record): {gaps}"
        );
    }
    let _ = writeln!(out, "- Storeline version: {}", ctx.app_version);
    let _ = writeln!(out);

    summary_section(&mut out, plan);
    counts_section(&mut out, plan);
    money_section(&mut out, plan);
    duplicates_section(&mut out, plan);
    missing_section(&mut out, plan, ctx.gaps_file);
    customer_section(&mut out, plan);
    supplier_section(&mut out, plan);
    categories_section(&mut out, plan);
    issues_section(&mut out, plan);
    if let Some(written) = ctx.written {
        stored_section(&mut out, plan, written);
    }
    out
}

/// The CSV of every gap: one row per removed, skipped, auto-filled, created, merged,
/// left-blank, checked or not-imported record. The header is always written.
pub fn gaps_csv(plan: &Plan) -> String {
    let mut out =
        String::from("kind,outcome,missing,source_file,record_no,code,field,reason,action\n");
    for g in &plan.gaps {
        csv_row(&mut out, g);
    }
    out
}

fn csv_row(out: &mut String, g: &Gap) {
    let fields = [
        g.kind.to_string(),
        g.outcome.to_string(),
        if g.is_missing() { "yes" } else { "no" }.to_string(),
        g.file.to_string(),
        g.record_no.map_or(String::new(), |r| r.to_string()),
        g.code.clone(),
        g.field.to_string(),
        g.reason.clone(),
        g.action.clone(),
    ];
    let line: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
    let _ = writeln!(out, "{}", line.join(","));
}

/// RFC 4180 quoting. Values that a spreadsheet could read as a formula get a leading
/// apostrophe, so a code or text cannot run as a formula when the CSV is opened.
fn csv_field(value: &str) -> String {
    let guarded = if value.starts_with(['=', '+', '@']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if guarded.contains([',', '"', '\n', '\r']) || guarded.is_empty() {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

fn summary_section(out: &mut String, plan: &Plan) {
    let missing: usize = plan.gaps.iter().filter(|g| g.is_missing()).count();
    let check: usize = plan.gaps.len() - missing;
    let _ = writeln!(out, "## Summary");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- Missing (removed, skipped or not imported): **{missing}** records. Each one is listed in the CSV with the action to take."
    );
    let _ = writeln!(
        out,
        "- Imported with a placeholder, default, merge or value to check: **{check}** records (also in the CSV)."
    );
    let _ = writeln!(
        out,
        "- Issues: {} error, {} warning, {} info.",
        plan.issue_count(Severity::Error),
        plan.issue_count(Severity::Warning),
        plan.issue_count(Severity::Info)
    );
    if !plan.include_opening {
        let _ = writeln!(
            out,
            "- Clean go-live: no customer balance or post-dated cheque is imported. Customer balances to enter by hand total {} over {} open items; pending cheques total {}.",
            money_text(plan.legacy_open_total),
            plan.ar_open_rows,
            money_text(plan.pdc_legacy_total)
        );
    }
    let _ = writeln!(out);
}

fn counts_section(out: &mut String, plan: &Plan) {
    let t = &plan.table_counts;
    let read = |k: &str| t.get(k).copied().unwrap_or(0);
    let _ = writeln!(out, "## Records read, imported and missing");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Read = rows in the legacy table. Imported + missing = read for each row; \"to check\" counts imported records that the owner should look at."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Source (legacy file) | Read | Imported | Missing | To check | Notes |"
    );
    let _ = writeln!(out, "|---|---:|---:|---:|---:|---|");
    let open_note = if plan.include_opening {
        format!(
            "{} open items imported; {} skipped",
            plan.opening.len(),
            plan.ar_open_skipped
        )
    } else {
        format!(
            "clean go-live: {} open items ({}) not imported",
            plan.ar_open_rows,
            money_text(plan.legacy_open_total)
        )
    };
    let pdc_note = if plan.include_opening {
        "pending cheques only".to_string()
    } else {
        "clean go-live: pending cheques not imported".to_string()
    };
    let supplier_gaps = |file: &str, o: &str| {
        plan.gaps
            .iter()
            .filter(|g| g.kind == kind::SUPPLIER && g.outcome == o && g.file == file)
            .count()
    };
    let from_list = supplier_gaps("supplier_list", outcome::CREATED);
    let from_balances = supplier_gaps("AP-OS.DAT", outcome::CREATED);
    let list_merged = supplier_gaps("supplier_list", outcome::MERGED);
    let rows: Vec<[String; 6]> = vec![
        row(
            "STOCK.DAT (items)",
            read("stock"),
            plan.items.len(),
            plan.missing_count(kind::ITEM),
            plan.check_count(kind::ITEM),
            "duplicate codes removed (listed below); quantities not imported; blank part no. and rack imported blank",
        ),
        plain(
            "Item fitments",
            plan.items.iter().map(|i| i.fitments.len()).sum(),
            "one per brand/model, or universal",
        ),
        plain(
            "Item equivalents",
            plan.equivalents.len(),
            "pairs of imported item codes",
        ),
        row(
            "SET-CAT.DAT (categories)",
            read("category"),
            plan.categories.len(),
            plan.missing_count(kind::CATEGORY),
            plan.check_count(kind::CATEGORY),
            "includes categories created from items and the UNCATEGORISED placeholder",
        ),
        plain(
            "Makes",
            plan.makes.len(),
            "from items; blank makes are UNKNOWN",
        ),
        plain(
            "Vehicle brands",
            plan.brands.len(),
            &format!(
                "from SET-VMOD.DAT and STOCK.DAT; read {}",
                read("vehicle_model")
            ),
        ),
        plain(
            "Vehicle models",
            plan.models.len(),
            &format!(
                "{} typed T (three-wheeler), rest M; read {}",
                plan.models.iter().filter(|m| m.vehicle_type == "T").count(),
                read("vehicle_model")
            ),
        ),
        row(
            "AR-MST.DAT (customers)",
            read("customer"),
            plan.customers.len(),
            plan.missing_count(kind::CUSTOMER),
            plan.check_count(kind::CUSTOMER),
            "group RETAIL; blank phone or address imported blank (listed)",
        ),
        row(
            "AP-MST.DAT (suppliers)",
            read("supplier"),
            plan.suppliers.len() - from_list - from_balances,
            plan.missing_count(kind::SUPPLIER),
            plan.check_count(kind::SUPPLIER) - from_list - from_balances - list_merged,
            &format!(
                "plus {} created from other lists (below); duplicates removed listed below",
                from_list + from_balances
            ),
        ),
        row(
            "supplier_list (legacy supplier list)",
            read("supplier_list"),
            from_list,
            0,
            from_list,
            &format!(
                "created when not in the master by code or name; {list_merged} already in the master (merged)"
            ),
        ),
        row(
            "AP-OS.DAT suppliers not in the master",
            0,
            from_balances,
            0,
            from_balances,
            "created so the open balance can be confirmed and entered",
        ),
        row(
            "SLSREP.DAT (mechanics)",
            read("sales_rep"),
            plan.mechanics.len(),
            plan.missing_count(kind::MECHANIC),
            plan.check_count(kind::MECHANIC),
            "every usable sales rep is a mechanic; codes without a dash and inactive reps are listed to check; no user accounts",
        ),
        row(
            "AR-OS.DAT (open customer items)",
            read("customer_outstanding"),
            plan.opening.len(),
            plan.missing_count(kind::OPEN_ITEM),
            plan.check_count(kind::OPEN_ITEM),
            &open_note,
        ),
        row(
            "PD-CQ.DAT (post-dated cheques)",
            read("postdated_cheque"),
            plan.cheques.len(),
            plan.missing_count(kind::CHEQUE),
            plan.check_count(kind::CHEQUE),
            &pdc_note,
        ),
        row(
            "AP-OS.DAT (supplier open items)",
            read("supplier_outstanding"),
            0,
            plan.supplier_balances.len(),
            0,
            "listed per supplier for confirmation; never imported",
        ),
    ];
    for r in rows {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} |",
            r[0], r[1], r[2], r[3], r[4], r[5]
        );
    }
    let _ = writeln!(out);
}

fn row(
    label: &str,
    read: i64,
    imported: usize,
    missing: usize,
    check: usize,
    note: &str,
) -> [String; 6] {
    [
        label.to_string(),
        read.to_string(),
        imported.to_string(),
        missing.to_string(),
        check.to_string(),
        note.to_string(),
    ]
}

fn plain(label: &str, imported: usize, note: &str) -> [String; 6] {
    [
        label.to_string(),
        "-".into(),
        imported.to_string(),
        "-".into(),
        "-".into(),
        note.to_string(),
    ]
}

fn money_section(out: &mut String, plan: &Plan) {
    let imported: i64 = plan.opening.iter().map(|o| o.amount).sum();
    let _ = writeln!(out, "## Money");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Item | Amount |");
    let _ = writeln!(out, "|---|---:|");
    let _ = writeln!(
        out,
        "| Σ customer open balances in the legacy file | {} |",
        money_text(plan.legacy_open_total)
    );
    let _ = writeln!(
        out,
        "| Σ opening receivables imported | {} |",
        money_text(imported)
    );
    let skipped_label = if plan.include_opening {
        "Σ skipped (customer not in master)"
    } else {
        "Σ not imported (clean go-live: enter by hand)"
    };
    let _ = writeln!(
        out,
        "| {skipped_label} | {} |",
        money_text(plan.open_skipped_total)
    );
    let _ = writeln!(
        out,
        "| Difference (must equal not imported) | {} |",
        money_text(plan.legacy_open_total - imported)
    );
    let _ = writeln!(
        out,
        "| Σ pending post-dated cheques in the legacy file | {} |",
        money_text(plan.pdc_legacy_total)
    );
    let _ = writeln!(
        out,
        "| Σ post-dated cheques imported | {} |",
        money_text(plan.pdc_imported_total)
    );
    let _ = writeln!(out);
}

/// Every removed or merged record, with the code it shares and the record it kept.
fn duplicates_section(out: &mut String, plan: &Plan) {
    let rows: Vec<&Gap> = plan
        .gaps
        .iter()
        .filter(|g| g.outcome == outcome::REMOVED || g.outcome == outcome::MERGED)
        .collect();
    let removed = rows
        .iter()
        .filter(|g| g.outcome == outcome::REMOVED)
        .count();
    let merged = rows.len() - removed;
    let _ = writeln!(out, "## Duplicates removed and merged");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Removed: {removed} records with a code already used by an earlier record (the earlier record is kept). Merged: {merged} reference values that differ only by case, spaces or punctuation (the kept spelling is used)."
    );
    let _ = writeln!(out);
    if rows.is_empty() {
        let _ = writeln!(out, "None.");
        let _ = writeln!(out);
        return;
    }
    let _ = writeln!(
        out,
        "| Kind | Outcome | Code or name | Source record | Detail |"
    );
    let _ = writeln!(out, "|---|---|---|---:|---|");
    for g in rows {
        let rec = g.record_no.map_or(String::new(), |r| r.to_string());
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            g.kind,
            g.outcome,
            md(&g.code),
            rec,
            md(&g.reason)
        );
    }
    let _ = writeln!(out);
}

/// Counts of every gap by kind and outcome, and the path of the CSV.
fn missing_section(out: &mut String, plan: &Plan, gaps_file: Option<&str>) {
    let _ = writeln!(out, "## Missing and to-check pieces");
    let _ = writeln!(out);
    let mut by: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for g in &plan.gaps {
        *by.entry((g.kind, g.outcome)).or_default() += 1;
    }
    let _ = writeln!(out, "| Kind | Outcome | Records |");
    let _ = writeln!(out, "|---|---|---:|");
    for ((k, o), n) in &by {
        let _ = writeln!(out, "| {k} | {o} | {n} |");
    }
    let _ = writeln!(out);
    match gaps_file {
        Some(name) => {
            let _ = writeln!(
                out,
                "Every row above is listed in **{name}** with the reason and the action. Fix them in Storeline (items F04, customers and suppliers in their masters, mechanics F15), then re-check."
            );
        }
        None => {
            let _ = writeln!(
                out,
                "Run with `--report` to write the CSV with every row listed above."
            );
        }
    }
    let _ = writeln!(out);
}

fn customer_section(out: &mut String, plan: &Plan) {
    let _ = writeln!(out, "## Customer open balances");
    let _ = writeln!(out);
    if plan.include_opening {
        let _ = writeln!(
            out,
            "Per customer: Σ open balances in the legacy file against the opening receivables imported. \
             The legacy ledger balance (sales − receipts) is information only: it is not the open-item total."
        );
    } else {
        let _ = writeln!(
            out,
            "Clean go-live: nothing is imported here. These are the legacy open balances to enter by hand, per customer, as the opening balance. The legacy ledger balance (sales − receipts) is information only."
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Customer | Legacy open | Imported | Difference | Legacy ledger (info) |"
    );
    let _ = writeln!(out, "|---|---:|---:|---:|---:|");
    let mut differences = 0usize;
    for r in &plan.customer_recon {
        if r.legacy_open == 0 && r.imported_open == 0 {
            continue;
        }
        let diff = r.legacy_open - r.imported_open;
        if diff != 0 {
            differences += 1;
        }
        let ledger = r.ledger.map_or("-".to_string(), money_text);
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            r.code,
            money_text(r.legacy_open),
            money_text(r.imported_open),
            money_text(diff),
            ledger
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "Customers with a difference: {differences}.");
    let _ = writeln!(out);
}

fn supplier_section(out: &mut String, plan: &Plan) {
    let _ = writeln!(
        out,
        "## Supplier balances (not imported: owner to confirm each)"
    );
    let _ = writeln!(out);
    let total: i64 = plan.supplier_balances.iter().map(|s| s.owed).sum();
    let _ = writeln!(
        out,
        "Net owed to suppliers per the legacy open items: {} over {} suppliers. \
         Each one is confirmed with the supplier before it is entered (F22 §6 step 2).",
        money_text(total),
        plan.supplier_balances.len()
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Supplier | Name | Open items | Owed (+) / owed by supplier (−) |"
    );
    let _ = writeln!(out, "|---|---|---:|---:|");
    for s in &plan.supplier_balances {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} |",
            s.code,
            s.name.as_deref().unwrap_or("(not in supplier master)"),
            s.open_items,
            money_text(s.owed)
        );
    }
    let _ = writeln!(out);
}

fn categories_section(out: &mut String, plan: &Plan) {
    let _ = writeln!(out, "## Items per category");
    let _ = writeln!(out);
    let mut per: BTreeMap<&str, (String, usize)> = BTreeMap::new();
    for c in &plan.categories {
        per.insert(c.key.as_str(), (c.name.clone(), 0));
    }
    for item in &plan.items {
        if let Some(entry) = per.get_mut(item.category_key.as_str()) {
            entry.1 += 1;
        }
    }
    let _ = writeln!(out, "| Category | Items |");
    let _ = writeln!(out, "|---|---:|");
    let mut rows: Vec<(&String, usize)> = per
        .values()
        .map(|(n, c)| (n, *c))
        .filter(|(_, c)| *c > 0)
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    for (name, count) in rows {
        let _ = writeln!(out, "| {name} | {count} |");
    }
    let _ = writeln!(out);
}

fn issues_section(out: &mut String, plan: &Plan) {
    let _ = writeln!(out, "## Issues");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "ERROR: not imported. WARNING: imported, owner to check. INFO: a recorded change."
    );
    let _ = writeln!(out);
    let mut by_problem: BTreeMap<(Severity, &str, &str), usize> = BTreeMap::new();
    for i in &plan.issues {
        *by_problem
            .entry((i.severity, i.file, i.problem.as_str()))
            .or_default() += 1;
    }
    let _ = writeln!(out, "| Severity | File | Problem | Count |");
    let _ = writeln!(out, "|---|---|---|---:|");
    for ((severity, file, problem), count) in &by_problem {
        let _ = writeln!(
            out,
            "| {} | {file} | {problem} | {count} |",
            severity.as_str()
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "### Every issue");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Severity | File | Record | Field | Value | Problem | Action |"
    );
    let _ = writeln!(out, "|---|---|---:|---|---|---|---|");
    for i in &plan.issues {
        let rec = i.record_no.map_or(String::new(), |r| r.to_string());
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            i.severity.as_str(),
            i.file,
            rec,
            i.field,
            md(&i.value),
            i.problem,
            i.action
        );
    }
    let _ = writeln!(out);
}

fn stored_section(out: &mut String, plan: &Plan, written: &Written) {
    let _ = writeln!(out, "## Stored in the target database");
    let _ = writeln!(out);
    let _ = writeln!(out, "- Import run id: {}", written.run_id);
    let _ = writeln!(
        out,
        "- Opening receivables stored: {} (plan {})",
        money_text(written.opening_total),
        money_text(plan.opening.iter().map(|o| o.amount).sum())
    );
    let _ = writeln!(
        out,
        "- Post-dated cheques stored: {} (plan {})",
        money_text(written.cheques_total),
        money_text(plan.pdc_imported_total)
    );
    for (name, n) in &written.stored {
        let _ = writeln!(out, "- {name}: {n}");
    }
    let _ = writeln!(out);
}

/// A table cell: no pipes or line breaks.
fn md(text: &str) -> String {
    text.replace('|', "/").replace(['\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::csv_field;

    #[test]
    fn f22_fr_005_csv_quotes_fields_and_guards_formulas() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a, b"), "\"a, b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field(""), "\"\"");
        assert_eq!(csv_field("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(csv_field("+1"), "'+1");
        assert_eq!(csv_field("-1"), "-1", "a leading minus is kept as is");
    }
}
