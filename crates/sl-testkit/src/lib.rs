#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

//! `sl-testkit` — test helpers: in-memory DB, integrity checks and a test
//! [`TestApp`] (in-memory DB, fixed clock, deterministic ids).
//!
//! Dev-only; never a normal dependency of a shipped crate (enforced by
//! `cargo xtask check-deps`).

pub mod app;
pub mod db;
pub mod integrity;

pub use app::{
    Delivered, FixedClock, MemorySink, OWNER_CODE, OWNER_PASSWORD, OWNER_PIN, SeqIds, TestApp,
};
pub use db::in_memory_db;
pub use integrity::{IntegrityError, assert_integrity};
