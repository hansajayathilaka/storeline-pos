//! `document_templates` (F19-FR-003/007): versioned templates per document type and
//! printer kind.

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{DocumentTemplateRepo, NewDocumentTemplate};
use sl_contract::dto::{DocType, DocumentTemplate, PrinterKind};

const COLS: &str = "id, doc_type, printer_kind, name, version, source, is_builtin, is_default";

fn template_row(r: &Row<'_>) -> rusqlite::Result<DocumentTemplate> {
    let doc_type: String = r.get(1)?;
    let kind: String = r.get(2)?;
    let source: String = r.get(5)?;
    Ok(DocumentTemplate {
        id: r.get(0)?,
        doc_type: DocType::parse(&doc_type).unwrap_or(DocType::Invoice),
        printer_kind: PrinterKind::parse(&kind).unwrap_or(PrinterKind::DotMatrix),
        name: r.get(3)?,
        version: r.get(4)?,
        source: serde_json::from_str(&source).unwrap_or(serde_json::Value::Null),
        is_builtin: r.get(6)?,
        is_default: r.get(7)?,
    })
}

impl SqlTx<'_> {
    fn one_template(
        &self,
        sql: &str,
        args: impl rusqlite::Params,
    ) -> AppResult<Option<DocumentTemplate>> {
        opt(self.conn.query_row(sql, args, template_row))
    }
}

impl DocumentTemplateRepo for SqlTx<'_> {
    fn list(&self) -> AppResult<Vec<DocumentTemplate>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {COLS} FROM document_templates
                 ORDER BY doc_type, printer_kind, name, version"
            ))
            .app()?;
        stmt.query_map([], template_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn get(&self, id: i64) -> AppResult<Option<DocumentTemplate>> {
        self.one_template(
            &format!("SELECT {COLS} FROM document_templates WHERE id = ?1"),
            [id],
        )
    }

    fn default_for(
        &self,
        doc_type: &str,
        printer_kind: &str,
    ) -> AppResult<Option<DocumentTemplate>> {
        self.one_template(
            &format!(
                "SELECT {COLS} FROM document_templates
                 WHERE doc_type = ?1 AND printer_kind = ?2 AND is_default = 1"
            ),
            params![doc_type, printer_kind],
        )
    }

    fn latest_of(
        &self,
        doc_type: &str,
        printer_kind: &str,
        name: &str,
    ) -> AppResult<Option<DocumentTemplate>> {
        self.one_template(
            &format!(
                "SELECT {COLS} FROM document_templates
                 WHERE doc_type = ?1 AND printer_kind = ?2 AND name = ?3
                 ORDER BY version DESC LIMIT 1"
            ),
            params![doc_type, printer_kind, name],
        )
    }

    fn insert(&self, t: &NewDocumentTemplate<'_>) -> AppResult<i64> {
        self.conn
            .query_row(
                "INSERT INTO document_templates
                     (doc_type, printer_kind, name, version, source, is_builtin, is_default, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) RETURNING id",
                params![
                    t.doc_type,
                    t.printer_kind,
                    t.name,
                    t.version,
                    t.source_json,
                    t.is_builtin,
                    t.is_default,
                    t.at,
                    t.by
                ],
                |r| r.get(0),
            )
            .app()
    }

    fn clear_defaults(&self, doc_type: &str, printer_kind: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE document_templates SET is_default = 0
                 WHERE doc_type = ?1 AND printer_kind = ?2 AND is_default = 1",
                params![doc_type, printer_kind],
            )
            .app()
            .map(|_| ())
    }
}
