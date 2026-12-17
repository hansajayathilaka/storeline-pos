//! `sl-cli` — maintenance commands for a Storeline database (backend plan §4.6):
//! `seed`, `migrate`, `backup`, `check`, `fts-rebuild`, and `import` (F22, the data
//! import of the shop's legacy extract).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use sl_app::seed::{SeedProfile, SeedReport};
use sl_infra_backup::{BackupPace, create_backup};
use sl_infra_sqlite::seed::{self, SeedOptions};
use sl_infra_sqlite::{Db, OpenMode, bootstrap, fts, maintenance, migrations, schema_version};

mod export_masters;
mod import;
use std::path::{Path, PathBuf};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser)]
#[command(name = "sl-cli", version, about = "Storeline database maintenance")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Load the master-data seed fixture (development, demo and training only).
    Seed {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        fixture: PathBuf,
        #[arg(long, value_enum, default_value_t = Profile::Base)]
        profile: Profile,
        /// Required with `--profile demo`: creates users with known PINs.
        #[arg(long)]
        allow_demo_users: bool,
        /// Report what would change and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Create or upgrade the database schema (backs up before an upgrade).
    Migrate {
        #[arg(long)]
        db: PathBuf,
        /// Only print the schema version; change nothing.
        #[arg(long)]
        status: bool,
    },
    /// Take a verified online backup.
    Backup {
        #[arg(long)]
        db: PathBuf,
        /// Folder for the backup file and its manifest.
        #[arg(long)]
        out: PathBuf,
    },
    /// Run the integrity, audit-chain and foreign-key checks.
    Check {
        #[arg(long)]
        db: PathBuf,
    },
    /// Rebuild the item search index.
    FtsRebuild {
        #[arg(long)]
        db: PathBuf,
    },
    /// Import the legacy shop extract (F22): masters and open balances into a new
    /// database. Use --dry-run first; see docs/04-plan/production-seeding.md.
    Import {
        /// The decoded legacy database, or the folder that contains `buddhika.db`.
        #[arg(long, default_value = "legacy/extracted/buddhika.db")]
        source: PathBuf,
        /// The database to create (or upgrade, when empty). Required unless --dry-run.
        #[arg(long)]
        target: Option<PathBuf>,
        /// Plan and report only: nothing is written to the target.
        #[arg(long)]
        dry_run: bool,
        /// Mark the run FINAL (the cut-off import). Without it the run is a TRIAL.
        #[arg(long = "final")]
        final_run: bool,
        /// The company name of the new database.
        #[arg(long, default_value = "Buddhika Motors")]
        company_name: String,
        /// Where to write the reconciliation report (default: next to the target). The
        /// missing-pieces CSV is written next to it, with a `.csv` extension.
        #[arg(long)]
        report: Option<PathBuf>,
        /// Also import the open customer items and the pending post-dated cheques. Off by
        /// default: the clean go-live starts with masters only (balances entered by hand).
        #[arg(long = "include-opening")]
        include_opening: bool,
    },
    /// Write the legacy master-data package (items, categories, customers, suppliers,
    /// mechanics and the related lists; no transactions) for the app's Master import
    /// screen. Reads the extract read-only. See docs/04-plan/production-seeding.md.
    ExportMasters {
        /// The decoded legacy database, or the folder that contains `buddhika.db`.
        #[arg(long, default_value = "legacy/extracted/buddhika.db")]
        source: PathBuf,
        /// The package file to write (JSON, UTF-8). Replaced if it exists.
        #[arg(long)]
        output: PathBuf,
        /// Where to write the Markdown report of the export (counts, adjustments, rows left out).
        #[arg(long)]
        report: Option<PathBuf>,
        /// The company name written into the package.
        #[arg(long, default_value = "Buddhika Motors")]
        company_name: String,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Profile {
    Base,
    Demo,
}

impl From<Profile> for SeedProfile {
    fn from(p: Profile) -> Self {
        match p {
            Profile::Base => Self::Base,
            Profile::Demo => Self::Demo,
        }
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Seed {
            db,
            fixture,
            profile,
            allow_demo_users,
            dry_run,
        } => run_seed(&db, &fixture, profile.into(), allow_demo_users, dry_run),
        Command::Migrate { db, status } => run_migrate(&db, status),
        Command::Backup { db, out } => run_backup(&db, &out),
        Command::Check { db } => run_check(&db),
        Command::FtsRebuild { db } => run_fts_rebuild(&db),
        Command::Import {
            source,
            target,
            dry_run,
            final_run,
            company_name,
            report,
            include_opening,
        } => import::run(import::ImportArgs {
            source,
            target,
            dry_run,
            final_run,
            company_name,
            report,
            include_opening,
        }),
        Command::ExportMasters {
            source,
            output,
            report,
            company_name,
        } => export_masters::run(export_masters::ExportArgs {
            source,
            output,
            report,
            company_name,
        }),
    }
}

/// Create or upgrade the database, taking the pre-upgrade backup next to it.
fn upgrade(db: &Path) -> Result<sl_infra_sqlite::BootstrapReport> {
    let parent = db
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    Ok(bootstrap(db, &parent.join("backups"), APP_VERSION)?)
}

/// The schema version of an existing file, read without changing it.
fn current_schema(path: &Path) -> Result<i32> {
    let db = open_existing(path, OpenMode::ReadOnly)?;
    Ok(db.read(migrations::current_version)?)
}

/// Open an existing database without changing its schema.
fn open_existing(path: &Path, mode: OpenMode) -> Result<Db> {
    if !path.is_file() {
        bail!("database {} does not exist", path.display());
    }
    Ok(Db::open(path, mode)?)
}

/// Open an existing database that is already on this app's schema.
fn open_current(path: &Path, mode: OpenMode) -> Result<Db> {
    let found = current_schema(path)?;
    if found != schema_version() {
        bail!(
            "database schema version is {found}, this app needs {}; run `sl-cli migrate`",
            schema_version()
        );
    }
    open_existing(path, mode)
}

fn run_seed(
    db_path: &Path,
    fixture: &Path,
    profile: SeedProfile,
    allow_demo_users: bool,
    dry_run: bool,
) -> Result<()> {
    let bytes = std::fs::read(fixture)
        .with_context(|| format!("cannot read fixture {}", fixture.display()))?;
    // Refuse a bad file or profile before the database is even created.
    if let Err(errors) = sl_app::seed::parse(&bytes) {
        bail!("the seed file is not valid:\n  {}", errors.join("\n  "));
    }
    if profile == SeedProfile::Demo && !allow_demo_users {
        bail!("--profile demo creates users with known PINs; add --allow-demo-users");
    }

    let db = match (dry_run, db_path.exists()) {
        // A dry run may not create or upgrade a file.
        (true, false) => Db::open_in_memory()?,
        (true, true) => open_current(db_path, OpenMode::ReadWrite)?,
        (false, _) => {
            upgrade(db_path)?;
            open_existing(db_path, OpenMode::ReadWrite)?
        }
    };

    let source_name = fixture
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let report = seed::apply(
        &db,
        &bytes,
        SeedOptions {
            profile,
            allow_demo_users,
            dry_run,
            source_name: &source_name,
            app_version: APP_VERSION,
            actor_user_id: 1,
            audit_action: "seed.applied",
            client: Some("sl-cli"),
            keep_company_details: false,
        },
    )?;
    print_report(&report);
    Ok(())
}

fn print_report(report: &SeedReport) {
    println!(
        "{:<20} {:>6} {:>9} {:>8} {:>10} {:>9}",
        "entity", "file", "inserted", "updated", "unchanged", "rejected"
    );
    for r in &report.rows {
        println!(
            "{:<20} {:>6} {:>9} {:>8} {:>10} {:>9}",
            r.entity, r.file, r.inserted, r.updated, r.unchanged, r.rejected
        );
    }
    for issue in &report.issues {
        println!("rejected: {issue}");
    }
    if report.dry_run {
        println!("dry run: nothing was written");
    }
}

fn run_migrate(db: &Path, status: bool) -> Result<()> {
    if status {
        let found = if db.exists() { current_schema(db)? } else { 0 };
        println!("schema version {found}, latest {}", schema_version());
        return Ok(());
    }
    let report = upgrade(db)?;
    println!(
        "schema version {} -> {}{}",
        report.from_version,
        report.to_version,
        if report.backed_up {
            " (pre-upgrade backup taken)"
        } else {
            ""
        }
    );
    Ok(())
}

fn run_backup(db_path: &Path, out: &Path) -> Result<()> {
    let db = open_current(db_path, OpenMode::ReadWrite)?;
    std::fs::create_dir_all(out)?;
    let stamp: String = sl_infra_backup::now_utc_iso()
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let path = out.join(format!("shop_{stamp}.db"));
    let version = schema_version();
    let manifest = db.read(|conn| {
        Ok(create_backup(
            conn,
            &path,
            version,
            version,
            BackupPace::Online,
            APP_VERSION,
        )?)
    })?;
    maintenance::record_manual_backup(&db, &path, &manifest, APP_VERSION)?;
    println!("backup written to {}", path.display());
    Ok(())
}

fn run_check(db_path: &Path) -> Result<()> {
    let db = open_current(db_path, OpenMode::ReadOnly)?;
    let problems = db.read(maintenance::check)?;
    if problems.is_empty() {
        println!("check: ok (IC-1, IC-2, IC-8, audit chain, foreign keys, integrity)");
        return Ok(());
    }
    for problem in &problems {
        println!("{problem}");
    }
    bail!("check: {} problem(s) found", problems.len());
}

fn run_fts_rebuild(db_path: &Path) -> Result<()> {
    let db = open_current(db_path, OpenMode::ReadWrite)?;
    let rows = sl_infra_sqlite::SqliteStore::new(db).write(|tx| fts::rebuild(tx.conn()))?;
    println!("fts-rebuild: {rows} items indexed");
    Ok(())
}
