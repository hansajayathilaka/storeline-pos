//! SQLite implementation of the F12 payables ports ([`sl_app::ports::PayablesRepo`]):
//! the payables ledger (`ap_entries`, `ap_allocations`), supplier payments, bills and
//! notes. Guards live in migration 0024 (append-only ledger, one allocation link per
//! owed and settling item, posted headers final).

use super::receivables::{card_doc_of, card_item_of};
use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    ApAllocationRow, ApEntryRow, CardDocRow, CardItemRow, NewApAllocation, NewApEntry,
    NewSupplierBill, NewSupplierLine, NewSupplierNote, NewSupplierPayment, PayablesRepo,
    SupplierBillLineRow, SupplierBillRow, SupplierNoteLineRow, SupplierNoteRow, SupplierPaymentRow,
};

/// Net settled on an item: owed-side − settle-side allocations. Open = amount − settled.
pub(crate) const NET_SETTLED: &str = "(COALESCE((SELECT SUM(a.amount) FROM ap_allocations a
        WHERE a.owed_entry_id = e.id), 0)
    - COALESCE((SELECT SUM(a.amount) FROM ap_allocations a WHERE a.settle_entry_id = e.id), 0))";

pub(crate) const AP_ITEM_COLS: &str = "e.id, e.supplier_id, e.business_date, e.due_date,
    e.doc_type, e.doc_id, e.doc_no, e.supplier_invoice_no, e.amount";

/// Row of an item: the columns of [`AP_ITEM_COLS`] and the net settled amount last.
pub(crate) fn ap_item_of(r: &Row<'_>) -> rusqlite::Result<ApEntryRow> {
    Ok(ApEntryRow {
        id: r.get(0)?,
        supplier_id: r.get(1)?,
        business_date: r.get(2)?,
        due_date: r.get(3)?,
        doc_type: r.get(4)?,
        doc_id: r.get(5)?,
        doc_no: r.get(6)?,
        supplier_invoice_no: r.get(7)?,
        amount: r.get(8)?,
        allocated: r.get(9)?,
    })
}

fn allocation_of(r: &Row<'_>) -> rusqlite::Result<ApAllocationRow> {
    Ok(ApAllocationRow {
        id: r.get(0)?,
        owed_entry_id: r.get(1)?,
        settle_entry_id: r.get(2)?,
        amount: r.get(3)?,
        source_type: r.get(4)?,
        source_id: r.get(5)?,
        business_date: r.get(6)?,
    })
}

const ALLOCATION_COLS: &str = "a.id, a.owed_entry_id, a.settle_entry_id, a.amount,
    a.source_type, a.source_id, a.business_date";

const PAYMENT_COLS: &str = "p.id, p.number, p.status, p.business_date, p.supplier_id,
    p.supplier_name, p.method, p.cash_account_id, p.bank_account_id, p.cheque_id, p.amount,
    p.allocated_total, p.advance_amount, p.ledger_entry_id, p.reversal_entry_id, p.notes,
    p.journal_entry_id, p.reversal_journal_entry_id, p.reversal_reason, p.reversed_at,
    p.reversed_by, p.client_request_id, p.printed_count, p.posted_at, p.posted_by,
    p.created_at, p.created_by";

fn payment_of(r: &Row<'_>) -> rusqlite::Result<SupplierPaymentRow> {
    Ok(SupplierPaymentRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        supplier_id: r.get(4)?,
        supplier_name: r.get(5)?,
        method: r.get(6)?,
        cash_account_id: r.get(7)?,
        bank_account_id: r.get(8)?,
        cheque_id: r.get(9)?,
        amount: r.get(10)?,
        allocated_total: r.get(11)?,
        advance_amount: r.get(12)?,
        ledger_entry_id: r.get(13)?,
        reversal_entry_id: r.get(14)?,
        notes: r.get(15)?,
        journal_entry_id: r.get(16)?,
        reversal_journal_entry_id: r.get(17)?,
        reversal_reason: r.get(18)?,
        reversed_at: r.get(19)?,
        reversed_by: r.get(20)?,
        client_request_id: r.get(21)?,
        printed_count: r.get(22)?,
        posted_at: r.get(23)?,
        posted_by: r.get(24)?,
        created_at: r.get(25)?,
        created_by: r.get(26)?,
    })
}

const BILL_COLS: &str = "b.id, b.number, b.business_date, b.due_date, b.supplier_id,
    b.supplier_name, b.supplier_invoice_no, b.total, b.ap_entry_id, b.journal_entry_id,
    b.notes, b.client_request_id, b.printed_count, b.created_at, b.created_by";

fn bill_of(r: &Row<'_>) -> rusqlite::Result<SupplierBillRow> {
    Ok(SupplierBillRow {
        id: r.get(0)?,
        number: r.get(1)?,
        business_date: r.get(2)?,
        due_date: r.get(3)?,
        supplier_id: r.get(4)?,
        supplier_name: r.get(5)?,
        supplier_invoice_no: r.get(6)?,
        total: r.get(7)?,
        ap_entry_id: r.get(8)?,
        journal_entry_id: r.get(9)?,
        notes: r.get(10)?,
        client_request_id: r.get(11)?,
        printed_count: r.get(12)?,
        created_at: r.get(13)?,
        created_by: r.get(14)?,
    })
}

const NOTE_COLS: &str = "n.id, n.number, n.kind, n.business_date, n.supplier_id,
    n.supplier_name, n.reason, n.total, n.ap_entry_id, n.journal_entry_id,
    n.client_request_id, n.printed_count, n.created_at, n.created_by";

fn note_of(r: &Row<'_>) -> rusqlite::Result<SupplierNoteRow> {
    Ok(SupplierNoteRow {
        id: r.get(0)?,
        number: r.get(1)?,
        kind: r.get(2)?,
        business_date: r.get(3)?,
        supplier_id: r.get(4)?,
        supplier_name: r.get(5)?,
        reason: r.get(6)?,
        total: r.get(7)?,
        ap_entry_id: r.get(8)?,
        journal_entry_id: r.get(9)?,
        client_request_id: r.get(10)?,
        printed_count: r.get(11)?,
        created_at: r.get(12)?,
        created_by: r.get(13)?,
    })
}

impl PayablesRepo for SqlTx<'_> {
    fn insert_ap_item(&self, e: &NewApEntry<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO ap_entries
                    (supplier_id, business_date, due_date, doc_type, doc_id, doc_no,
                     supplier_invoice_no, amount, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    e.supplier_id,
                    e.business_date,
                    e.due_date,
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

    fn ap_item(&self, id: i64) -> AppResult<Option<ApEntryRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {AP_ITEM_COLS}, {NET_SETTLED} FROM ap_entries e WHERE e.id = ?1"),
            params![id],
            ap_item_of,
        ))
    }

    fn supplier_items(&self, supplier_id: i64) -> AppResult<Vec<ApEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {AP_ITEM_COLS}, {NET_SETTLED} FROM ap_entries e
                 WHERE e.supplier_id = ?1 ORDER BY e.id"
            ))
            .app()?;
        let rows = stmt.query_map(params![supplier_id], ap_item_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn all_open_items(&self) -> AppResult<Vec<ApEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {AP_ITEM_COLS}, {NET_SETTLED} FROM ap_entries e ORDER BY e.business_date, e.id"
            ))
            .app()?;
        let rows = stmt.query_map([], ap_item_of).app()?;
        let all = rows.collect::<rusqlite::Result<Vec<_>>>().app()?;
        Ok(all
            .into_iter()
            .filter(|i| i.amount != i.allocated)
            .collect())
    }

    fn suppliers_with_items(&self) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT supplier_id FROM ap_entries ORDER BY supplier_id")
            .app()?;
        let rows = stmt.query_map([], |r| r.get(0)).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn supplier_balance(&self, supplier_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM ap_entries WHERE supplier_id = ?1",
                params![supplier_id],
                |r| r.get(0),
            )
            .app()
    }

    fn ap_control_balance(&self) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(l.credit - l.debit), 0)
                 FROM journal_lines l JOIN gl_accounts a ON a.id = l.account_id
                 WHERE a.control_kind = 'AP'",
                [],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_ap_allocation(&self, a: &NewApAllocation<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO ap_allocations
                    (owed_entry_id, settle_entry_id, amount, source_type, source_id,
                     business_date, allocated_at, allocated_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    a.owed_entry_id,
                    a.settle_entry_id,
                    a.amount,
                    a.source_type,
                    a.source_id,
                    a.business_date,
                    a.at,
                    a.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn ap_allocations_of(&self, item_id: i64) -> AppResult<Vec<ApAllocationRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ALLOCATION_COLS} FROM ap_allocations a
                 WHERE a.owed_entry_id = ?1 OR a.settle_entry_id = ?1 ORDER BY a.id"
            ))
            .app()?;
        let rows = stmt.query_map(params![item_id], allocation_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn ap_allocations_by_source(
        &self,
        source_type: &str,
        source_id: i64,
    ) -> AppResult<Vec<ApAllocationRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ALLOCATION_COLS} FROM ap_allocations a
                 WHERE a.source_type = ?1 AND a.source_id = ?2 ORDER BY a.id"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![source_type, source_id], allocation_of)
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn insert_payment(&self, p: &NewSupplierPayment<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO supplier_payments
                    (number, status, business_date, supplier_id, supplier_name, method,
                     cash_account_id, bank_account_id, cheque_id, amount, allocated_total,
                     advance_amount, notes, client_request_id, printed_count, posted_at,
                     posted_by, created_at, created_by)
                 VALUES (?1, 'POSTED', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                         0, ?14, ?15, ?14, ?15)",
                params![
                    p.number,
                    p.business_date,
                    p.supplier_id,
                    p.supplier_name,
                    p.method,
                    p.cash_account_id,
                    p.bank_account_id,
                    p.cheque_id,
                    p.amount,
                    p.allocated_total,
                    p.advance_amount,
                    p.notes,
                    p.client_request_id,
                    p.at,
                    p.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn payment(&self, id: i64) -> AppResult<Option<SupplierPaymentRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {PAYMENT_COLS} FROM supplier_payments p WHERE p.id = ?1"),
            params![id],
            payment_of,
        ))
    }

    fn payment_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM supplier_payments WHERE client_request_id = ?1",
            params![client_request_id],
            |r| r.get(0),
        ))
    }

    fn save_payment(&self, p: &SupplierPaymentRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE supplier_payments SET status = ?2, ledger_entry_id = ?3,
                    reversal_entry_id = ?4, journal_entry_id = ?5,
                    reversal_journal_entry_id = ?6, reversal_reason = ?7, reversed_at = ?8,
                    reversed_by = ?9, printed_count = ?10
                 WHERE id = ?1",
                params![
                    p.id,
                    p.status,
                    p.ledger_entry_id,
                    p.reversal_entry_id,
                    p.journal_entry_id,
                    p.reversal_journal_entry_id,
                    p.reversal_reason,
                    p.reversed_at,
                    p.reversed_by,
                    p.printed_count
                ],
            )
            .app()?;
        Ok(())
    }

    fn payments_of_supplier(&self, supplier_id: i64) -> AppResult<Vec<SupplierPaymentRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {PAYMENT_COLS} FROM supplier_payments p
                 WHERE p.supplier_id = ?1 ORDER BY p.id"
            ))
            .app()?;
        let rows = stmt.query_map(params![supplier_id], payment_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn payment_of_cheque(&self, cheque_id: i64) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM supplier_payments WHERE cheque_id = ?1",
            params![cheque_id],
            |r| r.get(0),
        ))
    }

    fn insert_bill(&self, b: &NewSupplierBill<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO supplier_bills
                    (number, business_date, due_date, supplier_id, supplier_name,
                     supplier_invoice_no, total, notes, client_request_id, printed_count,
                     created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11)",
                params![
                    b.number,
                    b.business_date,
                    b.due_date,
                    b.supplier_id,
                    b.supplier_name,
                    b.supplier_invoice_no,
                    b.total,
                    b.notes,
                    b.client_request_id,
                    b.at,
                    b.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn bill(&self, id: i64) -> AppResult<Option<SupplierBillRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {BILL_COLS} FROM supplier_bills b WHERE b.id = ?1"),
            params![id],
            bill_of,
        ))
    }

    fn bill_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM supplier_bills WHERE client_request_id = ?1",
            params![client_request_id],
            |r| r.get(0),
        ))
    }

    fn save_bill(&self, b: &SupplierBillRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE supplier_bills SET ap_entry_id = ?2, journal_entry_id = ?3,
                    printed_count = ?4
                 WHERE id = ?1",
                params![b.id, b.ap_entry_id, b.journal_entry_id, b.printed_count],
            )
            .app()?;
        Ok(())
    }

    fn insert_bill_line(&self, bill_id: i64, l: &NewSupplierLine<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO supplier_bill_lines (bill_id, line_no, description, gl_account_id, amount)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![bill_id, l.line_no, l.description, l.gl_account_id, l.amount],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn bill_lines(&self, bill_id: i64) -> AppResult<Vec<SupplierBillLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.id, l.bill_id, l.line_no, l.description, l.gl_account_id, g.code, l.amount
                 FROM supplier_bill_lines l JOIN gl_accounts g ON g.id = l.gl_account_id
                 WHERE l.bill_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![bill_id], |r| {
                Ok(SupplierBillLineRow {
                    id: r.get(0)?,
                    bill_id: r.get(1)?,
                    line_no: r.get(2)?,
                    description: r.get(3)?,
                    gl_account_id: r.get(4)?,
                    gl_account_code: r.get(5)?,
                    amount: r.get(6)?,
                })
            })
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn bill_for_invoice(&self, supplier_id: i64, invoice_no: &str) -> AppResult<Option<String>> {
        opt(self.conn.query_row(
            "SELECT number FROM supplier_bills WHERE supplier_id = ?1 AND supplier_invoice_no = ?2
             ORDER BY id LIMIT 1",
            params![supplier_id, invoice_no],
            |r| r.get(0),
        ))
    }

    fn insert_note(&self, n: &NewSupplierNote<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO supplier_notes
                    (number, kind, business_date, supplier_id, supplier_name, reason, total,
                     client_request_id, printed_count, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?10)",
                params![
                    n.number,
                    n.kind,
                    n.business_date,
                    n.supplier_id,
                    n.supplier_name,
                    n.reason,
                    n.total,
                    n.client_request_id,
                    n.at,
                    n.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn note(&self, id: i64) -> AppResult<Option<SupplierNoteRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {NOTE_COLS} FROM supplier_notes n WHERE n.id = ?1"),
            params![id],
            note_of,
        ))
    }

    fn note_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM supplier_notes WHERE client_request_id = ?1",
            params![client_request_id],
            |r| r.get(0),
        ))
    }

    fn save_note(&self, n: &SupplierNoteRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE supplier_notes SET ap_entry_id = ?2, journal_entry_id = ?3, printed_count = ?4
                 WHERE id = ?1",
                params![n.id, n.ap_entry_id, n.journal_entry_id, n.printed_count],
            )
            .app()?;
        Ok(())
    }

    fn insert_note_line(&self, note_id: i64, l: &NewSupplierLine<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO supplier_note_lines
                    (note_id, line_no, owed_entry_id, description, gl_account_id, amount)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    note_id,
                    l.line_no,
                    l.owed_entry_id,
                    l.description,
                    l.gl_account_id,
                    l.amount
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn note_lines(&self, note_id: i64) -> AppResult<Vec<SupplierNoteLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.id, l.note_id, l.line_no, l.owed_entry_id, l.description,
                        l.gl_account_id, g.code, l.amount
                 FROM supplier_note_lines l JOIN gl_accounts g ON g.id = l.gl_account_id
                 WHERE l.note_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![note_id], |r| {
                Ok(SupplierNoteLineRow {
                    id: r.get(0)?,
                    note_id: r.get(1)?,
                    line_no: r.get(2)?,
                    owed_entry_id: r.get(3)?,
                    description: r.get(4)?,
                    gl_account_id: r.get(5)?,
                    gl_account_code: r.get(6)?,
                    amount: r.get(7)?,
                })
            })
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn supplier_last_grn(&self, supplier_id: i64) -> AppResult<Option<CardDocRow>> {
        opt(self.conn.query_row(
            "SELECT id, number, business_date, grand_total FROM grns
             WHERE supplier_id = ?1 AND status = 'POSTED'
             ORDER BY business_date DESC, id DESC LIMIT 1",
            params![supplier_id],
            card_doc_of,
        ))
    }

    fn supplier_last_payment(&self, supplier_id: i64) -> AppResult<Option<CardDocRow>> {
        opt(self.conn.query_row(
            "SELECT id, number, business_date, amount FROM supplier_payments
             WHERE supplier_id = ?1 AND status = 'POSTED'
             ORDER BY business_date DESC, id DESC LIMIT 1",
            params![supplier_id],
            card_doc_of,
        ))
    }

    fn supplier_items_supplied(&self, supplier_id: i64, limit: i64) -> AppResult<Vec<CardItemRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.item_id, MAX(i.code), MAX(i.description), SUM(l.qty),
                        (SELECT l2.supplier_price FROM grn_lines l2
                           JOIN grns g2 ON g2.id = l2.grn_id
                          WHERE g2.supplier_id = ?1 AND g2.status = 'POSTED' AND l2.item_id = l.item_id
                          ORDER BY g2.business_date DESC, g2.id DESC, l2.line_no DESC LIMIT 1),
                        MAX(g.business_date), COUNT(DISTINCT g.id)
                 FROM grn_lines l
                 JOIN grns g ON g.id = l.grn_id
                 JOIN items i ON i.id = l.item_id
                 WHERE g.supplier_id = ?1 AND g.status = 'POSTED'
                 GROUP BY l.item_id
                 ORDER BY MAX(g.business_date) DESC, MAX(g.id) DESC
                 LIMIT ?2",
            )
            .app()?;
        let rows = stmt
            .query_map(params![supplier_id, limit], card_item_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }
}
