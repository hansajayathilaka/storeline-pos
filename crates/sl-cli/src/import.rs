//! `sl-cli import` — the F22 data import (see `docs/04-plan/production-seeding.md`).
//!
//! The source is read through a read-only connection and hashed before and after the
//! read. A dry run plans the import and writes the report, but never creates or changes
//! the target. A real run creates or upgrades an empty target, writes the plan in one
//! transaction and then checks the stored receivables against the plan.

use anyhow::{Context, Result, bail};
use sl_domain::date::Timestamp;
use sl_infra_backup::now_utc_iso;
use sl_infra_sqlite::import::{self, Plan, RunInfo, Severity, Source, report};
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
}

pub fn run(args: ImportArgs) -> Result<()> {
    let mode = if args.final_run { "FINAL" } else { "TRIAL" };
    if !args.dry_run && args.target.is_none() {
        bail!("--target is required for a real import (use --dry-run to plan without a target)");
    }
    if args.company_name.trim().is_empty() {
        bail!("--company-name cannot be empty");
    }

    // Hash, read, hash again: the source must be the same bytes throughout.
    let before = import::hash_sources(&args.source)?;
    if before.is_empty() {
        bail!("no source file found at {}", args.source.display());
    }
    let plan = {
        let source = Source::open(&args.source)?;
        let extract = source.extract()?;
        let today = Timestamp::now_utc().colombo_date();
        import::build(&extract, today, args.company_name.trim())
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
            },
        );
        print_summary(&plan, None);
        if let Some(path) = &args.report {
            write_report(path, &text)?;
            println!("report written to {}", path.display());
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
        },
    );
    write_report(&report_path, &text)?;
    print_summary(&plan, Some(&written));
    println!("target: {}", target.display());
    println!("report: {}", report_path.display());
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

fn write_report(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text).with_context(|| format!("cannot write report {}", path.display()))
}

/// The summary printed after a run: counts, money and issue totals.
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
    println!(
        "{:<34} {:>8} {:>10}",
        "source table / record", "read", "imported"
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "stock -> items",
        read("stock"),
        imported("items")
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "categories (SET-CAT)",
        read("category"),
        plan.categories.len()
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "vehicle models (SET-VMOD)",
        read("vehicle_model"),
        plan.models.len()
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "customers (AR-MST)",
        read("customer"),
        imported("customers")
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "suppliers (AP-MST)",
        read("supplier"),
        imported("suppliers")
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "mechanics (SLSREP, dash codes)",
        read("sales_rep"),
        imported("mechanics")
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "open customer items (AR-OS)",
        plan.ar_open_rows,
        imported("opening_items")
    );
    println!(
        "{:<34} {:>8} {:>10}",
        "post-dated cheques (PD-CQ)",
        read("postdated_cheque"),
        imported("cheques")
    );
    println!();
    let imported_open: i64 = plan.opening.iter().map(|o| o.amount).sum();
    println!(
        "customer open balances: legacy {}  imported {}  skipped {}",
        import::plan::money_text(plan.legacy_open_total),
        import::plan::money_text(imported_open),
        import::plan::money_text(plan.open_skipped_total)
    );
    println!(
        "post-dated cheques: legacy {}  imported {}",
        import::plan::money_text(plan.pdc_legacy_total),
        import::plan::money_text(plan.pdc_imported_total)
    );
    println!(
        "supplier open balances listed (not imported): {} suppliers",
        plan.supplier_balances.len()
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
