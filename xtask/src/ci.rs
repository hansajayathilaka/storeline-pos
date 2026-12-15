//! Local CI: runs the same checks as GitHub CI, in order (backend plan §9 slice 1):
//! `fmt --check`, `clippy -D warnings`, `check-deps`, `check-migrations`,
//! `seed-export --check`, `codegen --check`, `cargo deny` (when installed),
//! `nextest`, then the UI checks (when `ui/node_modules` exists).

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

fn cargo_subcommand_exists(name: &str) -> bool {
    Command::new(cargo())
        .args([name, "--version"])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn ui_checks() -> Result<()> {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    if !ui.join("node_modules").exists() {
        println!("==> ui checks: ui/node_modules missing (run `pnpm -C ui install`); skipped");
        return Ok(());
    }
    for script in ["lint", "check", "test", "build"] {
        println!("==> pnpm -C ui {script}");
        let status = crate::release::pnpm(&["-C", "ui", script]).status()?;
        if !status.success() {
            bail!("`pnpm -C ui {script}` failed");
        }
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
    if cargo_subcommand_exists("deny") {
        run_step("cargo deny check", &["deny", "check"])?;
    } else {
        println!("==> cargo deny check: cargo-deny is not installed; skipped (CI runs it)");
    }
    ui_checks()?;
    println!("ci: all checks passed");
    Ok(())
}
