//! F21 audit viewer (Owner): search and hash-chain verification.

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::AuditQuery;
use sl_contract::dto::{AuditChainReport, AuditPage, AuditSearchRequest, Empty};
use sl_contract::permissions::AUDIT_VIEW;
use sl_domain::date::DateYmd;

const MAX_LIMIT: i64 = 500;

fn day_start(field: &str, s: Option<&str>, next_day: bool) -> AppResult<Option<String>> {
    let Some(s) = s.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let d = DateYmd::parse(s)
        .map_err(|_| AppError::invalid(field, "INVALID_DATE", "Use the format YYYY-MM-DD"))?;
    let d = if next_day {
        d.add_days(1)
            .ok_or_else(|| AppError::invalid(field, "INVALID_DATE", "Date out of range"))?
    } else {
        d
    };
    Ok(Some(d.colombo_start().to_iso8601()))
}

impl App {
    /// F21-FR-004: filter by date, user, entity and action, newest first.
    pub fn audit_search(&self, ctx: &Ctx, req: AuditSearchRequest) -> AppResult<AuditPage> {
        self.authorize(ctx, Some(AUDIT_VIEW))?;
        let limit = req.limit.unwrap_or(100).clamp(1, MAX_LIMIT);
        let offset = req.offset.unwrap_or(0).max(0);
        let query = AuditQuery {
            at_from: day_start("from", req.filter.from.as_deref(), false)?,
            at_to: day_start("to", req.filter.to.as_deref(), true)?,
            filter: req.filter,
            limit,
            offset,
        };
        let (rows, total) = self.read(|tx| tx.audit().search(&query))?;
        Ok(AuditPage {
            rows,
            total,
            limit,
            offset,
        })
    }

    /// F21-FR-003 / F21-AC-002: walk the hash chain.
    pub fn audit_verify_chain(&self, ctx: &Ctx, _req: Empty) -> AppResult<AuditChainReport> {
        self.authorize(ctx, Some(AUDIT_VIEW))?;
        let (rows_checked, first_bad_id) = self.read(|tx| tx.audit().verify_chain())?;
        Ok(AuditChainReport {
            ok: first_bad_id.is_none(),
            rows_checked,
            first_bad_id,
        })
    }
}
