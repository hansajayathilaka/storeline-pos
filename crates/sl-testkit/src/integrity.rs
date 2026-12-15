//! Integrity checks for tests (data-model-overview §4).
//!
//! The checks live in `sl_infra_sqlite::integrity` because `sl-cli check` and the
//! scheduled job (F20-FR-008) need them in production. This module re-exports
//! them and adds the assertion every posting test calls.

use sl_infra_sqlite::Db;
pub use sl_infra_sqlite::integrity::{
    IntegrityError, ic1_violations, ic2_violations, ic3_violations, ic5_violations, ic8_violations,
    ic12_violations, violations,
};

/// Assert every implemented integrity check (IC-1 … IC-12 that are built) holds.
pub fn assert_integrity(db: &Db) -> Result<(), IntegrityError> {
    sl_infra_sqlite::integrity::check_db(db)
}
