//! End-to-end runs of the `sl-cli` binary on temporary databases.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::path::Path;
use std::process::{Command, Output};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/seed/storeline-seed.v1.json"
);

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sl-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn ok(args: &[&str]) -> String {
    let out = cli(args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn seed_twice_then_check_backup_and_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("data").join("shop.db");
    let seed = ["seed", "--db", path(&db), "--fixture", FIXTURE];

    let first = ok(&seed);
    assert!(first.contains("items"), "{first}");
    let second = ok(&seed);
    let items = second.lines().find(|l| l.starts_with("items ")).unwrap();
    assert_eq!(
        items.split_whitespace().collect::<Vec<_>>(),
        ["items", "120", "0", "0", "120", "0"]
    );

    assert!(ok(&["check", "--db", path(&db)]).contains("check: ok"));
    assert!(ok(&["fts-rebuild", "--db", path(&db)]).contains("121 items"));
    assert!(ok(&["migrate", "--db", path(&db), "--status"]).contains("schema version 23"));

    let out = dir.path().join("backups");
    ok(&["backup", "--db", path(&db), "--out", path(&out)]);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
    assert!(ok(&["check", "--db", path(&db)]).contains("check: ok"));
}

#[test]
fn dry_run_creates_no_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("shop.db");
    let out = ok(&["seed", "--db", path(&db), "--fixture", FIXTURE, "--dry-run"]);
    assert!(out.contains("nothing was written"));
    assert!(!db.exists());
}

#[test]
fn demo_profile_needs_explicit_permission() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("shop.db");
    let out = cli(&[
        "seed",
        "--db",
        path(&db),
        "--fixture",
        FIXTURE,
        "--profile",
        "demo",
    ]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--allow-demo-users"));
    assert!(!db.exists());
}

#[test]
fn check_of_a_missing_database_fails_without_creating_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("shop.db");
    assert!(!cli(&["check", "--db", path(&db)]).status.success());
    assert!(!db.exists());
}
