//! Tauri build script. The command list comes from `sl-contract` (one source of
//! truth). Every command gets an `allow-<name>` permission, and this script writes
//! `capabilities/app-commands.json`, which grants all of them to the main window.
//! The file is generated (git-ignored), so a new contract command is allowed
//! without a hand edit.

// Build-script failures should stop the build with a message.
#![allow(clippy::expect_used, clippy::print_stdout)]

use std::fs;
use std::path::Path;
use std::process::Command;

/// The git short SHA for the version string (same rule as `sl-server`): `GITHUB_SHA`
/// in CI, otherwise `git rev-parse --short HEAD`, otherwise empty.
fn git_sha() -> String {
    let from_env = std::env::var("GITHUB_SHA")
        .ok()
        .filter(|s| s.len() >= 7)
        .map(|s| s[..7].to_string());
    let from_git = || {
        Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    from_env.or_else(from_git).unwrap_or_default()
}

macro_rules! command_names {
    ($( ($name:ident, $req:ident, $res:ident, $access:ident) ),* $(,)?) => {
        /// Every contract command, as passed to `AppManifest::commands`.
        const COMMAND_NAMES: &[&str] = &[ $( stringify!($name), )* ];
    };
}

sl_contract::for_each_command!(command_names);

fn main() {
    println!("cargo:rustc-env=GIT_SHA={}", git_sha());
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs/heads");
    write_app_commands_capability(Path::new("capabilities/app-commands.json"));
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMAND_NAMES)),
    )
    .expect("tauri build script failed");
}

/// Writes the capability that allows every app command for the main window.
/// Only rewritten when the content changes, so the build stays incremental.
fn write_app_commands_capability(path: &Path) {
    let permissions: Vec<String> = COMMAND_NAMES
        .iter()
        .map(|name| format!("allow-{}", name.replace('_', "-")))
        .collect();
    let capability = serde_json::json!({
        "$schema": "../gen/schemas/desktop-schema.json",
        "identifier": "app-commands",
        "description": "Every Storeline command, generated from sl-contract by build.rs",
        "windows": ["main"],
        "permissions": permissions,
    });
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&capability).expect("serialise capability")
    );
    if fs::read_to_string(path).ok().as_deref() != Some(text.as_str()) {
        fs::write(path, text).expect("write app-commands capability");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
