//! `commission_schemes`, `commission_rules`, `commission_entries` and
//! `commission_payments` (F15 §6). Entries are append-only; the only updates are the
//! status move and the payment and journal links (guarded by 0026 triggers).

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    CommissionEntryRow, CommissionRepo, NewCommissionEntry, NewPayment, NewReversal, PaymentRow,
    ReversalRow, RuleRow, RuleWrite, SchemeRow, SchemeWrite, TierRow, TierWrite,
};

const SCHEME_COLS: &str = "id, name, type, base, include_non_stock, payable_on, default_rate_bp,
     is_active, row_version";

const ENTRY_COLS: &str = "id, mechanic_id, scheme_id, invoice_id, kind, source_type, source_id,
     doc_no, business_date, base_amount, amount, status, payment_id, paid_at, journal_entry_id,
     created_at, created_by, tier_month";

const PAYMENT_COLS: &str = "id, number, business_date, mechanic_id, amount, method,
     cash_account_id, bank_account_id, cheque_id, entry_count, journal_entry_id, notes,
     client_request_id, printed_count, created_at, created_by";

fn scheme_row(r: &Row<'_>) -> rusqlite::Result<SchemeRow> {
    Ok(SchemeRow {
        id: r.get(0)?,
        name: r.get(1)?,
        scheme_type: r.get(2)?,
        base: r.get(3)?,
        include_non_stock: r.get::<_, i64>(4)? != 0,
        payable_on: r.get(5)?,
        default_rate_bp: r.get(6)?,
        is_active: r.get::<_, i64>(7)? != 0,
        row_version: r.get(8)?,
    })
}

fn rule_row(r: &Row<'_>) -> rusqlite::Result<RuleRow> {
    Ok(RuleRow {
        id: r.get(0)?,
        scheme_id: r.get(1)?,
        category_id: r.get(2)?,
        make_id: r.get(3)?,
        item_id: r.get(4)?,
        rate_bp: r.get(5)?,
        fixed_amount: r.get(6)?,
    })
}

fn entry_row(r: &Row<'_>) -> rusqlite::Result<CommissionEntryRow> {
    Ok(CommissionEntryRow {
        id: r.get(0)?,
        mechanic_id: r.get(1)?,
        scheme_id: r.get(2)?,
        invoice_id: r.get(3)?,
        kind: r.get(4)?,
        source_type: r.get(5)?,
        source_id: r.get(6)?,
        doc_no: r.get(7)?,
        business_date: r.get(8)?,
        base_amount: r.get(9)?,
        amount: r.get(10)?,
        status: r.get(11)?,
        payment_id: r.get(12)?,
        paid_at: r.get(13)?,
        journal_entry_id: r.get(14)?,
        created_at: r.get(15)?,
        created_by: r.get(16)?,
        tier_month: r.get(17)?,
    })
}

fn tier_row(r: &Row<'_>) -> rusqlite::Result<TierRow> {
    Ok(TierRow {
        id: r.get(0)?,
        scheme_id: r.get(1)?,
        from_amount: r.get(2)?,
        to_amount: r.get(3)?,
        rate_bp: r.get(4)?,
        fixed_amount: r.get(5)?,
    })
}

fn reversal_row(r: &Row<'_>) -> rusqlite::Result<ReversalRow> {
    Ok(ReversalRow {
        id: r.get(0)?,
        payment_id: r.get(1)?,
        business_date: r.get(2)?,
        reason: r.get(3)?,
        journal_entry_id: r.get(4)?,
        created_at: r.get(5)?,
        created_by: r.get(6)?,
    })
}

fn payment_row(r: &Row<'_>) -> rusqlite::Result<PaymentRow> {
    Ok(PaymentRow {
        id: r.get(0)?,
        number: r.get(1)?,
        business_date: r.get(2)?,
        mechanic_id: r.get(3)?,
        amount: r.get(4)?,
        method: r.get(5)?,
        cash_account_id: r.get(6)?,
        bank_account_id: r.get(7)?,
        cheque_id: r.get(8)?,
        entry_count: r.get(9)?,
        journal_entry_id: r.get(10)?,
        notes: r.get(11)?,
        client_request_id: r.get(12)?,
        printed_count: r.get(13)?,
        created_at: r.get(14)?,
        created_by: r.get(15)?,
    })
}

fn collect<T>(
    rows: rusqlite::Result<impl Iterator<Item = rusqlite::Result<T>>>,
) -> AppResult<Vec<T>> {
    rows.app()?.collect::<rusqlite::Result<Vec<T>>>().app()
}

impl CommissionRepo for SqlTx<'_> {
    fn scheme(&self, id: i64) -> AppResult<Option<SchemeRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {SCHEME_COLS} FROM commission_schemes WHERE id = ?1"),
            [id],
            scheme_row,
        ))
    }

    fn schemes(&self, include_inactive: bool) -> AppResult<Vec<SchemeRow>> {
        let sql = format!(
            "SELECT {SCHEME_COLS} FROM commission_schemes
             WHERE ?1 = 1 OR is_active = 1 ORDER BY name, id"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        collect(stmt.query_map([i64::from(include_inactive)], scheme_row))
    }

    fn insert_scheme(&self, s: &SchemeWrite<'_>, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO commission_schemes
                    (name, type, base, include_non_stock, payable_on, default_rate_bp,
                     is_active, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    s.name,
                    s.scheme_type,
                    s.base,
                    i64::from(s.include_non_stock),
                    s.payable_on,
                    s.default_rate_bp,
                    i64::from(s.is_active),
                    at,
                    by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update_scheme(&self, id: i64, s: &SchemeWrite<'_>, at: &str, by: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE commission_schemes
                 SET name = ?2, type = ?3, base = ?4, include_non_stock = ?5, payable_on = ?6,
                     default_rate_bp = ?7, is_active = ?8, updated_at = ?9, updated_by = ?10,
                     row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    id,
                    s.name,
                    s.scheme_type,
                    s.base,
                    i64::from(s.include_non_stock),
                    s.payable_on,
                    s.default_rate_bp,
                    i64::from(s.is_active),
                    at,
                    by
                ],
            )
            .app()?;
        Ok(())
    }

    fn rules(&self, scheme_id: i64) -> AppResult<Vec<RuleRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, scheme_id, category_id, make_id, item_id, rate_bp, fixed_amount
                 FROM commission_rules WHERE scheme_id = ?1 ORDER BY id",
            )
            .app()?;
        collect(stmt.query_map([scheme_id], rule_row))
    }

    fn replace_rules(&self, scheme_id: i64, rules: &[RuleWrite]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM commission_rules WHERE scheme_id = ?1",
                [scheme_id],
            )
            .app()?;
        for r in rules {
            self.conn
                .execute(
                    "INSERT INTO commission_rules
                        (scheme_id, category_id, make_id, item_id, rate_bp, fixed_amount)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        scheme_id,
                        r.category_id,
                        r.make_id,
                        r.item_id,
                        r.rate_bp,
                        r.fixed_amount
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn tiers(&self, scheme_id: i64) -> AppResult<Vec<TierRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, scheme_id, from_amount, to_amount, rate_bp, fixed_amount
                 FROM commission_tiers WHERE scheme_id = ?1 ORDER BY from_amount, id",
            )
            .app()?;
        collect(stmt.query_map([scheme_id], tier_row))
    }

    fn replace_tiers(&self, scheme_id: i64, tiers: &[TierWrite]) -> AppResult<()> {
        self.conn
            .execute(
                "DELETE FROM commission_tiers WHERE scheme_id = ?1",
                [scheme_id],
            )
            .app()?;
        for t in tiers {
            self.conn
                .execute(
                    "INSERT INTO commission_tiers
                        (scheme_id, from_amount, to_amount, rate_bp, fixed_amount)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        scheme_id,
                        t.from_amount,
                        t.to_amount,
                        t.rate_bp,
                        t.fixed_amount
                    ],
                )
                .app()?;
        }
        Ok(())
    }

    fn insert_entry(&self, e: &NewCommissionEntry<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO commission_entries
                    (mechanic_id, scheme_id, invoice_id, kind, source_type, source_id, doc_no,
                     business_date, base_amount, amount, status, created_at, created_by,
                     tier_month)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    e.mechanic_id,
                    e.scheme_id,
                    e.invoice_id,
                    e.kind,
                    e.source_type,
                    e.source_id,
                    e.doc_no,
                    e.business_date,
                    e.base_amount,
                    e.amount,
                    e.status,
                    e.at,
                    e.by,
                    e.tier_month
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn entries_of_mechanic(&self, mechanic_id: i64) -> AppResult<Vec<CommissionEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ENTRY_COLS} FROM commission_entries WHERE mechanic_id = ?1 ORDER BY id"
            ))
            .app()?;
        collect(stmt.query_map([mechanic_id], entry_row))
    }

    fn release_paid(&self, id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE commission_entries SET status = 'PAYABLE', payment_id = NULL, paid_at = NULL
                 WHERE id = ?1 AND status = 'PAID'",
                [id],
            )
            .app()?;
        Ok(())
    }

    fn payment_reversal(&self, payment_id: i64) -> AppResult<Option<ReversalRow>> {
        opt(self.conn.query_row(
            "SELECT id, payment_id, business_date, reason, journal_entry_id, created_at, created_by
             FROM commission_payment_reversals WHERE payment_id = ?1",
            [payment_id],
            reversal_row,
        ))
    }

    fn insert_reversal(&self, r: &NewReversal<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO commission_payment_reversals
                    (payment_id, business_date, reason, journal_entry_id, client_request_id,
                     created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    r.payment_id,
                    r.business_date,
                    r.reason,
                    r.journal_entry_id,
                    r.client_request_id,
                    r.at,
                    r.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn insert_reversal_entry(&self, reversal_id: i64, entry_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO commission_payment_reversal_entries (reversal_id, entry_id)
                 VALUES (?1, ?2)",
                params![reversal_id, entry_id],
            )
            .app()?;
        Ok(())
    }

    fn entry(&self, id: i64) -> AppResult<Option<CommissionEntryRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {ENTRY_COLS} FROM commission_entries WHERE id = ?1"),
            [id],
            entry_row,
        ))
    }

    fn entries_of_invoice(&self, invoice_id: i64) -> AppResult<Vec<CommissionEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ENTRY_COLS} FROM commission_entries WHERE invoice_id = ?1 ORDER BY id"
            ))
            .app()?;
        collect(stmt.query_map([invoice_id], entry_row))
    }

    fn entries_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<CommissionEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ENTRY_COLS} FROM commission_entries
                 WHERE (?1 IS NULL OR business_date >= ?1)
                   AND (?2 IS NULL OR business_date <= ?2)
                 ORDER BY id"
            ))
            .app()?;
        collect(stmt.query_map(params![from, to], entry_row))
    }

    fn payable_entries(&self, mechanic_id: i64) -> AppResult<Vec<CommissionEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ENTRY_COLS} FROM commission_entries
                 WHERE mechanic_id = ?1 AND status = 'PAYABLE' AND payment_id IS NULL
                 ORDER BY business_date, id"
            ))
            .app()?;
        collect(stmt.query_map([mechanic_id], entry_row))
    }

    fn set_status(&self, id: i64, status: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE commission_entries SET status = ?2 WHERE id = ?1 AND status <> ?2",
                params![id, status],
            )
            .app()?;
        Ok(())
    }

    fn mark_paid(&self, id: i64, payment_id: i64, paid_at: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE commission_entries SET status = 'PAID', payment_id = ?2, paid_at = ?3
                 WHERE id = ?1",
                params![id, payment_id, paid_at],
            )
            .app()?;
        Ok(())
    }

    fn set_entry_journal(&self, id: i64, journal_entry_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE commission_entries SET journal_entry_id = ?2 WHERE id = ?1",
                params![id, journal_entry_id],
            )
            .app()?;
        Ok(())
    }

    fn open_invoices_of_customer(&self, customer_id: i64) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT e.invoice_id FROM commission_entries e
                 JOIN sales_invoices i ON i.id = e.invoice_id
                 WHERE i.customer_id = ?1 AND e.status IN ('PENDING', 'PAYABLE')
                 ORDER BY e.invoice_id",
            )
            .app()?;
        collect(stmt.query_map([customer_id], |r| r.get(0)))
    }

    fn posted_return_value(&self, invoice_id: i64, exclude_return_id: i64) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(net_total), 0) FROM sales_returns
                 WHERE original_invoice_id = ?1 AND status = 'POSTED' AND id <> ?2",
                params![invoice_id, exclude_return_id],
                |r| r.get(0),
            )
            .app()
    }

    fn insert_payment(&self, p: &NewPayment<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO commission_payments
                    (number, business_date, mechanic_id, amount, method, cash_account_id,
                     bank_account_id, cheque_id, entry_count, notes, client_request_id,
                     created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    p.number,
                    p.business_date,
                    p.mechanic_id,
                    p.amount,
                    p.method,
                    p.cash_account_id,
                    p.bank_account_id,
                    p.cheque_id,
                    p.entry_count,
                    p.notes,
                    p.client_request_id,
                    p.at,
                    p.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn payment(&self, id: i64) -> AppResult<Option<PaymentRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {PAYMENT_COLS} FROM commission_payments WHERE id = ?1"),
            [id],
            payment_row,
        ))
    }

    fn payment_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM commission_payments WHERE client_request_id = ?1",
            [client_request_id],
            |r| r.get(0),
        ))
    }

    fn payment_entries(&self, payment_id: i64) -> AppResult<Vec<CommissionEntryRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ENTRY_COLS} FROM commission_entries WHERE payment_id = ?1 ORDER BY id"
            ))
            .app()?;
        collect(stmt.query_map([payment_id], entry_row))
    }

    fn set_payment_journal(&self, id: i64, journal_entry_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE commission_payments SET journal_entry_id = ?2 WHERE id = ?1",
                params![id, journal_entry_id],
            )
            .app()?;
        Ok(())
    }

    fn set_payment_printed(&self, id: i64, printed_count: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE commission_payments SET printed_count = ?2 WHERE id = ?1",
                params![id, printed_count],
            )
            .app()?;
        Ok(())
    }
}
