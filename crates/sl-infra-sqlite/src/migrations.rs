//! Schema migrations (backend plan §3.2).
//!
//! An explicit, ordered list of `include_str!` migrations applied with
//! `rusqlite_migration` (user_version based). A `CHECKSUMS` file pins the SHA-256
//! of every migration; [`verify_checksums`] fails if a file changes or a file is
//! added/removed without updating the list — enforcing "never edit an applied
//! migration".

use crate::db::Db;
use crate::error::{Error, Result};
use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;

/// Migration file names, in application order. Must match `MIGRATIONS` one-for-one.
pub const MIGRATION_FILES: &[&str] = &[
    "0001_auth.sql",
    "0002_company_settings_printing.sql",
    "0003_audit_backup_import.sql",
    "0004_refdata.sql",
    "0005_parties.sql",
    "0006_items.sql",
    "0007_items_fts.sql",
    "0008_stock_core.sql",
    "0009_sales_core.sql",
    "0010_grn_core.sql",
    "0011_labels.sql",
    "0012_system_roles.sql",
];

/// The ordered migration set, in application order.
pub static MIGRATIONS: &[M] = &[
    M::up(include_str!("../migrations/0001_auth.sql")),
    M::up(include_str!(
        "../migrations/0002_company_settings_printing.sql"
    )),
    M::up(include_str!("../migrations/0003_audit_backup_import.sql")),
    M::up(include_str!("../migrations/0004_refdata.sql")),
    M::up(include_str!("../migrations/0005_parties.sql")),
    M::up(include_str!("../migrations/0006_items.sql")),
    M::up(include_str!("../migrations/0007_items_fts.sql")),
    M::up(include_str!("../migrations/0008_stock_core.sql")),
    M::up(include_str!("../migrations/0009_sales_core.sql")),
    M::up(include_str!("../migrations/0010_grn_core.sql")),
    M::up(include_str!("../migrations/0011_labels.sql")),
    M::up(include_str!("../migrations/0012_system_roles.sql")),
];

/// The latest schema version (== the number of migrations).
pub fn schema_version() -> i32 {
    MIGRATIONS.len() as i32
}

/// Apply all pending migrations to a database (already open with pragmas applied).
pub fn migrate(db: &Db) -> Result<()> {
    db.write(|conn| {
        Migrations::from_slice(MIGRATIONS).to_latest(conn)?;
        Ok(())
    })
}

/// Read `PRAGMA user_version`.
pub fn current_version(conn: &Connection) -> Result<i32> {
    let v: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(v)
}

/// Verify that every migration file is listed, in the right order, and unchanged.
///
/// Used by the `migrations_are_append_only` test (and available to CI).
pub fn verify_checksums() -> Result<()> {
    if MIGRATION_FILES.len() != MIGRATIONS.len() {
        return Err(Error::MigrationList(format!(
            "MIGRATION_FILES ({}) and MIGRATIONS ({}) are out of sync",
            MIGRATION_FILES.len(),
            MIGRATIONS.len()
        )));
    }

    let expected = parse_checksums(include_str!("../migrations/CHECKSUMS"))?;

    let listed: BTreeSet<String> = MIGRATION_FILES.iter().map(|s| (*s).to_string()).collect();
    let on_disk = disk_migration_files()?;

    let missing_from_list: Vec<String> = on_disk
        .difference(&listed)
        .map(std::string::ToString::to_string)
        .collect();
    let listed_but_missing: Vec<String> = listed
        .difference(&on_disk)
        .map(std::string::ToString::to_string)
        .collect();

    if !missing_from_list.is_empty() || !listed_but_missing.is_empty() {
        return Err(Error::MigrationList(format!(
            "migration file list mismatch: on disk but not listed = {missing_from_list:?}, \
             listed but not on disk = {listed_but_missing:?}"
        )));
    }

    for name in MIGRATION_FILES {
        let actual = sha256_of_disk_file(name)?;
        let Some(expected_hex) = expected.get(*name) else {
            return Err(Error::MigrationList(format!(
                "migration `{name}` is missing from CHECKSUMS"
            )));
        };
        if &actual != expected_hex {
            return Err(Error::MigrationList(format!(
                "migration `{name}` changed: sha256 {actual} != expected {expected_hex}"
            )));
        }
    }

    Ok(())
}

fn parse_checksums(content: &str) -> Result<std::collections::HashMap<&str, String>> {
    let mut map = std::collections::HashMap::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(hex), Some(name)) = (parts.next(), parts.next()) else {
            return Err(Error::MigrationList(format!(
                "malformed CHECKSUMS line: `{line}`"
            )));
        };
        map.insert(name, hex.to_string());
    }
    Ok(map)
}

fn disk_migration_files() -> Result<BTreeSet<String>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut files = BTreeSet::new();
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".sql") {
            files.insert(name);
        }
    }
    Ok(files)
}

fn sha256_of_disk_file(name: &str) -> Result<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("migrations")
        .join(name);
    let bytes = std::fs::read(path)?;
    Ok(hex::encode(Sha256::digest(bytes)))
}
