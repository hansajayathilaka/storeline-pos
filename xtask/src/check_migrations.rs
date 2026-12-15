//! "Never edit an applied migration" against git history (backend plan §3.2).
//!
//! The `migrations_are_append_only` test pins the compiled SQL to `CHECKSUMS`,
//! but an edit that also rewrites `CHECKSUMS` would pass it. This step compares
//! with the merge-base of `HEAD` and `main` (or `origin/main`):
//! - every `CHECKSUMS` line at the base must still be there, unchanged and in the
//!   same position (new lines may only be appended);
//! - every migration file at the base must be byte-identical in the working tree.
//!
//! Skipped with a notice when git or a `main` branch is not available.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

const MIGRATIONS_DIR: &str = "crates/sl-infra-sqlite/migrations";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn git(root: &Path, args: &[&str]) -> Option<std::process::Output> {
    Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .ok()
}

fn merge_base(root: &Path) -> Option<String> {
    for main in ["main", "origin/main"] {
        if let Some(out) = git(root, &["merge-base", "HEAD", main])
            && out.status.success()
        {
            let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !sha.is_empty() {
                return Some(sha);
            }
        }
    }
    None
}

pub fn run() -> Result<()> {
    println!("==> check-migrations");
    let root = repo_root();
    let Some(base) = merge_base(&root) else {
        println!("check-migrations: no git or no `main` branch; skipped");
        return Ok(());
    };

    let checksums_path = format!("{MIGRATIONS_DIR}/CHECKSUMS");
    let Some(base_out) = git(&root, &["show", &format!("{base}:{checksums_path}")]) else {
        bail!("could not run `git show`");
    };
    if !base_out.status.success() {
        println!("check-migrations: no CHECKSUMS at {base}; nothing applied yet");
        return Ok(());
    }
    let base_checksums = String::from_utf8_lossy(&base_out.stdout).to_string();
    let current = std::fs::read_to_string(root.join(&checksums_path))
        .with_context(|| format!("reading {checksums_path}"))?;

    if let Err(problem) = appended_only(&base_checksums, &current) {
        bail!("{checksums_path}: {problem} (compared with {base})");
    }

    for (_, file) in entries(&base_checksums) {
        let path = format!("{MIGRATIONS_DIR}/{file}");
        let Some(out) = git(&root, &["diff", "--quiet", &base, "--", &path]) else {
            bail!("could not run `git diff`");
        };
        match out.status.code() {
            Some(0) => {}
            Some(1) => bail!(
                "applied migration `{path}` changed since {base}; add a new migration instead"
            ),
            _ => bail!(
                "`git diff` failed for {path}: {}",
                String::from_utf8_lossy(&out.stderr)
            ),
        }
    }

    println!("check-migrations: applied migrations unchanged since {base}");
    Ok(())
}

fn entries(checksums: &str) -> Vec<(&str, &str)> {
    checksums
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            Some((parts.next()?, parts.next()?))
        })
        .collect()
}

/// `current` must start with every entry of `base`, unchanged and in order.
pub fn appended_only(base: &str, current: &str) -> std::result::Result<(), String> {
    let base = entries(base);
    let current = entries(current);
    if current.len() < base.len() {
        return Err(format!(
            "{} applied migration(s) were removed",
            base.len() - current.len()
        ));
    }
    for (i, (b, c)) in base.iter().zip(&current).enumerate() {
        if b != c {
            return Err(format!(
                "line {} changed from `{} {}` to `{} {}`; applied migrations are append-only",
                i + 1,
                b.0,
                b.1,
                c.0,
                c.1
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "aaa  0001_a.sql\nbbb  0002_b.sql\n";

    #[test]
    fn appending_is_allowed() {
        assert!(appended_only(BASE, "aaa  0001_a.sql\nbbb  0002_b.sql\nccc  0003_c.sql\n").is_ok());
        assert!(appended_only(BASE, BASE).is_ok());
    }

    #[test]
    fn changed_hash_is_refused() {
        assert!(appended_only(BASE, "aaa  0001_a.sql\nzzz  0002_b.sql\n").is_err());
    }

    #[test]
    fn reorder_or_removal_is_refused() {
        assert!(appended_only(BASE, "bbb  0002_b.sql\naaa  0001_a.sql\n").is_err());
        assert!(appended_only(BASE, "aaa  0001_a.sql\n").is_err());
        assert!(
            appended_only(BASE, "aaa  0001_a.sql\nccc  0003_c.sql\nbbb  0002_b.sql\n").is_err()
        );
    }
}
