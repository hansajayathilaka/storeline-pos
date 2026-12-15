//! "Never edit an applied migration" (backend plan §3.2, CLAUDE.md).
//!
//! Compares the SQL compiled into the crate with `migrations/CHECKSUMS`, and
//! both with the files on disk. `cargo xtask check-migrations` adds the check
//! this test cannot do: that existing CHECKSUMS lines and files are unchanged
//! since `main`.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use sha2::{Digest, Sha256};
use sl_infra_sqlite::migrations::{CHECKSUMS, MIGRATION_SOURCES, MIGRATIONS};
use std::collections::BTreeSet;
use std::path::Path;

fn checksum_lines() -> Vec<(String, String)> {
    CHECKSUMS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.split_whitespace();
            let hex = parts.next().expect("hash").to_string();
            let name = parts.next().expect("file name").to_string();
            assert!(parts.next().is_none(), "malformed CHECKSUMS line `{l}`");
            (hex, name)
        })
        .collect()
}

#[test]
fn migrations_are_append_only() {
    assert_eq!(MIGRATIONS.len(), MIGRATION_SOURCES.len());

    let pinned = checksum_lines();
    let names: Vec<&str> = MIGRATION_SOURCES.iter().map(|(n, _)| *n).collect();
    let pinned_names: Vec<&str> = pinned.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(
        names, pinned_names,
        "MIGRATION_SOURCES and CHECKSUMS must list the same files in the same order \
         (no reorder, no extra, no missing)"
    );

    for ((name, sql), (hex, _)) in MIGRATION_SOURCES.iter().zip(&pinned) {
        let actual = hex::encode(Sha256::digest(sql.as_bytes()));
        assert_eq!(
            &actual, hex,
            "migration `{name}` changed after it was pinned; add a new migration instead"
        );
    }
}

#[test]
fn migrations_are_numbered_without_gaps() {
    for (i, (name, _)) in MIGRATION_SOURCES.iter().enumerate() {
        let expected = format!("{:04}_", i + 1);
        assert!(
            name.starts_with(&expected) && name.ends_with(".sql"),
            "migration #{} is `{name}`, expected `{expected}<name>.sql`",
            i + 1
        );
    }
}

#[test]
fn migrations_list_matches_files_on_disk() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let on_disk: BTreeSet<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".sql"))
        .collect();
    let listed: BTreeSet<String> = MIGRATION_SOURCES
        .iter()
        .map(|(n, _)| (*n).to_string())
        .collect();
    assert_eq!(
        on_disk, listed,
        "every .sql file must be listed, and vice versa"
    );

    // The compiled-in text is the file on disk (no stale build, no CRLF drift).
    for (name, sql) in MIGRATION_SOURCES {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        assert_eq!(
            bytes,
            sql.as_bytes(),
            "`{name}` differs from the compiled copy"
        );
        assert!(!sql.contains('\r'), "`{name}` must use LF line endings");
    }
}
