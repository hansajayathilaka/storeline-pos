//! `sl-infra-backup` — online SQLite backup, verify and restore.
//!
//! Implements the data-layer part of F20: consistent backups through SQLite's
//! online backup API, a JSON manifest per backup, verification and restore.
//!
//! Kept reusable so `sl-infra-sqlite` can take the pre-upgrade backup required by
//! NFR-REL-006 / F20-FR-010 during bootstrap.

pub mod error;
pub mod manifest;
pub mod online;

pub use error::{BackupError, Result};
pub use manifest::BackupManifest;
pub use online::{
    BackupPace, COUNTED_TABLES, copy_backup_to_folder, create_backup, integrity_check, now_utc_iso,
    remove_backup_files, restore_backup, row_counts, sha256_file, verify_backup,
};
