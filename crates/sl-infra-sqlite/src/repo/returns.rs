//! SQLite implementation of the F07 sales-return port ([`sl_app::ports::ReturnsRepo`]).
//! Guards for posted returns and their lines live in migration 0023.

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    NewSalesReturn, NewSalesReturnLine, ReturnsRepo, SalesReturnLineRow, SalesReturnRow,
    SalesReturnSearch,
};

const RETURN_COLS: &str = "id, number, status, business_date, original_invoice_id, customer_id,
    customer_name, reason_code, reason_note, refund_method, refund_amount, net_total,
    cost_total, exchange_invoice_id, approval_id, journal_entry_id, client_request_id,
    printed_count, posted_at, posted_by, created_at, created_by, updated_at, updated_by";

fn return_of(r: &Row<'_>) -> rusqlite::Result<SalesReturnRow> {
    Ok(SalesReturnRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        original_invoice_id: r.get(4)?,
        customer_id: r.get(5)?,
        customer_name: r.get(6)?,
        reason_code: r.get(7)?,
        reason_note: r.get(8)?,
        refund_method: r.get(9)?,
        refund_amount: r.get(10)?,
        net_total: r.get(11)?,
        cost_total: r.get(12)?,
        exchange_invoice_id: r.get(13)?,
        approval_id: r.get(14)?,
        journal_entry_id: r.get(15)?,
        client_request_id: r.get(16)?,
        printed_count: r.get(17)?,
        posted_at: r.get(18)?,
        posted_by: r.get(19)?,
        created_at: r.get(20)?,
        created_by: r.get(21)?,
        updated_at: r.get(22)?,
        updated_by: r.get(23)?,
    })
}

const LINE_SELECT: &str = "SELECT l.id, l.return_id, l.line_no, l.original_line_id, l.item_id,
    i.code, l.description, i.is_stock, l.qty, l.unit_price, l.net_unit_price, l.amount,
    l.condition, l.unit_cost, l.cost_amount, l.stock_movement_id, l.write_off_movement_id
    FROM sales_return_lines l JOIN items i ON i.id = l.item_id";

fn line_of(r: &Row<'_>) -> rusqlite::Result<SalesReturnLineRow> {
    Ok(SalesReturnLineRow {
        id: r.get(0)?,
        return_id: r.get(1)?,
        line_no: r.get(2)?,
        original_line_id: r.get(3)?,
        item_id: r.get(4)?,
        item_code: r.get(5)?,
        description: r.get(6)?,
        is_stock: r.get::<_, i64>(7)? != 0,
        qty: r.get(8)?,
        unit_price: r.get(9)?,
        net_unit_price: r.get(10)?,
        amount: r.get(11)?,
        condition: r.get(12)?,
        unit_cost: r.get(13)?,
        cost_amount: r.get(14)?,
        stock_movement_id: r.get(15)?,
        write_off_movement_id: r.get(16)?,
    })
}

impl ReturnsRepo for SqlTx<'_> {
    fn insert_return(&self, r: &NewSalesReturn<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO sales_returns
                 (status, business_date, original_invoice_id, customer_id, customer_name,
                  refund_method, client_request_id, created_at, created_by)
                 VALUES ('DRAFT', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    r.business_date,
                    r.original_invoice_id,
                    r.customer_id,
                    r.customer_name,
                    r.refund_method,
                    r.client_request_id,
                    r.at,
                    r.by,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn sales_return(&self, id: i64) -> AppResult<Option<SalesReturnRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {RETURN_COLS} FROM sales_returns WHERE id = ?1"),
            params![id],
            return_of,
        ))
    }

    fn sales_return_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM sales_returns WHERE client_request_id = ?1",
            params![client_request_id],
            |r| r.get(0),
        ))
    }

    fn save_sales_return(&self, r: &SalesReturnRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE sales_returns SET status = ?2, number = ?3, business_date = ?4,
                    original_invoice_id = ?5, customer_id = ?6, customer_name = ?7,
                    reason_code = ?8, reason_note = ?9, refund_method = ?10,
                    refund_amount = ?11, net_total = ?12, cost_total = ?13,
                    exchange_invoice_id = ?14, approval_id = ?15, journal_entry_id = ?16,
                    printed_count = ?17, posted_at = ?18, posted_by = ?19,
                    updated_at = ?20, updated_by = ?21, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    r.id,
                    r.status,
                    r.number,
                    r.business_date,
                    r.original_invoice_id,
                    r.customer_id,
                    r.customer_name,
                    r.reason_code,
                    r.reason_note,
                    r.refund_method,
                    r.refund_amount,
                    r.net_total,
                    r.cost_total,
                    r.exchange_invoice_id,
                    r.approval_id,
                    r.journal_entry_id,
                    r.printed_count,
                    r.posted_at,
                    r.posted_by,
                    r.updated_at,
                    r.updated_by,
                ],
            )
            .app()?;
        Ok(())
    }

    fn replace_return_lines(&self, return_id: i64, lines: &[NewSalesReturnLine]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM sales_return_lines WHERE return_id = ?1",
                params![return_id],
            )
            .app()?;
        for l in lines {
            self.conn
                .execute(
                    "INSERT INTO sales_return_lines
                     (return_id, line_no, original_line_id, item_id, description, is_stock, qty,
                      unit_price, net_unit_price, amount, condition, unit_cost, cost_amount)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        return_id,
                        l.line_no,
                        l.original_line_id,
                        l.item_id,
                        l.description,
                        i64::from(l.is_stock),
                        l.qty,
                        l.unit_price,
                        l.net_unit_price,
                        l.amount,
                        l.condition,
                        l.unit_cost,
                        l.cost_amount,
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn return_lines(&self, return_id: i64) -> AppResult<Vec<SalesReturnLineRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{LINE_SELECT} WHERE l.return_id = ?1 ORDER BY l.line_no"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![return_id], line_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn set_return_line_postings(
        &self,
        line_id: i64,
        stock_movement_id: Option<i64>,
        write_off_movement_id: Option<i64>,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE sales_return_lines SET stock_movement_id = ?2, write_off_movement_id = ?3
                 WHERE id = ?1",
                params![line_id, stock_movement_id, write_off_movement_id],
            )
            .app()?;
        Ok(())
    }

    fn set_return_line_tax(
        &self,
        line_id: i64,
        tax_code_id: Option<i64>,
        tax_amount: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE sales_return_lines SET tax_code_id = ?2, tax_amount = ?3 WHERE id = ?1",
                params![line_id, tax_code_id, tax_amount],
            )
            .app()?;
        Ok(())
    }

    fn returned_qty(&self, original_line_id: i64, exclude_return_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(l.qty), 0) FROM sales_return_lines l
                 JOIN sales_returns r ON r.id = l.return_id
                 WHERE l.original_line_id = ?1 AND r.status = 'POSTED' AND r.id <> ?2",
                params![original_line_id, exclude_return_id],
                |r| r.get(0),
            )
            .app()
    }

    fn posted_returns_of_invoice(&self, invoice_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM sales_returns
                 WHERE original_invoice_id = ?1 AND status = 'POSTED'",
                params![invoice_id],
                |r| r.get(0),
            )
            .app()
    }

    fn search_sales_returns(&self, q: &SalesReturnSearch) -> AppResult<Vec<SalesReturnRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {RETURN_COLS} FROM sales_returns
                 WHERE (?1 IS NULL OR number = ?1)
                   AND (?2 IS NULL OR original_invoice_id = ?2)
                   AND (?3 IS NULL OR customer_id = ?3)
                   AND (?4 IS NULL OR business_date >= ?4)
                   AND (?5 IS NULL OR business_date <= ?5)
                   AND (?6 IS NULL OR status = ?6)
                 ORDER BY id DESC LIMIT ?7"
            ))
            .app()?;
        let rows = stmt
            .query_map(
                params![
                    q.number,
                    q.invoice_id,
                    q.customer_id,
                    q.from,
                    q.to,
                    q.status,
                    q.limit,
                ],
                return_of,
            )
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn invoice_number(&self, invoice_id: i64) -> AppResult<Option<String>> {
        opt(self.conn.query_row(
            "SELECT number FROM sales_invoices WHERE id = ?1",
            params![invoice_id],
            |r| r.get::<_, Option<String>>(0),
        ))
        .map(|o| o.flatten())
    }
}
