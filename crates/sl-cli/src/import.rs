//! `sl-cli import` — the F22 data import (see `docs/04-plan/production-seeding.md`).
//!
//! The source is read through a read-only connection and hashed before and after the
//! read. A dry run plans the import and writes the report, but never creates or changes
//! the target. A real run creates or upgrades an empty target, writes the plan in one
//! transaction and then checks the stored receivables against the plan.
//!
//! The default is the clean go-live: masters only. Open customer items and pending
//! post-dated cheques are not imported unless `--include-opening` is given.

use anyhow::{Context, Result, bail};
use sl_domain::date::Timestamp;
use sl_infra_backup::now_utc_iso;
use sl_infra_sqlite::import::{self, Plan, RunInfo, Severity, Source, plan::Options, report};
use sl_infra_sqlite::{Db, OpenMode, bootstrap, maintenance, migrations, schema_version};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The arguments of `sl-cli import`.
pub struct ImportArgs {
    pub source: PathBuf,
    pub target: Option<PathBuf>,
    pub dry_run: bool,
    pub final_run: bool,
    pub company_name: String,
    pub report: Option<PathBuf>,
    pub include_opening: bool,
}

pub fn run(args: ImportArgs) -> Result<()> {
    let mode = if args.final_run { "FINAL" } else { "TRIAL" };
    if !args.dry_run && args.target.is_none() {
        bail!("--target is required for a real import (use --dry-run to plan without a target)");
    }
    if args.company_name.trim().is_empty() {
        bail!("--company-name cannot be empty");
    }
    let options = Options {
        include_opening: args.include_opening,
    };

    // Hash, read, hash again: the source must be the same bytes throughout.
    let before = import::hash_sources(&args.source)?;
    if before.is_empty() {
        bail!("no source file found at {}", args.source.display());
    }
    let plan = {
        let source = Source::open(&args.source)?;
        let extract = source.extract()?;
        let today = Timestamp::now_utc().colombo_date();
        import::build(&extract, today, args.company_name.trim(), options)
    };
    let after = import::hash_sources(&args.source)?;
    if before != after {
        bail!(
            "the source files changed while they were read; nothing was written, run the import again"
        );
    }

    let source_names = before.keys().cloned().collect::<Vec<_>>().join(", ");
    let started_at = now_utc_iso();

    if args.dry_run {
        if let Some(target) = &args.target {
            check_target_for_dry_run(target)?;
        }
        print_summary(&plan, None);
        if let Some(path) = &args.report {
            let csv = csv_path(path);
            let text = report::render(
                &plan,
                &report::ReportContext {
                    mode,
                    dry_run: true,
                    source_names: &source_names,
                    hashes_before: &before,
                    hashes_after: &after,
                    target: None,
                    written: None,
                    app_version: APP_VERSION,
                    gaps_file: file_name(&csv),
                },
            );
            write_outputs(path, &text, &csv, &plan)?;
            println!("report written to {}", path.display());
            println!("missing pieces written to {}", csv.display());
        }
        println!("dry run: nothing was written");
        return Ok(());
    }

    let target = args.target.clone().context("--target is required")?;
    refuse_non_empty_target(&target)?;
    let db = open_target(&target)?;
    let written = import::apply(
        &db,
        &plan,
        &RunInfo {
            mode,
            started_at,
            finished_at: now_utc_iso(),
            source_names: source_names.clone(),
            hashes: before.clone(),
            app_version: APP_VERSION,
        },
    )?;
    let check = db.read(maintenance::check)?;
    drop(db);

    let report_path = args
        .report
        .clone()
        .unwrap_or_else(|| default_report_path(&target));
    let csv = csv_path(&report_path);
    let text = report::render(
        &plan,
        &report::ReportContext {
            mode,
            dry_run: false,
            source_names: &source_names,
            hashes_before: &before,
            hashes_after: &after,
            target: Some(&target.display().to_string()),
            written: Some(&written),
            app_version: APP_VERSION,
            gaps_file: file_name(&csv),
        },
    );
    write_outputs(&report_path, &text, &csv, &plan)?;
    print_summary(&plan, Some(&written));
    println!("target: {}", target.display());
    println!("report: {}", report_path.display());
    println!("missing pieces: {}", csv.display());
    if check.is_empty() {
        println!("integrity: ok");
    } else {
        println!(
            "integrity: {} check(s) report differences; the opening journal entry is not posted yet (see the report and the production seeding guide):",
            check.len()
        );
        for line in check.iter().take(5) {
            println!("  {line}");
        }
    }
    Ok(())
}

/// A dry run may look at an existing target, read-only. It never migrates it.
fn check_target_for_dry_run(target: &Path) -> Result<()> {
    if !target.is_file() {
        println!(
            "target {} does not exist yet: a real run would create it",
            target.display()
        );
        return Ok(());
    }
    let db = Db::open(target, OpenMode::ReadOnly)?;
    let version = db.read(migrations::current_version)?;
    if version != schema_version() {
        println!(
            "target schema is {version}, this app needs {}: a real run would upgrade it (with a backup) and then refuse if it holds data",
            schema_version()
        );
        return Ok(());
    }
    db.read(import::ensure_fresh)
        .map_err(|e| anyhow::anyhow!("a real run would refuse this target: {e}"))?;
    println!(
        "target {} is empty: a real run would import into it",
        target.display()
    );
    Ok(())
}

/// Refuse an existing target that already holds data, before anything is migrated.
fn refuse_non_empty_target(target: &Path) -> Result<()> {
    if !target.is_file() {
        return Ok(());
    }
    let db = Db::open(target, OpenMode::ReadOnly)?;
    let version = db.read(migrations::current_version)?;
    if version == schema_version() {
        db.read(import::ensure_fresh)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    Ok(())
}

/// Create the target when it does not exist, or upgrade it (with a backup), then open it.
fn open_target(target: &Path) -> Result<Db> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    bootstrap(target, &parent.join("backups"), APP_VERSION)?;
    Ok(Db::open(target, OpenMode::ReadWrite)?)
}

/// `<target>.import-report.md`, next to the target.
fn default_report_path(target: &Path) -> PathBuf {
    let mut name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "import".into());
    name.push_str(".import-report.md");
    target.with_file_name(name)
}

/// The missing-pieces CSV: the report path with a `.csv` extension, in the same folder.
fn csv_path(report: &Path) -> PathBuf {
    report.with_extension("csv")
}

fn file_name(path: &Path) -> Option<&str> {
    path.file_name().and_then(|n| n.to_str())
}

/// Write the Markdown report and the missing-pieces CSV, creating the folder if needed.
fn write_outputs(report_path: &Path, text: &str, csv: &Path, plan: &Plan) -> Result<()> {
    write_file(report_path, text)?;
    write_file(csv, &report::gaps_csv(plan))
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// The summary printed after a run: records read, imported and missing, balances and
/// the issue counts.
fn print_summary(plan: &Plan, written: Option<&import::Written>) {
    let imported = |key: &str| -> i64 {
        written
            .and_then(|w| w.stored.get(key).copied())
            .unwrap_or(match key {
                "items" => plan.items.len() as i64,
                "customers" => plan.customers.len() as i64,
                "suppliers" => plan.suppliers.len() as i64,
                "mechanics" => plan.mechanics.len() as i64,
                "cheques" => plan.cheques.len() as i64,
                "opening_items" => plan.opening.len() as i64,
                _ => 0,
            })
    };
    let read = |key: &str| plan.table_counts.get(key).copied().unwrap_or(0);
    let missing = |kind: &str| plan.missing_count(kind) as i64;
    let check = |kind: &str| plan.check_count(kind) as i64;
    println!(
        "{:<30} {:>7} {:>9} {:>8} {:>9}",
        "source table / record", "read", "imported", "missing", "to check"
    );
    let line = |label: &str, r: i64, i: i64, m: i64, c: i64| {
        println!("{label:<30} {r:>7} {i:>9} {m:>8} {c:>9}");
    };
    line(
        "stock -> items",
        read("stock"),
        imported("items"),
        missing(import::plan::kind::ITEM),
        check(import::plan::kind::ITEM),
    );
    line(
        "categories (SET-CAT)",
        read("category"),
        plan.categories.len() as i64,
        missing(import::plan::kind::CATEGORY),
        check(import::plan::kind::CATEGORY),
    );
    line(
        "vehicle models (SET-VMOD)",
        read("vehicle_model"),
        plan.models.len() as i64,
        0,
        0,
    );
    line(
        "customers (AR-MST)",
        read("customer"),
        imported("customers"),
        missing(import::plan::kind::CUSTOMER),
        check(import::plan::kind::CUSTOMER),
    );
    line(
        "suppliers (AP-MST + lists)",
        read("supplier") + read("supplier_list"),
        imported("suppliers"),
        missing(import::plan::kind::SUPPLIER),
        check(import::plan::kind::SUPPLIER),
    );
    line(
        "mechanics (SLSREP)",
        read("sales_rep"),
        imported("mechanics"),
        missing(import::plan::kind::MECHANIC),
        check(import::plan::kind::MECHANIC),
    );
    line(
        "open customer items (AR-OS)",
        plan.ar_open_rows,
        imported("opening_items"),
        if plan.include_opening {
            plan.ar_open_skipped
        } else {
            plan.ar_open_rows
        },
        0,
    );
    line(
        "post-dated cheques (PD-CQ)",
        read("postdated_cheque"),
        imported("cheques"),
        missing(import::plan::kind::CHEQUE),
        check(import::plan::kind::CHEQUE),
    );
    println!();
    let balances = if plan.include_opening {
        "included (--include-opening)"
    } else {
        "NOT imported (clean go-live: enter them by hand)"
    };
    println!("balances: {balances}");
    println!(
        "customer open balances: legacy {}  imported {}  not imported {}",
        import::plan::money_text(plan.legacy_open_total),
        import::plan::money_text(plan.opening.iter().map(|o| o.amount).sum()),
        import::plan::money_text(plan.open_skipped_total)
    );
    println!(
        "post-dated cheques: pending legacy {}  imported {}",
        import::plan::money_text(plan.pdc_legacy_total),
        import::plan::money_text(plan.pdc_imported_total)
    );
    println!(
        "supplier open balances listed (not imported): {} suppliers",
        plan.supplier_balances.len()
    );
    let gaps_missing = plan.gaps.iter().filter(|g| g.is_missing()).count();
    println!(
        "missing pieces: {} records removed, skipped or not imported; {} to check (see the CSV)",
        gaps_missing,
        plan.gaps.len() - gaps_missing
    );
    println!(
        "issues: {} error, {} warning, {} info",
        plan.issue_count(Severity::Error),
        plan.issue_count(Severity::Warning),
        plan.issue_count(Severity::Info)
    );
    let mut by_problem: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for issue in &plan.issues {
        if issue.severity == Severity::Error {
            *by_problem
                .entry((issue.file, issue.problem.as_str()))
                .or_default() += 1;
        }
    }
    for ((file, problem), n) in by_problem {
        println!("  ERROR {file}: {problem} x{n}");
    }
}
