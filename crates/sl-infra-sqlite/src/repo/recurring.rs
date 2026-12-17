//! F16-FR-024 recurring voucher templates, lines and due months (migration 0039).

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    RecurringInstanceRow, RecurringLineRow, RecurringLineWrite, RecurringRepo,
    RecurringTemplateRow, RecurringTemplateWrite,
};

const TEMPLATE_COLS: &str = "id, code, name, kind, method, cash_account_id, bank_account_id,
     payee, day_of_month, start_period, end_period, is_active, row_version";

const INSTANCE_COLS: &str = "i.id, i.template_id, t.code, t.name, i.period, i.due_date,
     i.status, i.gl_voucher_id, v.number, i.skip_reason, i.decided_at";

fn template_row(r: &Row<'_>) -> rusqlite::Result<RecurringTemplateRow> {
    Ok(RecurringTemplateRow {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        method: r.get(4)?,
        cash_account_id: r.get(5)?,
        bank_account_id: r.get(6)?,
        payee: r.get(7)?,
        day_of_month: r.get(8)?,
        start_period: r.get(9)?,
        end_period: r.get(10)?,
        is_active: r.get::<_, i64>(11)? != 0,
        row_version: r.get(12)?,
    })
}

fn instance_row(r: &Row<'_>) -> rusqlite::Result<RecurringInstanceRow> {
    Ok(RecurringInstanceRow {
        id: r.get(0)?,
        template_id: r.get(1)?,
        template_code: r.get(2)?,
        template_name: r.get(3)?,
        period: r.get(4)?,
        due_date: r.get(5)?,
        status: r.get(6)?,
        gl_voucher_id: r.get(7)?,
        voucher_number: r.get(8)?,
        skip_reason: r.get(9)?,
        decided_at: r.get(10)?,
    })
}

fn line_row(r: &Row<'_>) -> rusqlite::Result<RecurringLineRow> {
    Ok(RecurringLineRow {
        line_no: r.get(0)?,
        account_id: r.get(1)?,
        account_code: r.get(2)?,
        account_name: r.get(3)?,
        description: r.get(4)?,
        amount: r.get(5)?,
    })
}

fn collect<T>(
    rows: rusqlite::Result<impl Iterator<Item = rusqlite::Result<T>>>,
) -> AppResult<Vec<T>> {
    rows.app()?.collect::<rusqlite::Result<Vec<T>>>().app()
}

impl RecurringRepo for SqlTx<'_> {
    fn templates(&self) -> AppResult<Vec<RecurringTemplateRow>> {
        let sql = format!("SELECT {TEMPLATE_COLS} FROM recurring_voucher_templates ORDER BY code");
        let mut stmt = self.conn.prepare(&sql).app()?;
        collect(stmt.query_map([], template_row))
    }

    fn template(&self, id: i64) -> AppResult<Option<RecurringTemplateRow>> {
        let sql = format!("SELECT {TEMPLATE_COLS} FROM recurring_voucher_templates WHERE id = ?1");
        opt(self.conn.query_row(&sql, [id], template_row))
    }

    fn template_by_code(&self, code: &str) -> AppResult<Option<RecurringTemplateRow>> {
        let sql =
            format!("SELECT {TEMPLATE_COLS} FROM recurring_voucher_templates WHERE code = ?1");
        opt(self.conn.query_row(&sql, [code], template_row))
    }

    fn insert_template(&self, t: &RecurringTemplateWrite<'_>, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO recurring_voucher_templates (code, name, kind, method, cash_account_id,
                     bank_account_id, payee, day_of_month, start_period, end_period, is_active,
                     created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    t.code,
                    t.name,
                    t.kind,
                    t.method,
                    t.cash_account_id,
                    t.bank_account_id,
                    t.payee,
                    t.day_of_month,
                    t.start_period,
                    t.end_period,
                    i64::from(t.is_active),
                    at,
                    by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update_template(
        &self,
        id: i64,
        t: &RecurringTemplateWrite<'_>,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE recurring_voucher_templates SET name = ?2, kind = ?3, method = ?4,
                     cash_account_id = ?5, bank_account_id = ?6, payee = ?7, day_of_month = ?8,
                     start_period = ?9, end_period = ?10, is_active = ?11,
                     updated_at = ?12, updated_by = ?13, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    id,
                    t.name,
                    t.kind,
                    t.method,
                    t.cash_account_id,
                    t.bank_account_id,
                    t.payee,
                    t.day_of_month,
                    t.start_period,
                    t.end_period,
                    i64::from(t.is_active),
                    at,
                    by
                ],
            )
            .app()?;
        Ok(())
    }

    fn replace_lines(&self, template_id: i64, lines: &[RecurringLineWrite<'_>]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM recurring_voucher_lines WHERE template_id = ?1",
                [template_id],
            )
            .app()?;
        for (i, l) in lines.iter().enumerate() {
            let line_no = i64::try_from(i + 1).unwrap_or(i64::MAX);
            self.conn
                .execute(
                    "INSERT INTO recurring_voucher_lines (template_id, line_no, account_id,
                         description, amount)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![template_id, line_no, l.account_id, l.description, l.amount],
                )
                .app()?;
        }
        Ok(())
    }

    fn lines(&self, template_id: i64) -> AppResult<Vec<RecurringLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.line_no, l.account_id, a.code, a.name, l.description, l.amount
                 FROM recurring_voucher_lines l JOIN gl_accounts a ON a.id = l.account_id
                 WHERE l.template_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        collect(stmt.query_map([template_id], line_row))
    }

    fn insert_instance_if_absent(
        &self,
        template_id: i64,
        period: &str,
        due_date: &str,
        at: &str,
        by: i64,
    ) -> AppResult<bool> {
        let n = self
            .conn
            .execute(
                "INSERT OR IGNORE INTO recurring_voucher_instances
                     (template_id, period, due_date, status, created_at, created_by)
                 VALUES (?1, ?2, ?3, 'DRAFT', ?4, ?5)",
                params![template_id, period, due_date, at, by],
            )
            .app()?;
        Ok(n > 0)
    }

    fn instance(&self, id: i64) -> AppResult<Option<RecurringInstanceRow>> {
        let sql = format!(
            "SELECT {INSTANCE_COLS} FROM recurring_voucher_instances i
             JOIN recurring_voucher_templates t ON t.id = i.template_id
             LEFT JOIN gl_vouchers v ON v.id = i.gl_voucher_id
             WHERE i.id = ?1"
        );
        opt(self.conn.query_row(&sql, [id], instance_row))
    }

    fn instances(
        &self,
        status: Option<&str>,
        template_id: Option<i64>,
    ) -> AppResult<Vec<RecurringInstanceRow>> {
        let sql = format!(
            "SELECT {INSTANCE_COLS} FROM recurring_voucher_instances i
             JOIN recurring_voucher_templates t ON t.id = i.template_id
             LEFT JOIN gl_vouchers v ON v.id = i.gl_voucher_id
             WHERE (?1 IS NULL OR i.status = ?1) AND (?2 IS NULL OR i.template_id = ?2)
             ORDER BY i.due_date DESC, i.id DESC"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        collect(stmt.query_map(params![status, template_id], instance_row))
    }

    fn mark_instance_posted(&self, id: i64, voucher_id: i64, at: &str, by: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE recurring_voucher_instances
                 SET status = 'POSTED', gl_voucher_id = ?2, decided_at = ?3, decided_by = ?4
                 WHERE id = ?1 AND status = 'DRAFT'",
                params![id, voucher_id, at, by],
            )
            .app()?;
        Ok(())
    }

    fn mark_instance_skipped(&self, id: i64, reason: &str, at: &str, by: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE recurring_voucher_instances
                 SET status = 'SKIPPED', skip_reason = ?2, decided_at = ?3, decided_by = ?4
                 WHERE id = ?1 AND status = 'DRAFT'",
                params![id, reason, at, by],
            )
            .app()?;
        Ok(())
    }
}
