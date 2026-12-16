//! The reconciliation report of an import (F22-FR-005): counts read against counts
//! imported, the opening receivables per customer, the supplier balances for the
//! owner to confirm, and every issue.
//!
//! The report holds business data (customer and supplier codes, amounts, the
//! issue values). Write it only to a local folder; never commit or paste it.

use super::plan::{Plan, Severity, money_text};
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
    let _ = writeln!(out, "- Storeline version: {}", ctx.app_version);
    let _ = writeln!(out);

    counts_section(&mut out, plan);
    money_section(&mut out, plan);
    customer_section(&mut out, plan);
    supplier_section(&mut out, plan);
    categories_section(&mut out, plan);
    issues_section(&mut out, plan);
    if let Some(written) = ctx.written {
        stored_section(&mut out, plan, written);
    }
    out
}

fn counts_section(out: &mut String, plan: &Plan) {
    let t = &plan.table_counts;
    let read = |k: &str| t.get(k).copied().unwrap_or(0);
    let imported = |n: usize| n.to_string();
    let _ = writeln!(out, "## Records read and imported");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Source (legacy file) | Read | Imported | Not imported / notes |"
    );
    let _ = writeln!(out, "|---|---:|---:|---|");
    let rows: Vec<(String, String, String, String)> = vec![
        (
            "STOCK.DAT (items)".into(),
            read("stock").to_string(),
            imported(plan.items.len()),
            format!(
                "{} not imported (bad or duplicate code); quantities not imported",
                read("stock") - plan.items.len() as i64
            ),
        ),
        (
            "Item fitments".into(),
            "-".into(),
            imported(plan.items.iter().map(|i| i.fitments.len()).sum()),
            "one per brand/model, or universal".into(),
        ),
        (
            "Item equivalents".into(),
            "-".into(),
            imported(plan.equivalents.len()),
            "pairs of imported item codes".into(),
        ),
        (
            "SET-CAT.DAT (categories)".into(),
            read("category").to_string(),
            imported(plan.categories.len()),
            "includes categories created from items".into(),
        ),
        (
            "Makes (from STOCK.DAT)".into(),
            "-".into(),
            imported(plan.makes.len()),
            "no make list in the extract".into(),
        ),
        (
            "Vehicle brands".into(),
            read("vehicle_model").to_string(),
            imported(plan.brands.len()),
            "from SET-VMOD.DAT and STOCK.DAT".into(),
        ),
        (
            "Vehicle models".into(),
            read("vehicle_model").to_string(),
            imported(plan.models.len()),
            format!(
                "{} vehicle-type T (three-wheeler), rest M: rule in the spec",
                plan.models.iter().filter(|m| m.vehicle_type == "T").count()
            ),
        ),
        (
            "AR-MST.DAT (customers)".into(),
            read("customer").to_string(),
            imported(plan.customers.len()),
            "group RETAIL; credit limit from the legacy field".into(),
        ),
        (
            "AP-MST.DAT (suppliers)".into(),
            read("supplier").to_string(),
            imported(plan.suppliers.len()),
            "supplier balances are listed, not imported".into(),
        ),
        (
            "SLSREP.DAT (mechanics)".into(),
            read("sales_rep").to_string(),
            imported(plan.mechanics.len()),
            format!(
                "{} codes without a dash listed for reference, not imported",
                plan.reference_reps.len()
            ),
        ),
        (
            "AR-OS.DAT (open customer items)".into(),
            read("customer_outstanding").to_string(),
            imported(plan.opening.len()),
            format!(
                "{} open items (flag 1, balance not 0); {} skipped",
                plan.ar_open_rows, plan.ar_open_skipped
            ),
        ),
        (
            "PD-CQ.DAT (post-dated cheques)".into(),
            read("postdated_cheque").to_string(),
            imported(plan.cheques.len()),
            format!(
                "{} not imported",
                read("postdated_cheque") - plan.cheques.len() as i64
            ),
        ),
        (
            "AP-OS.DAT (supplier open items)".into(),
            read("supplier_outstanding").to_string(),
            "0".into(),
            format!(
                "{} suppliers with an open balance listed",
                plan.supplier_balances.len()
            ),
        ),
    ];
    for (a, b, c, d) in rows {
        let _ = writeln!(out, "| {a} | {b} | {c} | {d} |");
    }
    let _ = writeln!(out);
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
    let _ = writeln!(
        out,
        "| Σ skipped (customer not in master) | {} |",
        money_text(plan.open_skipped_total)
    );
    let _ = writeln!(
        out,
        "| Difference (must equal skipped) | {} |",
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

fn customer_section(out: &mut String, plan: &Plan) {
    let _ = writeln!(out, "## Customer opening balances");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Per customer: Σ open balances in the legacy file against the opening receivables imported. \
         The legacy ledger balance (sales − receipts) is information only: it is not the open-item total."
    );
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
            i.value.replace('|', "/"),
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
