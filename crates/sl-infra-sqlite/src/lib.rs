#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

//! `sl-infra-sqlite` — SQLite repositories, unit of work, migrations and report
//! SQL (backend plan §4.4).
//!
//! Slice 2a delivers the data layer: connection management (`db`), the migration
//! set (`migrations`), start-up bootstrap with pre-upgrade backup (`bootstrap`),
//! the transaction boundary (`tx`), the audit hash chain (`audit`) and the
//! integrity checks (`integrity`). Slice 2b adds the seed importer (`seed`), the
//! search index (`fts`), PIN hashing (`secret`) and the checks behind `sl-cli`
//! (`maintenance`). Slice 3 adds the repositories (`repo`) behind the
//! `sl-app` ports, the [`SqliteStore`] unit of work and the Argon2id hasher.

pub mod audit;
pub mod bootstrap;
pub mod db;
pub mod error;
pub mod fts;
pub mod import;
pub mod integrity;
pub mod maintenance;
pub mod migrations;
pub mod repo;
pub mod secret;
pub mod seed;
pub mod tx;

pub use bootstrap::{BootstrapReport, bootstrap};
pub use db::{Db, OpenMode};
pub use error::{Error, Result};
pub use integrity::{IntegrityError, check_db};
pub use migrations::{MIGRATIONS, migrate, schema_version};
pub use secret::{Argon2Hasher, OsRandom};
pub use tx::{SqliteStore, SqliteWriteTx};
