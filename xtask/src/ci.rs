//! Local CI: runs the same checks as GitHub CI, in order (backend plan §9 slice 1):
//! `fmt --check`, `clippy -D warnings`, `check-deps`, `check-migrations`,
//! `seed-export --check`, `codegen --check`, `nextest`.

use anyhow::{Result, bail};
use std::process::Command;

fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

fn run_step(label: &str, args: &[&str]) -> Result<()> {
    println!("==> {label}");
    let status = Command::new(cargo()).args(args).status()?;
    if !status.success() {
        bail!("`cargo {}` failed", args.join(" "));
    }
    Ok(())
}

pub fn run() -> Result<()> {
    run_step("cargo fmt --all --check", &["fmt", "--all", "--check"])?;
    run_step(
        "cargo clippy --locked --workspace --all-targets -- -D warnings",
        &[
            "clippy",
            "--locked",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    crate::check_deps::run()?;
    crate::check_migrations::run()?;
    crate::seed_export::run(&["--check".to_string()])?;
    crate::codegen::run(&["--check".to_string()])?;
    run_step(
        "cargo nextest run --locked --workspace",
        &["nextest", "run", "--locked", "--workspace"],
    )?;
    println!("ci: all checks passed");
    Ok(())
}
