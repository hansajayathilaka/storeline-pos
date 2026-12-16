//! F18 system reports (catalogue §4, System): the audit log (F21), the backup history
//! (F20), the import runs (F22) and the integrity check report (F20-FR-008).
//!
//! The audit and backup rows are the same reads the F21 and F20 screens use. The audit log
//! shows at most [`AUDIT_ROWS`] newest rows; its footer says how many rows matched. The
//! integrity report lists each violation of IC-1 to IC-12, or one OK result.

use std::collections::BTreeMap;

use sl_contract::audit::AuditFilter;
use sl_contract::backup::BackupKind;
use sl_contract::permissions::REPORTS_EXPORT;
use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportValue};
use sl_domain::date::DateYmd;

use super::{Built, FilterLine, Frame, Line, Stamp, col, dmy, run_text, text};
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::ledger::parse_date;
use crate::ports::{AuditQuery, ImportRunRow, Tx};

/// The audit log rows one run shows, newest first (F21-FR-004).
pub(super) const AUDIT_ROWS: usize = 1_000;

/// Builds one system report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::AuditLog => audit_log(tx, actor, f, today, stamp),
        ReportId::BackupHistory => backup_history(tx, actor, today, stamp),
        ReportId::ImportReport => import_report(tx, actor, today, stamp),
        ReportId::IntegrityCheckReport => integrity_report(tx, actor, today, stamp),
        _ => Err(AppError::internal("not a system report")),
    }
}

/// A filter value that is set and not blank.
fn given(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn opt_date(field: &str, value: &Option<String>) -> AppResult<Option<DateYmd>> {
    given(value).map(|d| parse_date(field, &d)).transpose()
}

fn overflow() -> AppError {
    AppError::internal("amount overflow in a report")
}

/// The From and To lines; an open bound reads as `All dates`.
fn range_lines(from: Option<DateYmd>, to: Option<DateYmd>) -> Vec<FilterLine> {
    vec![
        FilterLine {
            label_key: "report.filter.from",
            label: "From",
            value: from.map_or_else(|| "All dates".to_string(), |d| dmy(&d.format())),
        },
        FilterLine {
            label_key: "report.filter.to",
            label: "To",
            value: to.map_or_else(|| "All dates".to_string(), |d| dmy(&d.format())),
        },
    ]
}

/// F21-FR-004 audit log: the newest rows that match the filters. The filters are a
/// business-date range, a free-text search, a user code, an action (exact or a prefix ending
/// in `.`) and an entity type.
fn audit_log(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    if let (Some(a), Some(b)) = (from, to)
        && a.is_after(b)
    {
        return Err(AppError::invalid(
            "from",
            "DATE_RANGE",
            "The first date is after the last date",
        ));
    }
    let at_from = from.map(|d| d.colombo_start().to_iso8601());
    let at_to = match to {
        Some(d) => Some(
            d.add_days(1)
                .ok_or_else(|| AppError::invalid("to", "INVALID_DATE", "Date out of range"))?
                .colombo_start()
                .to_iso8601(),
        ),
        None => None,
    };
    let query = given(&f.query);
    let user_code = given(&f.user_code);
    let action = given(&f.action);
    let entity = given(&f.entity);
    let filter = AuditFilter {
        query: query.clone(),
        user_code: user_code.clone(),
        action: action.clone(),
        entity: entity.clone(),
        entity_id: None,
        from: None,
        to: None,
    };
    let (rows, total) = tx.audit().search(&AuditQuery {
        filter,
        at_from,
        at_to,
        limit: i64::try_from(AUDIT_ROWS).unwrap_or(i64::MAX),
        offset: 0,
    })?;

    let lines = rows
        .iter()
        .map(|e| {
            Line::new(e.id.to_string())
                .put("at", text(&run_text(&e.at)))
                .put("user", text(&e.user_code))
                .put("action", text(&e.action))
                .put("entity", text(e.entity.as_deref().unwrap_or("")))
                .put("entity_code", opt_text(e.entity_code.clone()))
                .put("detail", opt_text(e.detail.clone()))
                .put("approver", opt_text(e.approver_code.clone()))
        })
        .collect();

    let mut filters = range_lines(from, to);
    if let Some(q) = query {
        filters.push(FilterLine {
            label_key: "report.filter.auditSearch",
            label: "Search text",
            value: q,
        });
    }
    if let Some(u) = user_code {
        filters.push(FilterLine {
            label_key: "report.filter.user",
            label: "User",
            value: u,
        });
    }
    if let Some(a) = action {
        filters.push(FilterLine {
            label_key: "report.filter.action",
            label: "Action",
            value: a,
        });
    }
    if let Some(e) = entity {
        filters.push(FilterLine {
            label_key: "report.filter.entity",
            label: "Entity",
            value: e,
        });
    }
    filters.push(FilterLine {
        label_key: "report.filter.rowsShown",
        label: "Rows shown",
        value: format!("{} of {total}", rows.len()),
    });
    let cols = vec![
        col(
            "at",
            "report.col.dateTime",
            "Date and time",
            ReportColumnType::Text,
        ),
        col("user", "report.col.user", "User", ReportColumnType::Text),
        col(
            "action",
            "report.col.action",
            "Action",
            ReportColumnType::Mono,
        ),
        col(
            "entity",
            "report.col.entity",
            "Entity",
            ReportColumnType::Text,
        ),
        col(
            "entity_code",
            "report.col.entityCode",
            "Entity code",
            ReportColumnType::Text,
        ),
        col(
            "detail",
            "report.col.detail",
            "Detail",
            ReportColumnType::Text,
        ),
        col(
            "approver",
            "report.col.approver",
            "Approver",
            ReportColumnType::Text,
        ),
    ];
    Ok(Frame {
        report: ReportId::AuditLog,
        title_key: "rep.name.audit_log",
        title: "Audit log",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

fn opt_text(value: Option<String>) -> ReportValue {
    value.map_or(ReportValue::Null, ReportValue::Text)
}

/// The label of a backup kind, for the screen and files.
fn kind_label(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Auto => "Automatic",
        BackupKind::Manual => "Manual",
        BackupKind::PreUpgrade => "Before upgrade",
        BackupKind::Safety => "Safety copy",
    }
}

/// F20 backup history: every backup run, newest first, with its file, size, checksum,
/// verification and result. The size total is the storage the backups hold.
fn backup_history(tx: &dyn Tx, actor: &Actor, today: DateYmd, stamp: &Stamp) -> AppResult<Built> {
    let mut lines = Vec::new();
    let mut size_total = 0i64;
    for row in tx.backups().list()? {
        let info = crate::backups::info_of(&row);
        size_total = size_total
            .checked_add(info.size_bytes)
            .ok_or_else(overflow)?;
        let result = if info.ok {
            "OK".to_string()
        } else {
            info.error.clone().unwrap_or_else(|| "Failed".to_string())
        };
        lines.push(
            Line::new(info.id.to_string())
                .put("finished", text(&run_text(&info.finished_at)))
                .put("kind", text(kind_label(info.kind)))
                .put("file", text(info.file_name.as_deref().unwrap_or("")))
                .put("size", ReportValue::Int(info.size_bytes))
                .put("sha256", opt_text(info.sha256.clone()))
                .put("verified", text(if info.verified { "Yes" } else { "No" }))
                .put("result", text(&result)),
        );
    }
    let cols = vec![
        col(
            "finished",
            "report.col.finished",
            "Finished",
            ReportColumnType::Text,
        ),
        col("kind", "report.col.kind", "Kind", ReportColumnType::Text),
        col("file", "report.col.file", "File", ReportColumnType::Text),
        col(
            "size",
            "report.col.sizeBytes",
            "Size (bytes)",
            ReportColumnType::Int,
        ),
        col(
            "sha256",
            "report.col.sha256",
            "SHA-256",
            ReportColumnType::Mono,
        ),
        col(
            "verified",
            "report.col.verified",
            "Verified",
            ReportColumnType::Text,
        ),
        col(
            "result",
            "report.col.result",
            "Result",
            ReportColumnType::Text,
        ),
    ];
    Ok(Frame {
        report: ReportId::BackupHistory,
        title_key: "rep.name.backup_history",
        title: "Backup history",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: today.format(),
        filters: Vec::new(),
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::from([("size".to_string(), ReportValue::Int(size_total))]),
    }
    .finish())
}

/// The counts of one import run as `name n` pairs, sorted by name (`counts_json`).
fn counts_text(json: Option<&str>) -> String {
    let Some(json) = json else {
        return String::new();
    };
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(serde_json::Value::Object(map)) => map
            .iter()
            .map(|(k, v)| {
                let value = match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                format!("{k} {value}")
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => json.to_string(),
    }
}

/// F22 import report: every import run, newest first, with its mode, status, source, the
/// user, the counts it read and the issues it logged.
fn import_report(tx: &dyn Tx, actor: &Actor, today: DateYmd, stamp: &Stamp) -> AppResult<Built> {
    let runs: Vec<ImportRunRow> = tx.reports().import_runs()?;
    let mut issues = 0i64;
    let mut lines = Vec::with_capacity(runs.len());
    for r in &runs {
        issues = issues.checked_add(r.issue_count).ok_or_else(overflow)?;
        lines.push(
            Line::new(r.id.to_string())
                .put("started", text(&run_text(&r.started_at)))
                .put(
                    "finished",
                    text(&r.finished_at.as_deref().map(run_text).unwrap_or_default()),
                )
                .put("mode", text(&r.mode))
                .put("status", text(&r.status))
                .put("source", opt_text(r.source_path.clone()))
                .put("user", opt_text(r.user_name.clone()))
                .put("issues", ReportValue::Int(r.issue_count))
                .put("counts", text(&counts_text(r.counts_json.as_deref()))),
        );
    }
    let cols = vec![
        col(
            "started",
            "report.col.started",
            "Started",
            ReportColumnType::Text,
        ),
        col(
            "finished",
            "report.col.finished",
            "Finished",
            ReportColumnType::Text,
        ),
        col("mode", "report.col.mode", "Mode", ReportColumnType::Text),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        col(
            "source",
            "report.col.source",
            "Source",
            ReportColumnType::Text,
        ),
        col("user", "report.col.user", "User", ReportColumnType::Text),
        col(
            "issues",
            "report.col.issues",
            "Issues",
            ReportColumnType::Int,
        ),
        col(
            "counts",
            "report.col.counts",
            "Counts",
            ReportColumnType::Text,
        ),
    ];
    Ok(Frame {
        report: ReportId::ImportReport,
        title_key: "rep.name.import_report",
        title: "Import report",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: today.format(),
        filters: Vec::new(),
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::from([("issues".to_string(), ReportValue::Int(issues))]),
    }
    .finish())
}

/// F20-FR-008 integrity check report: one row per violation of IC-1 to IC-12, or a single
/// OK result when every check holds. Posted data is never changed by the check.
fn integrity_report(tx: &dyn Tx, actor: &Actor, today: DateYmd, stamp: &Stamp) -> AppResult<Built> {
    let violations = tx.reports().integrity_violations()?;
    let result = if violations.is_empty() {
        "OK: every check holds".to_string()
    } else {
        format!("{} violation(s) found", violations.len())
    };
    let lines = violations
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let (check, detail) = match v.split_once(": ") {
                Some((check, detail)) if check.starts_with("IC-") => (check, detail),
                _ => ("", v.as_str()),
            };
            Line::new(i.to_string())
                .put("check", text(check))
                .put("detail", text(detail))
        })
        .collect();
    let cols = vec![
        col("check", "report.col.check", "Check", ReportColumnType::Mono),
        col(
            "detail",
            "report.col.detail",
            "Detail",
            ReportColumnType::Text,
        ),
    ];
    Ok(Frame {
        report: ReportId::IntegrityCheckReport,
        title_key: "rep.name.integrity_check_report",
        title: "Integrity check report",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: today.format(),
        filters: vec![FilterLine {
            label_key: "report.filter.result",
            label: "Result",
            value: result,
        }],
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_as_name_and_number_pairs() {
        assert_eq!(
            counts_text(Some(r#"{"items":7150,"customers":164}"#)),
            "customers 164, items 7150"
        );
        assert_eq!(counts_text(None), "");
        assert_eq!(counts_text(Some("not json")), "not json");
    }
}
