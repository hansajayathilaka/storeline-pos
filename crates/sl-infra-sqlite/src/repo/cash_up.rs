//! SQLite implementation of the F06 cash-up port ([`sl_app::ports::CashUpRepo`]).
//! `cash_ups` is append-only (migration 0031): one posted cash-up per user and day.

use super::{SqlResultExt, SqlTx, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{CashUpRepo, CashUpRow, NewCashUp};

const COLS: &str = "id, business_date, user_id, expected_cash, counted_cash, difference,
    denominations_json, note, approved_by, journal_entry_id, client_request_id, posted_at,
    posted_by";

fn of(r: &Row<'_>) -> rusqlite::Result<CashUpRow> {
    Ok(CashUpRow {
        id: r.get(0)?,
        business_date: r.get(1)?,
        user_id: r.get(2)?,
        expected_cash: r.get(3)?,
        counted_cash: r.get(4)?,
        difference: r.get(5)?,
        denominations_json: r.get(6)?,
        note: r.get(7)?,
        approved_by: r.get(8)?,
        journal_entry_id: r.get(9)?,
        client_request_id: r.get(10)?,
        posted_at: r.get(11)?,
        posted_by: r.get(12)?,
    })
}

impl CashUpRepo for SqlTx<'_> {
    fn find(&self, business_date: &str, user_id: i64) -> AppResult<Option<CashUpRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {COLS} FROM cash_ups WHERE business_date = ?1 AND user_id = ?2"),
            params![business_date, user_id],
            of,
        ))
    }

    fn insert(&self, row: &NewCashUp<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO cash_ups
                     (business_date, user_id, expected_cash, counted_cash, difference,
                      denominations_json, note, approval_id, approved_by, journal_entry_id,
                      client_request_id, posted_at, posted_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    row.business_date,
                    row.user_id,
                    row.expected_cash,
                    row.counted_cash,
                    row.difference,
                    row.denominations_json,
                    row.note,
                    row.approval_id,
                    row.approved_by,
                    row.journal_entry_id,
                    row.client_request_id,
                    row.posted_at,
                    row.posted_by,
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }
}
