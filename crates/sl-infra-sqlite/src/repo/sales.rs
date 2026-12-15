//! SQLite implementation of the F06 counter-sale, F10 receivables-ledger and F11
//! cheque ports ([`sl_app::ports::SalesRepo`]). Guards for posted invoices, lines,
//! tenders, cheques and AR entries live in the migrations (0009, 0013, 0022), so a
//! write that breaks them fails there.

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    ArEntryRow, ChequeRow, DaySummaryRow, NewArEntry, NewCheque, NewSalesInvoice, NewSalesLine,
    NewSalesTender, SalesInvoiceRow, SalesLineRow, SalesRepo, SalesSearch, SalesTenderRow,
};

const INVOICE_COLS: &str = "id, number, status, business_date, customer_id, customer_name,
    customer_address, customer_phone, salesperson_user_id, mechanic_id, vehicle_no, notes,
    gross, line_discount_total, invoice_discount, tax_total, rounding, net_total, paid_total,
    on_account, change_given, cost_total, posted_at, posted_by, printed_count, void_reason,
    voided_by, voided_at, approval_id, client_request_id, journal_entry_id,
    void_journal_entry_id, created_at, created_by";

fn invoice_of(r: &Row<'_>) -> rusqlite::Result<SalesInvoiceRow> {
    Ok(SalesInvoiceRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        customer_id: r.get(4)?,
        customer_name: r.get(5)?,
        customer_address: r.get(6)?,
        customer_phone: r.get(7)?,
        salesperson_user_id: r.get(8)?,
        mechanic_id: r.get(9)?,
        vehicle_no: r.get(10)?,
        notes: r.get(11)?,
        gross: r.get(12)?,
        line_discount_total: r.get(13)?,
        invoice_discount: r.get(14)?,
        tax_total: r.get(15)?,
        rounding: r.get(16)?,
        net_total: r.get(17)?,
        paid_total: r.get(18)?,
        on_account: r.get(19)?,
        change_given: r.get(20)?,
        cost_total: r.get(21)?,
        posted_at: r.get(22)?,
        posted_by: r.get(23)?,
        printed_count: r.get(24)?,
        void_reason: r.get(25)?,
        voided_by: r.get(26)?,
        voided_at: r.get(27)?,
        approval_id: r.get(28)?,
        client_request_id: r.get(29)?,
        journal_entry_id: r.get(30)?,
        void_journal_entry_id: r.get(31)?,
        created_at: r.get(32)?,
        created_by: r.get(33)?,
    })
}

const LINE_SELECT: &str = "SELECT l.id, l.invoice_id, l.line_no, l.item_id, l.item_code,
    l.description, i.is_stock, l.qty, l.unit, l.unit_price, l.discount_bp, l.discount_amount,
    l.net_unit_price, l.amount, l.cost_amount, l.stock_movement_id, l.approval_id,
    l.price_reason, i.category_id, i.last_cost
    FROM sales_invoice_lines l JOIN items i ON i.id = l.item_id";

fn line_of(r: &Row<'_>) -> rusqlite::Result<SalesLineRow> {
    Ok(SalesLineRow {
        id: r.get(0)?,
        invoice_id: r.get(1)?,
        line_no: r.get(2)?,
        item_id: r.get(3)?,
        item_code: r.get(4)?,
        description: r.get(5)?,
        is_stock: r.get::<_, i64>(6)? != 0,
        qty: r.get(7)?,
        unit: r.get(8)?,
        unit_price: r.get(9)?,
        discount_bp: r.get(10)?,
        discount_amount: r.get(11)?,
        net_unit_price: r.get(12)?,
        amount: r.get(13)?,
        cost_amount: r.get(14)?,
        stock_movement_id: r.get(15)?,
        approval_id: r.get(16)?,
        price_reason: r.get(17)?,
        category_id: r.get(18)?,
        last_cost: r.get(19)?,
    })
}

const TENDER_COLS: &str = "id, invoice_id, kind, amount, cheque_id, reference, bank_id, branch,
    cheque_no, cheque_date";

fn tender_of(r: &Row<'_>) -> rusqlite::Result<SalesTenderRow> {
    Ok(SalesTenderRow {
        id: r.get(0)?,
        invoice_id: r.get(1)?,
        kind: r.get(2)?,
        amount: r.get(3)?,
        cheque_id: r.get(4)?,
        reference: r.get(5)?,
        bank_id: r.get(6)?,
        branch: r.get(7)?,
        cheque_no: r.get(8)?,
        cheque_date: r.get(9)?,
    })
}

const CHEQUE_COLS: &str = "id, direction, status, customer_id, bank_id, branch, cheque_no,
    cheque_date, amount, source_type, source_id";

fn cheque_of(r: &Row<'_>) -> rusqlite::Result<ChequeRow> {
    Ok(ChequeRow {
        id: r.get(0)?,
        direction: r.get(1)?,
        status: r.get(2)?,
        customer_id: r.get(3)?,
        bank_id: r.get(4)?,
        branch: r.get(5)?,
        cheque_no: r.get(6)?,
        cheque_date: r.get(7)?,
        amount: r.get(8)?,
        source_type: r.get(9)?,
        source_id: r.get(10)?,
    })
}

fn ar_of(r: &Row<'_>) -> rusqlite::Result<ArEntryRow> {
    Ok(ArEntryRow {
        id: r.get(0)?,
        customer_id: r.get(1)?,
        business_date: r.get(2)?,
        doc_type: r.get(3)?,
        doc_id: r.get(4)?,
        doc_no: r.get(5)?,
        amount: r.get(6)?,
    })
}

impl SalesRepo for SqlTx<'_> {
    fn sundry_item_id(&self) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT id FROM items WHERE is_sundry = 1 ORDER BY id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .app()
    }

    fn unit_allows_decimal(&self, unit: &str) -> AppResult<bool> {
        let v: Option<i64> = opt(self.conn.query_row(
            "SELECT allows_decimal FROM units WHERE code = ?1",
            params![unit],
            |r| r.get(0),
        ))?;
        Ok(v.unwrap_or(0) != 0)
    }

    fn group_discount_bp(&self, group_code: &str) -> AppResult<i64> {
        let v: Option<i64> = opt(self.conn.query_row(
            "SELECT default_discount_bp FROM customer_groups WHERE code = ?1",
            params![group_code],
            |r| r.get(0),
        ))?;
        Ok(v.unwrap_or(0))
    }

    fn insert_invoice(&self, h: &NewSalesInvoice<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO sales_invoices
                 (business_date, status, customer_id, salesperson_user_id, created_at, created_by)
                 VALUES (?1, 'DRAFT', ?2, ?3, ?4, ?5)",
                params![
                    h.business_date,
                    h.customer_id,
                    h.salesperson_user_id,
                    h.at,
                    h.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn invoice(&self, id: i64) -> AppResult<Option<SalesInvoiceRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {INVOICE_COLS} FROM sales_invoices WHERE id = ?1"),
            params![id],
            invoice_of,
        ))
    }

    fn save_invoice(&self, h: &SalesInvoiceRow) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE sales_invoices SET number = ?2, status = ?3, business_date = ?4,
                    customer_id = ?5, customer_name = ?6, customer_address = ?7,
                    customer_phone = ?8, salesperson_user_id = ?9, mechanic_id = ?10,
                    vehicle_no = ?11, notes = ?12, gross = ?13, line_discount_total = ?14,
                    invoice_discount = ?15, tax_total = ?16, rounding = ?17, net_total = ?18,
                    paid_total = ?19, on_account = ?20, change_given = ?21, cost_total = ?22,
                    posted_at = ?23, posted_by = ?24, printed_count = ?25, void_reason = ?26,
                    voided_by = ?27, voided_at = ?28, approval_id = ?29,
                    client_request_id = ?30, journal_entry_id = ?31, void_journal_entry_id = ?32
                 WHERE id = ?1",
                params![
                    h.id,
                    h.number,
                    h.status,
                    h.business_date,
                    h.customer_id,
                    h.customer_name,
                    h.customer_address,
                    h.customer_phone,
                    h.salesperson_user_id,
                    h.mechanic_id,
                    h.vehicle_no,
                    h.notes,
                    h.gross,
                    h.line_discount_total,
                    h.invoice_discount,
                    h.tax_total,
                    h.rounding,
                    h.net_total,
                    h.paid_total,
                    h.on_account,
                    h.change_given,
                    h.cost_total,
                    h.posted_at,
                    h.posted_by,
                    h.printed_count,
                    h.void_reason,
                    h.voided_by,
                    h.voided_at,
                    h.approval_id,
                    h.client_request_id,
                    h.journal_entry_id,
                    h.void_journal_entry_id,
                ],
            )
            .app()?;
        one_row(n, "Invoice")
    }

    fn delete_draft(&self, id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM sales_tenders WHERE invoice_id = ?1",
                params![id],
            )
            .app()?;
        self.conn
            .execute(
                "DELETE FROM sales_invoice_lines WHERE invoice_id = ?1",
                params![id],
            )
            .app()?;
        let n = self
            .conn
            .execute("DELETE FROM sales_invoices WHERE id = ?1", params![id])
            .app()?;
        one_row(n, "Invoice")
    }

    fn list_drafts(&self, user_id: Option<i64>) -> AppResult<Vec<SalesInvoiceRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {INVOICE_COLS} FROM sales_invoices
                 WHERE status = 'DRAFT' AND (?1 IS NULL OR salesperson_user_id = ?1)
                 ORDER BY id"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![user_id], invoice_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn search_invoices(&self, q: &SalesSearch) -> AppResult<Vec<SalesInvoiceRow>> {
        let number = q.number.as_ref().map(|n| format!("%{}%", n.trim()));
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {INVOICE_COLS} FROM sales_invoices
                 WHERE status <> 'DRAFT'
                   AND (?1 IS NULL OR number LIKE ?1)
                   AND (?2 IS NULL OR business_date >= ?2)
                   AND (?3 IS NULL OR business_date <= ?3)
                   AND (?4 IS NULL OR customer_id = ?4)
                   AND (?5 IS NULL OR net_total >= ?5)
                   AND (?6 IS NULL OR net_total <= ?6)
                   AND (?7 IS NULL OR status = ?7)
                 ORDER BY id DESC
                 LIMIT ?8"
            ))
            .app()?;
        let rows = stmt
            .query_map(
                params![
                    number,
                    q.from,
                    q.to,
                    q.customer_id,
                    q.amount_min,
                    q.amount_max,
                    q.status,
                    q.limit
                ],
                invoice_of,
            )
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn line_count(&self, invoice_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM sales_invoice_lines WHERE invoice_id = ?1",
                params![invoice_id],
                |r| r.get(0),
            )
            .app()
    }

    fn replace_lines(&self, invoice_id: i64, lines: &[NewSalesLine]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM sales_invoice_lines WHERE invoice_id = ?1",
                params![invoice_id],
            )
            .app()?;
        for l in lines {
            let (code, unit): (String, String) = self
                .conn
                .query_row(
                    "SELECT code, unit FROM items WHERE id = ?1",
                    params![l.item_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .app()?;
            self.conn
                .execute(
                    "INSERT INTO sales_invoice_lines
                     (invoice_id, line_no, item_id, item_code, description, qty, unit,
                      unit_price, discount_bp, discount_amount, net_unit_price, amount,
                      tax_amount, price_reason, approval_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0, ?13, ?14)",
                    params![
                        invoice_id,
                        l.line_no,
                        l.item_id,
                        code,
                        l.description,
                        l.qty,
                        unit,
                        l.unit_price,
                        l.discount_bp,
                        l.discount_amount,
                        l.net_unit_price,
                        l.amount,
                        l.price_reason,
                        l.approval_id,
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn lines(&self, invoice_id: i64) -> AppResult<Vec<SalesLineRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{LINE_SELECT} WHERE l.invoice_id = ?1 ORDER BY l.line_no"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![invoice_id], line_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn set_line_posting(
        &self,
        line_id: i64,
        movement_id: Option<i64>,
        cost_amount: Option<i64>,
        approval_id: Option<i64>,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE sales_invoice_lines SET stock_movement_id = ?2, cost_amount = ?3,
                    approval_id = COALESCE(?4, approval_id)
                 WHERE id = ?1",
                params![line_id, movement_id, cost_amount, approval_id],
            )
            .app()?;
        one_row(n, "Invoice line")
    }

    fn replace_tenders(&self, invoice_id: i64, tenders: &[NewSalesTender<'_>]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM sales_tenders WHERE invoice_id = ?1",
                params![invoice_id],
            )
            .app()?;
        for t in tenders {
            self.conn
                .execute(
                    "INSERT INTO sales_tenders
                     (invoice_id, kind, amount, cheque_id, reference, bank_id, branch,
                      cheque_no, cheque_date)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        invoice_id,
                        t.kind,
                        t.amount,
                        t.cheque_id,
                        t.reference,
                        t.bank_id,
                        t.branch,
                        t.cheque_no,
                        t.cheque_date,
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn tenders(&self, invoice_id: i64) -> AppResult<Vec<SalesTenderRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {TENDER_COLS} FROM sales_tenders WHERE invoice_id = ?1 ORDER BY id"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![invoice_id], tender_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn insert_cheque(&self, c: &NewCheque<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO cheques
                 (direction, status, customer_id, bank_id, branch, cheque_no, cheque_date,
                  amount, source_type, source_id, created_at, created_by)
                 VALUES ('IN', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    c.status,
                    c.customer_id,
                    c.bank_id,
                    c.branch,
                    c.cheque_no,
                    c.cheque_date,
                    c.amount,
                    c.source_type,
                    c.source_id,
                    c.at,
                    c.by,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn cheque(&self, id: i64) -> AppResult<Option<ChequeRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {CHEQUE_COLS} FROM cheques WHERE id = ?1"),
            params![id],
            cheque_of,
        ))
    }

    fn set_cheque_status(&self, id: i64, status: &str, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE cheques SET status = ?2, updated_at = ?3, updated_by = ?4,
                    row_version = row_version + 1
                 WHERE id = ?1",
                params![id, status, at, by],
            )
            .app()?;
        one_row(n, "Cheque")
    }

    fn duplicate_cheques(&self, bank_id: i64, cheque_no: &str, exclude_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM cheques
                 WHERE bank_id = ?1 AND cheque_no = ?2 AND id <> ?3 AND status <> 'CANCELLED'",
                params![bank_id, cheque_no, exclude_id],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_ar_entry(&self, e: &NewArEntry<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO ar_entries
                 (customer_id, business_date, doc_type, doc_id, doc_no, amount, created_at,
                  created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    e.customer_id,
                    e.business_date,
                    e.doc_type,
                    e.doc_id,
                    e.doc_no,
                    e.amount,
                    e.at,
                    e.by,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn ar_entry_for_doc(&self, doc_type: &str, doc_id: i64) -> AppResult<Option<ArEntryRow>> {
        opt(self.conn.query_row(
            "SELECT id, customer_id, business_date, doc_type, doc_id, doc_no, amount
             FROM ar_entries WHERE doc_type = ?1 AND doc_id = ?2",
            params![doc_type, doc_id],
            ar_of,
        ))
    }

    fn ar_entry_allocated(&self, entry_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM ar_allocations WHERE entry_id = ?1",
                params![entry_id],
                |r| r.get(0),
            )
            .app()
    }

    fn ar_balance(&self, customer_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM ar_entries WHERE customer_id = ?1",
                params![customer_id],
                |r| r.get(0),
            )
            .app()
    }

    fn ar_open_sales(&self, customer_id: i64) -> AppResult<Vec<(String, i64)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.business_date,
                        e.amount - COALESCE((SELECT SUM(a.amount) FROM ar_allocations a
                                             WHERE a.entry_id = e.id), 0)
                 FROM ar_entries e
                 WHERE e.customer_id = ?1 AND e.doc_type = 'SALE'
                   AND NOT EXISTS (SELECT 1 FROM ar_entries v
                                   WHERE v.doc_type = 'SALE_VOID' AND v.doc_id = e.doc_id)
                 ORDER BY e.id",
            )
            .app()?;
        let rows = stmt
            .query_map(params![customer_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .app()?
            .collect::<rusqlite::Result<Vec<(String, i64)>>>()
            .app()?;
        Ok(rows.into_iter().filter(|(_, open)| *open > 0).collect())
    }

    fn day_summary(
        &self,
        business_date: &str,
        user_id: Option<i64>,
    ) -> AppResult<Vec<DaySummaryRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT i.salesperson_user_id, COALESCE(u.full_name, u.code),
                    SUM(CASE WHEN i.status = 'POSTED' THEN 1 ELSE 0 END),
                    SUM(CASE WHEN i.status = 'VOID' THEN 1 ELSE 0 END),
                    COALESCE(SUM(CASE WHEN i.status = 'POSTED' THEN
                        (SELECT COALESCE(SUM(t.amount), 0) FROM sales_tenders t
                          WHERE t.invoice_id = i.id AND t.kind = 'CASH') - i.change_given
                        ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN i.status = 'POSTED' THEN i.on_account ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN i.status = 'POSTED' THEN
                        (SELECT COALESCE(SUM(t.amount), 0) FROM sales_tenders t
                          WHERE t.invoice_id = i.id AND t.kind = 'CHEQUE')
                        ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN i.status = 'POSTED' THEN
                        (SELECT COALESCE(SUM(t.amount), 0) FROM sales_tenders t
                          WHERE t.invoice_id = i.id AND t.kind = 'CARD')
                        ELSE 0 END), 0)
                 FROM sales_invoices i
                 JOIN users u ON u.id = i.salesperson_user_id
                 WHERE i.business_date = ?1 AND i.status IN ('POSTED', 'VOID')
                   AND (?2 IS NULL OR i.salesperson_user_id = ?2)
                 GROUP BY i.salesperson_user_id, COALESCE(u.full_name, u.code)
                 ORDER BY COALESCE(u.full_name, u.code)",
            )
            .app()?;
        let rows = stmt
            .query_map(params![business_date, user_id], |r| {
                Ok(DaySummaryRow {
                    user_id: r.get(0)?,
                    user_name: r.get(1)?,
                    invoice_count: r.get(2)?,
                    void_count: r.get(3)?,
                    cash_sales: r.get(4)?,
                    credit_sales: r.get(5)?,
                    cheques: r.get(6)?,
                    card: r.get(7)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }
}
