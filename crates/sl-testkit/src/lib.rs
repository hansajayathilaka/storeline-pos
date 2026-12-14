#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

//! `sl-testkit` — test helpers: in-memory DB and integrity checks.
//!
//! Dev-only; never a normal dependency of a shipped crate (enforced by
//! `cargo xtask check-deps`).

pub mod db;
pub mod integrity;

pub use db::in_memory_db;
pub use integrity::{IntegrityError, assert_integrity};
