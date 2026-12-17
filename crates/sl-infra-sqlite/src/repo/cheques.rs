//! SQLite implementation of the F11 cheque ports ([`sl_app::ports::ChequeRepo`]):
//! cheques (received and issued), bank deposits and the cheque history. Guards live in
//! migration 0024 (identity frozen, one bank account per cheque, draft deposits only,
//! append-only history).

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{
    BankDepositPosting, BankDepositRow, ChequeEventRow, ChequeRecord, ChequeRepo, ChequeSearch,
    ChequeStateUpdate, NewBankDeposit, NewChequeEvent, NewIssuedCheque,
};

const CHEQUE_RECORD_SELECT: &str = "SELECT c.id, c.direction, c.status, c.customer_id,
        cu.name, c.supplier_id, s.name, c.payee, c.bank_id, b.name, c.branch, c.cheque_no,
        c.cheque_date, c.amount, c.source_type, c.source_id, c.bank_account_id, c.deposit_id,
        c.cleared_date, c.return_reason, c.charges, c.notes, c.created_at, c.row_version
     FROM cheques c
     JOIN banks b ON b.id = c.bank_id
     LEFT JOIN customers cu ON cu.id = c.customer_id
     LEFT JOIN suppliers s ON s.id = c.supplier_id";

fn cheque_record_of(r: &Row<'_>) -> rusqlite::Result<ChequeRecord> {
    Ok(ChequeRecord {
        id: r.get(0)?,
        direction: r.get(1)?,
        status: r.get(2)?,
        customer_id: r.get(3)?,
        customer_name: r.get(4)?,
        supplier_id: r.get(5)?,
        supplier_name: r.get(6)?,
        payee: r.get(7)?,
        bank_id: r.get(8)?,
        bank_name: r.get(9)?,
        branch: r.get(10)?,
        cheque_no: r.get(11)?,
        cheque_date: r.get(12)?,
        amount: r.get(13)?,
        source_type: r.get(14)?,
        source_id: r.get(15)?,
        bank_account_id: r.get(16)?,
        deposit_id: r.get(17)?,
        cleared_date: r.get(18)?,
        return_reason: r.get(19)?,
        charges: r.get(20)?,
        notes: r.get(21)?,
        created_at: r.get(22)?,
        row_version: r.get(23)?,
    })
}

fn event_of(r: &Row<'_>) -> rusqlite::Result<ChequeEventRow> {
    let recovered: Option<i64> = r.get(11)?;
    Ok(ChequeEventRow {
        id: r.get(0)?,
        cheque_id: r.get(1)?,
        event: r.get(2)?,
        business_date: r.get(3)?,
        at: r.get(4)?,
        user_id: r.get(5)?,
        deposit_id: r.get(6)?,
        journal_entry_id: r.get(7)?,
        ar_entry_id: r.get(8)?,
        return_reason: r.get(9)?,
        charges: r.get(10)?,
        recovered: recovered.map(|v| v != 0),
        reason: r.get(12)?,
    })
}

const DEPOSIT_COLS: &str = "d.id, d.number, d.status, d.business_date, d.bank_account_id,
    a.name, d.cash_account_id, d.cheque_total, d.cash_total, d.approval_id,
    d.journal_entry_id, d.notes, d.client_request_id, d.printed_count, d.posted_at,
    d.posted_by, d.created_at, d.created_by";

fn deposit_of(r: &Row<'_>) -> rusqlite::Result<BankDepositRow> {
    Ok(BankDepositRow {
        id: r.get(0)?,
        number: r.get(1)?,
        status: r.get(2)?,
        business_date: r.get(3)?,
        bank_account_id: r.get(4)?,
        bank_account_name: r.get(5)?,
        cash_account_id: r.get(6)?,
        cheque_total: r.get(7)?,
        cash_total: r.get(8)?,
        approval_id: r.get(9)?,
        journal_entry_id: r.get(10)?,
        notes: r.get(11)?,
        client_request_id: r.get(12)?,
        printed_count: r.get(13)?,
        posted_at: r.get(14)?,
        posted_by: r.get(15)?,
        created_at: r.get(16)?,
        created_by: r.get(17)?,
    })
}

impl ChequeRepo for SqlTx<'_> {
    fn insert_issued_cheque(&self, c: &NewIssuedCheque<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO cheques
                    (direction, status, supplier_id, payee, bank_id, bank_account_id, branch,
                     cheque_no, cheque_date, amount, source_type, source_id, created_at, created_by)
                 VALUES ('OUT', 'ISSUED', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?12, ?9, ?10, ?11)",
                params![
                    c.supplier_id,
                    c.payee,
                    c.bank_id,
                    c.bank_account_id,
                    c.branch,
                    c.cheque_no,
                    c.cheque_date,
                    c.amount,
                    c.source_id,
                    c.at,
                    c.by,
                    c.source_type
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn cheque_for_source(
        &self,
        source_type: &str,
        source_id: i64,
    ) -> AppResult<Option<(i64, String)>> {
        opt(self.conn.query_row(
            "SELECT id, status FROM cheques WHERE source_type = ?1 AND source_id = ?2
             ORDER BY id LIMIT 1",
            params![source_type, source_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ))
    }

    fn cheque_record(&self, id: i64) -> AppResult<Option<ChequeRecord>> {
        opt(self.conn.query_row(
            &format!("{CHEQUE_RECORD_SELECT} WHERE c.id = ?1"),
            params![id],
            cheque_record_of,
        ))
    }

    fn search_cheques(&self, q: &ChequeSearch) -> AppResult<Vec<ChequeRecord>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{CHEQUE_RECORD_SELECT}
                 WHERE (?1 IS NULL OR c.direction = ?1)
                   AND (?2 IS NULL OR c.status = ?2)
                   AND (?3 IS NULL OR c.customer_id = ?3)
                   AND (?4 IS NULL OR c.supplier_id = ?4)
                   AND (?5 IS NULL OR c.bank_account_id = ?5)
                   AND (?6 IS NULL OR c.deposit_id = ?6)
                   AND (?7 IS NULL OR c.cheque_no LIKE ?7 || '%')
                 ORDER BY c.cheque_date, c.id
                 LIMIT ?8"
            ))
            .app()?;
        let rows = stmt
            .query_map(
                params![
                    q.direction,
                    q.status,
                    q.customer_id,
                    q.supplier_id,
                    q.bank_account_id,
                    q.deposit_id,
                    q.cheque_no,
                    q.limit
                ],
                cheque_record_of,
            )
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn set_cheque_reconciliation(&self, id: i64, reconciliation_id: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE cheques SET bank_reconciliation_id = ?2 WHERE id = ?1",
                params![id, reconciliation_id],
            )
            .app()?;
        one_row(n, "Cheque")
    }

    fn set_cheque_state(&self, u: &ChequeStateUpdate<'_>) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE cheques SET status = ?2,
                    deposit_id = COALESCE(?3, deposit_id),
                    bank_account_id = COALESCE(?4, bank_account_id),
                    cleared_date = COALESCE(?5, cleared_date),
                    return_reason = COALESCE(?6, return_reason),
                    charges = COALESCE(?7, charges),
                    updated_at = ?8, updated_by = ?9, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    u.id,
                    u.status,
                    u.deposit_id,
                    u.bank_account_id,
                    u.cleared_date,
                    u.return_reason,
                    u.charges,
                    u.at,
                    u.by
                ],
            )
            .app()?;
        Ok(())
    }

    fn duplicate_cheque(
        &self,
        bank_id: i64,
        cheque_no: &str,
        amount: i64,
        exclude_id: i64,
    ) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM cheques
             WHERE bank_id = ?1 AND cheque_no = ?2 AND amount = ?3 AND id <> ?4
               AND status <> 'CANCELLED'
             ORDER BY id LIMIT 1",
            params![bank_id, cheque_no, amount, exclude_id],
            |r| r.get(0),
        ))
    }

    fn insert_cheque_event(&self, e: &NewChequeEvent<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO cheque_events
                    (cheque_id, event, business_date, at, user_id, deposit_id, journal_entry_id,
                     ar_entry_id, return_reason, charges, recovered, reason)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    e.cheque_id,
                    e.event,
                    e.business_date,
                    e.at,
                    e.by,
                    e.deposit_id,
                    e.journal_entry_id,
                    e.ar_entry_id,
                    e.return_reason,
                    e.charges,
                    e.recovered.map(i64::from),
                    e.reason
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn cheque_events(&self, cheque_id: i64) -> AppResult<Vec<ChequeEventRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, cheque_id, event, business_date, at, user_id, deposit_id,
                        journal_entry_id, ar_entry_id, return_reason, charges, recovered, reason
                 FROM cheque_events WHERE cheque_id = ?1 ORDER BY id",
            )
            .app()?;
        let rows = stmt.query_map(params![cheque_id], event_of).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn insert_deposit(&self, d: &NewBankDeposit<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO bank_deposits
                    (status, business_date, bank_account_id, cash_account_id, cheque_total,
                     cash_total, notes, client_request_id, printed_count, created_at, created_by)
                 VALUES ('DRAFT', ?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9)",
                params![
                    d.business_date,
                    d.bank_account_id,
                    d.cash_account_id,
                    d.cheque_total,
                    d.cash_total,
                    d.notes,
                    d.client_request_id,
                    d.at,
                    d.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn insert_deposit_cheque(&self, deposit_id: i64, cheque_id: i64) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO bank_deposit_cheques (deposit_id, cheque_id) VALUES (?1, ?2)",
                params![deposit_id, cheque_id],
            )
            .app()?;
        Ok(())
    }

    fn deposit(&self, id: i64) -> AppResult<Option<BankDepositRow>> {
        opt(self.conn.query_row(
            &format!(
                "SELECT {DEPOSIT_COLS} FROM bank_deposits d
                 JOIN bank_accounts a ON a.id = d.bank_account_id WHERE d.id = ?1"
            ),
            params![id],
            deposit_of,
        ))
    }

    fn deposit_by_client_request(&self, client_request_id: &str) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM bank_deposits WHERE client_request_id = ?1",
            params![client_request_id],
            |r| r.get(0),
        ))
    }

    fn deposit_cheque_ids(&self, deposit_id: i64) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT cheque_id FROM bank_deposit_cheques WHERE deposit_id = ?1 ORDER BY id")
            .app()?;
        let rows = stmt.query_map(params![deposit_id], |r| r.get(0)).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn post_deposit(&self, p: &BankDepositPosting<'_>) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE bank_deposits SET status = 'POSTED', number = ?2, journal_entry_id = ?3,
                    approval_id = ?4, posted_at = ?5, posted_by = ?6, updated_at = ?5,
                    updated_by = ?6, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    p.id,
                    p.number,
                    p.journal_entry_id,
                    p.approval_id,
                    p.at,
                    p.by
                ],
            )
            .app()?;
        Ok(())
    }

    fn set_deposit_printed(&self, id: i64, printed_count: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE bank_deposits SET printed_count = ?2 WHERE id = ?1",
                params![id, printed_count],
            )
            .app()?;
        Ok(())
    }

    fn deposits_since(&self, bank_account_id: i64, from: &str) -> AppResult<Vec<BankDepositRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {DEPOSIT_COLS} FROM bank_deposits d
                 JOIN bank_accounts a ON a.id = d.bank_account_id
                 WHERE d.bank_account_id = ?1 AND d.status = 'POSTED' AND d.business_date >= ?2
                 ORDER BY d.id"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![bank_account_id, from], deposit_of)
            .app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }
}
