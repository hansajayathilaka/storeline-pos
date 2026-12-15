//! SQLite implementation of the F13 purchasing and F12 payables ports
//! ([`sl_app::ports::PurchasingRepo`]). Guards for posted rows live in the
//! migrations (0013, 0019), so a repository write that breaks them fails there.

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    ApEntryRow, GrnExtraCostRow, GrnLineRow, GrnRegisterRow, GrnRow, GrnSearch, GrnSummaryRow,
    NewApEntry, NewGrn, NewGrnExtraCost, NewGrnLine, NewPurchaseReturn, NewPurchaseReturnLine,
    PurchaseDefaults, PurchaseReturnLineRow, PurchaseReturnRow, PurchasingRepo,
};

const GRN_COLS: &str = "id, number, status, business_date, supplier_id, supplier_name,
    supplier_invoice_no, supplier_invoice_date, supplier_invoice_total, payment_type, gross,
    discount_total, net_total, extra_cost_total, tax_total, grand_total, notes, journal_entry_id,
    reversal_journal_entry_id, reversed_at, reversed_by, reversal_reason, posted_at, posted_by,
    printed_count, client_request_id, created_at, created_by";

fn grn_of(r: &Row<'_>) -> rusqlite::Result<GrnRow> {
    Ok(GrnRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        supplier_id: r.get(4)?,
        supplier_name: r.get(5)?,
        supplier_invoice_no: r.get(6)?,
        supplier_invoice_date: r.get(7)?,
        supplier_invoice_total: r.get(8)?,
        payment_type: r.get(9)?,
        gross: r.get(10)?,
        discount_total: r.get(11)?,
        net_total: r.get(12)?,
        extra_cost_total: r.get(13)?,
        tax_total: r.get(14)?,
        grand_total: r.get(15)?,
        notes: r.get(16)?,
        journal_entry_id: r.get(17)?,
        reversal_journal_entry_id: r.get(18)?,
        reversed_at: r.get(19)?,
        reversed_by: r.get(20)?,
        reversal_reason: r.get(21)?,
        posted_at: r.get(22)?,
        posted_by: r.get(23)?,
        printed_count: r.get(24)?,
        client_request_id: r.get(25)?,
        created_at: r.get(26)?,
        created_by: r.get(27)?,
    })
}

const GRN_LINE_SELECT: &str = "SELECT l.id, l.grn_id, l.line_no, l.item_id, i.code, i.description,
    i.unit, l.qty, l.supplier_price, l.discount_bp, l.unit_cost, l.landed_unit_cost, l.margin_bp,
    l.selling_price, l.update_price, l.previous_selling_price, l.value, l.label_qty,
    l.extra_cost_share, l.stock_movement_id, i.last_cost
    FROM grn_lines l JOIN items i ON i.id = l.item_id";

fn grn_line_of(r: &Row<'_>) -> rusqlite::Result<GrnLineRow> {
    Ok(GrnLineRow {
        id: r.get(0)?,
        grn_id: r.get(1)?,
        line_no: r.get(2)?,
        item_id: r.get(3)?,
        item_code: r.get(4)?,
        item_description: r.get(5)?,
        unit: r.get(6)?,
        qty: r.get(7)?,
        supplier_price: r.get(8)?,
        discount_bp: r.get(9)?,
        unit_cost: r.get(10)?,
        landed_unit_cost: r.get(11)?,
        margin_bp: r.get(12)?,
        selling_price: r.get(13)?,
        update_price: r.get::<_, i64>(14)? != 0,
        previous_selling_price: r.get(15)?,
        value: r.get(16)?,
        label_qty: r.get(17)?,
        extra_cost_share: r.get(18)?,
        stock_movement_id: r.get(19)?,
        last_cost: r.get(20)?,
    })
}

fn extra_cost_of(r: &Row<'_>) -> rusqlite::Result<GrnExtraCostRow> {
    Ok(GrnExtraCostRow {
        id: r.get(0)?,
        grn_id: r.get(1)?,
        description: r.get(2)?,
        amount: r.get(3)?,
        payable_to: r.get(4)?,
        payee_supplier_id: r.get(5)?,
        gl_account_id: r.get(6)?,
    })
}

const RETURN_COLS: &str = "id, number, status, business_date, supplier_id, supplier_name,
    original_grn_id, reason, refund_type, total, journal_entry_id, notes, printed_count,
    created_at, created_by, updated_at, updated_by, posted_at, posted_by";

fn return_of(r: &Row<'_>) -> rusqlite::Result<PurchaseReturnRow> {
    Ok(PurchaseReturnRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        supplier_id: r.get(4)?,
        supplier_name: r.get(5)?,
        original_grn_id: r.get(6)?,
        reason: r.get(7)?,
        refund_type: r.get(8)?,
        total: r.get(9)?,
        journal_entry_id: r.get(10)?,
        notes: r.get(11)?,
        printed_count: r.get(12)?,
        created_at: r.get(13)?,
        created_by: r.get(14)?,
        updated_at: r.get(15)?,
        updated_by: r.get(16)?,
        posted_at: r.get(17)?,
        posted_by: r.get(18)?,
    })
}

impl PurchasingRepo for SqlTx<'_> {
    fn insert_grn(&self, g: &NewGrn<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO grns
                    (business_date, supplier_id, supplier_name, supplier_invoice_no, payment_type,
                     status, printed_count, client_request_id, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'DRAFT', 0, ?6, ?7, ?8)",
                params![
                    g.business_date,
                    g.supplier_id,
                    g.supplier_name,
                    g.supplier_invoice_no,
                    g.payment_type,
                    g.client_request_id,
                    g.at,
                    g.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn grn(&self, id: i64) -> AppResult<Option<GrnRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {GRN_COLS} FROM grns WHERE id = ?1"),
            params![id],
            grn_of,
        ))
    }

    fn save_grn(&self, g: &GrnRow) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE grns SET number = ?2, status = ?3, business_date = ?4, supplier_id = ?5,
                    supplier_name = ?6, supplier_invoice_no = ?7, supplier_invoice_date = ?8,
                    supplier_invoice_total = ?9, payment_type = ?10, gross = ?11,
                    discount_total = ?12, net_total = ?13, extra_cost_total = ?14, tax_total = ?15,
                    grand_total = ?16, notes = ?17, journal_entry_id = ?18,
                    reversal_journal_entry_id = ?19, reversed_at = ?20, reversed_by = ?21,
                    reversal_reason = ?22, posted_at = ?23, posted_by = ?24, printed_count = ?25
                 WHERE id = ?1",
                params![
                    g.id,
                    g.number,
                    g.status,
                    g.business_date,
                    g.supplier_id,
                    g.supplier_name,
                    g.supplier_invoice_no,
                    g.supplier_invoice_date,
                    g.supplier_invoice_total,
                    g.payment_type,
                    g.gross,
                    g.discount_total,
                    g.net_total,
                    g.extra_cost_total,
                    g.tax_total,
                    g.grand_total,
                    g.notes,
                    g.journal_entry_id,
                    g.reversal_journal_entry_id,
                    g.reversed_at,
                    g.reversed_by,
                    g.reversal_reason,
                    g.posted_at,
                    g.posted_by,
                    g.printed_count
                ],
            )
            .app()?;
        one_row(n, "GRN")
    }

    fn grn_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM grns WHERE client_request_id = ?1",
            params![client_request_id],
            |r| r.get(0),
        ))
    }

    fn replace_grn_lines(&self, grn_id: i64, lines: &[NewGrnLine]) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM grn_lines WHERE grn_id = ?1", params![grn_id])
            .app()?;
        for l in lines {
            self.conn
                .execute(
                    "INSERT INTO grn_lines
                        (grn_id, line_no, item_id, qty, supplier_price, discount_bp, unit_cost,
                         landed_unit_cost, margin_bp, selling_price, update_price,
                         previous_selling_price, value, label_qty, extra_cost_share)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                    params![
                        grn_id,
                        l.line_no,
                        l.item_id,
                        l.qty,
                        l.supplier_price,
                        l.discount_bp,
                        l.unit_cost,
                        l.landed_unit_cost,
                        l.margin_bp,
                        l.selling_price,
                        i64::from(l.update_price),
                        l.previous_selling_price,
                        l.value,
                        l.label_qty,
                        l.extra_cost_share
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn grn_lines(&self, grn_id: i64) -> AppResult<Vec<GrnLineRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{GRN_LINE_SELECT} WHERE l.grn_id = ?1 ORDER BY l.line_no"
            ))
            .app()?;
        let rows = stmt.query_map(params![grn_id], grn_line_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn grn_line(&self, id: i64) -> AppResult<Option<GrnLineRow>> {
        opt(self.conn.query_row(
            &format!("{GRN_LINE_SELECT} WHERE l.id = ?1"),
            params![id],
            grn_line_of,
        ))
    }

    fn set_grn_line_movement(&self, line_id: i64, movement_id: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE grn_lines SET stock_movement_id = ?2 WHERE id = ?1",
                params![line_id, movement_id],
            )
            .app()?;
        one_row(n, "GRN line")
    }

    fn replace_grn_extra_costs(&self, grn_id: i64, costs: &[NewGrnExtraCost]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM grn_extra_costs WHERE grn_id = ?1",
                params![grn_id],
            )
            .app()?;
        for c in costs {
            self.conn
                .execute(
                    "INSERT INTO grn_extra_costs
                        (grn_id, description, amount, payable_to, payee_supplier_id, gl_account_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        grn_id,
                        c.description,
                        c.amount,
                        c.payable_to,
                        c.payee_supplier_id,
                        c.gl_account_id
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn grn_extra_costs(&self, grn_id: i64) -> AppResult<Vec<GrnExtraCostRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, grn_id, description, amount, payable_to, payee_supplier_id,
                        gl_account_id
                 FROM grn_extra_costs WHERE grn_id = ?1 ORDER BY id",
            )
            .app()?;
        let rows = stmt.query_map(params![grn_id], extra_cost_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn search_grns(&self, q: &GrnSearch) -> AppResult<Vec<GrnSummaryRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT g.id, g.number, g.status, g.business_date, g.supplier_id, g.supplier_name,
                        g.supplier_invoice_no, g.grand_total,
                        (SELECT COUNT(*) FROM grn_lines l WHERE l.grn_id = g.id)
                 FROM grns g
                 WHERE (?1 IS NULL OR g.supplier_id = ?1)
                   AND (?2 IS NULL OR g.status = ?2)
                   AND (?3 IS NULL OR g.business_date >= ?3)
                   AND (?4 IS NULL OR g.business_date <= ?4)
                   AND (?5 IS NULL OR g.number LIKE ?5 OR g.supplier_invoice_no LIKE ?5
                        OR g.supplier_name LIKE ?5)
                 ORDER BY g.business_date DESC, g.id DESC
                 LIMIT ?6",
            )
            .app()?;
        let rows = stmt
            .query_map(
                params![q.supplier_id, q.status, q.from, q.to, q.query, q.limit],
                |r| {
                    Ok(GrnSummaryRow {
                        id: r.get(0)?,
                        number: r.get(1)?,
                        status: r.get(2)?,
                        business_date: r.get(3)?,
                        supplier_id: r.get(4)?,
                        supplier_name: r.get(5)?,
                        supplier_invoice_no: r.get(6)?,
                        grand_total: r.get(7)?,
                        line_count: r.get(8)?,
                    })
                },
            )
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn grn_register(
        &self,
        from: &str,
        to: &str,
        supplier_id: Option<i64>,
    ) -> AppResult<Vec<GrnRegisterRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT g.id, g.number, g.status, g.business_date, g.supplier_name,
                        g.supplier_invoice_no, i.code, i.description, l.qty, l.supplier_price,
                        l.discount_bp, l.margin_bp, l.selling_price, l.unit_cost, l.value
                 FROM grn_lines l
                 JOIN grns g ON g.id = l.grn_id
                 JOIN items i ON i.id = l.item_id
                 WHERE g.status IN ('POSTED', 'REVERSED')
                   AND g.business_date >= ?1 AND g.business_date <= ?2
                   AND (?3 IS NULL OR g.supplier_id = ?3)
                 ORDER BY g.business_date, g.id, l.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![from, to, supplier_id], |r| {
                Ok(GrnRegisterRow {
                    grn_id: r.get(0)?,
                    number: r.get(1)?,
                    status: r.get(2)?,
                    business_date: r.get(3)?,
                    supplier_name: r.get(4)?,
                    supplier_invoice_no: r.get(5)?,
                    item_code: r.get(6)?,
                    item_description: r.get(7)?,
                    qty: r.get(8)?,
                    supplier_price: r.get(9)?,
                    discount_bp: r.get(10)?,
                    margin_bp: r.get(11)?,
                    selling_price: r.get(12)?,
                    unit_cost: r.get(13)?,
                    value: r.get(14)?,
                })
            })
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn duplicate_invoice(
        &self,
        supplier_id: i64,
        invoice_no: &str,
        exclude_grn_id: i64,
    ) -> AppResult<Option<String>> {
        let found: Option<Option<String>> = opt(self.conn.query_row(
            "SELECT number FROM grns
             WHERE supplier_id = ?1 AND supplier_invoice_no = ?2 AND status = 'POSTED' AND id <> ?3
             ORDER BY id LIMIT 1",
            params![supplier_id, invoice_no, exclude_grn_id],
            |r| r.get(0),
        ))?;
        Ok(found.flatten())
    }

    fn grn_has_allocations(&self, grn_id: i64) -> AppResult<bool> {
        self.conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM ap_allocations a JOIN ap_entries e ON e.id = a.entry_id
                 WHERE e.doc_type IN ('GRN', 'GRN_EXTRA_COST') AND e.doc_id = ?1)",
                params![grn_id],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n != 0)
            .app()
    }

    fn grn_stock_sold(&self, grn_id: i64) -> AppResult<bool> {
        self.conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM grn_lines l
                 JOIN cost_layers c ON c.source_movement_id = l.stock_movement_id
                 WHERE l.grn_id = ?1 AND c.qty_remaining <> c.qty_in)",
                params![grn_id],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n != 0)
            .app()
    }

    fn returned_qty(&self, grn_line_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(l.qty), 0) FROM purchase_return_lines l
                 JOIN purchase_returns r ON r.id = l.return_id
                 WHERE l.grn_line_id = ?1 AND r.status = 'POSTED'",
                params![grn_line_id],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_ap_entry(&self, e: &NewApEntry<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO ap_entries
                    (supplier_id, business_date, doc_type, doc_id, doc_no, supplier_invoice_no,
                     amount, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    e.supplier_id,
                    e.business_date,
                    e.doc_type,
                    e.doc_id,
                    e.doc_no,
                    e.supplier_invoice_no,
                    e.amount,
                    e.at,
                    e.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn ap_entries(&self, supplier_id: i64) -> AppResult<Vec<ApEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.supplier_id, e.business_date, e.doc_type, e.doc_id, e.doc_no,
                        e.supplier_invoice_no, e.amount,
                        COALESCE((SELECT SUM(a.amount) FROM ap_allocations a
                                  WHERE a.entry_id = e.id), 0)
                 FROM ap_entries e WHERE e.supplier_id = ?1 ORDER BY e.id",
            )
            .app()?;
        let rows = stmt
            .query_map(params![supplier_id], |r| {
                Ok(ApEntryRow {
                    id: r.get(0)?,
                    supplier_id: r.get(1)?,
                    business_date: r.get(2)?,
                    doc_type: r.get(3)?,
                    doc_id: r.get(4)?,
                    doc_no: r.get(5)?,
                    supplier_invoice_no: r.get(6)?,
                    amount: r.get(7)?,
                    allocated: r.get(8)?,
                })
            })
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn ap_balance(&self, supplier_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(e.amount), 0)
                        - COALESCE((SELECT SUM(a.amount) FROM ap_allocations a
                                    JOIN ap_entries x ON x.id = a.entry_id
                                    WHERE x.supplier_id = ?1), 0)
                 FROM ap_entries e WHERE e.supplier_id = ?1",
                params![supplier_id],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_purchase_return(&self, r: &NewPurchaseReturn<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO purchase_returns
                    (status, business_date, supplier_id, supplier_name, original_grn_id, reason,
                     refund_type, total, printed_count, client_request_id, created_at, created_by,
                     updated_at, updated_by, row_version)
                 VALUES ('DRAFT', ?1, ?2, ?3, ?4, '', ?5, 0, 0, ?6, ?7, ?8, ?7, ?8, 1)",
                params![
                    r.business_date,
                    r.supplier_id,
                    r.supplier_name,
                    r.original_grn_id,
                    r.refund_type,
                    r.client_request_id,
                    r.at,
                    r.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn purchase_return(&self, id: i64) -> AppResult<Option<PurchaseReturnRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {RETURN_COLS} FROM purchase_returns WHERE id = ?1"),
            params![id],
            return_of,
        ))
    }

    fn save_purchase_return(&self, r: &PurchaseReturnRow) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE purchase_returns SET number = ?2, status = ?3, business_date = ?4,
                    supplier_id = ?5, supplier_name = ?6, original_grn_id = ?7, reason = ?8,
                    refund_type = ?9, total = ?10, journal_entry_id = ?11, notes = ?12,
                    printed_count = ?13, updated_at = ?14, updated_by = ?15, posted_at = ?16,
                    posted_by = ?17, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    r.id,
                    r.number,
                    r.status,
                    r.business_date,
                    r.supplier_id,
                    r.supplier_name,
                    r.original_grn_id,
                    r.reason,
                    r.refund_type,
                    r.total,
                    r.journal_entry_id,
                    r.notes,
                    r.printed_count,
                    r.updated_at,
                    r.updated_by,
                    r.posted_at,
                    r.posted_by
                ],
            )
            .app()?;
        one_row(n, "purchase return")
    }

    fn replace_return_lines(
        &self,
        return_id: i64,
        lines: &[NewPurchaseReturnLine],
    ) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM purchase_return_lines WHERE return_id = ?1",
                params![return_id],
            )
            .app()?;
        for l in lines {
            self.conn
                .execute(
                    "INSERT INTO purchase_return_lines
                        (return_id, line_no, grn_line_id, item_id, qty, unit_cost, value)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        return_id,
                        l.line_no,
                        l.grn_line_id,
                        l.item_id,
                        l.qty,
                        l.unit_cost,
                        l.value
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn return_lines(&self, return_id: i64) -> AppResult<Vec<PurchaseReturnLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.id, l.return_id, l.line_no, l.grn_line_id, l.item_id, i.code,
                        i.description, i.unit, l.qty, l.unit_cost, l.value, l.stock_movement_id
                 FROM purchase_return_lines l JOIN items i ON i.id = l.item_id
                 WHERE l.return_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![return_id], |r| {
                Ok(PurchaseReturnLineRow {
                    id: r.get(0)?,
                    return_id: r.get(1)?,
                    line_no: r.get(2)?,
                    grn_line_id: r.get(3)?,
                    item_id: r.get(4)?,
                    item_code: r.get(5)?,
                    item_description: r.get(6)?,
                    unit: r.get(7)?,
                    qty: r.get(8)?,
                    unit_cost: r.get(9)?,
                    value: r.get(10)?,
                    stock_movement_id: r.get(11)?,
                })
            })
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn set_return_line_movement(&self, line_id: i64, movement_id: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE purchase_return_lines SET stock_movement_id = ?2 WHERE id = ?1",
                params![line_id, movement_id],
            )
            .app()?;
        one_row(n, "purchase return line")
    }

    fn purchase_defaults(&self, item_id: i64) -> AppResult<PurchaseDefaults> {
        self.conn
            .query_row(
                "SELECT i.last_supplier_price, c.default_margin_bp
                 FROM items i LEFT JOIN categories c ON c.id = i.category_id
                 WHERE i.id = ?1",
                params![item_id],
                |r| {
                    Ok(PurchaseDefaults {
                        last_supplier_price: r.get(0)?,
                        category_margin_bp: r.get(1)?,
                    })
                },
            )
            .app()
    }

    fn grn_ap_entries(&self, grn_id: i64) -> AppResult<Vec<ApEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.supplier_id, e.business_date, e.doc_type, e.doc_id, e.doc_no,
                        e.supplier_invoice_no, e.amount,
                        COALESCE((SELECT SUM(a.amount) FROM ap_allocations a
                                  WHERE a.entry_id = e.id), 0)
                 FROM ap_entries e
                 WHERE e.doc_id = ?1 AND e.doc_type IN ('GRN', 'GRN_EXTRA_COST')
                 ORDER BY e.id",
            )
            .app()?;
        let rows = stmt
            .query_map(params![grn_id], |r| {
                Ok(ApEntryRow {
                    id: r.get(0)?,
                    supplier_id: r.get(1)?,
                    business_date: r.get(2)?,
                    doc_type: r.get(3)?,
                    doc_id: r.get(4)?,
                    doc_no: r.get(5)?,
                    supplier_invoice_no: r.get(6)?,
                    amount: r.get(7)?,
                    allocated: r.get(8)?,
                })
            })
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }
}
