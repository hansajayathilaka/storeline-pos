//! Local CI: runs the same checks as GitHub CI, in order (backend plan §9 slice 1):
//! `fmt --check`, `clippy -D warnings`, `check-deps`, `check-migrations`,
//! `seed-export --check`, `codegen --check`, `cargo deny` (when installed),
//! `nextest`, then the UI checks (when `ui/node_modules` exists) and the desktop shell
//! (`storeline-desktop`: the UI desktop build, then clippy; needs the Tauri system
//! packages on Linux, see docs/04-plan/dev-environment.md).
//!
//! The workspace-wide clippy and nextest runs exclude `storeline-desktop`: it needs the
//! webview libraries and a built `ui/dist-tauri` to compile, so it is checked on its own.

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

/// The desktop shell: builds the UI for Tauri (`ui/dist-tauri`, which the app embeds at
/// compile time), then clippies `storeline-desktop` with `-D warnings`.
fn desktop_checks() -> Result<()> {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    if !ui.join("node_modules").exists() {
        println!("==> desktop check: ui/node_modules missing (run `pnpm -C ui install`); skipped");
        return Ok(());
    }
    println!("==> pnpm -C ui build:tauri");
    let status = crate::release::pnpm(&["-C", "ui", "build:tauri"]).status()?;
    if !status.success() {
        bail!("`pnpm -C ui build:tauri` failed");
    }
    run_step(
        "cargo clippy -p storeline-desktop --locked --all-targets -- -D warnings",
        &[
            "clippy",
            "-p",
            "storeline-desktop",
            "--locked",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    // The clippy run above executed the build script that writes the generated capability.
    crate::check_tauri::run()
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
        "cargo clippy --locked --workspace --exclude storeline-desktop --all-targets -- -D warnings",
        &[
            "clippy",
            "--locked",
            "--workspace",
            "--exclude",
            "storeline-desktop",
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
        "cargo nextest run --locked --workspace --exclude storeline-desktop",
        &[
            "nextest",
            "run",
            "--locked",
            "--workspace",
            "--exclude",
            "storeline-desktop",
        ],
    )?;
    if cargo_subcommand_exists("deny") {
        run_step("cargo deny check", &["deny", "check"])?;
    } else {
        println!("==> cargo deny check: cargo-deny is not installed; skipped (CI runs it)");
    }
    ui_checks()?;
    desktop_checks()?;
    println!("ci: all checks passed");
    Ok(())
}
