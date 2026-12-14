//! In-memory database helper for service tests (backend plan §10).

use sl_infra_sqlite::{Db, Result as SqlResult};

/// Open a fresh, migrated in-memory database (shared-cache so readers see the
/// writer). Each call returns a database independent of the others.
pub fn in_memory_db() -> SqlResult<Db> {
    Db::open_in_memory()
}
