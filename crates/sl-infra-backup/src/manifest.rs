//! Backup manifest: metadata written alongside every backup file (F20-FR-001).
//!
//! The manifest records where the backup came from, which schema versions it
//! spans, when it was taken, the SHA-256 of the backup file and the result of
//! `PRAGMA integrity_check` run against the copy.

use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Metadata for one backup file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BackupManifest {
    /// Path (or description) of the source database.
    pub source_db: String,
    /// `PRAGMA user_version` of the source before the backup.
    pub from_schema_version: i32,
    /// Target schema version the backup was taken ahead of (equal to `from_schema_version`
    /// for a plain backup).
    pub to_schema_version: i32,
    /// ISO-8601 UTC timestamp when the backup was taken.
    pub created_at: String,
    /// SHA-256 of the backup file, hex encoded.
    pub sha256: String,
    /// Result of `PRAGMA integrity_check` run on the copy ("ok" or the reported problem).
    pub integrity_check: String,
    /// The Storeline version that took the backup (F20-FR-001). Empty for manifests
    /// written before this field existed.
    #[serde(default)]
    pub app_version: String,
    /// Rows per counted table (see [`crate::online::COUNTED_TABLES`]) in the copy. Checked
    /// again by `verify_backup` (F20-FR-002). Empty for manifests written before this
    /// field existed.
    #[serde(default)]
    pub row_counts: BTreeMap<String, i64>,
}

impl BackupManifest {
    /// Serialize to pretty JSON.
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Parse a manifest from JSON.
    pub fn from_json(json: &str) -> Result<Self> {
        Ok(serde_json::from_str(json)?)
    }

    /// The sidecar path next to a backup file (`<backup>.manifest.json`).
    pub fn sidecar_path(backup_path: &Path) -> std::path::PathBuf {
        let mut os = backup_path.as_os_str().to_os_string();
        os.push(".manifest.json");
        std::path::PathBuf::from(os)
    }

    /// Write this manifest to the sidecar next to `backup_path`.
    pub fn write_sidecar(&self, backup_path: &Path) -> Result<()> {
        let sidecar = Self::sidecar_path(backup_path);
        std::fs::write(&sidecar, self.to_json()?)?;
        Ok(())
    }

    /// Read the sidecar manifest next to `backup_path`, if it exists.
    pub fn read_sidecar(backup_path: &Path) -> Result<Option<Self>> {
        let sidecar = Self::sidecar_path(backup_path);
        if !sidecar.exists() {
            return Ok(None);
        }
        let json = std::fs::read_to_string(&sidecar)?;
        Ok(Some(Self::from_json(&json)?))
    }
}
