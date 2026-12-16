//! F17 tax engine tables: `tax_codes`, `tax_rates` and `document_tax_lines`
//! (migration 0027). Rates and document tax lines are append-only (triggers).

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{DocumentTaxLineRow, NewDocumentTaxLine, TaxCodeRow, TaxCodeWrite, TaxRepo};

const CODE_COLS: &str = "id, code, name, kind, output_account_id, input_account_id,
     recoverable, is_active";

const LINE_COLS: &str = "id, doc_type, doc_id, doc_line_id, direction, tax_code_id,
     business_date, rate_bp, recoverable, taxable_amount, tax_amount, price_basis";

fn code_row(r: &Row<'_>) -> rusqlite::Result<TaxCodeRow> {
    Ok(TaxCodeRow {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        output_account_id: r.get(4)?,
        input_account_id: r.get(5)?,
        recoverable: r.get::<_, i64>(6)? != 0,
        is_active: r.get::<_, i64>(7)? != 0,
    })
}

fn line_row(r: &Row<'_>) -> rusqlite::Result<DocumentTaxLineRow> {
    Ok(DocumentTaxLineRow {
        id: r.get(0)?,
        doc_type: r.get(1)?,
        doc_id: r.get(2)?,
        doc_line_id: r.get(3)?,
        direction: r.get(4)?,
        tax_code_id: r.get(5)?,
        business_date: r.get(6)?,
        rate_bp: r.get(7)?,
        recoverable: r.get::<_, i64>(8)? != 0,
        taxable: r.get(9)?,
        tax: r.get(10)?,
        price_basis: r.get(11)?,
    })
}

impl TaxRepo for SqlTx<'_> {
    fn codes(&self, include_inactive: bool) -> AppResult<Vec<TaxCodeRow>> {
        let sql = format!(
            "SELECT {CODE_COLS} FROM tax_codes WHERE ?1 = 1 OR is_active = 1 ORDER BY code"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        collect(stmt.query_map([i64::from(include_inactive)], code_row))
    }

    fn code(&self, id: i64) -> AppResult<Option<TaxCodeRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {CODE_COLS} FROM tax_codes WHERE id = ?1"),
            [id],
            code_row,
        ))
    }

    fn code_by_code(&self, code: &str) -> AppResult<Option<TaxCodeRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {CODE_COLS} FROM tax_codes WHERE code = ?1"),
            [code],
            code_row,
        ))
    }

    fn insert_code(&self, c: &TaxCodeWrite<'_>, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO tax_codes
                    (code, name, kind, output_account_id, input_account_id, recoverable,
                     is_active, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    c.code,
                    c.name,
                    c.kind,
                    c.output_account_id,
                    c.input_account_id,
                    i64::from(c.recoverable),
                    i64::from(c.is_active),
                    at,
                    by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update_code(&self, id: i64, c: &TaxCodeWrite<'_>, at: &str, by: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE tax_codes SET name = ?2, output_account_id = ?3, input_account_id = ?4,
                    recoverable = ?5, is_active = ?6, updated_at = ?7, updated_by = ?8,
                    row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    id,
                    c.name,
                    c.output_account_id,
                    c.input_account_id,
                    i64::from(c.recoverable),
                    i64::from(c.is_active),
                    at,
                    by
                ],
            )
            .app()?;
        Ok(())
    }

    fn rates(&self, code_id: i64) -> AppResult<Vec<(String, i64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT effective_from, rate_bp FROM tax_rates WHERE tax_code_id = ?1 ORDER BY effective_from")
            .app()?;
        collect(stmt.query_map([code_id], |r| Ok((r.get(0)?, r.get(1)?))))
    }

    fn insert_rate(
        &self,
        code_id: i64,
        effective_from: &str,
        rate_bp: i64,
        at: &str,
        by: i64,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO tax_rates (tax_code_id, effective_from, rate_bp, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![code_id, effective_from, rate_bp, at, by],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn insert_document_line(&self, l: &NewDocumentTaxLine<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO document_tax_lines
                    (doc_type, doc_id, doc_line_id, direction, tax_code_id, business_date,
                     rate_bp, recoverable, taxable_amount, tax_amount, price_basis, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    l.doc_type,
                    l.doc_id,
                    l.doc_line_id,
                    l.direction,
                    l.tax_code_id,
                    l.business_date,
                    l.rate_bp,
                    i64::from(l.recoverable),
                    l.taxable,
                    l.tax,
                    l.price_basis,
                    l.at
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn document_lines(&self, doc_type: &str, doc_id: i64) -> AppResult<Vec<DocumentTaxLineRow>> {
        let sql = format!(
            "SELECT {LINE_COLS} FROM document_tax_lines
             WHERE doc_type = ?1 AND doc_id = ?2 ORDER BY id"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        collect(stmt.query_map(params![doc_type, doc_id], line_row))
    }

    fn lines_between(
        &self,
        direction: &str,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<DocumentTaxLineRow>> {
        let sql = format!(
            "SELECT {LINE_COLS} FROM document_tax_lines
             WHERE direction = ?1 AND (?2 IS NULL OR business_date >= ?2)
               AND (?3 IS NULL OR business_date <= ?3)
             ORDER BY business_date, id"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        collect(stmt.query_map(params![direction, from, to], line_row))
    }
}

fn collect<T>(
    rows: rusqlite::Result<impl Iterator<Item = rusqlite::Result<T>>>,
) -> AppResult<Vec<T>> {
    rows.app()?.collect::<rusqlite::Result<Vec<T>>>().app()
}
