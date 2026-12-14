//! Database handle: one writer connection plus a pool of read-only readers.
//!
//! Follows backend plan §3.1: a single writer behind `parking_lot::Mutex`, four
//! read-only connections (WAL readers), and the documented set of pragmas.

use crate::error::Result;
use crate::migrations;
use parking_lot::{Mutex, MutexGuard};
use rusqlite::Connection;
use rusqlite::OpenFlags;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How the database is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// Read-write writer plus a pool of read-only readers.
    ReadWrite,
    /// A single read-only connection (no writer).
    ReadOnly,
}

const READER_POOL_SIZE: usize = 4;

static IN_MEMORY_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A SQLite database with a writer connection and a reader pool.
///
/// `Send + Sync`: the writer and the reader pool are both guarded by mutexes.
pub struct Db {
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
    path: Option<PathBuf>,
}

impl Db {
    /// Open (or create) a file database. Does not run migrations — call
    /// [`crate::bootstrap::bootstrap`] or [`crate::migrations::migrate`].
    pub fn open(path: &Path, mode: OpenMode) -> Result<Self> {
        match mode {
            OpenMode::ReadWrite => {
                let writer = Connection::open_with_flags(
                    path,
                    OpenFlags::SQLITE_OPEN_READ_WRITE
                        | OpenFlags::SQLITE_OPEN_CREATE
                        | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                apply_pragmas(&writer)?;

                let mut readers = Vec::with_capacity(READER_POOL_SIZE);
                for _ in 0..READER_POOL_SIZE {
                    let r = Connection::open_with_flags(
                        path,
                        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                    )?;
                    apply_pragmas(&r)?;
                    readers.push(r);
                }

                Ok(Self {
                    writer: Mutex::new(writer),
                    readers: Mutex::new(readers),
                    path: Some(path.to_path_buf()),
                })
            }
            OpenMode::ReadOnly => {
                let conn = Connection::open_with_flags(
                    path,
                    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                apply_pragmas(&conn)?;
                Ok(Self {
                    writer: Mutex::new(conn),
                    readers: Mutex::new(Vec::new()),
                    path: Some(path.to_path_buf()),
                })
            }
        }
    }

    /// Open a shared-cache in-memory database with the same migrations as a file
    /// database. Readers share the writer's view (shared cache).
    pub fn open_in_memory() -> Result<Self> {
        let n = IN_MEMORY_COUNTER.fetch_add(1, Ordering::Relaxed);
        let uri = format!("file:storeline_mem_{n}?mode=memory&cache=shared");

        let writer = Connection::open_with_flags(
            &uri,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        apply_pragmas(&writer)?;

        let mut readers = Vec::with_capacity(READER_POOL_SIZE);
        for _ in 0..READER_POOL_SIZE {
            let r = Connection::open_with_flags(
                &uri,
                OpenFlags::SQLITE_OPEN_READ_ONLY
                    | OpenFlags::SQLITE_OPEN_URI
                    | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            apply_pragmas(&r)?;
            readers.push(r);
        }

        let db = Self {
            writer: Mutex::new(writer),
            readers: Mutex::new(readers),
            path: None,
        };
        migrations::migrate(&db)?;
        Ok(db)
    }

    /// The on-disk path, if this is a file database.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Run a closure against the writer connection, holding the writer lock.
    pub fn write<R>(&self, f: impl FnOnce(&mut Connection) -> Result<R>) -> Result<R> {
        let mut guard = self.writer.lock();
        f(&mut guard)
    }

    /// Run a closure against a reader connection. Falls back to the writer if the
    /// reader pool is exhausted.
    pub fn read<R>(&self, f: impl FnOnce(&Connection) -> Result<R>) -> Result<R> {
        let reader = self.readers.lock().pop();
        match reader {
            Some(conn) => {
                let result = f(&conn);
                self.readers.lock().push(conn);
                result
            }
            None => {
                let guard = self.writer.lock();
                f(&guard)
            }
        }
    }

    /// Lock the writer connection directly (used by the transaction wrapper).
    pub(crate) fn writer_lock(&self) -> MutexGuard<'_, Connection> {
        self.writer.lock()
    }
}

/// Apply the documented pragmas to a connection (backend plan §3.1).
pub(crate) fn apply_pragmas(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA synchronous = FULL;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -32000;",
    )?;
    Ok(())
}
