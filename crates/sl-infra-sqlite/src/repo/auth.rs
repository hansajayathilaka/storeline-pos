//! `sessions`, `approvals`, `owner_recovery`, `idempotency_keys`.

use super::{SqlResultExt, SqlTx, opt, token_hash};
use rusqlite::params;
use sl_app::error::AppResult;
use sl_app::ports::{
    ApprovalRepo, ApprovalRow, EndReason, IdempotencyRepo, NewApproval, RecoveryRepo, SessionRepo,
    StoredResponse,
};

impl SessionRepo for SqlTx<'_> {
    fn insert(&self, token: &str, user_id: i64, client: Option<&str>, at: &str) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO sessions (token_hash, user_id, client, started_at, last_seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                params![token_hash(token), user_id, client, at],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn touch(&self, id: i64, at: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE sessions SET last_seen_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
                params![id, at],
            )
            .app()
            .map(|_| ())
    }

    fn end(&self, id: i64, at: &str, reason: EndReason) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE sessions SET ended_at = ?2, end_reason = ?3
                 WHERE id = ?1 AND ended_at IS NULL",
                params![id, at, reason.as_str()],
            )
            .app()
            .map(|_| ())
    }

    fn end_all_open(&self, at: &str, reason: EndReason) -> AppResult<usize> {
        self.conn
            .execute(
                "UPDATE sessions SET ended_at = ?1, end_reason = ?2 WHERE ended_at IS NULL",
                params![at, reason.as_str()],
            )
            .app()
    }

    fn count_open_except(&self, user_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE ended_at IS NULL AND user_id <> ?1",
                params![user_id],
                |r| r.get(0),
            )
            .app()
    }
}

impl ApprovalRepo for SqlTx<'_> {
    fn insert(&self, a: &NewApproval<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO approvals (token_hash, action, approver_id, requested_by, reason,
                                        created_at, expires_at, bound_type, bound_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    token_hash(a.token),
                    a.action,
                    a.approver_id,
                    a.requested_by,
                    a.reason,
                    a.created_at,
                    a.expires_at,
                    a.bound_type,
                    a.bound_id
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn find_by_token(&self, token: &str) -> AppResult<Option<ApprovalRow>> {
        opt(self.conn.query_row(
            "SELECT id, action, approver_id, requested_by, expires_at, used_at,
                    bound_type, bound_id
             FROM approvals WHERE token_hash = ?1",
            [token_hash(token)],
            |r| {
                Ok(ApprovalRow {
                    id: r.get(0)?,
                    action: r.get(1)?,
                    approver_id: r.get(2)?,
                    requested_by: r.get(3)?,
                    expires_at: r.get(4)?,
                    used_at: r.get(5)?,
                    bound_type: r.get(6)?,
                    bound_id: r.get(7)?,
                })
            },
        ))
    }

    fn mark_used(
        &self,
        id: i64,
        at: &str,
        source_type: Option<&str>,
        source_id: Option<i64>,
    ) -> AppResult<bool> {
        let n = self
            .conn
            .execute(
                "UPDATE approvals SET used_at = ?2, used_source_type = ?3, used_source_id = ?4
                 WHERE id = ?1 AND used_at IS NULL",
                params![id, at, source_type, source_id],
            )
            .app()?;
        Ok(n == 1)
    }
}

impl RecoveryRepo for SqlTx<'_> {
    fn insert(&self, code_hash: &str, at: &str) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO owner_recovery (code_hash, created_at) VALUES (?1, ?2)",
                params![code_hash, at],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn latest_unused(&self) -> AppResult<Option<(i64, String)>> {
        opt(self.conn.query_row(
            "SELECT id, CAST(code_hash AS TEXT) FROM owner_recovery
             WHERE used_at IS NULL ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ))
    }

    fn mark_all_used(&self, at: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE owner_recovery SET used_at = ?1 WHERE used_at IS NULL",
                [at],
            )
            .app()
            .map(|_| ())
    }
}

impl IdempotencyRepo for SqlTx<'_> {
    fn get(&self, id: &str) -> AppResult<Option<StoredResponse>> {
        opt(self.conn.query_row(
            "SELECT command, user_id, response_json FROM idempotency_keys
             WHERE client_request_id = ?1",
            [id],
            |r| {
                Ok(StoredResponse {
                    command: r.get(0)?,
                    user_id: r.get(1)?,
                    response_json: r.get(2)?,
                })
            },
        ))
    }

    fn put(
        &self,
        id: &str,
        command: &str,
        user_id: i64,
        response_json: &str,
        at: &str,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO idempotency_keys
                     (client_request_id, command, user_id, response_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, command, user_id, response_json, at],
            )
            .app()
            .map(|_| ())
    }
}
