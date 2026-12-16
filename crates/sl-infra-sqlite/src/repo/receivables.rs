//! SQLite implementation of the F10 receivables ports ([`sl_app::ports::ReceivablesRepo`]):
//! the receivables ledger (`ar_entries`, `ar_allocations`) and receipts (`receipts`,
//! `receipt_tenders`). Guards live in migration 0023 (append-only ledger, one-way
//! receipt status, sign and customer checks on allocations).

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    ArAllocationRow, ArEntryRow, ArOpenRow, CardDocRow, CardItemRow, CustomerNoteLineRow,
    CustomerNoteRow, NewArAllocation, NewArEntry, NewCustomerNote, NewCustomerNoteLine, NewReceipt,
    NewReceiptTender, ReceiptRow, ReceiptTenderRow, ReceivablesRepo,
};

/// Open amount of an entry: `amount − debit-side + credit-side` allocations.
const OPEN_SQL: &str = "e.amount
    - COALESCE((SELECT SUM(a.amount) FROM ar_allocations a WHERE a.debit_entry_id = e.id), 0)
    + COALESCE((SELECT SUM(a.amount) FROM ar_allocations a WHERE a.credit_entry_id = e.id), 0)";

const ENTRY_COLS: &str = "e.id, e.customer_id, e.business_date, e.due_date, e.doc_type,
    e.doc_id, e.doc_no, e.amount";

fn entry_of(r: &Row<'_>) -> rusqlite::Result<ArEntryRow> {
    Ok(ArEntryRow {
        id: r.get(0)?,
        customer_id: r.get(1)?,
        business_date: r.get(2)?,
        due_date: r.get(3)?,
        doc_type: r.get(4)?,
        doc_id: r.get(5)?,
        doc_no: r.get(6)?,
        amount: r.get(7)?,
    })
}

fn open_of(r: &Row<'_>) -> rusqlite::Result<ArOpenRow> {
    Ok(ArOpenRow {
        entry: entry_of(r)?,
        open_amount: r.get(8)?,
    })
}

fn allocation_of(r: &Row<'_>) -> rusqlite::Result<ArAllocationRow> {
    Ok(ArAllocationRow {
        id: r.get(0)?,
        debit_entry_id: r.get(1)?,
        credit_entry_id: r.get(2)?,
        amount: r.get(3)?,
        discount_amount: r.get(4)?,
        source_type: r.get(5)?,
        source_id: r.get(6)?,
        business_date: r.get(7)?,
    })
}

const ALLOCATION_COLS: &str = "id, debit_entry_id, credit_entry_id, amount, discount_amount,
    source_type, source_id, business_date";

const RECEIPT_COLS: &str = "id, number, status, business_date, customer_id, customer_name,
    tender_total, allocated_total, advance_amount, settlement_discount, notes,
    journal_entry_id, reversal_journal_entry_id, reversal_reason, reversed_at, reversed_by,
    client_request_id, printed_count, posted_at, posted_by, created_at, created_by";

fn receipt_of(r: &Row<'_>) -> rusqlite::Result<ReceiptRow> {
    Ok(ReceiptRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        customer_id: r.get(4)?,
        customer_name: r.get(5)?,
        tender_total: r.get(6)?,
        allocated_total: r.get(7)?,
        advance_amount: r.get(8)?,
        settlement_discount: r.get(9)?,
        notes: r.get(10)?,
        journal_entry_id: r.get(11)?,
        reversal_journal_entry_id: r.get(12)?,
        reversal_reason: r.get(13)?,
        reversed_at: r.get(14)?,
        reversed_by: r.get(15)?,
        client_request_id: r.get(16)?,
        printed_count: r.get(17)?,
        posted_at: r.get(18)?,
        posted_by: r.get(19)?,
        created_at: r.get(20)?,
        created_by: r.get(21)?,
    })
}

fn tender_of(r: &Row<'_>) -> rusqlite::Result<ReceiptTenderRow> {
    Ok(ReceiptTenderRow {
        id: r.get(0)?,
        receipt_id: r.get(1)?,
        kind: r.get(2)?,
        amount: r.get(3)?,
        reference: r.get(4)?,
        cheque_id: r.get(5)?,
        cheque_no: r.get(6)?,
        cheque_date: r.get(7)?,
        cheque_status: r.get(8)?,
    })
}

impl ReceivablesRepo for SqlTx<'_> {
    fn insert_entry(&self, e: &NewArEntry<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO ar_entries
                 (customer_id, business_date, due_date, doc_type, doc_id, doc_no, amount,
                  created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    e.customer_id,
                    e.business_date,
                    e.due_date,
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

    fn entry(&self, id: i64) -> AppResult<Option<ArEntryRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {ENTRY_COLS} FROM ar_entries e WHERE e.id = ?1"),
            params![id],
            entry_of,
        ))
    }

    fn entry_for_doc(&self, doc_type: &str, doc_id: i64) -> AppResult<Option<ArEntryRow>> {
        opt(self.conn.query_row(
            &format!(
                "SELECT {ENTRY_COLS} FROM ar_entries e WHERE e.doc_type = ?1 AND e.doc_id = ?2"
            ),
            params![doc_type, doc_id],
            entry_of,
        ))
    }

    fn customer_entries(&self, customer_id: i64) -> AppResult<Vec<ArOpenRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ENTRY_COLS}, {OPEN_SQL} AS open_amount
                 FROM ar_entries e WHERE e.customer_id = ?1
                 ORDER BY e.business_date, e.id"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![customer_id], open_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn all_open_entries(&self) -> AppResult<Vec<ArOpenRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ENTRY_COLS}, {OPEN_SQL} AS open_amount
                 FROM ar_entries e
                 WHERE {OPEN_SQL} <> 0
                 ORDER BY e.customer_id, e.business_date, e.id"
            ))
            .app()?;
        let rows = stmt
            .query_map([], open_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn customers_with_entries(&self) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT customer_id FROM ar_entries ORDER BY customer_id")
            .app()?;
        let rows = stmt
            .query_map([], |r| r.get(0))
            .app()?
            .collect::<rusqlite::Result<Vec<i64>>>()
            .app()?;
        Ok(rows)
    }

    fn balance(&self, customer_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM ar_entries WHERE customer_id = ?1",
                params![customer_id],
                |r| r.get(0),
            )
            .app()
    }

    fn balance_as_of(&self, customer_id: i64, as_of: &str) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM ar_entries
                 WHERE customer_id = ?1 AND business_date <= ?2",
                params![customer_id, as_of],
                |r| r.get(0),
            )
            .app()
    }

    fn control_balance(&self) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(l.debit - l.credit), 0)
                 FROM journal_lines l
                 JOIN gl_accounts a ON a.id = l.account_id
                 WHERE a.control_kind = 'AR'",
                [],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_allocation(&self, a: &NewArAllocation<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO ar_allocations
                 (debit_entry_id, credit_entry_id, amount, discount_amount, source_type,
                  source_id, business_date, allocated_at, allocated_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    a.debit_entry_id,
                    a.credit_entry_id,
                    a.amount,
                    a.discount_amount,
                    a.source_type,
                    a.source_id,
                    a.business_date,
                    a.at,
                    a.by,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn allocations_of(&self, entry_id: i64) -> AppResult<Vec<ArAllocationRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ALLOCATION_COLS} FROM ar_allocations
                 WHERE debit_entry_id = ?1 OR credit_entry_id = ?1 ORDER BY id"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![entry_id], allocation_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn allocated_on(&self, entry_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM ar_allocations
                 WHERE debit_entry_id = ?1 OR credit_entry_id = ?1",
                params![entry_id],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_receipt(&self, r: &NewReceipt<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO receipts
                 (number, status, business_date, customer_id, customer_name, tender_total,
                  allocated_total, advance_amount, settlement_discount, notes,
                  client_request_id, posted_at, posted_by, created_at, created_by)
                 VALUES (?1, 'POSTED', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?11, ?12)",
                params![
                    r.number,
                    r.business_date,
                    r.customer_id,
                    r.customer_name,
                    r.tender_total,
                    r.allocated_total,
                    r.advance_amount,
                    r.settlement_discount,
                    r.notes,
                    r.client_request_id,
                    r.at,
                    r.by,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn receipt(&self, id: i64) -> AppResult<Option<ReceiptRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {RECEIPT_COLS} FROM receipts WHERE id = ?1"),
            params![id],
            receipt_of,
        ))
    }

    fn save_receipt(&self, r: &ReceiptRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE receipts SET status = ?2, reversal_journal_entry_id = ?3,
                    reversal_reason = ?4, reversed_at = ?5, reversed_by = ?6, printed_count = ?7
                 WHERE id = ?1",
                params![
                    r.id,
                    r.status,
                    r.reversal_journal_entry_id,
                    r.reversal_reason,
                    r.reversed_at,
                    r.reversed_by,
                    r.printed_count,
                ],
            )
            .app()?;
        Ok(())
    }

    fn set_receipt_journal(&self, id: i64, journal_entry_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE receipts SET journal_entry_id = ?2 WHERE id = ?1",
                params![id, journal_entry_id],
            )
            .app()?;
        Ok(())
    }

    fn insert_receipt_tender(&self, receipt_id: i64, t: &NewReceiptTender<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO receipt_tenders (receipt_id, kind, amount, reference, cheque_id)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![receipt_id, t.kind, t.amount, t.reference, t.cheque_id],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn receipt_tenders(&self, receipt_id: i64) -> AppResult<Vec<ReceiptTenderRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT t.id, t.receipt_id, t.kind, t.amount, t.reference, t.cheque_id,
                        c.cheque_no, c.cheque_date, c.status
                 FROM receipt_tenders t
                 LEFT JOIN cheques c ON c.id = t.cheque_id
                 WHERE t.receipt_id = ?1 ORDER BY t.id",
            )
            .app()?;
        let rows = stmt
            .query_map(params![receipt_id], tender_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn receipt_allocations(&self, receipt_id: i64) -> AppResult<Vec<ArAllocationRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ALLOCATION_COLS} FROM ar_allocations
                 WHERE source_type = 'RECEIPT' AND source_id = ?1 ORDER BY id"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![receipt_id], allocation_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn last_posted_invoice(&self, customer_id: i64) -> AppResult<Option<CardDocRow>> {
        opt(self.conn.query_row(
            "SELECT id, COALESCE(number, ''), business_date, net_total FROM sales_invoices
             WHERE customer_id = ?1 AND status = 'POSTED'
             ORDER BY business_date DESC, id DESC LIMIT 1",
            params![customer_id],
            card_doc_of,
        ))
    }

    fn last_posted_receipt(&self, customer_id: i64) -> AppResult<Option<CardDocRow>> {
        opt(self.conn.query_row(
            "SELECT id, number, business_date, tender_total FROM receipts
             WHERE customer_id = ?1 AND status = 'POSTED'
             ORDER BY business_date DESC, id DESC LIMIT 1",
            params![customer_id],
            card_doc_of,
        ))
    }

    fn customer_items_bought(&self, customer_id: i64, limit: i64) -> AppResult<Vec<CardItemRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.item_id, MAX(l.item_code), MAX(l.description), SUM(l.qty),
                        (SELECT l2.net_unit_price FROM sales_invoice_lines l2
                           JOIN sales_invoices i2 ON i2.id = l2.invoice_id
                          WHERE i2.customer_id = ?1 AND i2.status = 'POSTED' AND l2.item_id = l.item_id
                          ORDER BY i2.business_date DESC, i2.id DESC, l2.line_no DESC LIMIT 1),
                        MAX(i.business_date), COUNT(DISTINCT i.id)
                 FROM sales_invoice_lines l
                 JOIN sales_invoices i ON i.id = l.invoice_id
                 WHERE i.customer_id = ?1 AND i.status = 'POSTED'
                 GROUP BY l.item_id
                 ORDER BY MAX(i.business_date) DESC, MAX(i.id) DESC
                 LIMIT ?2",
            )
            .app()?;
        let rows = stmt
            .query_map(params![customer_id, limit], card_item_of)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn insert_customer_note(&self, n: &NewCustomerNote<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO customer_notes
                 (number, kind, source, business_date, customer_id, customer_name, reason, total,
                  client_request_id, printed_count, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11)",
                params![
                    n.number,
                    n.kind,
                    n.source,
                    n.business_date,
                    n.customer_id,
                    n.customer_name,
                    n.reason,
                    n.total,
                    n.client_request_id,
                    n.at,
                    n.by,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn customer_note(&self, id: i64) -> AppResult<Option<CustomerNoteRow>> {
        opt(self.conn.query_row(
            "SELECT id, number, kind, source, business_date, customer_id, customer_name, reason,
                    total, ar_entry_id, journal_entry_id, client_request_id, printed_count,
                    created_at, created_by
             FROM customer_notes WHERE id = ?1",
            params![id],
            note_of,
        ))
    }

    fn save_customer_note(&self, n: &CustomerNoteRow) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE customer_notes
                 SET ar_entry_id = ?2, journal_entry_id = ?3, printed_count = ?4
                 WHERE id = ?1",
                params![n.id, n.ar_entry_id, n.journal_entry_id, n.printed_count],
            )
            .app()?;
        Ok(())
    }

    fn insert_customer_note_line(
        &self,
        note_id: i64,
        l: &NewCustomerNoteLine<'_>,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO customer_note_lines
                 (note_id, line_no, debit_entry_id, description, gl_account_id, amount)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    note_id,
                    l.line_no,
                    l.debit_entry_id,
                    l.description,
                    l.gl_account_id,
                    l.amount
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn customer_note_lines(&self, note_id: i64) -> AppResult<Vec<CustomerNoteLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.line_no, l.debit_entry_id, e.doc_no, l.description, l.gl_account_id,
                        a.code, l.amount
                 FROM customer_note_lines l
                 LEFT JOIN ar_entries e ON e.id = l.debit_entry_id
                 JOIN gl_accounts a ON a.id = l.gl_account_id
                 WHERE l.note_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        let rows = stmt
            .query_map(params![note_id], |r| {
                Ok(CustomerNoteLineRow {
                    line_no: r.get(0)?,
                    debit_entry_id: r.get(1)?,
                    doc_no: r.get(2)?,
                    description: r.get(3)?,
                    gl_account_id: r.get(4)?,
                    gl_account_code: r.get(5)?,
                    amount: r.get(6)?,
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok(rows)
    }

    fn customer_note_allocated(&self, note_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(amount), 0) FROM ar_allocations
                 WHERE source_type = 'CUSTOMER_NOTE' AND source_id = ?1",
                params![note_id],
                |r| r.get(0),
            )
            .app()
    }
}

pub(crate) fn card_doc_of(r: &Row<'_>) -> rusqlite::Result<CardDocRow> {
    Ok(CardDocRow {
        id: r.get(0)?,
        number: r.get(1)?,
        business_date: r.get(2)?,
        total: r.get(3)?,
    })
}

/// A summarised item row: `item_id, code, description, qty, last price, last date, times`.
pub(crate) fn card_item_of(r: &Row<'_>) -> rusqlite::Result<CardItemRow> {
    Ok(CardItemRow {
        item_id: r.get(0)?,
        item_code: r.get(1)?,
        description: r.get(2)?,
        qty: r.get(3)?,
        last_unit_price: r.get(4)?,
        last_date: r.get(5)?,
        times: r.get(6)?,
    })
}

fn note_of(r: &Row<'_>) -> rusqlite::Result<CustomerNoteRow> {
    Ok(CustomerNoteRow {
        id: r.get(0)?,
        number: r.get(1)?,
        kind: r.get(2)?,
        source: r.get(3)?,
        business_date: r.get(4)?,
        customer_id: r.get(5)?,
        customer_name: r.get(6)?,
        reason: r.get(7)?,
        total: r.get(8)?,
        ar_entry_id: r.get(9)?,
        journal_entry_id: r.get(10)?,
        client_request_id: r.get(11)?,
        printed_count: r.get(12)?,
        created_at: r.get(13)?,
        created_by: r.get(14)?,
    })
}
