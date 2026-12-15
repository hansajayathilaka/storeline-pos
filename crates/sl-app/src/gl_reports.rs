//! F16 statements and registers (F16-FR-050..054): trial balance, profit and
//! loss, balance sheet, account history and the day book.
//!
//! Every figure is integer cents read from journal lines. A reversed entry and
//! its reversal both count, so their net is zero. Dates are inclusive. Export
//! (F16-FR-056) and monthly comparison (F16-FR-055) are not in this slice.

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::gl_accounts::account_dto;
use crate::gl_entries::journal_dto;
use crate::ledger::parse_date;
use crate::ports::{AccountRow, AccountSums, Tx};
use sl_contract::dto::{
    AccountHistory, AccountHistoryRequest, BalanceSheet, BalanceSheetRequest, DayBook,
    DayBookRequest, HistoryLine, ProfitAndLoss, StatementLine, StatementRequest, StatementSection,
    TrialBalance, TrialBalanceRequest, TrialBalanceRow, TrialBalanceTotals,
};
use sl_contract::permissions::{GL_VIEW, REPORTS_PROFIT};
use sl_domain::date::DateYmd;
use std::collections::HashMap;

const DAY_BOOK_LIMIT: i64 = 200;

fn overflow() -> AppError {
    AppError::internal("amount overflow in a report")
}

fn add(a: i64, b: i64) -> AppResult<i64> {
    a.checked_add(b).ok_or_else(overflow)
}

fn sub(a: i64, b: i64) -> AppResult<i64> {
    a.checked_sub(b).ok_or_else(overflow)
}

fn accounts_by_id(tx: &dyn Tx) -> AppResult<(Vec<AccountRow>, HashMap<i64, AccountRow>)> {
    let list = tx.gl().accounts(true, None)?;
    let map = list.iter().map(|a| (a.id, a.clone())).collect();
    Ok((list, map))
}

fn sums_map(sums: &[AccountSums]) -> HashMap<i64, (i64, i64)> {
    sums.iter()
        .map(|s| (s.account_id, (s.debit, s.credit)))
        .collect()
}

/// Income is shown as credit minus debit, expense as debit minus credit.
fn pl_amount(account: &AccountRow, debit: i64, credit: i64) -> AppResult<i64> {
    match account.account_type.as_str() {
        "INCOME" => sub(credit, debit),
        "EXPENSE" => sub(debit, credit),
        _ => Ok(0),
    }
}

/// Income and expense amounts of every account over `[from, to]`.
fn pl_by_account(
    tx: &dyn Tx,
    accounts: &HashMap<i64, AccountRow>,
    from: Option<&str>,
    to: Option<&str>,
) -> AppResult<HashMap<i64, i64>> {
    let sums = tx.gl().account_sums(from, to)?;
    let mut out = HashMap::new();
    for s in &sums {
        if let Some(a) = accounts.get(&s.account_id) {
            let amount = pl_amount(a, s.debit, s.credit)?;
            if amount != 0 {
                out.insert(s.account_id, amount);
            }
        }
    }
    Ok(out)
}

/// A statement section: the accounts that pass `keep` and have an amount in
/// either period.
fn section(
    key: &str,
    accounts: &[AccountRow],
    current: &HashMap<i64, i64>,
    compare: Option<&HashMap<i64, i64>>,
    keep: impl Fn(&AccountRow) -> bool,
) -> AppResult<StatementSection> {
    let mut lines = Vec::new();
    let mut total = 0i64;
    let mut compare_total = compare.map(|_| 0i64);
    for a in accounts.iter().filter(|a| keep(a)) {
        let amount = current.get(&a.id).copied().unwrap_or(0);
        let cmp = compare.map(|m| m.get(&a.id).copied().unwrap_or(0));
        if amount == 0 && cmp.unwrap_or(0) == 0 {
            continue;
        }
        total = add(total, amount)?;
        if let (Some(ct), Some(c)) = (compare_total.as_mut(), cmp) {
            *ct = add(*ct, c)?;
        }
        lines.push(StatementLine {
            account_id: a.id,
            code: a.code.clone(),
            name: a.name.clone(),
            amount,
            compare_amount: cmp,
        });
    }
    Ok(StatementSection {
        key: key.to_string(),
        lines,
        total,
        compare_total,
    })
}

impl App {
    /// Trial balance: opening, movement and closing for each account with any
    /// activity or balance (F16-FR-050).
    pub fn trial_balance(&self, ctx: &Ctx, req: TrialBalanceRequest) -> AppResult<TrialBalance> {
        self.authorize(ctx, Some(GL_VIEW))?;
        let to = parse_date("to_date", &req.to_date)?;
        let from = req
            .from_date
            .as_deref()
            .map(|d| parse_date("from_date", d))
            .transpose()?;
        if from.is_some_and(|f| f > to) {
            return Err(AppError::invalid(
                "from_date",
                "RANGE",
                "The start date must be on or before the end date",
            ));
        }
        self.read(|tx| {
            let (accounts, _) = accounts_by_id(tx)?;
            let (opening, movement) = match from {
                Some(f) => {
                    let before = f.add_days(-1).ok_or_else(|| {
                        AppError::invalid("from_date", "RANGE", "Date out of range")
                    })?;
                    (
                        sums_map(&tx.gl().account_sums(None, Some(&before.format()))?),
                        sums_map(
                            &tx.gl()
                                .account_sums(Some(&f.format()), Some(&to.format()))?,
                        ),
                    )
                }
                None => (
                    HashMap::new(),
                    sums_map(&tx.gl().account_sums(None, Some(&to.format()))?),
                ),
            };

            let mut rows = Vec::new();
            let mut totals = TrialBalanceTotals::default();
            for a in &accounts {
                let (od, oc) = opening.get(&a.id).copied().unwrap_or((0, 0));
                let (md, mc) = movement.get(&a.id).copied().unwrap_or((0, 0));
                if od == 0 && oc == 0 && md == 0 && mc == 0 {
                    continue;
                }
                let open_net = sub(od, oc)?;
                let close_net = add(open_net, sub(md, mc)?)?;
                let row = TrialBalanceRow {
                    account_id: a.id,
                    code: a.code.clone(),
                    name: a.name.clone(),
                    account_type: a.account_type.clone(),
                    opening_debit: open_net.max(0),
                    opening_credit: (-open_net).max(0),
                    movement_debit: md,
                    movement_credit: mc,
                    closing_debit: close_net.max(0),
                    closing_credit: (-close_net).max(0),
                };
                totals.opening_debit = add(totals.opening_debit, row.opening_debit)?;
                totals.opening_credit = add(totals.opening_credit, row.opening_credit)?;
                totals.movement_debit = add(totals.movement_debit, row.movement_debit)?;
                totals.movement_credit = add(totals.movement_credit, row.movement_credit)?;
                totals.closing_debit = add(totals.closing_debit, row.closing_debit)?;
                totals.closing_credit = add(totals.closing_credit, row.closing_credit)?;
                rows.push(row);
            }
            let balanced = totals.opening_debit == totals.opening_credit
                && totals.movement_debit == totals.movement_credit
                && totals.closing_debit == totals.closing_credit;
            Ok(TrialBalance {
                from_date: from.map(|f| f.format()),
                to_date: to.format(),
                rows,
                totals,
                balanced,
            })
        })
    }

    /// Profit and loss for a period, optionally against a comparison period
    /// (F16-FR-051).
    pub fn profit_and_loss(&self, ctx: &Ctx, req: StatementRequest) -> AppResult<ProfitAndLoss> {
        self.authorize(ctx, Some(REPORTS_PROFIT))?;
        let from = parse_date("from_date", &req.from_date)?;
        let to = parse_date("to_date", &req.to_date)?;
        if from > to {
            return Err(AppError::invalid(
                "from_date",
                "RANGE",
                "The start date must be on or before the end date",
            ));
        }
        let compare = match (&req.compare_from_date, &req.compare_to_date) {
            (Some(cf), Some(ct)) => {
                let cf = parse_date("compare_from_date", cf)?;
                let ct = parse_date("compare_to_date", ct)?;
                if cf > ct {
                    return Err(AppError::invalid(
                        "compare_from_date",
                        "RANGE",
                        "The comparison start must be on or before its end",
                    ));
                }
                Some((cf, ct))
            }
            (None, None) => None,
            _ => {
                return Err(AppError::invalid(
                    "compare_from_date",
                    "PAIR",
                    "Give both comparison dates or neither",
                ));
            }
        };
        self.read(|tx| {
            let (accounts, by_id) = accounts_by_id(tx)?;
            let current = pl_by_account(tx, &by_id, Some(&from.format()), Some(&to.format()))?;
            let compared = match compare {
                Some((cf, ct)) => Some(pl_by_account(
                    tx,
                    &by_id,
                    Some(&cf.format()),
                    Some(&ct.format()),
                )?),
                None => None,
            };
            let cmp = compared.as_ref();
            let is_income = |a: &AccountRow| a.account_type == "INCOME";
            let is_expense = |a: &AccountRow| a.account_type == "EXPENSE";
            let revenue = section("REVENUE", &accounts, &current, cmp, |a| {
                is_income(a) && a.sub_type == "REVENUE"
            })?;
            let cost_of_sales = section("COST_OF_SALES", &accounts, &current, cmp, |a| {
                is_expense(a) && a.sub_type == "COST_OF_SALES"
            })?;
            let operating_expenses =
                section("OPERATING_EXPENSES", &accounts, &current, cmp, |a| {
                    is_expense(a) && a.sub_type != "COST_OF_SALES"
                })?;
            let other_income = section("OTHER_INCOME", &accounts, &current, cmp, |a| {
                is_income(a) && a.sub_type != "REVENUE"
            })?;

            let gross_profit = sub(revenue.total, cost_of_sales.total)?;
            let net_profit = add(
                sub(gross_profit, operating_expenses.total)?,
                other_income.total,
            )?;
            let compare_gross_profit = match (revenue.compare_total, cost_of_sales.compare_total) {
                (Some(r), Some(c)) => Some(sub(r, c)?),
                _ => None,
            };
            let compare_net_profit = match (
                compare_gross_profit,
                operating_expenses.compare_total,
                other_income.compare_total,
            ) {
                (Some(g), Some(o), Some(i)) => Some(add(sub(g, o)?, i)?),
                _ => None,
            };
            Ok(ProfitAndLoss {
                from_date: from.format(),
                to_date: to.format(),
                compare_from_date: compare.map(|(f, _)| f.format()),
                compare_to_date: compare.map(|(_, t)| t.format()),
                revenue,
                cost_of_sales,
                gross_profit,
                compare_gross_profit,
                operating_expenses,
                other_income,
                net_profit,
                compare_net_profit,
            })
        })
    }

    /// Balance sheet as of a date (F16-FR-052). Profit not yet closed to equity is
    /// shown separately (`current_year_profit`): every income and expense posting to
    /// the date until year-end closing moves it to retained earnings.
    pub fn balance_sheet(&self, ctx: &Ctx, req: BalanceSheetRequest) -> AppResult<BalanceSheet> {
        self.authorize(ctx, Some(REPORTS_PROFIT))?;
        let as_of = parse_date("as_of_date", &req.as_of_date)?;
        self.read(|tx| {
            let (accounts, by_id) = accounts_by_id(tx)?;
            let balances = sums_map(&tx.gl().account_sums(None, Some(&as_of.format()))?);
            let mut amounts: HashMap<i64, i64> = HashMap::new();
            for (id, (d, c)) in &balances {
                let Some(a) = by_id.get(id) else { continue };
                let amount = match a.account_type.as_str() {
                    "ASSET" => sub(*d, *c)?,
                    "LIABILITY" | "EQUITY" => sub(*c, *d)?,
                    _ => continue,
                };
                if amount != 0 {
                    amounts.insert(*id, amount);
                }
            }
            // Profit not yet closed to equity is all income and expense posted up to the
            // date. Year-end closing does not post closing entries yet, so no earlier
            // year's profit sits in retained earnings; limiting this to the current
            // fiscal year left earlier years' profit out and the sheet unbalanced.
            let profit_by_account = pl_by_account(tx, &by_id, None, Some(&as_of.format()))?;
            let mut current_year_profit = 0i64;
            for (id, amount) in &profit_by_account {
                let Some(a) = by_id.get(id) else { continue };
                current_year_profit = match a.account_type.as_str() {
                    "INCOME" => add(current_year_profit, *amount)?,
                    _ => sub(current_year_profit, *amount)?,
                };
            }
            let assets = section("ASSETS", &accounts, &amounts, None, |a| {
                a.account_type == "ASSET"
            })?;
            let liabilities = section("LIABILITIES", &accounts, &amounts, None, |a| {
                a.account_type == "LIABILITY"
            })?;
            let equity = section("EQUITY", &accounts, &amounts, None, |a| {
                a.account_type == "EQUITY"
            })?;
            let total_assets = assets.total;
            let total_liabilities_and_equity =
                add(add(liabilities.total, equity.total)?, current_year_profit)?;
            Ok(BalanceSheet {
                as_of_date: as_of.format(),
                balanced: total_assets == total_liabilities_and_equity,
                assets,
                liabilities,
                equity,
                current_year_profit,
                total_assets,
                total_liabilities_and_equity,
            })
        })
    }

    /// Ledger of one account with a running balance (F16-FR-053).
    pub fn gl_account_history(
        &self,
        ctx: &Ctx,
        req: AccountHistoryRequest,
    ) -> AppResult<AccountHistory> {
        self.authorize(ctx, Some(GL_VIEW))?;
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
        self.read(|tx| {
            let account = tx
                .gl()
                .account(req.account_id)?
                .ok_or_else(|| AppError::not_found("Account not found"))?;
            let opening = match from {
                Some(f) => {
                    let before = f.add_days(-1).ok_or_else(|| {
                        AppError::invalid("from_date", "RANGE", "Date out of range")
                    })?;
                    net_of_lines(tx, account.id, None, Some(&before))?
                }
                None => 0,
            };
            let lines = tx.gl().ledger_lines(
                account.id,
                from.map(|f| f.format()).as_deref(),
                to.map(|t| t.format()).as_deref(),
            )?;
            let mut running = opening;
            let mut rows = Vec::with_capacity(lines.len());
            for l in lines {
                running = add(running, sub(l.debit, l.credit)?)?;
                rows.push(HistoryLine {
                    entry_id: l.entry_id,
                    entry_number: l.entry_number,
                    business_date: l.business_date,
                    narration: l.narration,
                    source_type: l.source_type,
                    source_id: l.source_id,
                    entry_status: l.entry_status,
                    description: l.description,
                    debit: l.debit,
                    credit: l.credit,
                    running_balance: running,
                });
            }
            Ok(AccountHistory {
                account: account_dto(&account),
                from_date: from.map(|f| f.format()),
                to_date: to.map(|t| t.format()),
                opening_balance: opening,
                closing_balance: running,
                rows,
            })
        })
    }

    /// Journal register: entries in date order with their lines (F16-FR-054).
    pub fn day_book(&self, ctx: &Ctx, req: DayBookRequest) -> AppResult<DayBook> {
        self.authorize(ctx, Some(GL_VIEW))?;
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
        let limit = req.limit.unwrap_or(50).clamp(1, DAY_BOOK_LIMIT);
        let offset = req.offset.unwrap_or(0).max(0);
        self.read(|tx| {
            let (entries, total_count) = tx.gl().entries_between(
                from.map(|f| f.format()).as_deref(),
                to.map(|t| t.format()).as_deref(),
                limit,
                offset,
            )?;
            let mut dtos = Vec::with_capacity(entries.len());
            for e in &entries {
                dtos.push(journal_dto(tx, e)?);
            }
            Ok(DayBook {
                entries: dtos,
                total_count,
            })
        })
    }
}

/// Σ (debit − credit) of one account over `[from, to]`.
fn net_of_lines(
    tx: &dyn Tx,
    account_id: i64,
    from: Option<&DateYmd>,
    to: Option<&DateYmd>,
) -> AppResult<i64> {
    let from = from.map(|d| d.format());
    let to = to.map(|d| d.format());
    let lines = tx
        .gl()
        .ledger_lines(account_id, from.as_deref(), to.as_deref())?;
    let mut net = 0i64;
    for l in lines {
        net = add(net, sub(l.debit, l.credit)?)?;
    }
    Ok(net)
}
