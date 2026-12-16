//! `audit_log` through the hash chain in [`crate::audit`] (F21-FR-003).

use super::{SqlResultExt, SqlTx};
use crate::audit::{self, AuditRow};
use rusqlite::types::Value;
use sl_app::error::AppResult;
use sl_app::ports::{AuditQuery, AuditRecord, AuditRepo};
use sl_contract::dto::AuditEntry;

impl AuditRepo for SqlTx<'_> {
    fn max_id(&self) -> AppResult<i64> {
        self.conn
            .query_row("SELECT COALESCE(MAX(id), 0) FROM audit_log", [], |r| {
                r.get(0)
            })
            .app()
    }

    fn data_changes_since(&self, id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log
                 WHERE id > ?1 AND action NOT LIKE 'backup.%' AND action NOT LIKE 'maintenance.%'",
                [id],
                |r| r.get(0),
            )
            .app()
    }

    fn insert(&self, r: &AuditRecord) -> AppResult<i64> {
        Ok(audit::insert(
            self.conn,
            AuditRow {
                at: &r.at,
                user_id: r.user_id,
                approver_id: r.approver_id,
                action: &r.action,
                entity_type: r.entity_type.as_deref(),
                entity_id: r.entity_id,
                entity_code: r.entity_code.as_deref(),
                summary: r.summary.as_deref(),
                diff_json: r.diff_json.as_deref(),
                client: r.client.as_deref(),
                app_version: r.app_version.as_deref(),
            },
        )?)
    }

    fn search(&self, q: &AuditQuery) -> AppResult<(Vec<AuditEntry>, i64)> {
        let mut clauses: Vec<String> = Vec::new();
        let mut args: Vec<Value> = Vec::new();
        // Bind a value and return its placeholder (`?N`), so one value can be
        // used more than once in a clause.
        let mut bind = |v: Value| -> String {
            args.push(v);
            format!("?{}", args.len())
        };
        let f = &q.filter;
        if let Some(from) = &q.at_from {
            clauses.push(format!("a.at >= {}", bind(from.clone().into())));
        }
        if let Some(to) = &q.at_to {
            clauses.push(format!("a.at < {}", bind(to.clone().into())));
        }
        if let Some(code) = f
            .user_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            clauses.push(format!("u.code = {}", bind(code.to_uppercase().into())));
        }
        if let Some(action) = f.action.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let p = bind(action.to_string().into());
            if action.ends_with('.') {
                clauses.push(format!("substr(a.action, 1, length({p})) = {p}"));
            } else {
                clauses.push(format!("a.action = {p}"));
            }
        }
        if let Some(entity) = f.entity.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            clauses.push(format!(
                "a.entity_type = {}",
                bind(entity.to_string().into())
            ));
        }
        if let Some(id) = f.entity_id {
            clauses.push(format!("a.entity_id = {}", bind(id.into())));
        }
        if let Some(text) = f.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let escaped = text
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let p = bind(format!("%{escaped}%").into());
            clauses.push(format!(
                "(a.summary LIKE {p} ESCAPE '\\' OR a.entity_code LIKE {p} ESCAPE '\\' \
                 OR a.action LIKE {p} ESCAPE '\\')"
            ));
        }
        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };
        let from = "FROM audit_log a JOIN users u ON u.id = a.user_id
                    LEFT JOIN users ap ON ap.id = a.approver_id";
        let total: i64 = self
            .conn
            .query_row(
                &format!("SELECT count(*) {from} {where_sql}"),
                rusqlite::params_from_iter(args.iter()),
                |r| r.get(0),
            )
            .app()?;
        let mut page_args = args.clone();
        page_args.push(q.limit.into());
        page_args.push(q.offset.into());
        let n = args.len();
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT a.id, a.at, u.code, ap.code, a.action, a.entity_type, a.entity_id,
                        a.entity_code, a.summary, a.diff_json, a.client
                 {from} {where_sql} ORDER BY a.id DESC LIMIT ?{} OFFSET ?{}",
                n + 1,
                n + 2
            ))
            .app()?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(page_args.iter()), |r| {
                Ok(AuditEntry {
                    id: r.get(0)?,
                    at: r.get(1)?,
                    user_code: r.get(2)?,
                    approver_code: r.get(3)?,
                    action: r.get(4)?,
                    entity: r.get(5)?,
                    entity_id: r.get(6)?,
                    entity_code: r.get(7)?,
                    detail: r.get(8)?,
                    diff_json: r.get(9)?,
                    client: r.get(10)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok((rows, total))
    }

    fn verify_chain(&self) -> AppResult<(i64, Option<i64>)> {
        let rows: i64 = self
            .conn
            .query_row("SELECT count(*) FROM audit_log", [], |r| r.get(0))
            .app()?;
        Ok((rows, audit::verify_chain(self.conn)?))
    }
}
