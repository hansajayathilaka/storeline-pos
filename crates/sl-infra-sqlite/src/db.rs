//! Database handle: one writer connection plus a pool of read-only readers.
//!
//! Follows backend plan §3.1: a single writer behind `parking_lot::Mutex`, four
//! read-only connections (`SQLITE_OPEN_READ_ONLY` + `query_only = ON`), and the
//! documented set of pragmas.

use crate::error::{Error, Result};
use crate::migrations;
use parking_lot::{Condvar, Mutex, MutexGuard};
use rusqlite::Connection;
use rusqlite::OpenFlags;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// How the database is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// Read-write writer plus a pool of read-only readers.
    ReadWrite,
    /// A single read-only connection (no writer).
    ReadOnly,
}

const READER_POOL_SIZE: usize = 4;

/// How long [`Db::read`] waits for a free reader before giving up.
const READER_WAIT: Duration = Duration::from_secs(30);

static IN_MEMORY_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A SQLite database with a writer connection and a reader pool.
///
/// `Send + Sync`: the writer and the reader pool are both guarded by mutexes.
pub struct Db {
    writer: Option<Mutex<Connection>>,
    readers: Mutex<Vec<Connection>>,
    reader_returned: Condvar,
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
                let readers = open_readers(path.as_os_str(), OpenFlags::empty())?;
                Ok(Self::assemble(Some(writer), readers, Some(path)))
            }
            OpenMode::ReadOnly => {
                let readers = (0..1)
                    .map(|_| open_reader(path.as_os_str(), OpenFlags::empty()))
                    .collect::<Result<Vec<_>>>()?;
                Ok(Self::assemble(None, readers, Some(path)))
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
        let readers = open_readers(uri.as_ref(), OpenFlags::SQLITE_OPEN_URI)?;

        let db = Self::assemble(Some(writer), readers, None);
        migrations::migrate(&db)?;
        Ok(db)
    }

    fn assemble(writer: Option<Connection>, readers: Vec<Connection>, path: Option<&Path>) -> Self {
        Self {
            writer: writer.map(Mutex::new),
            readers: Mutex::new(readers),
            reader_returned: Condvar::new(),
            path: path.map(Path::to_path_buf),
        }
    }

    /// The on-disk path, if this is a file database.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Run a closure against the writer connection, holding the writer lock.
    pub fn write<R>(&self, f: impl FnOnce(&mut Connection) -> Result<R>) -> Result<R> {
        let mut guard = self.writer_lock()?;
        f(&mut guard)
    }

    /// Run a closure against a read-only reader connection.
    ///
    /// Never falls back to the writer (that would deadlock when called inside a
    /// [`Db::write`] closure): if every reader is busy it waits for one to be
    /// returned, and fails with [`Error::ReaderPoolExhausted`] after 30 s.
    pub fn read<R>(&self, f: impl FnOnce(&Connection) -> Result<R>) -> Result<R> {
        let conn = {
            let mut pool = self.readers.lock();
            loop {
                if let Some(conn) = pool.pop() {
                    break conn;
                }
                if self
                    .reader_returned
                    .wait_for(&mut pool, READER_WAIT)
                    .timed_out()
                {
                    return Err(Error::ReaderPoolExhausted);
                }
            }
        };
        let result = f(&conn);
        self.readers.lock().push(conn);
        self.reader_returned.notify_one();
        result
    }

    /// Lock the writer connection directly (used by the transaction wrapper).
    pub(crate) fn writer_lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.writer.as_ref().map(Mutex::lock).ok_or(Error::ReadOnly)
    }
}

fn open_readers(target: &std::ffi::OsStr, extra: OpenFlags) -> Result<Vec<Connection>> {
    (0..READER_POOL_SIZE)
        .map(|_| open_reader(target, extra))
        .collect()
}

fn open_reader(target: &std::ffi::OsStr, extra: OpenFlags) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        Path::new(target),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | extra,
    )?;
    apply_pragmas(&conn)?;
    conn.execute_batch("PRAGMA query_only = ON;")?;
    Ok(conn)
}

/// Apply the documented pragmas to a connection (backend plan §3.1).
///
/// `recursive_triggers = ON` makes the append-only delete guards fire when an
/// `INSERT OR REPLACE` deletes a conflicting row.
pub(crate) fn apply_pragmas(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA recursive_triggers = ON;
         PRAGMA synchronous = FULL;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -32000;",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_are_query_only() {
        let db = Db::open_in_memory().unwrap();
        db.read(|conn| {
            let q: i64 = conn.query_row("PRAGMA query_only", [], |r| r.get(0))?;
            assert_eq!(q, 1);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn read_inside_write_does_not_deadlock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shop.db");
        let db = Db::open(&path, OpenMode::ReadWrite).unwrap();
        migrations::migrate(&db).unwrap();

        // Drain the pool, then read while holding the writer: the reader must come
        // from the pool once returned, never from the (locked) writer.
        db.write(|_w| {
            let users = db.read(|r| {
                // Nested reads use further pool connections.
                let inner =
                    db.read(|r2| Ok(r2.query_row("SELECT 1", [], |x| x.get::<_, i64>(0))?))?;
                assert_eq!(inner, 1);
                Ok(r.query_row("SELECT count(*) FROM users", [], |x| x.get::<_, i64>(0))?)
            })?;
            assert_eq!(users, 1);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn read_only_mode_refuses_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shop.db");
        {
            let db = Db::open(&path, OpenMode::ReadWrite).unwrap();
            migrations::migrate(&db).unwrap();
        }
        let ro = Db::open(&path, OpenMode::ReadOnly).unwrap();
        assert!(ro.write(|_| Ok(())).is_err());
        let n = ro
            .read(|c| Ok(c.query_row("SELECT count(*) FROM users", [], |r| r.get::<_, i64>(0))?))
            .unwrap();
        assert_eq!(n, 1);
    }
}
