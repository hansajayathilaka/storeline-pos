//! `sl-cli export-masters` — the legacy master-data package for the Master import screen.
//!
//! The source is read through a read-only connection and hashed before and after the
//! read (the same guard as `sl-cli import`). Nothing is written to the source. The
//! package is a `storeline-seed` v1 file: masters only, no transactions and no
//! balances. The package is parsed again with the app's own parser before it is
//! written, so the file that is written is one the app accepts.

use anyhow::{Context, Result, bail};
use sl_domain::date::Timestamp;
use sl_infra_sqlite::import::{
    self, Plan, Severity, Source,
    export::{self, Export, ExportOptions},
    plan::Options,
};
use sl_infra_sqlite::seed::sha256_hex;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The arguments of `sl-cli export-masters`.
pub struct ExportArgs {
    pub source: PathBuf,
    pub output: PathBuf,
    pub report: Option<PathBuf>,
    pub company_name: String,
}

pub fn run(args: ExportArgs) -> Result<()> {
    if args.company_name.trim().is_empty() {
        bail!("--company-name cannot be empty");
    }
    let before = import::hash_sources(&args.source)?;
    if before.is_empty() {
        bail!("no source file found at {}", args.source.display());
    }
    let now = Timestamp::now_utc();
    let date = now.to_iso8601().chars().take(10).collect::<String>();
    let (plan, package) = {
        let source = Source::open(&args.source)?;
        let extract = source.extract()?;
        let plan = import::build(
            &extract,
            now.colombo_date(),
            args.company_name.trim(),
            Options {
                include_opening: false,
            },
        );
        let package = export::to_package(
            &plan,
            &ExportOptions {
                company_name: args.company_name.trim(),
                generated_from: &format!("legacy master export {date}"),
            },
        )
        .map_err(|errors| {
            anyhow::anyhow!(
                "the package does not pass the seed validation (a conversion defect):\n  {}",
                errors.join("\n  ")
            )
        })?;
        (plan, package)
    };
    let after = import::hash_sources(&args.source)?;
    if before != after {
        bail!(
            "the source files changed while they were read; nothing was written, run the export again"
        );
    }

    let json = export::to_json(&package.file)?;
    // The app's own parser must accept what is written.
    sl_app::seed::parse(json.as_bytes()).map_err(|errors| {
        anyhow::anyhow!(
            "the written package is not valid:\n  {}",
            errors.join("\n  ")
        )
    })?;

    write_file(&args.output, json.as_bytes())?;
    let bytes = json.len();
    let digest = sha256_hex(json.as_bytes());

    let source_names = before.keys().cloned().collect::<Vec<_>>().join(", ");
    if let Some(report) = &args.report {
        let text = render_report(&ReportInput {
            plan: &plan,
            package: &package,
            output: &args.output,
            bytes,
            digest: &digest,
            source_names: &source_names,
            hashes: &before,
            date: &date,
        });
        write_file(report, text.as_bytes())?;
        println!("report written to {}", report.display());
    }

    print_summary(&package);
    println!(
        "package written to {} ({} bytes, sha256 {digest})",
        args.output.display(),
        bytes
    );
    println!("app version {APP_VERSION}; source hashes unchanged");
    Ok(())
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
}

fn print_summary(package: &Export) {
    println!("package counts:");
    for (entity, count) in &package.summary.counts {
        println!("  {entity:<16} {count:>7}");
    }
    println!(
        "adjusted values: {}; rows left out: {}",
        package.summary.adjustments.len(),
        package.summary.dropped.len()
    );
}

/// Everything the report shows.
struct ReportInput<'a> {
    plan: &'a Plan,
    package: &'a Export,
    output: &'a Path,
    bytes: usize,
    digest: &'a str,
    source_names: &'a str,
    hashes: &'a BTreeMap<String, String>,
    date: &'a str,
}

/// The Markdown report. It holds counts, codes of adjusted and left-out rows and the
/// reasons. It holds no names, addresses or phone numbers.
fn render_report(r: &ReportInput<'_>) -> String {
    let mut out = String::new();
    let summary = &r.package.summary;
    let _ = writeln!(out, "# Buddhika Motors master data package\n");
    let _ = writeln!(out, "- Exported on: {}", r.date);
    let _ = writeln!(out, "- Storeline version: {APP_VERSION}");
    let _ = writeln!(out, "- Source: {}", r.source_names);
    for (name, hash) in r.hashes {
        let _ = writeln!(out, "  - `{name}` sha256 `{hash}`");
    }
    let _ = writeln!(out, "- Package: `{}`", r.output.display());
    let _ = writeln!(out, "- Package size: {} bytes", r.bytes);
    let _ = writeln!(out, "- Package sha256: `{}`", r.digest);
    let _ = writeln!(
        out,
        "- Format: storeline-seed v1 (masters only, no balances)\n"
    );

    let _ = writeln!(out, "## Counts in the package\n");
    let _ = writeln!(out, "| Entity | Rows |\n|---|---:|");
    for (entity, count) in &summary.counts {
        let _ = writeln!(out, "| {entity} | {count} |");
    }

    let _ = writeln!(out, "\n## Legacy totals\n");
    let _ = writeln!(out, "| Legacy table | Rows |\n|---|---:|");
    for (table, count) in &r.plan.table_counts {
        let _ = writeln!(out, "| {table} | {count} |");
    }

    let _ = writeln!(out, "\n## Import issues found while reading\n");
    let _ = writeln!(
        out,
        "- Errors: {}\n- Warnings and information: {}",
        r.plan.issue_count(Severity::Error),
        r.plan.issue_count(Severity::Warning) + r.plan.issue_count(Severity::Info)
    );

    let _ = writeln!(out, "\n## Gaps recorded by the legacy reader\n");
    let totals = export_gap_totals(r.plan);
    if totals.is_empty() {
        let _ = writeln!(out, "None.");
    } else {
        let _ = writeln!(out, "| Kind | Outcome | Records |\n|---|---|---:|");
        for ((kind, outcome), n) in &totals {
            let _ = writeln!(out, "| {kind} | {outcome} | {n} |");
        }
    }

    let _ = writeln!(out, "\n## Values changed to fit the format\n");
    write_rows(&mut out, &summary.adjustments);

    let _ = writeln!(out, "\n## Rows left out\n");
    write_rows(&mut out, &summary.dropped);

    let _ = writeln!(out, "\n## Not in the legacy masters (set in the app)\n");
    let _ = writeln!(
        out,
        "- Units: every item is `PCS` (pieces). The legacy stock file has no unit.\n\
         - Items: all marked as stock items; no barcodes; reorder quantity 0; no minimum price.\n\
         - Categories: default margin 0 (the item margins are imported).\n\
         - Mechanics: commission rate 0 (the legacy file has no rate). Set it on each mechanic.\n\
         - Suppliers: payment terms {} days; city blank.\n\
         - Customers: group RETAIL; city blank; on hold no.\n\
         - Countries, banks and units: the usual lists (Sri Lankan banks; China, India, Japan, Sri Lanka, Thailand).\n\
         - Company: name only. Address, phones and registration numbers are entered in the app.\n\
         - Demo users: none. No opening stock, balances or cheques (owner decision D5).",
        export::DEFAULT_TERMS_DAYS
    );
    out
}

fn export_gap_totals(plan: &Plan) -> BTreeMap<(String, String), usize> {
    let mut totals = BTreeMap::new();
    for g in &plan.gaps {
        *totals
            .entry((g.kind.to_string(), g.outcome.to_string()))
            .or_default() += 1;
    }
    totals
}

fn write_rows(out: &mut String, rows: &[export::Adjustment]) {
    if rows.is_empty() {
        let _ = writeln!(out, "None.");
        return;
    }
    let _ = writeln!(out, "| Entity | Code | Change |\n|---|---|---|");
    for row in rows {
        let _ = writeln!(out, "| {} | `{}` | {} |", row.entity, row.code, row.change);
    }
}
