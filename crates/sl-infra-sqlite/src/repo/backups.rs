//! SQLite implementation of the F20 backup-history port ([`sl_app::ports::BackupRepo`]).
//! `backup_runs` (migration 0003) is the history. A run is written once; its only later
//! change is the verification result.

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{BackupRepo, BackupRunRow, NewBackupRun};
use sl_contract::ErrorCode;

const COLS: &str = "id, started_at, finished_at, kind, file_path, size, sha256, targets_json,
    verified, error, audit_seq, pruned_at";

fn of(r: &Row<'_>) -> rusqlite::Result<BackupRunRow> {
    let verified: i64 = r.get(8)?;
    Ok(BackupRunRow {
        id: r.get(0)?,
        started_at: r.get(1)?,
        finished_at: r.get(2)?,
        kind: r.get(3)?,
        file_path: r.get(4)?,
        size: r.get(5)?,
        sha256: r.get(6)?,
        targets_json: r.get(7)?,
        verified: verified != 0,
        error: r.get(9)?,
        audit_seq: r.get(10)?,
        pruned_at: r.get(11)?,
    })
}

impl BackupRepo for SqlTx<'_> {
    fn list(&self) -> AppResult<Vec<BackupRunRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {COLS} FROM backup_runs ORDER BY id DESC"))
            .app()?;
        let rows = stmt
            .query_map([], of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn get(&self, id: i64) -> AppResult<Option<BackupRunRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {COLS} FROM backup_runs WHERE id = ?1"),
            params![id],
            of,
        ))
    }

    fn insert(&self, row: &NewBackupRun<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO backup_runs
                     (started_at, finished_at, kind, file_path, size, sha256, targets_json,
                      verified, error, audit_seq)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    row.started_at,
                    row.finished_at,
                    row.kind,
                    row.file_path,
                    row.size,
                    row.sha256,
                    row.targets_json,
                    i64::from(row.verified),
                    row.error,
                    row.audit_seq,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn record_verify(&self, id: i64, verified: bool, error: Option<&str>) -> AppResult<()> {
        let changed = self
            .conn
            .execute(
                "UPDATE backup_runs SET verified = ?2, error = ?3 WHERE id = ?1",
                params![id, i64::from(verified), error],
            )
            .app()?;
        if changed == 1 {
            Ok(())
        } else {
            Err(AppError::new(
                ErrorCode::NotFound,
                "That backup no longer exists",
            ))
        }
    }

    fn set_pruned(&self, id: i64, at: &str) -> AppResult<()> {
        let changed = self
            .conn
            .execute(
                "UPDATE backup_runs SET pruned_at = ?2 WHERE id = ?1 AND pruned_at IS NULL",
                params![id, at],
            )
            .app()?;
        if changed == 1 {
            Ok(())
        } else {
            Err(AppError::new(
                ErrorCode::NotFound,
                "That backup no longer exists",
            ))
        }
    }
}
