//! Transaction boundary skeleton (backend plan §4.4).
//!
//! `SqliteStore` wraps a [`Db`] and runs closures inside an immediate transaction
//! on the writer connection. Repositories are added in later slices; for now the
//! wrapper exposes the raw [`rusqlite::Connection`] so callers/tests can issue SQL
//! directly.

use crate::db::Db;
use crate::error::Result;
use rusqlite::TransactionBehavior;
use rusqlite::{Connection, Transaction};
use std::sync::Arc;

/// Store facade: holds the database and provides read/write access.
pub struct SqliteStore {
    db: Arc<Db>,
}

impl SqliteStore {
    /// Wrap an existing [`Db`].
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db: Arc::new(db) }
    }

    /// Run `f` inside a single `BEGIN IMMEDIATE` transaction, committing on `Ok`
    /// and rolling back on `Err`.
    pub fn write<T>(&self, f: impl FnOnce(&mut SqliteWriteTx<'_>) -> Result<T>) -> Result<T> {
        let mut guard = self.db.writer_lock()?;
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut wtx = SqliteWriteTx { tx };
        match f(&mut wtx) {
            Ok(value) => {
                wtx.tx.commit()?;
                Ok(value)
            }
            Err(e) => {
                let _ = wtx.tx.rollback();
                Err(e)
            }
        }
    }

    /// Run a read-only closure against a reader connection.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        self.db.read(f)
    }

    /// Access the underlying [`Db`].
    #[must_use]
    pub fn db(&self) -> &Db {
        &self.db
    }
}

/// An open write transaction (repositories attach to this later).
pub struct SqliteWriteTx<'c> {
    tx: Transaction<'c>,
}

impl SqliteWriteTx<'_> {
    /// The underlying connection. `rusqlite`'s write methods take `&self`
    /// (interior mutability), so `&Connection` is sufficient inside a transaction.
    #[must_use]
    pub fn conn(&self) -> &Connection {
        &self.tx
    }
}
