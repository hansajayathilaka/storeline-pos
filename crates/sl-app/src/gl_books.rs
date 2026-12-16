//! F16-FR-030 cash book and bank book: one cash or bank account with its opening balance,
//! receipts, payments and running balance over a date range. Each line names its
//! document (source type and id) and, for a bank book, the statement date it cleared on.
//!
//! Permission: `gl.view` or `gl.bank.reconcile` (the Manager keeps the books for the
//! reconciliation). Money is integer cents; balances are debit minus credit.

use sl_contract::dto::{AccountBook, AccountBookRequest, BookLine};
use sl_contract::permissions::{GL_BANK_RECONCILE, GL_VIEW};
use sl_domain::date::DateYmd;

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ledger::parse_date;
use crate::ports::Tx;

/// The permissions that read a cash or bank book (any one of them).
pub(crate) const BOOK_VIEW: &[&str] = &[GL_VIEW, GL_BANK_RECONCILE];

fn overflow() -> AppError {
    AppError::internal("amount overflow in a book")
}

/// Σ (debit − credit) of one account for entries dated on or before `to` (`YYYY-MM-DD`).
pub(crate) fn balance_to(tx: &dyn Tx, account_id: i64, to: &str) -> AppResult<i64> {
    let sums = tx.gl().account_sums(None, Some(to))?;
    match sums.iter().find(|s| s.account_id == account_id) {
        Some(s) => s.debit.checked_sub(s.credit).ok_or_else(overflow),
        None => Ok(0),
    }
}

/// The book of one account: opening balance before `from`, every line in `[from, to]`
/// with its running balance, then the closing balance.
fn book_in(
    tx: &dyn Tx,
    req: &AccountBookRequest,
    kind: &str,
    target: BookTarget<'_>,
) -> AppResult<AccountBook> {
    let from = req
        .from_date
        .as_deref()
        .map(|d| parse_date("from_date", d))
        .transpose()?;
    let to = req
        .to_date
        .as_deref()
        .map(|d| parse_date("to_date", d))
        .transpose()?;
    if let (Some(f), Some(t)) = (from, to)
        && f > t
    {
        return Err(AppError::invalid(
            "from_date",
            "RANGE",
            "The start date must be on or before the end date",
        ));
    }
    let opening = match from {
        Some(f) => balance_to(tx, target.gl_account_id, &before(f)?)?,
        None => 0,
    };
    let lines = tx.gl().account_lines_between(
        target.gl_account_id,
        from.map(|f| f.format()).as_deref(),
        to.map(|t| t.format()).as_deref(),
    )?;
    let mut running = opening;
    let mut receipts = 0i64;
    let mut payments = 0i64;
    let mut out = Vec::with_capacity(lines.len());
    for l in lines {
        receipts = receipts.checked_add(l.debit).ok_or_else(overflow)?;
        payments = payments.checked_add(l.credit).ok_or_else(overflow)?;
        running = running
            .checked_add(l.debit)
            .and_then(|v| v.checked_sub(l.credit))
            .ok_or_else(overflow)?;
        out.push(BookLine {
            entry_id: l.entry_id,
            entry_number: l.entry_number,
            business_date: l.business_date,
            narration: l.narration,
            source_type: l.source_type,
            source_id: l.source_id,
            description: l.description,
            receipt: l.debit,
            payment: l.credit,
            running_balance: running,
            cleared_date: l.cleared_date,
        });
    }
    Ok(AccountBook {
        kind: kind.to_string(),
        account_id: target.account_id,
        account_name: target.name.to_string(),
        gl_account_id: target.gl_account_id,
        gl_account_code: target.gl_account_code.to_string(),
        from_date: from.map(|f| f.format()),
        to_date: to.map(|t| t.format()),
        opening_balance: opening,
        receipts,
        payments,
        closing_balance: running,
        lines: out,
    })
}

/// The day before `d`, as text: the book's opening balance is read up to it.
fn before(d: DateYmd) -> AppResult<String> {
    d.add_days(-1)
        .map(|p| p.format())
        .ok_or_else(|| AppError::invalid("from_date", "RANGE", "Date out of range"))
}

/// The account a book reads: its id in the cash or bank list, and its GL account.
struct BookTarget<'a> {
    account_id: i64,
    name: &'a str,
    gl_account_id: i64,
    gl_account_code: &'a str,
}

impl App {
    /// F16-FR-030 cash book of one cash account (`cash_accounts.id`).
    pub fn cash_book(&self, ctx: &Ctx, req: AccountBookRequest) -> AppResult<AccountBook> {
        self.authorize_any(ctx, BOOK_VIEW)?;
        self.read(|tx| {
            let cash = tx
                .gl()
                .cash_account(req.account_id)?
                .ok_or_else(|| AppError::not_found("Cash account not found"))?;
            book_in(
                tx,
                &req,
                "CASH",
                BookTarget {
                    account_id: cash.id,
                    name: &cash.name,
                    gl_account_id: cash.gl_account_id,
                    gl_account_code: &cash.gl_account_code,
                },
            )
        })
    }

    /// F16-FR-030 bank book of one bank account (`bank_accounts.id`).
    pub fn bank_book(&self, ctx: &Ctx, req: AccountBookRequest) -> AppResult<AccountBook> {
        self.authorize_any(ctx, BOOK_VIEW)?;
        self.read(|tx| {
            let bank = tx
                .gl()
                .bank_account(req.account_id)?
                .ok_or_else(|| AppError::not_found("Bank account not found"))?;
            book_in(
                tx,
                &req,
                "BANK",
                BookTarget {
                    account_id: bank.id,
                    name: &bank.name,
                    gl_account_id: bank.gl_account_id,
                    gl_account_code: &bank.gl_account_code,
                },
            )
        })
    }
}
