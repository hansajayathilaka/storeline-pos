//! F16 general ledger repositories: chart of accounts, posting map, fiscal
//! periods, journal entries and lines, vouchers, bank and cash accounts.
//!
//! Journal rows are written only through the methods below. The database
//! refuses deletes, refuses any change to a posted line, and allows an entry
//! to move only from POSTED to REVERSED (migration 0017).

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::params;
use sl_app::error::AppResult;
use sl_app::ports::{
    AccountFields, AccountRow, AccountSums, BankAccountFields, BankAccountRow, BankLineRow,
    CashAccountRow, EntryRow, FiscalYearRow, GlRepo, LedgerRow, LineRow, NewAccount, NewEntry,
    NewLine, NewPeriod, NewRec, NewVoucher, PeriodRow, PostingMapRow, RecFinish, RecItemRow,
    RecRow, ScheduledReversalRow, VoucherLineRow, VoucherRow,
};

const ACCOUNT_SELECT: &str = "SELECT a.id, a.code, a.name, a.type, a.sub_type, a.parent_id,
        a.is_control, a.control_kind, a.is_cash, a.is_bank, a.allow_manual, a.is_active,
        EXISTS (SELECT 1 FROM journal_lines l WHERE l.account_id = a.id), a.row_version
    FROM gl_accounts a";

fn account_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AccountRow> {
    Ok(AccountRow {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        account_type: r.get(3)?,
        sub_type: r.get(4)?,
        parent_id: r.get(5)?,
        is_control: r.get::<_, i64>(6)? != 0,
        control_kind: r.get(7)?,
        is_cash: r.get::<_, i64>(8)? != 0,
        is_bank: r.get::<_, i64>(9)? != 0,
        allow_manual: r.get::<_, i64>(10)? != 0,
        is_active: r.get::<_, i64>(11)? != 0,
        has_postings: r.get::<_, i64>(12)? != 0,
        row_version: r.get(13)?,
    })
}

const PERIOD_SELECT: &str = "SELECT id, fiscal_year_id, period_no, start_date, end_date, status,
        closed_at, closed_by, reopened_at, reopen_reason FROM gl_periods";

fn period_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PeriodRow> {
    Ok(PeriodRow {
        id: r.get(0)?,
        fiscal_year_id: r.get(1)?,
        period_no: r.get(2)?,
        start_date: r.get(3)?,
        end_date: r.get(4)?,
        status: r.get(5)?,
        closed_at: r.get(6)?,
        closed_by: r.get(7)?,
        reopened_at: r.get(8)?,
        reopen_reason: r.get(9)?,
    })
}

const ENTRY_SELECT: &str = "SELECT id, number, business_date, period_id, source_type, source_id,
        narration, status, reversal_of_id, created_by, created_at FROM journal_entries";

fn scheduled_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScheduledReversalRow> {
    Ok(ScheduledReversalRow {
        id: r.get(0)?,
        entry_id: r.get(1)?,
        reversal_date: r.get(2)?,
        status: r.get(3)?,
        reversal_entry_id: r.get(4)?,
        scheduled_by: r.get(5)?,
        scheduled_at: r.get(6)?,
        settled_at: r.get(7)?,
    })
}

const SCHEDULED_SELECT: &str = "SELECT id, entry_id, reversal_date, status, reversal_entry_id,
        scheduled_by, scheduled_at, settled_at FROM journal_scheduled_reversals";

fn entry_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<EntryRow> {
    Ok(EntryRow {
        id: r.get(0)?,
        number: r.get(1)?,
        business_date: r.get(2)?,
        period_id: r.get(3)?,
        source_type: r.get(4)?,
        source_id: r.get(5)?,
        narration: r.get(6)?,
        status: r.get(7)?,
        reversal_of_id: r.get(8)?,
        created_by: r.get(9)?,
        created_at: r.get(10)?,
    })
}

const VOUCHER_SELECT: &str = "SELECT id, number, kind, method, business_date, cash_account_id,
        bank_account_id, to_cash_account_id, to_bank_account_id, cheque_no, payee, narration,
        total, status, journal_entry_id, created_by, created_at FROM gl_vouchers";

fn voucher_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<VoucherRow> {
    Ok(VoucherRow {
        id: r.get(0)?,
        number: r.get(1)?,
        kind: r.get(2)?,
        method: r.get(3)?,
        business_date: r.get(4)?,
        cash_account_id: r.get(5)?,
        bank_account_id: r.get(6)?,
        to_cash_account_id: r.get(7)?,
        to_bank_account_id: r.get(8)?,
        cheque_no: r.get(9)?,
        payee: r.get(10)?,
        narration: r.get(11)?,
        total: r.get(12)?,
        status: r.get(13)?,
        journal_entry_id: r.get(14)?,
        created_by: r.get(15)?,
        created_at: r.get(16)?,
    })
}

const BANK_SELECT: &str = "SELECT b.id, b.name, b.bank_id, bk.name, b.branch, b.account_no,
        b.gl_account_id, a.code, b.next_cheque_no, b.is_active, b.row_version
    FROM bank_accounts b
    JOIN gl_accounts a ON a.id = b.gl_account_id
    LEFT JOIN banks bk ON bk.id = b.bank_id";

fn bank_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<BankAccountRow> {
    Ok(BankAccountRow {
        id: r.get(0)?,
        name: r.get(1)?,
        bank_id: r.get(2)?,
        bank_name: r.get(3)?,
        branch: r.get(4)?,
        account_no: r.get(5)?,
        gl_account_id: r.get(6)?,
        gl_account_code: r.get(7)?,
        next_cheque_no: r.get(8)?,
        is_active: r.get::<_, i64>(9)? != 0,
        row_version: r.get(10)?,
    })
}

const CASH_SELECT: &str = "SELECT c.id, c.name, c.gl_account_id, a.code, c.is_active, c.row_version
    FROM cash_accounts c JOIN gl_accounts a ON a.id = c.gl_account_id";

fn cash_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CashAccountRow> {
    Ok(CashAccountRow {
        id: r.get(0)?,
        name: r.get(1)?,
        gl_account_id: r.get(2)?,
        gl_account_code: r.get(3)?,
        is_active: r.get::<_, i64>(4)? != 0,
        row_version: r.get(5)?,
    })
}

impl GlRepo for SqlTx<'_> {
    fn accounts(
        &self,
        include_inactive: bool,
        account_type: Option<&str>,
    ) -> AppResult<Vec<AccountRow>> {
        let sql = format!(
            "{ACCOUNT_SELECT} WHERE (?1 = 1 OR a.is_active = 1) AND (?2 IS NULL OR a.type = ?2)
             ORDER BY a.code"
        );
        let mut stmt = self.conn.prepare(&sql).app()?;
        stmt.query_map(params![include_inactive, account_type], account_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn account(&self, id: i64) -> AppResult<Option<AccountRow>> {
        opt(self.conn.query_row(
            &format!("{ACCOUNT_SELECT} WHERE a.id = ?1"),
            [id],
            account_row,
        ))
    }

    fn account_by_code(&self, code: &str) -> AppResult<Option<AccountRow>> {
        opt(self.conn.query_row(
            &format!("{ACCOUNT_SELECT} WHERE a.code = ?1"),
            [code],
            account_row,
        ))
    }

    fn insert_account(&self, a: &NewAccount<'_>, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO gl_accounts
                    (code, name, type, sub_type, parent_id, allow_manual, is_cash, is_bank,
                     is_active, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9, ?10)",
                params![
                    a.code,
                    a.name,
                    a.account_type,
                    a.sub_type,
                    a.parent_id,
                    a.allow_manual,
                    a.is_cash,
                    a.is_bank,
                    at,
                    by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update_account(&self, id: i64, f: &AccountFields<'_>, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE gl_accounts
                 SET code = ?2, name = ?3, type = ?4, sub_type = ?5, parent_id = ?6,
                     allow_manual = ?7, is_active = ?8, updated_at = ?9, updated_by = ?10,
                     row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    id,
                    f.code,
                    f.name,
                    f.account_type,
                    f.sub_type,
                    f.parent_id,
                    f.allow_manual,
                    f.is_active,
                    at,
                    by
                ],
            )
            .app()?;
        one_row(n, "Account")
    }

    fn account_is_referenced(&self, id: i64) -> AppResult<bool> {
        let n: i64 = self
            .conn
            .query_row(
                "SELECT (EXISTS (SELECT 1 FROM posting_map WHERE account_id = ?1))
                      + (EXISTS (SELECT 1 FROM cash_accounts WHERE gl_account_id = ?1))
                      + (EXISTS (SELECT 1 FROM bank_accounts WHERE gl_account_id = ?1))",
                [id],
                |r| r.get(0),
            )
            .app()?;
        Ok(n > 0)
    }

    fn next_free_code(&self, from: u32, to: u32) -> AppResult<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT code FROM gl_accounts WHERE code >= ?1 AND code <= ?2")
            .app()?;
        let used: std::collections::BTreeSet<String> = stmt
            .query_map(params![from.to_string(), to.to_string()], |r| r.get(0))
            .app()?
            .collect::<rusqlite::Result<_>>()
            .app()?;
        Ok((from..=to)
            .map(|c| c.to_string())
            .find(|c| !used.contains(c)))
    }

    fn posting_map(&self) -> AppResult<Vec<PostingMapRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT p.event_key, p.qualifier, p.account_id, a.code, a.name
                 FROM posting_map p JOIN gl_accounts a ON a.id = p.account_id
                 ORDER BY p.event_key, p.qualifier",
            )
            .app()?;
        stmt.query_map([], |r| {
            Ok(PostingMapRow {
                event_key: r.get(0)?,
                qualifier: r.get(1)?,
                account_id: r.get(2)?,
                account_code: r.get(3)?,
                account_name: r.get(4)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn posting_account(&self, key: &str, qualifier: Option<&str>) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT account_id FROM posting_map
             WHERE event_key = ?1 AND IFNULL(qualifier, '') = IFNULL(?2, '')",
            params![key, qualifier],
            |r| r.get(0),
        ))
    }

    fn upsert_posting_map(
        &self,
        key: &str,
        qualifier: Option<&str>,
        account_id: i64,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE posting_map SET account_id = ?3, updated_at = ?4, updated_by = ?5
                 WHERE event_key = ?1 AND IFNULL(qualifier, '') = IFNULL(?2, '')",
                params![key, qualifier, account_id, at, by],
            )
            .app()?;
        if n == 0 {
            self.conn
                .execute(
                    "INSERT INTO posting_map (event_key, qualifier, account_id, updated_at, updated_by)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![key, qualifier, account_id, at, by],
                )
                .app()?;
        }
        Ok(())
    }

    fn fiscal_years(&self) -> AppResult<Vec<FiscalYearRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, start_date, end_date, status FROM fiscal_years ORDER BY start_date")
            .app()?;
        stmt.query_map([], fiscal_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn fiscal_year_for_date(&self, date: &str) -> AppResult<Option<FiscalYearRow>> {
        opt(self.conn.query_row(
            "SELECT id, name, start_date, end_date, status FROM fiscal_years
             WHERE start_date <= ?1 AND end_date >= ?1",
            [date],
            fiscal_row,
        ))
    }

    fn insert_fiscal_year(
        &self,
        name: &str,
        start_date: &str,
        end_date: &str,
        at: &str,
        by: i64,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO fiscal_years (name, start_date, end_date, status, created_at, created_by)
                 VALUES (?1, ?2, ?3, 'OPEN', ?4, ?5)",
                params![name, start_date, end_date, at, by],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn periods_of(&self, fiscal_year_id: i64) -> AppResult<Vec<PeriodRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{PERIOD_SELECT} WHERE fiscal_year_id = ?1 ORDER BY period_no"
            ))
            .app()?;
        stmt.query_map([fiscal_year_id], period_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn period(&self, id: i64) -> AppResult<Option<PeriodRow>> {
        opt(self
            .conn
            .query_row(&format!("{PERIOD_SELECT} WHERE id = ?1"), [id], period_row))
    }

    fn period_for_date(&self, date: &str) -> AppResult<Option<PeriodRow>> {
        opt(self.conn.query_row(
            &format!("{PERIOD_SELECT} WHERE start_date <= ?1 AND end_date >= ?1"),
            [date],
            period_row,
        ))
    }

    fn insert_period(&self, p: &NewPeriod<'_>, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO gl_periods
                    (fiscal_year_id, period_no, start_date, end_date, status, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, 'OPEN', ?5, ?6)",
                params![p.fiscal_year_id, p.period_no, p.start_date, p.end_date, at, by],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn close_period(&self, id: i64, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE gl_periods SET status = 'CLOSED', closed_at = ?2, closed_by = ?3,
                        updated_at = ?2, updated_by = ?3, row_version = row_version + 1
                 WHERE id = ?1 AND status = 'OPEN'",
                params![id, at, by],
            )
            .app()?;
        one_row(n, "Period")
    }

    fn lock_fiscal_year(&self, id: i64, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE fiscal_years SET status = 'LOCKED', updated_at = ?2, updated_by = ?3,
                        row_version = row_version + 1
                 WHERE id = ?1 AND status = 'OPEN'",
                params![id, at, by],
            )
            .app()?;
        one_row(n, "Fiscal year")
    }

    fn reopen_period(&self, id: i64, reason: &str, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE gl_periods SET status = 'OPEN', reopened_at = ?2, reopened_by = ?3,
                        reopen_reason = ?4, updated_at = ?2, updated_by = ?3,
                        row_version = row_version + 1
                 WHERE id = ?1 AND status = 'CLOSED'",
                params![id, at, by, reason],
            )
            .app()?;
        one_row(n, "Closed period")
    }

    fn insert_entry(&self, e: &NewEntry<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO journal_entries
                    (number, business_date, period_id, source_type, source_id, narration,
                     status, reversal_of_id, created_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'POSTED', ?7, ?8, ?9)",
                params![
                    e.number,
                    e.business_date,
                    e.period_id,
                    e.source_type,
                    e.source_id,
                    e.narration,
                    e.reversal_of_id,
                    e.created_by,
                    e.created_at
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn insert_line(&self, line: &NewLine<'_>) -> AppResult<i64> {
        let (party_type, party_id) = match line.party {
            Some((t, id)) => (Some(t), Some(id)),
            None => (None, None),
        };
        self.conn
            .execute(
                "INSERT INTO journal_lines
                    (entry_id, line_no, account_id, debit, credit, description, party_type, party_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    line.entry_id,
                    line.line_no,
                    line.account_id,
                    line.debit,
                    line.credit,
                    line.description,
                    party_type,
                    party_id
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn mark_entry_reversed(&self, id: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE journal_entries SET status = 'REVERSED' WHERE id = ?1 AND status = 'POSTED'",
                [id],
            )
            .app()?;
        one_row(n, "Posted entry")
    }

    fn insert_scheduled_reversal(
        &self,
        entry_id: i64,
        reversal_date: &str,
        at: &str,
        by: i64,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO journal_scheduled_reversals
                    (entry_id, reversal_date, status, scheduled_by, scheduled_at)
                 VALUES (?1, ?2, 'PENDING', ?3, ?4)",
                params![entry_id, reversal_date, by, at],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn scheduled_reversal_of(&self, entry_id: i64) -> AppResult<Option<ScheduledReversalRow>> {
        opt(self.conn.query_row(
            &format!("{SCHEDULED_SELECT} WHERE entry_id = ?1"),
            [entry_id],
            scheduled_row,
        ))
    }

    fn due_scheduled_reversals(&self, as_of: &str) -> AppResult<Vec<ScheduledReversalRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{SCHEDULED_SELECT} WHERE status = 'PENDING' AND reversal_date <= ?1
                 ORDER BY reversal_date, id"
            ))
            .app()?;
        let rows = stmt.query_map([as_of], scheduled_row).app()?;
        rows.collect::<rusqlite::Result<Vec<_>>>().app()
    }

    fn settle_scheduled_reversal(
        &self,
        id: i64,
        status: &str,
        reversal_entry_id: Option<i64>,
        at: &str,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE journal_scheduled_reversals
                 SET status = ?2, reversal_entry_id = ?3, settled_at = ?4
                 WHERE id = ?1 AND status = 'PENDING'",
                params![id, status, reversal_entry_id, at],
            )
            .app()?;
        one_row(n, "Pending scheduled reversal")
    }

    fn entry(&self, id: i64) -> AppResult<Option<EntryRow>> {
        opt(self
            .conn
            .query_row(&format!("{ENTRY_SELECT} WHERE id = ?1"), [id], entry_row))
    }

    fn entry_lines(&self, entry_id: i64) -> AppResult<Vec<LineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.line_no, l.account_id, a.code, a.name, l.debit, l.credit,
                        l.description, l.party_type, l.party_id, l.cleared_date
                 FROM journal_lines l JOIN gl_accounts a ON a.id = l.account_id
                 WHERE l.entry_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        stmt.query_map([entry_id], |r| {
            Ok(LineRow {
                line_no: r.get(0)?,
                account_id: r.get(1)?,
                account_code: r.get(2)?,
                account_name: r.get(3)?,
                debit: r.get(4)?,
                credit: r.get(5)?,
                description: r.get(6)?,
                party_type: r.get(7)?,
                party_id: r.get(8)?,
                cleared_date: r.get(9)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn entries_between(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        source_type: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<EntryRow>, i64)> {
        let total: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM journal_entries
                 WHERE (?1 IS NULL OR business_date >= ?1) AND (?2 IS NULL OR business_date <= ?2)
                   AND (?3 IS NULL OR source_type = ?3)",
                params![from, to, source_type],
                |r| r.get(0),
            )
            .app()?;
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{ENTRY_SELECT}
                 WHERE (?1 IS NULL OR business_date >= ?1) AND (?2 IS NULL OR business_date <= ?2)
                   AND (?3 IS NULL OR source_type = ?3)
                 ORDER BY business_date, id LIMIT ?4 OFFSET ?5"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![from, to, source_type, limit, offset], entry_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok((rows, total))
    }

    fn vouchers_between(
        &self,
        kind: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<VoucherRow>, i64)> {
        let filter = "(?1 IS NULL OR kind = ?1) AND (?2 IS NULL OR business_date >= ?2)
                      AND (?3 IS NULL OR business_date <= ?3)";
        let total: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM gl_vouchers WHERE {filter}"),
                params![kind, from, to],
                |r| r.get(0),
            )
            .app()?;
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{VOUCHER_SELECT} WHERE {filter}
                 ORDER BY business_date DESC, id DESC LIMIT ?4 OFFSET ?5"
            ))
            .app()?;
        let rows = stmt
            .query_map(params![kind, from, to, limit, offset], voucher_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        Ok((rows, total))
    }

    fn account_sums_without_closing(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<AccountSums>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.account_id, SUM(l.debit), SUM(l.credit)
                 FROM journal_lines l JOIN journal_entries e ON e.id = l.entry_id
                 WHERE (?1 IS NULL OR e.business_date >= ?1) AND (?2 IS NULL OR e.business_date <= ?2)
                   AND e.source_type <> 'YEAR_CLOSE'
                 GROUP BY l.account_id ORDER BY l.account_id",
            )
            .app()?;
        stmt.query_map(params![from, to], |r| {
            Ok(AccountSums {
                account_id: r.get(0)?,
                debit: r.get(1)?,
                credit: r.get(2)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn account_sums(&self, from: Option<&str>, to: Option<&str>) -> AppResult<Vec<AccountSums>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.account_id, SUM(l.debit), SUM(l.credit)
                 FROM journal_lines l JOIN journal_entries e ON e.id = l.entry_id
                 WHERE (?1 IS NULL OR e.business_date >= ?1) AND (?2 IS NULL OR e.business_date <= ?2)
                 GROUP BY l.account_id ORDER BY l.account_id",
            )
            .app()?;
        stmt.query_map(params![from, to], |r| {
            Ok(AccountSums {
                account_id: r.get(0)?,
                debit: r.get(1)?,
                credit: r.get(2)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn ledger_lines(
        &self,
        account_id: i64,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<LedgerRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.number, e.business_date, e.narration, e.source_type, e.source_id,
                        e.status, l.description, l.debit, l.credit
                 FROM journal_lines l JOIN journal_entries e ON e.id = l.entry_id
                 WHERE l.account_id = ?1
                   AND (?2 IS NULL OR e.business_date >= ?2)
                   AND (?3 IS NULL OR e.business_date <= ?3)
                 ORDER BY e.business_date, e.id, l.line_no",
            )
            .app()?;
        stmt.query_map(params![account_id, from, to], |r| {
            Ok(LedgerRow {
                entry_id: r.get(0)?,
                entry_number: r.get(1)?,
                business_date: r.get(2)?,
                narration: r.get(3)?,
                source_type: r.get(4)?,
                source_id: r.get(5)?,
                entry_status: r.get(6)?,
                description: r.get(7)?,
                debit: r.get(8)?,
                credit: r.get(9)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn unbalanced_entries(&self) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM (
                    SELECT entry_id FROM journal_lines GROUP BY entry_id
                    HAVING SUM(debit) <> SUM(credit))",
                [],
                |r| r.get(0),
            )
            .app()
    }

    fn draft_documents_between(&self, from: &str, to: &str) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM sales_invoices
                           WHERE status = 'DRAFT' AND business_date BETWEEN ?1 AND ?2)
                      + (SELECT COUNT(*) FROM grns
                           WHERE status = 'DRAFT' AND business_date BETWEEN ?1 AND ?2)
                      + (SELECT COUNT(*) FROM purchase_returns
                           WHERE status = 'DRAFT' AND business_date BETWEEN ?1 AND ?2)
                      + (SELECT COUNT(*) FROM stock_adjustments
                           WHERE status = 'DRAFT' AND business_date BETWEEN ?1 AND ?2)
                      + (SELECT COUNT(*) FROM stock_counts
                           WHERE status IN ('DRAFT', 'COUNTING')
                             AND business_date BETWEEN ?1 AND ?2)",
                params![from, to],
                |r| r.get(0),
            )
            .app()
    }

    fn uncleared_bank_lines_between(
        &self,
        from: &str,
        to: &str,
    ) -> AppResult<Vec<(i64, String, i64)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT a.id, a.code, COUNT(*)
                 FROM journal_lines l
                 JOIN journal_entries e ON e.id = l.entry_id
                 JOIN gl_accounts a ON a.id = l.account_id
                 WHERE a.is_bank = 1 AND l.cleared_date IS NULL
                   AND e.business_date BETWEEN ?1 AND ?2
                 GROUP BY a.id, a.code ORDER BY a.code",
            )
            .app()?;
        stmt.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn insert_voucher(&self, v: &NewVoucher<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO gl_vouchers
                    (number, kind, method, business_date, cash_account_id, bank_account_id,
                     to_cash_account_id, to_bank_account_id, cheque_no, payee, narration, total,
                     status, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'POSTED', ?13, ?14)",
                params![
                    v.number,
                    v.kind,
                    v.method,
                    v.business_date,
                    v.cash_account_id,
                    v.bank_account_id,
                    v.to_cash_account_id,
                    v.to_bank_account_id,
                    v.cheque_no,
                    v.payee,
                    v.narration,
                    v.total,
                    v.created_at,
                    v.created_by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn insert_voucher_line(
        &self,
        voucher_id: i64,
        line_no: i64,
        account_id: i64,
        description: Option<&str>,
        amount: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO gl_voucher_lines (voucher_id, line_no, account_id, description, amount)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![voucher_id, line_no, account_id, description, amount],
            )
            .app()?;
        Ok(())
    }

    fn link_voucher_entry(&self, voucher_id: i64, entry_id: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE gl_vouchers SET journal_entry_id = ?2 WHERE id = ?1 AND journal_entry_id IS NULL",
                params![voucher_id, entry_id],
            )
            .app()?;
        one_row(n, "Voucher")
    }

    fn mark_voucher_reversed(&self, id: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE gl_vouchers SET status = 'REVERSED' WHERE id = ?1 AND status = 'POSTED'",
                [id],
            )
            .app()?;
        one_row(n, "Posted voucher")
    }

    fn voucher(&self, id: i64) -> AppResult<Option<VoucherRow>> {
        opt(self.conn.query_row(
            &format!("{VOUCHER_SELECT} WHERE id = ?1"),
            [id],
            voucher_row,
        ))
    }

    fn voucher_lines(&self, voucher_id: i64) -> AppResult<Vec<VoucherLineRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.line_no, l.account_id, a.code, a.name, l.description, l.amount
                 FROM gl_voucher_lines l JOIN gl_accounts a ON a.id = l.account_id
                 WHERE l.voucher_id = ?1 ORDER BY l.line_no",
            )
            .app()?;
        stmt.query_map([voucher_id], |r| {
            Ok(VoucherLineRow {
                line_no: r.get(0)?,
                account_id: r.get(1)?,
                account_code: r.get(2)?,
                account_name: r.get(3)?,
                description: r.get(4)?,
                amount: r.get(5)?,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn bank_accounts(&self, include_inactive: bool) -> AppResult<Vec<BankAccountRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{BANK_SELECT} WHERE (?1 = 1 OR b.is_active = 1) ORDER BY b.name"
            ))
            .app()?;
        stmt.query_map([include_inactive], bank_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn bank_account(&self, id: i64) -> AppResult<Option<BankAccountRow>> {
        opt(self
            .conn
            .query_row(&format!("{BANK_SELECT} WHERE b.id = ?1"), [id], bank_row))
    }

    fn insert_bank_account(
        &self,
        gl_account_id: i64,
        f: &BankAccountFields<'_>,
        at: &str,
        by: i64,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO bank_accounts
                    (name, bank_id, branch, account_no, gl_account_id, next_cheque_no, is_active,
                     created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    f.name,
                    f.bank_id,
                    f.branch,
                    f.account_no,
                    gl_account_id,
                    f.next_cheque_no,
                    f.is_active,
                    at,
                    by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update_bank_account(
        &self,
        id: i64,
        f: &BankAccountFields<'_>,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE bank_accounts
                 SET name = ?2, bank_id = ?3, branch = ?4, account_no = ?5, next_cheque_no = ?6,
                     is_active = ?7, updated_at = ?8, updated_by = ?9, row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    id,
                    f.name,
                    f.bank_id,
                    f.branch,
                    f.account_no,
                    f.next_cheque_no,
                    f.is_active,
                    at,
                    by
                ],
            )
            .app()?;
        one_row(n, "Bank account")
    }

    fn cash_accounts(&self, include_inactive: bool) -> AppResult<Vec<CashAccountRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{CASH_SELECT} WHERE (?1 = 1 OR c.is_active = 1) ORDER BY c.name"
            ))
            .app()?;
        stmt.query_map([include_inactive], cash_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn cash_account(&self, id: i64) -> AppResult<Option<CashAccountRow>> {
        opt(self
            .conn
            .query_row(&format!("{CASH_SELECT} WHERE c.id = ?1"), [id], cash_row))
    }

    fn insert_cash_account(
        &self,
        gl_account_id: i64,
        name: &str,
        at: &str,
        by: i64,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO cash_accounts (name, gl_account_id, is_active, created_at, created_by)
                 VALUES (?1, ?2, 1, ?3, ?4)",
                params![name, gl_account_id, at, by],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update_cash_account(
        &self,
        id: i64,
        name: &str,
        is_active: bool,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE cash_accounts
                 SET name = ?2, is_active = ?3, updated_at = ?4, updated_by = ?5,
                     row_version = row_version + 1
                 WHERE id = ?1",
                params![id, name, is_active, at, by],
            )
            .app()?;
        one_row(n, "Cash account")
    }

    fn rec_insert(&self, r: &NewRec<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO bank_reconciliations
                    (bank_account_id, statement_date, statement_balance, book_balance, status,
                     created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, 'DRAFT', ?5, ?6)",
                params![
                    r.bank_account_id,
                    r.statement_date,
                    r.statement_balance,
                    r.book_balance,
                    r.at,
                    r.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn rec(&self, id: i64) -> AppResult<Option<RecRow>> {
        opt(self
            .conn
            .query_row(&format!("{REC_SELECT} WHERE r.id = ?1"), [id], rec_row))
    }

    fn recs(&self, bank_account_id: Option<i64>, status: Option<&str>) -> AppResult<Vec<RecRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{REC_SELECT}
                 WHERE (?1 IS NULL OR r.bank_account_id = ?1) AND (?2 IS NULL OR r.status = ?2)
                 ORDER BY r.statement_date DESC, r.id DESC"
            ))
            .app()?;
        stmt.query_map(params![bank_account_id, status], rec_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn rec_last_finished_date(&self, bank_account_id: i64) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT MAX(statement_date) FROM bank_reconciliations
                 WHERE bank_account_id = ?1 AND status = 'FINISHED'",
                [bank_account_id],
                |r| r.get(0),
            )
            .app()
    }

    fn rec_set_finished(&self, f: &RecFinish<'_>) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE bank_reconciliations
                 SET status = 'FINISHED', book_balance = ?2, expected_balance = ?3,
                     difference = ?4, difference_reason = ?5, cleared_count = ?6,
                     finished_at = ?7, finished_by = ?8
                 WHERE id = ?1 AND status = 'DRAFT'",
                params![
                    f.id,
                    f.book_balance,
                    f.expected_balance,
                    f.difference,
                    f.difference_reason,
                    f.cleared_count,
                    f.at,
                    f.by
                ],
            )
            .app()?;
        one_row(n, "Draft reconciliation")
    }

    fn rec_set_cancelled(&self, id: i64, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE bank_reconciliations
                 SET status = 'CANCELLED', cancelled_at = ?2, cancelled_by = ?3
                 WHERE id = ?1 AND status = 'DRAFT'",
                params![id, at, by],
            )
            .app()?;
        one_row(n, "Draft reconciliation")
    }

    fn rec_item_set(&self, rec_id: i64, line_id: i64, cleared: bool) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO bank_reconciliation_items (reconciliation_id, journal_line_id, cleared)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT (reconciliation_id, journal_line_id) DO UPDATE SET cleared = excluded.cleared",
                params![rec_id, line_id, i64::from(cleared)],
            )
            .app()?;
        Ok(())
    }

    fn rec_items(&self, rec_id: i64) -> AppResult<Vec<RecItemRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT l.id, l.account_id, e.id, e.number, e.business_date, e.narration,
                        e.source_type, e.source_id, l.description, l.debit, l.credit,
                        l.cleared_date, l.bank_reconciliation_id, i.cleared
                 FROM bank_reconciliation_items i
                 JOIN journal_lines l ON l.id = i.journal_line_id
                 JOIN journal_entries e ON e.id = l.entry_id
                 WHERE i.reconciliation_id = ?1
                 ORDER BY e.business_date, e.id, l.line_no",
            )
            .app()?;
        stmt.query_map([rec_id], |r| {
            Ok(RecItemRow {
                line: bank_line_row(r)?,
                cleared: r.get::<_, i64>(13)? != 0,
            })
        })
        .app()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .app()
    }

    fn uncleared_account_lines(&self, account_id: i64, to: &str) -> AppResult<Vec<BankLineRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{BANK_LINE_SELECT}
                 WHERE l.account_id = ?1 AND l.cleared_date IS NULL AND e.business_date <= ?2
                 ORDER BY e.business_date, e.id, l.line_no"
            ))
            .app()?;
        stmt.query_map(params![account_id, to], bank_line_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn account_lines_between(
        &self,
        account_id: i64,
        from: Option<&str>,
        to: Option<&str>,
    ) -> AppResult<Vec<BankLineRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "{BANK_LINE_SELECT}
                 WHERE l.account_id = ?1
                   AND (?2 IS NULL OR e.business_date >= ?2)
                   AND (?3 IS NULL OR e.business_date <= ?3)
                 ORDER BY e.business_date, e.id, l.line_no"
            ))
            .app()?;
        stmt.query_map(params![account_id, from, to], bank_line_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn journal_line(&self, line_id: i64) -> AppResult<Option<BankLineRow>> {
        opt(self.conn.query_row(
            &format!("{BANK_LINE_SELECT} WHERE l.id = ?1"),
            [line_id],
            bank_line_row,
        ))
    }

    fn entry_line_for_account(&self, entry_id: i64, account_id: i64) -> AppResult<Option<i64>> {
        opt(self.conn.query_row(
            "SELECT id FROM journal_lines WHERE entry_id = ?1 AND account_id = ?2
             ORDER BY line_no LIMIT 1",
            params![entry_id, account_id],
            |r| r.get(0),
        ))
    }

    fn line_mark_cleared(&self, line_id: i64, rec_id: i64, cleared_date: &str) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE journal_lines SET bank_reconciliation_id = ?2, cleared_date = ?3
                 WHERE id = ?1 AND cleared_date IS NULL AND bank_reconciliation_id IS NULL",
                params![line_id, rec_id, cleared_date],
            )
            .app()?;
        one_row(n, "Uncleared journal line")
    }

    fn source_cheques(&self, source_type: &str, source_id: i64) -> AppResult<Vec<(i64, String)>> {
        let sql = match source_type {
            "BANK_DEPOSIT" => {
                "SELECT c.id, c.status FROM cheques c WHERE c.deposit_id = ?1 ORDER BY c.id"
            }
            "SUPPLIER_PAYMENT" => {
                "SELECT c.id, c.status FROM supplier_payments p
                 JOIN cheques c ON c.id = p.cheque_id WHERE p.id = ?1"
            }
            "COMMISSION_PAYMENT" => {
                "SELECT c.id, c.status FROM commission_payments p
                 JOIN cheques c ON c.id = p.cheque_id WHERE p.id = ?1"
            }
            _ => return Ok(Vec::new()),
        };
        let mut stmt = self.conn.prepare(sql).app()?;
        stmt.query_map([source_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }
}

const REC_SELECT: &str = "SELECT r.id, r.bank_account_id, b.name, a.id, a.code, r.statement_date,
        r.statement_balance, r.book_balance, r.expected_balance, r.difference,
        r.difference_reason, r.status, r.cleared_count, r.finished_at, r.cancelled_at,
        r.created_at, r.created_by
    FROM bank_reconciliations r
    JOIN bank_accounts b ON b.id = r.bank_account_id
    JOIN gl_accounts a ON a.id = b.gl_account_id";

fn rec_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecRow> {
    Ok(RecRow {
        id: r.get(0)?,
        bank_account_id: r.get(1)?,
        bank_account_name: r.get(2)?,
        gl_account_id: r.get(3)?,
        gl_account_code: r.get(4)?,
        statement_date: r.get(5)?,
        statement_balance: r.get(6)?,
        book_balance: r.get(7)?,
        expected_balance: r.get(8)?,
        difference: r.get(9)?,
        difference_reason: r.get(10)?,
        status: r.get(11)?,
        cleared_count: r.get(12)?,
        finished_at: r.get(13)?,
        cancelled_at: r.get(14)?,
        created_at: r.get(15)?,
        created_by: r.get(16)?,
    })
}

const BANK_LINE_SELECT: &str = "SELECT l.id, l.account_id, e.id, e.number, e.business_date,
        e.narration, e.source_type, e.source_id, l.description, l.debit, l.credit,
        l.cleared_date, l.bank_reconciliation_id
    FROM journal_lines l
    JOIN journal_entries e ON e.id = l.entry_id";

fn bank_line_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<BankLineRow> {
    Ok(BankLineRow {
        line_id: r.get(0)?,
        account_id: r.get(1)?,
        entry_id: r.get(2)?,
        entry_number: r.get(3)?,
        business_date: r.get(4)?,
        narration: r.get(5)?,
        source_type: r.get(6)?,
        source_id: r.get(7)?,
        description: r.get(8)?,
        debit: r.get(9)?,
        credit: r.get(10)?,
        cleared_date: r.get(11)?,
        reconciliation_id: r.get(12)?,
    })
}

fn fiscal_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<FiscalYearRow> {
    Ok(FiscalYearRow {
        id: r.get(0)?,
        name: r.get(1)?,
        start_date: r.get(2)?,
        end_date: r.get(3)?,
        status: r.get(4)?,
    })
}
