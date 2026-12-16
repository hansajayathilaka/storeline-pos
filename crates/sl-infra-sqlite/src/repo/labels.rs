//! `label_templates`, `label_jobs`, `label_job_lines`, `label_sheet_state` and
//! `print_log` (F14 §6, F19 §6).

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::{OptionalExtension, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    LabelJobLineRow, LabelJobRow, LabelRepo, LabelTemplatePatch, NewLabelJob, NewLabelJobLine,
    NewLabelTemplate, NewPrintLog, PrintLogRepo,
};
use sl_contract::dto::{LabelTemplate, LabelTemplateKind, PrintLogEntry};

fn layout_value(raw: &str) -> serde_json::Value {
    serde_json::from_str(raw).unwrap_or(serde_json::Value::Null)
}

const TEMPLATE_COLS: &str =
    "id, name, kind, layout_json, version, is_builtin, is_default, row_version, is_active";

fn template_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<LabelTemplate> {
    let kind: String = r.get(2)?;
    let raw: String = r.get(3)?;
    Ok(LabelTemplate {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: LabelTemplateKind::parse(&kind).unwrap_or(LabelTemplateKind::DotMatrix),
        layout: layout_value(&raw),
        version: r.get(4)?,
        is_builtin: r.get(5)?,
        is_default: r.get(6)?,
        row_version: r.get(7)?,
        is_active: r.get(8)?,
    })
}

impl LabelRepo for SqlTx<'_> {
    fn templates(&self) -> AppResult<Vec<LabelTemplate>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {TEMPLATE_COLS} FROM label_templates ORDER BY id"
            ))
            .app()?;
        stmt.query_map([], template_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn template_by_id(&self, id: i64) -> AppResult<Option<LabelTemplate>> {
        opt(self.conn.query_row(
            &format!("SELECT {TEMPLATE_COLS} FROM label_templates WHERE id = ?1"),
            [id],
            template_row,
        ))
    }

    fn template_by_name(&self, name: &str) -> AppResult<Option<LabelTemplate>> {
        opt(self.conn.query_row(
            &format!("SELECT {TEMPLATE_COLS} FROM label_templates WHERE name = ?1"),
            [name],
            template_row,
        ))
    }

    fn insert_template(&self, t: &NewLabelTemplate<'_>, at: &str, by: i64) -> AppResult<i64> {
        // One default template at a time (F14-FR-003): the new default replaces the old one.
        if t.is_default {
            self.conn
                .execute(
                    "UPDATE label_templates SET is_default = 0 WHERE is_default = 1",
                    [],
                )
                .app()?;
        }
        self.conn
            .query_row(
                "INSERT INTO label_templates (name, kind, layout_json, is_builtin, is_default, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
                params![t.name, t.kind, t.layout_json, t.is_builtin, t.is_default, at, by],
                |r| r.get(0),
            )
            .app()
    }

    fn update_template(
        &self,
        id: i64,
        patch: &LabelTemplatePatch,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        if patch.is_default == Some(true) {
            self.conn
                .execute(
                    "UPDATE label_templates SET is_default = 0 WHERE id <> ?1 AND is_default = 1",
                    [id],
                )
                .app()?;
        }
        let n = self
            .conn
            .execute(
                "UPDATE label_templates SET
                     name = COALESCE(?2, name),
                     layout_json = COALESCE(?3, layout_json),
                     is_default = COALESCE(?4, is_default),
                     version = version + ?7,
                     updated_at = ?5, updated_by = ?6, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    id,
                    &patch.name,
                    &patch.layout_json,
                    &patch.is_default,
                    at,
                    by,
                    i64::from(patch.bump_version),
                ],
            )
            .app()?;
        one_row(n, "Label template")
    }

    fn insert_job(&self, job: &NewLabelJob<'_>) -> AppResult<i64> {
        self.conn
            .query_row(
                "INSERT INTO label_jobs
                     (created_at, user_id, template_id, source_type, source_id, start_position, total_labels,
                      printer_profile_id, requested_start_position)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) RETURNING id",
                params![
                    job.at,
                    job.user_id,
                    job.template_id,
                    job.source_type,
                    job.source_id,
                    job.start_position,
                    job.total_labels,
                    job.printer_profile_id,
                    job.requested_start_position
                ],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_job_line(&self, line: &NewLabelJobLine<'_>) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO label_job_lines (job_id, line_no, item_id, qty, printed_values_json)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    line.job_id,
                    line.line_no,
                    line.item_id,
                    line.qty,
                    line.printed_values_json
                ],
            )
            .app()
            .map(|_| ())
    }

    fn job(&self, id: i64) -> AppResult<Option<LabelJobRow>> {
        opt(self.conn.query_row(
            "SELECT j.id, j.created_at, j.user_id, j.template_id, t.name, j.source_type, j.source_id,
                    j.start_position, j.total_labels, j.printed_at, j.printer_profile_id, j.status,
                    j.requested_start_position
             FROM label_jobs j JOIN label_templates t ON t.id = j.template_id
             WHERE j.id = ?1",
            [id],
            |r| {
                Ok(LabelJobRow {
                    id: r.get(0)?,
                    created_at: r.get(1)?,
                    user_id: r.get(2)?,
                    template_id: r.get(3)?,
                    template_name: r.get(4)?,
                    source_type: r.get(5)?,
                    source_id: r.get(6)?,
                    start_position: r.get(7)?,
                    total_labels: r.get(8)?,
                    printed_at: r.get(9)?,
                    printer_profile_id: r.get(10)?,
                    status: r.get(11)?,
                    requested_start_position: r.get(12)?,
                })
            },
        ))
    }

    fn job_lines(&self, job_id: i64) -> AppResult<Vec<LabelJobLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT line_no, item_id, qty, printed_values_json
                 FROM label_job_lines WHERE job_id = ?1 ORDER BY line_no",
            )
            .app()?;
        stmt.query_map([job_id], |r| {
            Ok(LabelJobLineRow {
                line_no: r.get(0)?,
                item_id: r.get(1)?,
                qty: r.get(2)?,
                printed_values_json: r.get(3)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn mark_printed(
        &self,
        id: i64,
        at: &str,
        start_position: i64,
        printer_profile_id: Option<i64>,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE label_jobs
                 SET printed_at = ?2, status = 'PRINTED', start_position = ?3,
                     printer_profile_id = COALESCE(?4, printer_profile_id)
                 WHERE id = ?1",
                params![id, at, start_position, printer_profile_id],
            )
            .app()?;
        one_row(n, "Label job")
    }

    fn next_position(&self, template_id: i64) -> AppResult<i64> {
        let row = self
            .conn
            .query_row(
                "SELECT next_position FROM label_sheet_state WHERE template_id = ?1",
                [template_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .app()?;
        Ok(row.unwrap_or(1))
    }

    fn set_next_position(&self, template_id: i64, next: i64) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO label_sheet_state (template_id, next_position) VALUES (?1, ?2)
                 ON CONFLICT (template_id) DO UPDATE SET next_position = excluded.next_position",
                params![template_id, next],
            )
            .app()
            .map(|_| ())
    }
}

impl PrintLogRepo for SqlTx<'_> {
    fn list(
        &self,
        doc_type: Option<&str>,
        doc_id: Option<i64>,
        limit: i64,
    ) -> AppResult<Vec<PrintLogEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, doc_type, doc_id, template_id, template_version, printer_profile_id,
                        user_id, copy_no, is_reprint, printed_at, status, error
                 FROM print_log
                 WHERE (?1 IS NULL OR doc_type = ?1) AND (?2 IS NULL OR doc_id = ?2)
                 ORDER BY id DESC LIMIT ?3",
            )
            .app()?;
        stmt.query_map(params![doc_type, doc_id, limit], |r| {
            Ok(PrintLogEntry {
                id: r.get(0)?,
                doc_type: r.get(1)?,
                doc_id: r.get(2)?,
                template_id: r.get(3)?,
                template_version: r.get(4)?,
                printer_profile_id: r.get(5)?,
                user_id: r.get(6)?,
                copy_no: r.get(7)?,
                is_reprint: r.get(8)?,
                printed_at: r.get(9)?,
                status: r.get(10)?,
                error: r.get(11)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn insert(&self, entry: &NewPrintLog<'_>) -> AppResult<i64> {
        self.conn
            .query_row(
                "INSERT INTO print_log
                     (doc_type, doc_id, template_id, template_version, printer_profile_id,
                      user_id, copy_no, is_reprint, printed_at, status, error)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) RETURNING id",
                params![
                    entry.doc_type,
                    entry.doc_id,
                    entry.template_id,
                    entry.template_version,
                    entry.printer_profile_id,
                    entry.user_id,
                    entry.copy_no,
                    entry.is_reprint,
                    entry.at,
                    entry.status,
                    entry.error
                ],
                |r| r.get(0),
            )
            .app()
    }
}
