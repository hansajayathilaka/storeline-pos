//! Stamps the git short SHA into the binary (backend plan §8): `GITHUB_SHA` in CI
//! (the first 7 characters), otherwise `git rev-parse --short HEAD`, otherwise
//! empty. `sl-server --version` prints `<version>+<sha>`.

use std::process::Command;

fn from_git() -> Option<String> {
    Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn main() {
    let sha = std::env::var("GITHUB_SHA")
        .ok()
        .filter(|s| s.len() >= 7)
        .map(|s| s[..7].to_string())
        .or_else(from_git)
        .unwrap_or_default();
    println!("cargo:rustc-env=GIT_SHA={sha}");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/refs/heads");
}
