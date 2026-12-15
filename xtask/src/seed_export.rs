//! `cargo xtask seed-export [--check]` — the seed fixture (backend plan §5).
//!
//! The fixture is produced by `ui/scripts/export-seed.ts`. `--check` always
//! validates the committed file with the Rust model; when the UI dependencies
//! are installed it also compares the file with a fresh export, so a change to
//! the mock data cannot drift from the fixture.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = "fixtures/seed/storeline-seed.v1.json";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn exporter(args: &[&str]) -> Result<()> {
    let status = Command::new("pnpm")
        .arg("-C")
        .arg(root().join("ui"))
        .args(["run", "seed:export"])
        .args(args)
        .status()
        .context("cannot run pnpm")?;
    if !status.success() {
        bail!("the seed exporter failed");
    }
    Ok(())
}

fn validate() -> Result<()> {
    let path = root().join(FIXTURE);
    let bytes = std::fs::read(&path).with_context(|| format!("cannot read {FIXTURE}"))?;
    if let Err(errors) = sl_app::seed::parse(&bytes) {
        bail!("{FIXTURE} is not valid:\n  {}", errors.join("\n  "));
    }
    println!("seed-export: {FIXTURE} is valid");
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    match args {
        [] => {
            exporter(&[])?;
            validate()
        }
        [flag] if flag == "--check" => {
            validate()?;
            if root().join("ui/node_modules/.bin/tsx").exists() {
                exporter(&["--check"])
            } else {
                println!(
                    "seed-export: ui dependencies are not installed; \
                     skipped the comparison with a fresh export"
                );
                Ok(())
            }
        }
        _ => bail!("usage: cargo xtask seed-export [--check]"),
    }
}
