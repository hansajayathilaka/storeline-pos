//! F18 accounts reports (catalogue §4, Accounts; F16, F17): trial balance, profit and
//! loss, balance sheet, account ledger, day book, cash and bank books, bank
//! reconciliation, monthly comparison and the tax reports.
//!
//! The statements and ledgers are the F16 arithmetic (`gl_reports::*_in`) and the tax
//! reports are the F17 rows (`tax::report_of`), so each screen ties to its command
//! (F18-AC-007..009). Cost accounts (cost of sales and the inventory control account)
//! need `items.view_cost` (F18-BR-003): without it their lines are left out, and no
//! total that includes them is shown.

use std::collections::{BTreeMap, HashMap};

use sl_contract::dto::{AccountHistory, HistoryLine};
use sl_contract::permissions::{ITEMS_VIEW_COST, REPORTS_EXPORT};
use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportOption, ReportValue};
use sl_domain::date::DateYmd;
use sl_domain::reports as rules;

use super::{Built, FilterLine, Frame, Line, Stamp, col, dmy, needs_choice, period, text};
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::gl_reports::{
    account_history_in, balance_sheet_in, profit_and_loss_in, trial_balance_in,
};
use crate::ledger::parse_date;
use crate::ports::{AccountRow, Tx};
use crate::purchasing::money_text;
use crate::tax::{levy_total, report_of};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Builds one accounts report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::TrialBalance => trial_balance(tx, actor, f, today, stamp),
        ReportId::ProfitAndLoss => profit_and_loss(tx, actor, f, today, stamp),
        ReportId::BalanceSheet => balance_sheet(tx, actor, f, today, stamp),
        ReportId::AccountLedger => account_ledger(tx, actor, f, today, stamp),
        ReportId::DayBook => day_book(tx, actor, f, today, stamp),
        ReportId::VoucherRegister => voucher_register(tx, actor, f, today, stamp),
        ReportId::CashBook => account_book(tx, actor, f, today, stamp, Book::Cash),
        ReportId::BankBook => account_book(tx, actor, f, today, stamp, Book::Bank),
        ReportId::BankReconciliationReport => bank_reconciliation(tx, actor, f, today, stamp),
        ReportId::MonthlyComparison => monthly_comparison(tx, actor, f, today, stamp),
        ReportId::TaxOutput => tax_report(tx, actor, f, today, stamp, "OUTPUT"),
        ReportId::TaxInput => tax_report(tx, actor, f, today, stamp, "INPUT"),
        ReportId::TaxSummary => tax_summary(tx, actor, f, today, stamp),
        ReportId::TurnoverLevy => turnover_levy_report(tx, actor, f, today, stamp),
        _ => Err(AppError::internal("not an accounts report")),
    }
}

/// A filter value that is set and not blank.
fn given(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

/// An optional `YYYY-MM-DD` filter.
fn opt_date(field: &str, value: &Option<String>) -> AppResult<Option<DateYmd>> {
    given(value).map(|d| parse_date(field, d)).transpose()
}

/// The first date after the last: a range the statements cannot show.
fn check_range(from: Option<DateYmd>, to: DateYmd) -> AppResult<()> {
    if from.is_some_and(|f| f.is_after(to)) {
        return Err(AppError::invalid(
            "from",
            "DATE_RANGE",
            "The first date is after the last date",
        ));
    }
    Ok(())
}

fn overflow() -> AppError {
    AppError::internal("amount overflow in a report")
}

fn checked_sum(mut values: impl Iterator<Item = i64>) -> AppResult<i64> {
    values.try_fold(0i64, |acc, v| acc.checked_add(v).ok_or_else(overflow))
}

/// The From and To filter lines; an open bound reads as `All dates`.
fn range_lines(from: Option<DateYmd>, to: Option<DateYmd>) -> Vec<FilterLine> {
    vec![
        FilterLine {
            label_key: "report.filter.from",
            label: "From",
            value: from.map_or_else(|| "All dates".to_string(), |d| dmy(&d.format())),
        },
        FilterLine {
            label_key: "report.filter.to",
            label: "To",
            value: to.map_or_else(|| "All dates".to_string(), |d| dmy(&d.format())),
        },
    ]
}

fn yes_no(value: bool) -> String {
    if value { "Yes" } else { "No" }.to_string()
}

/// The note that cost accounts are hidden for this user (F18-BR-003).
fn cost_note(hidden: bool) -> Option<FilterLine> {
    hidden.then(|| FilterLine {
        label_key: "report.filter.costHidden",
        label: "Cost lines",
        value: "Hidden: no items.view_cost".to_string(),
    })
}

/// The accounts by id, inactive accounts included (their history still reports).
fn accounts_map(tx: &dyn Tx) -> AppResult<HashMap<i64, AccountRow>> {
    Ok(tx
        .gl()
        .accounts(true, None)?
        .into_iter()
        .map(|a| (a.id, a))
        .collect())
}

/// Whether an account is a cost account this user may not see (F18-BR-003).
fn hidden_cost(actor: &Actor, account: &AccountRow) -> bool {
    !actor.allows(ITEMS_VIEW_COST)
        && rules::is_cost_account(&account.sub_type, account.control_kind.as_deref())
}

/// Whether the account behind a row is hidden from this user.
fn row_hidden(actor: &Actor, accounts: &HashMap<i64, AccountRow>, account_id: i64) -> bool {
    accounts
        .get(&account_id)
        .is_some_and(|a| hidden_cost(actor, a))
}

/// The status a journal entry shows on screen and in files.
fn status_label(status: &str) -> String {
    match status {
        "POSTED" => "Posted".to_string(),
        "REVERSED" => "Reversed".to_string(),
        other => other.to_string(),
    }
}

/// The journal sources the ledgers name, with their English labels (`report.source.<CODE>`).
const SOURCES: [(&str, &str); 25] = [
    ("SALE", "Sale"),
    ("SALE_RETURN", "Sales return"),
    ("SALE_VOID", "Sale void"),
    ("RECEIPT", "Receipt"),
    ("RECEIPT_VOID", "Receipt void"),
    ("GRN", "GRN"),
    ("PURCHASE_RETURN", "Purchase return"),
    ("SUPPLIER_BILL", "Supplier bill"),
    ("SUPPLIER_PAYMENT", "Supplier payment"),
    ("SUPPLIER_PAYMENT_VOID", "Supplier payment void"),
    ("SUPPLIER_NOTE", "Supplier note"),
    ("STOCK_ADJUSTMENT", "Stock adjustment"),
    ("STOCK_COUNT", "Stock count"),
    ("STOCK_SETTLEMENT", "Stock settlement"),
    ("COMMISSION", "Commission"),
    ("COMMISSION_PAYMENT", "Commission payment"),
    ("BANK_DEPOSIT", "Bank deposit"),
    ("CHEQUE", "Cheque"),
    ("CHEQUE_REDEPOSIT", "Cheque redeposit"),
    ("VOUCHER", "Voucher"),
    ("JOURNAL", "Journal"),
    ("REVERSAL", "Reversal"),
    ("ITEMS", "Items"),
    ("APPLY_CREDIT", "Apply credit"),
    ("SALE_REASSIGN", "Sale reassigned"),
];

/// The journal source cell: the i18n key of a known source, or its code as written.
fn source_cell(source: &str) -> (String, String) {
    match SOURCES.iter().find(|(code, _)| *code == source) {
        Some((code, label)) => (format!("report.source.{code}"), (*label).to_string()),
        None => (source.to_string(), source.replace('_', " ").to_lowercase()),
    }
}

/// A line that drills to its sales invoice when the entry came from one (F18 drill-down).
fn source_drill(line: Line, source: &str, source_id: Option<i64>) -> Line {
    match (source, source_id) {
        ("SALE", Some(id)) => line.drill("sales.invoice.view", &[("id", ReportValue::Int(id))]),
        _ => line,
    }
}

/// The choice list of every GL account (`value` is the account id).
fn account_options(tx: &dyn Tx) -> AppResult<Vec<ReportOption>> {
    Ok(tx
        .gl()
        .accounts(false, None)?
        .into_iter()
        .map(|a| ReportOption {
            value: ReportValue::Int(a.id),
            label: format!("{} · {}", a.code, a.name),
        })
        .collect())
}

/// The choice list of cash accounts, valued by their GL account.
fn cash_options(tx: &dyn Tx) -> AppResult<Vec<ReportOption>> {
    Ok(tx
        .gl()
        .cash_accounts(false)?
        .into_iter()
        .map(|c| ReportOption {
            value: ReportValue::Int(c.gl_account_id),
            label: format!("{} · {}", c.name, c.gl_account_code),
        })
        .collect())
}

/// The choice list of bank accounts, valued by their GL account.
fn bank_options(tx: &dyn Tx) -> AppResult<Vec<ReportOption>> {
    Ok(tx
        .gl()
        .bank_accounts(false)?
        .into_iter()
        .map(|b| ReportOption {
            value: ReportValue::Int(b.gl_account_id),
            label: format!("{} · {}", b.name, b.gl_account_code),
        })
        .collect())
}

fn money_col(key: &str, label: &str) -> crate::reports::Col {
    col(
        key,
        &format!("report.col.{key}"),
        label,
        ReportColumnType::Money,
    )
}

/// F16-FR-050 trial balance: opening, movement and closing debit and credit per account.
/// Without `items.view_cost` the cost accounts are left out and the totals are not shown.
fn trial_balance(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let to = opt_date("to", &f.to)?.unwrap_or(today);
    let from = opt_date("from", &f.from)?;
    check_range(from, to)?;
    let tb = trial_balance_in(tx, from, to)?;
    let accounts = accounts_map(tx)?;
    let mut hidden = false;
    let mut lines = Vec::new();
    for r in &tb.rows {
        if row_hidden(actor, &accounts, r.account_id) {
            hidden = true;
            continue;
        }
        lines.push(
            Line::new(r.account_id.to_string())
                .put("code", text(&r.code))
                .put("name", text(&r.name))
                .put("opening_debit", ReportValue::Int(r.opening_debit))
                .put("opening_credit", ReportValue::Int(r.opening_credit))
                .put("movement_debit", ReportValue::Int(r.movement_debit))
                .put("movement_credit", ReportValue::Int(r.movement_credit))
                .put("closing_debit", ReportValue::Int(r.closing_debit))
                .put("closing_credit", ReportValue::Int(r.closing_credit)),
        );
    }
    let t = &tb.totals;
    let totals = if hidden {
        BTreeMap::new()
    } else {
        BTreeMap::from([
            (
                "opening_debit".to_string(),
                ReportValue::Int(t.opening_debit),
            ),
            (
                "opening_credit".to_string(),
                ReportValue::Int(t.opening_credit),
            ),
            (
                "movement_debit".to_string(),
                ReportValue::Int(t.movement_debit),
            ),
            (
                "movement_credit".to_string(),
                ReportValue::Int(t.movement_credit),
            ),
            (
                "closing_debit".to_string(),
                ReportValue::Int(t.closing_debit),
            ),
            (
                "closing_credit".to_string(),
                ReportValue::Int(t.closing_credit),
            ),
        ])
    };
    let mut filters = range_lines(from, Some(to));
    if !hidden {
        filters.push(FilterLine {
            label_key: "report.filter.balanced",
            label: "Balanced",
            value: yes_no(tb.balanced),
        });
    }
    filters.extend(cost_note(hidden));
    let cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col("name", "report.col.name", "Name", ReportColumnType::Text),
        money_col("opening_debit", "Opening debit"),
        money_col("opening_credit", "Opening credit"),
        money_col("movement_debit", "Movement debit"),
        money_col("movement_credit", "Movement credit"),
        money_col("closing_debit", "Closing debit"),
        money_col("closing_credit", "Closing credit"),
    ];
    Ok(Frame {
        report: ReportId::TrialBalance,
        title_key: "rep.name.trial_balance",
        title: "Trial balance",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals,
    }
    .finish())
}

/// One statement line: section (its i18n key and English name), code, name, amount and, with
/// a comparison, the comparison amount (`Some(None)` is a comparison with no figure for the
/// line). A summary line has no code or name; its section cell is its label.
fn statement_line(
    key: String,
    section: (&str, &str),
    code: &str,
    name: &str,
    amount: i64,
    compare: Option<Option<i64>>,
) -> Line {
    let mut line = Line::new(key)
        .put("section", text(section.0))
        .show("section", text(section.1))
        .put("code", text(code))
        .put("name", text(name))
        .put("amount", ReportValue::Int(amount));
    if let Some(c) = compare {
        line = line.put("compare", c.map_or(ReportValue::Null, ReportValue::Int));
    }
    line
}

/// F16-FR-051 profit and loss, with an optional comparison period. Without
/// `items.view_cost` the cost of sales lines and the profit totals are left out.
fn profit_and_loss(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let compare = match (given(&f.compare_from), given(&f.compare_to)) {
        (Some(cf), Some(ct)) => Some((
            parse_date("compare_from", cf)?,
            parse_date("compare_to", ct)?,
        )),
        (None, None) => None,
        _ => {
            return Err(AppError::invalid(
                "compare_from",
                "PAIR",
                "Give both comparison dates or neither",
            ));
        }
    };
    if let Some((cf, ct)) = compare {
        check_range(Some(cf), ct)?;
    }
    let pl = profit_and_loss_in(tx, from, to, compare)?;
    let hide = !actor.allows(ITEMS_VIEW_COST);
    let has_compare = compare.is_some();
    let compared = |v: Option<i64>| has_compare.then_some(v);

    let mut lines = Vec::new();
    let sections = [
        (
            "REVENUE",
            ("report.section.revenue", "Revenue"),
            &pl.revenue,
        ),
        (
            "COST_OF_SALES",
            ("report.section.costOfSales", "Cost of sales"),
            &pl.cost_of_sales,
        ),
        (
            "OPERATING_EXPENSES",
            ("report.section.operatingExpenses", "Operating expenses"),
            &pl.operating_expenses,
        ),
        (
            "OTHER_INCOME",
            ("report.section.otherIncome", "Other income"),
            &pl.other_income,
        ),
    ];
    for (key, label, section) in sections {
        if key == "COST_OF_SALES" && hide {
            continue;
        }
        for l in &section.lines {
            lines.push(statement_line(
                format!("{key}:{}", l.account_id),
                label,
                &l.code,
                &l.name,
                l.amount,
                compared(l.compare_amount),
            ));
        }
    }
    let mut summary = |key: &str, label: &str, amount: i64, compare_amount: Option<i64>| {
        lines.push(statement_line(
            format!("summary:{key}"),
            (format!("report.summary.{key}").as_str(), label),
            "",
            "",
            amount,
            compared(compare_amount),
        ));
    };
    summary(
        "revenue",
        "Total revenue",
        pl.revenue.total,
        pl.revenue.compare_total,
    );
    if !hide {
        summary(
            "cost_of_sales",
            "Total cost of sales",
            pl.cost_of_sales.total,
            pl.cost_of_sales.compare_total,
        );
        summary(
            "gross_profit",
            "Gross profit",
            pl.gross_profit,
            pl.compare_gross_profit,
        );
    }
    summary(
        "operating_expenses",
        "Total operating expenses",
        pl.operating_expenses.total,
        pl.operating_expenses.compare_total,
    );
    summary(
        "other_income",
        "Total other income",
        pl.other_income.total,
        pl.other_income.compare_total,
    );
    if !hide {
        summary(
            "net_profit",
            "Net profit",
            pl.net_profit,
            pl.compare_net_profit,
        );
    }

    let mut filters = range_lines(Some(from), Some(to));
    if let Some((cf, ct)) = compare {
        filters.push(FilterLine {
            label_key: "report.filter.comparison",
            label: "Comparison",
            value: format!("{} to {}", dmy(&cf.format()), dmy(&ct.format())),
        });
    }
    filters.extend(cost_note(hide));
    let mut cols = vec![
        col(
            "section",
            "report.col.section",
            "Section",
            ReportColumnType::Label,
        ),
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col("name", "report.col.name", "Name", ReportColumnType::Text),
        money_col("amount", "Amount"),
    ];
    if has_compare {
        cols.push(money_col("compare", "Comparison"));
    }
    Ok(Frame {
        report: ReportId::ProfitAndLoss,
        title_key: "rep.name.profit_and_loss",
        title: "Profit and loss",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

/// F16-FR-052 balance sheet as of a date, with the profit not yet closed to equity. Without
/// `items.view_cost` the inventory line and every total are left out.
fn balance_sheet(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = opt_date("as_of", &f.as_of)?.unwrap_or(today);
    let bs = balance_sheet_in(tx, as_of)?;
    let accounts = accounts_map(tx)?;
    let hide = !actor.allows(ITEMS_VIEW_COST);
    let mut lines = Vec::new();
    let sections = [
        ("ASSETS", ("report.section.assets", "Assets"), &bs.assets),
        (
            "LIABILITIES",
            ("report.section.liabilities", "Liabilities"),
            &bs.liabilities,
        ),
        ("EQUITY", ("report.section.equity", "Equity"), &bs.equity),
    ];
    for (key, label, section) in sections {
        for l in &section.lines {
            if row_hidden(actor, &accounts, l.account_id) {
                continue;
            }
            lines.push(statement_line(
                format!("{key}:{}", l.account_id),
                label,
                &l.code,
                &l.name,
                l.amount,
                None,
            ));
        }
    }
    if !hide {
        let summaries = [
            ("total_assets", "Total assets", bs.total_assets),
            (
                "total_liabilities",
                "Total liabilities",
                bs.liabilities.total,
            ),
            ("total_equity", "Total equity", bs.equity.total),
            (
                "current_year_profit",
                "Profit not yet closed to equity",
                bs.current_year_profit,
            ),
            (
                "total_liabilities_and_equity",
                "Total liabilities and equity",
                bs.total_liabilities_and_equity,
            ),
        ];
        for (key, label, amount) in summaries {
            lines.push(statement_line(
                format!("summary:{key}"),
                (format!("report.summary.{key}").as_str(), label),
                "",
                "",
                amount,
                None,
            ));
        }
    }
    let mut filters = vec![FilterLine {
        label_key: "report.filter.asOf",
        label: "As of",
        value: dmy(&as_of.format()),
    }];
    if !hide {
        filters.push(FilterLine {
            label_key: "report.filter.balanced",
            label: "Balanced",
            value: yes_no(bs.balanced),
        });
    }
    filters.extend(cost_note(hide));
    Ok(Frame {
        report: ReportId::BalanceSheet,
        title_key: "rep.name.balance_sheet",
        title: "Balance sheet",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: as_of.format(),
        filters,
        options: BTreeMap::new(),
        cols: vec![
            col(
                "section",
                "report.col.section",
                "Section",
                ReportColumnType::Label,
            ),
            col("code", "report.col.code", "Code", ReportColumnType::Mono),
            col("name", "report.col.name", "Name", ReportColumnType::Text),
            money_col("amount", "Amount"),
        ],
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

/// The columns of a ledger: a date, number, description, debit, credit and balance.
/// `debit_label` and `credit_label` are the book's own names (receipts and payments in a
/// cash or bank book).
fn ledger_columns(
    debit_label: &str,
    credit_label: &str,
    with_source: bool,
) -> Vec<crate::reports::Col> {
    let mut cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "number",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
    ];
    if with_source {
        cols.push(col(
            "source",
            "report.col.source",
            "Source",
            ReportColumnType::Label,
        ));
        cols.push(col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ));
    }
    cols.push(money_col("debit", debit_label));
    cols.push(money_col("credit", credit_label));
    cols.push(money_col("balance", "Balance"));
    cols
}

/// The ledger rows of one account: an opening row, one row per line with its running
/// balance, and a closing row. Returns the rows and the debit and credit totals.
fn ledger_lines(
    history: &AccountHistoryRows,
    with_source: bool,
) -> AppResult<(Vec<Line>, i64, i64)> {
    let mut lines = vec![
        Line::new("opening")
            .put("description", text("Opening balance"))
            .put("balance", ReportValue::Int(history.opening)),
    ];
    let (mut debit, mut credit) = (0i64, 0i64);
    for (i, row) in history.rows.iter().enumerate() {
        debit = debit.checked_add(row.debit).ok_or_else(overflow)?;
        credit = credit.checked_add(row.credit).ok_or_else(overflow)?;
        let description = row
            .description
            .as_deref()
            .filter(|d| !d.is_empty())
            .unwrap_or(&row.narration)
            .to_string();
        let mut line = Line::new(format!("{}:{i}", row.entry_id))
            .put("date", text(&row.business_date))
            .put("number", text(&row.entry_number))
            .put("description", text(&description))
            .put("debit", ReportValue::Int(row.debit))
            .put("credit", ReportValue::Int(row.credit))
            .put("balance", ReportValue::Int(row.running_balance));
        if with_source {
            let (source_key, source_name) = source_cell(&row.source_type);
            line = line
                .put("source", text(&source_key))
                .show("source", text(&source_name))
                .put("status", text(&row.entry_status))
                .show("status", text(&status_label(&row.entry_status)));
            line = source_drill(line, &row.source_type, row.source_id);
        }
        lines.push(line);
    }
    lines.push(
        Line::new("closing")
            .put("description", text("Closing balance"))
            .put("balance", ReportValue::Int(history.closing)),
    );
    Ok((lines, debit, credit))
}

/// F16-FR-053 account ledger: one account's lines with the running balance. Needs an
/// account; a cost account needs `items.view_cost`.
fn account_ledger(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    check_range(from, to.unwrap_or(today))?;
    let cols = ledger_columns("Debit", "Credit", true);
    let Some(account_id) = f.account_id else {
        return Ok(needs_choice(
            actor,
            stamp,
            today,
            ReportId::AccountLedger,
            ("rep.name.account_ledger", "Account ledger"),
            ("accounts", account_options(tx)?),
            cols,
            Vec::new(),
        ));
    };
    let accounts = accounts_map(tx)?;
    let account = accounts.get(&account_id).ok_or_else(|| {
        AppError::invalid("account_id", "NOT_FOUND", "Choose an account from the list")
    })?;
    if hidden_cost(actor, account) {
        return Err(AppError::forbidden(
            "You do not have permission to view this account",
        ));
    }
    let history = account_history_in(tx, account_id, from, to)?;
    let rows = AccountHistoryRows::of(&history);
    let (lines, debit, credit) = ledger_lines(&rows, true)?;
    let choices = BTreeMap::from([("accounts".to_string(), account_options(tx)?)]);
    let totals = BTreeMap::from([
        ("debit".to_string(), ReportValue::Int(debit)),
        ("credit".to_string(), ReportValue::Int(credit)),
    ]);
    let mut filters = vec![FilterLine {
        label_key: "report.filter.account",
        label: "Account",
        value: format!("{} · {}", account.code, account.name),
    }];
    filters.extend(range_lines(from, to));
    filters.push(FilterLine {
        label_key: "report.filter.openingBalance",
        label: "Opening balance",
        value: money_text(rows.opening),
    });
    filters.push(FilterLine {
        label_key: "report.filter.closingBalance",
        label: "Closing balance",
        value: money_text(rows.closing),
    });
    Ok(Frame {
        report: ReportId::AccountLedger,
        title_key: "rep.name.account_ledger",
        title: "Account ledger",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters,
        options: choices,
        cols,
        lines,
        totals,
    }
    .finish())
}

/// The part of an account history the ledger rows need.
struct AccountHistoryRows {
    opening: i64,
    closing: i64,
    rows: Vec<HistoryLine>,
}

impl AccountHistoryRows {
    fn of(history: &AccountHistory) -> Self {
        Self {
            opening: history.opening_balance,
            closing: history.closing_balance,
            rows: history.rows.clone(),
        }
    }
}

/// F16-FR-054 day book: every journal line in a period, in entry order. Without
/// `items.view_cost` the cost account lines are left out and the totals are not shown.
fn day_book(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    check_range(from, to.unwrap_or(today))?;
    let rows = tx.reports().journal_lines_between(
        from.map(|d| d.format()).as_deref(),
        to.map(|d| d.format()).as_deref(),
    )?;
    let accounts = accounts_map(tx)?;
    let mut hidden = false;
    let mut lines = Vec::with_capacity(rows.len());
    let mut debit = 0i64;
    let mut credit = 0i64;
    for r in &rows {
        if row_hidden(actor, &accounts, r.account_id) {
            hidden = true;
            continue;
        }
        debit = debit.checked_add(r.debit).ok_or_else(overflow)?;
        credit = credit.checked_add(r.credit).ok_or_else(overflow)?;
        let description = r
            .description
            .as_deref()
            .filter(|d| !d.is_empty())
            .unwrap_or(&r.narration)
            .to_string();
        let line = Line::new(format!("{}:{}", r.entry_id, r.line_no))
            .put("date", text(&r.business_date))
            .put("number", text(&r.entry_number))
            .put("status", text(&r.entry_status))
            .show("status", text(&status_label(&r.entry_status)))
            .put(
                "account",
                text(&format!("{} · {}", r.account_code, r.account_name)),
            )
            .put("description", text(&description))
            .put("debit", ReportValue::Int(r.debit))
            .put("credit", ReportValue::Int(r.credit));
        lines.push(source_drill(line, &r.source_type, r.source_id));
    }
    let totals = if hidden {
        BTreeMap::new()
    } else {
        BTreeMap::from([
            ("debit".to_string(), ReportValue::Int(debit)),
            ("credit".to_string(), ReportValue::Int(credit)),
        ])
    };
    let mut filters = range_lines(from, to);
    if !hidden {
        filters.push(FilterLine {
            label_key: "report.filter.balanced",
            label: "Balanced",
            value: yes_no(debit == credit),
        });
    }
    filters.extend(cost_note(hidden));
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "number",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        col(
            "account",
            "report.col.account",
            "Account",
            ReportColumnType::Text,
        ),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        money_col("debit", "Debit"),
        money_col("credit", "Credit"),
    ];
    Ok(Frame {
        report: ReportId::DayBook,
        title_key: "rep.name.day_book",
        title: "Day book",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals,
    }
    .finish())
}

/// F16-FR-056 voucher register: every payment, receipt and transfer voucher dated in the
/// period, newest first. Reversed vouchers stay in the list with their status.
fn voucher_register(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    check_range(from, to.unwrap_or(today))?;
    // A negative limit is no limit in SQLite: the register is listed in full.
    let (rows, _) = tx.gl().vouchers_between(
        None,
        from.map(|d| d.format()).as_deref(),
        to.map(|d| d.format()).as_deref(),
        -1,
        0,
    )?;
    let mut total = 0i64;
    let mut lines = Vec::with_capacity(rows.len());
    for v in &rows {
        if v.status == "POSTED" {
            total = total.checked_add(v.total).ok_or_else(overflow)?;
        }
        let line = Line::new(v.id.to_string())
            .put("date", text(&v.business_date))
            .put("number", text(&v.number))
            .put("kind", text(&v.kind))
            .put("method", text(v.method.as_deref().unwrap_or("")))
            .put("payee", text(v.payee.as_deref().unwrap_or("")))
            .put("status", text(&v.status))
            .show("status", text(&status_label(&v.status)))
            .put("total", ReportValue::Int(v.total));
        lines.push(line);
    }
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "number",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col("kind", "report.col.kind", "Kind", ReportColumnType::Text),
        col(
            "method",
            "report.col.method",
            "Method",
            ReportColumnType::Text,
        ),
        col("payee", "report.col.payee", "Payee", ReportColumnType::Text),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        money_col("total", "Total"),
    ];
    Ok(Frame {
        report: ReportId::VoucherRegister,
        title_key: "rep.name.voucher_register",
        title: "Voucher register",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters: range_lines(from, to),
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::from([("total".to_string(), ReportValue::Int(total))]),
    }
    .finish())
}

/// Which book a cash or bank book report is.
#[derive(Clone, Copy)]
enum Book {
    Cash,
    Bank,
}

/// F16-FR-030 cash book or bank book of one account: receipts, payments and the running
/// balance, with the opening and closing balances.
fn account_book(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
    book: Book,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    check_range(from, to.unwrap_or(today))?;
    let (report, title_key, title, choice_key, options, noun) = match book {
        Book::Cash => (
            ReportId::CashBook,
            "rep.name.cash_book",
            "Cash book",
            "cash_accounts",
            cash_options(tx)?,
            "cash account",
        ),
        Book::Bank => (
            ReportId::BankBook,
            "rep.name.bank_book",
            "Bank book",
            "bank_accounts",
            bank_options(tx)?,
            "bank account",
        ),
    };
    let cols = ledger_columns("Receipts", "Payments", false);
    let Some(account_id) = f.account_id else {
        return Ok(needs_choice(
            actor,
            stamp,
            today,
            report,
            (title_key, title),
            (choice_key, options),
            cols,
            Vec::new(),
        ));
    };
    let chosen = options
        .iter()
        .find(|o| o.value == ReportValue::Int(account_id))
        .map(|o| o.label.clone())
        .ok_or_else(|| {
            AppError::invalid(
                "account_id",
                "NOT_FOUND",
                format!("Choose a {noun} from the list"),
            )
        })?;
    let history = account_history_in(tx, account_id, from, to)?;
    let rows = AccountHistoryRows::of(&history);
    let (lines, receipts, payments) = ledger_lines(&rows, false)?;
    let mut filters = vec![FilterLine {
        label_key: "report.filter.account",
        label: "Account",
        value: chosen,
    }];
    filters.extend(range_lines(from, to));
    Ok(Frame {
        report,
        title_key,
        title,
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters,
        options: BTreeMap::from([(choice_key.to_string(), options)]),
        cols,
        lines,
        totals: BTreeMap::from([
            ("debit".to_string(), ReportValue::Int(receipts)),
            ("credit".to_string(), ReportValue::Int(payments)),
        ]),
    }
    .finish())
}

/// F16-FR-032 bank reconciliation, read-only: the uncleared lines of one bank account up to
/// the statement date, the expected statement balance and, with a statement balance given,
/// the difference. Lines cleared by a finished reconciliation are not listed (they carry a
/// cleared date). The saved reconciliations of the account are summarised from the workflow
/// records: the latest one with its state and, when finished, its saved difference.
fn bank_reconciliation(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "number",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        money_col("deposits", "Deposits"),
        money_col("payments", "Payments"),
    ];
    let options = bank_options(tx)?;
    let Some(account_id) = f.account_id else {
        return Ok(needs_choice(
            actor,
            stamp,
            today,
            ReportId::BankReconciliationReport,
            ("rep.name.bank_reconciliation_report", "Bank reconciliation"),
            ("bank_accounts", options),
            cols,
            Vec::new(),
        ));
    };
    let bank = tx
        .gl()
        .bank_accounts(true)?
        .into_iter()
        .find(|b| b.gl_account_id == account_id)
        .ok_or_else(|| {
            AppError::invalid(
                "account_id",
                "NOT_FOUND",
                "Choose a bank account from the list",
            )
        })?;
    let as_of = match opt_date("as_of", &f.as_of)?.or(opt_date("to", &f.to)?) {
        Some(d) => d,
        None => today,
    };
    let as_of_text = as_of.format();
    let book = tx
        .gl()
        .account_sums(None, Some(&as_of_text))?
        .iter()
        .find(|s| s.account_id == account_id)
        .map_or(Ok(0), |s| {
            s.debit.checked_sub(s.credit).ok_or_else(overflow)
        })?;
    let uncleared = tx.reports().uncleared_bank_lines(account_id, &as_of_text)?;
    let deposits = checked_sum(uncleared.iter().map(|l| l.debit))?;
    let payments = checked_sum(uncleared.iter().map(|l| l.credit))?;
    let expected = rules::bank_expected_balance(book, deposits, payments);

    let lines = uncleared
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let description = l
                .description
                .as_deref()
                .filter(|d| !d.is_empty())
                .unwrap_or(&l.narration)
                .to_string();
            let line = Line::new(format!("{}:{i}", l.entry_id))
                .put("date", text(&l.business_date))
                .put("number", text(&l.entry_number))
                .put("description", text(&description))
                .put("deposits", ReportValue::Int(l.debit))
                .put("payments", ReportValue::Int(l.credit));
            source_drill(line, &l.source_type, l.source_id)
        })
        .collect();

    let saved = tx.gl().recs(Some(bank.id), None)?;
    let saved_text = match saved.first() {
        None => "None saved".to_string(),
        Some(latest) => {
            let base = format!(
                "{} saved; latest {} ({})",
                saved.len(),
                dmy(&latest.statement_date),
                latest.status
            );
            if latest.status == "FINISHED" {
                format!("{base}; difference {}", money_text(latest.difference))
            } else {
                base
            }
        }
    };
    let mut filters = vec![
        FilterLine {
            label_key: "report.filter.bankAccount",
            label: "Bank account",
            value: format!("{} · {}", bank.name, bank.gl_account_code),
        },
        FilterLine {
            label_key: "report.filter.statementDate",
            label: "Statement date",
            value: dmy(&as_of_text),
        },
        FilterLine {
            label_key: "report.filter.bookBalance",
            label: "Book balance",
            value: money_text(book),
        },
        FilterLine {
            label_key: "report.filter.unclearedDeposits",
            label: "Uncleared deposits",
            value: money_text(deposits),
        },
        FilterLine {
            label_key: "report.filter.unclearedPayments",
            label: "Uncleared payments",
            value: money_text(payments),
        },
        FilterLine {
            label_key: "report.filter.expectedBalance",
            label: "Expected statement balance",
            value: money_text(expected),
        },
    ];
    if let Some(statement) = f.statement_balance {
        filters.push(FilterLine {
            label_key: "report.filter.statementBalance",
            label: "Statement balance",
            value: money_text(statement),
        });
        filters.push(FilterLine {
            label_key: "report.filter.difference",
            label: "Difference",
            value: money_text(statement.checked_sub(expected).ok_or_else(overflow)?),
        });
    }
    filters.push(FilterLine {
        label_key: "report.filter.savedReconciliations",
        label: "Saved reconciliations",
        value: saved_text,
    });
    Ok(Frame {
        report: ReportId::BankReconciliationReport,
        title_key: "rep.name.bank_reconciliation_report",
        title: "Bank reconciliation",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: as_of_text,
        filters,
        options: BTreeMap::from([("bank_accounts".to_string(), options)]),
        cols,
        lines,
        totals: BTreeMap::from([
            ("deposits".to_string(), ReportValue::Int(deposits)),
            ("payments".to_string(), ReportValue::Int(payments)),
        ]),
    }
    .finish())
}

/// The first day of the month `months` before the month of `today`.
fn months_back(today: DateYmd, months: i32) -> AppResult<DateYmd> {
    let t = today.to_time();
    let index = t.year() * 12 + (i32::from(u8::from(t.month())) - 1) - months;
    let year = index.div_euclid(12);
    let month = u8::try_from(index.rem_euclid(12) + 1)
        .map_err(|_| AppError::internal("month out of range"))?;
    DateYmd::from_ymd(year, month, 1).map_err(|_| AppError::internal("month out of range"))
}

/// F16-FR-055 monthly comparison: each account's movement in twelve months, in its natural
/// sign, and the period total. The twelve months start with the month of `from`; with no
/// `from` they end with the current month. Without `items.view_cost` the cost accounts are
/// left out.
fn monthly_comparison(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let first = match opt_date("from", &f.from)? {
        Some(d) => d,
        None => months_back(today, 11)?,
    };
    let months = rules::twelve_months(first)
        .ok_or_else(|| AppError::invalid("from", "INVALID_DATE", "Use YYYY-MM-DD"))?;
    let mut accounts: Vec<AccountRow> = tx.gl().accounts(true, None)?;
    accounts.sort_by(|a, b| a.code.cmp(&b.code));
    let by_id: HashMap<i64, AccountRow> = accounts.iter().map(|a| (a.id, a.clone())).collect();

    let mut movements: HashMap<i64, Vec<i64>> = HashMap::new();
    for (i, (start, end)) in months.iter().enumerate() {
        for s in tx
            .gl()
            .account_sums(Some(&start.format()), Some(&end.format()))?
        {
            let Some(a) = by_id.get(&s.account_id) else {
                continue;
            };
            let slot = movements.entry(s.account_id).or_insert_with(|| vec![0; 12]);
            slot[i] = rules::natural_movement(&a.account_type, s.debit, s.credit);
        }
    }

    let mut hidden = false;
    let mut lines = Vec::new();
    for a in &accounts {
        let Some(values) = movements.get(&a.id) else {
            continue;
        };
        if hidden_cost(actor, a) {
            hidden = true;
            continue;
        }
        let mut line = Line::new(a.id.to_string())
            .put("code", text(&a.code))
            .put("name", text(&a.name));
        for (i, v) in values.iter().enumerate() {
            line = line.put(&format!("m{i}"), ReportValue::Int(*v));
        }
        line = line.put(
            "total",
            ReportValue::Int(checked_sum(values.iter().copied())?),
        );
        lines.push(line);
    }

    let mut cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col("name", "report.col.name", "Name", ReportColumnType::Text),
    ];
    for (i, (start, _)) in months.iter().enumerate() {
        let m = usize::from(u8::from(start.to_time().month())) - 1;
        let label = format!("{} {}", MONTHS[m], start.to_time().year());
        cols.push(crate::reports::Col {
            key: format!("m{i}"),
            label_key: String::new(),
            label,
            kind: ReportColumnType::Money,
        });
    }
    cols.push(money_col("total", "Total"));
    let mut filters = vec![
        FilterLine {
            label_key: "report.filter.from",
            label: "From",
            value: dmy(&months[0].0.format()),
        },
        FilterLine {
            label_key: "report.filter.to",
            label: "To",
            value: dmy(&months[11].1.format()),
        },
    ];
    filters.extend(cost_note(hidden));
    Ok(Frame {
        report: ReportId::MonthlyComparison,
        title_key: "rep.name.monthly_comparison",
        title: "Monthly comparison",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: months[11].1.format(),
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

/// F17-FR-007 output or input tax by code and rate (the F17 `tax_report_*` rows). The
/// input report also shows whether each rate is recoverable.
fn tax_report(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
    direction: &str,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    check_range(from, to.unwrap_or(today))?;
    let report = report_of(
        tx,
        direction,
        from.map(|d| d.format()),
        to.map(|d| d.format()),
    )?;
    let output = direction == "OUTPUT";
    let input_only = !output;
    let lines = report
        .lines
        .iter()
        .map(|l| {
            let mut line = Line::new(format!("{}:{}", l.tax_code_id, l.rate_bp))
                .put("code", text(&l.code))
                .put("kind", text(&l.kind))
                .put("rate", ReportValue::Int(l.rate_bp))
                .put("taxable", ReportValue::Int(l.taxable_total))
                .put("tax", ReportValue::Int(l.tax_total));
            if input_only {
                line = line.put("recoverable", text(&yes_no(l.recoverable)));
            }
            line
        })
        .collect();
    let mut cols = vec![
        col(
            "code",
            "report.col.taxCode",
            "Tax code",
            ReportColumnType::Mono,
        ),
        col("kind", "report.col.kind", "Kind", ReportColumnType::Text),
        col("rate", "report.col.rate", "Rate %", ReportColumnType::Pct),
        money_col("taxable", "Taxable amount"),
        money_col("tax", "Tax"),
    ];
    if input_only {
        cols.push(col(
            "recoverable",
            "report.col.recoverable",
            "Recoverable",
            ReportColumnType::Text,
        ));
    }
    let (report_id, title_key, title) = if output {
        (ReportId::TaxOutput, "rep.name.tax_output", "Output tax")
    } else {
        (ReportId::TaxInput, "rep.name.tax_input", "Input tax")
    };
    Ok(Frame {
        report: report_id,
        title_key,
        title,
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters: range_lines(from, to),
        options: BTreeMap::new(),
        cols,
        lines,
        totals: BTreeMap::from([
            (
                "taxable".to_string(),
                ReportValue::Int(report.taxable_total),
            ),
            ("tax".to_string(), ReportValue::Int(report.tax_total)),
        ]),
    }
    .finish())
}

/// F17-FR-007 tax summary: output tax less recoverable input tax (the `tax_report_summary`
/// figures). Non-recoverable input tax is a cost, not a claim.
fn tax_summary(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    check_range(from, to.unwrap_or(today))?;
    let from_text = from.map(|d| d.format());
    let to_text = to.map(|d| d.format());
    let output = report_of(tx, "OUTPUT", from_text.clone(), to_text.clone())?.tax_total;
    let levy = levy_total(tx, from_text.as_deref(), to_text.as_deref())?;
    let input = report_of(tx, "INPUT", from_text, to_text)?;
    let recoverable = checked_sum(
        input
            .lines
            .iter()
            .filter(|l| l.recoverable)
            .map(|l| l.tax_total),
    )?;
    let non_recoverable = input
        .tax_total
        .checked_sub(recoverable)
        .ok_or_else(overflow)?;
    let net = output.checked_sub(recoverable).ok_or_else(overflow)?;
    let measures = [
        ("report.metric.outputTax", "Output tax", output),
        (
            "report.metric.recoverableInput",
            "Recoverable input tax",
            recoverable,
        ),
        (
            "report.metric.nonRecoverableInput",
            "Non-recoverable input tax",
            non_recoverable,
        ),
        ("report.metric.netPayable", "Net payable", net),
        (
            "report.metric.turnoverLevy",
            "Turnover levy (not netted)",
            levy,
        ),
    ];
    let lines = measures
        .iter()
        .map(|(key, label, value)| {
            Line::new(*key)
                .put("metric", text(key))
                .show("metric", text(label))
                .put("amount", ReportValue::Int(*value))
        })
        .collect();
    Ok(Frame {
        report: ReportId::TaxSummary,
        title_key: "rep.name.tax_summary",
        title: "Tax summary",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters: range_lines(from, to),
        options: BTreeMap::new(),
        cols: vec![
            col(
                "metric",
                "report.col.metric",
                "Measure",
                ReportColumnType::Label,
            ),
            money_col("amount", "Amount"),
        ],
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

/// F17-FR-002/007 turnover levy: each active turnover levy code with the rate in force on
/// the period end, the period turnover it is charged on and the levy. Both dates are
/// needed; without them the report has no rows. The total is the levy only, since the
/// turnover is the same base for every code.
fn turnover_levy_report(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let from = opt_date("from", &f.from)?;
    let to = opt_date("to", &f.to)?;
    check_range(from, to.unwrap_or(today))?;
    let (_turnover, levy_lines) = match (from, to) {
        (Some(from), Some(to)) => crate::tax::turnover_levy(tx, from, to)?,
        _ => (0, Vec::new()),
    };
    let mut levy_total_value = 0i64;
    let lines = levy_lines
        .iter()
        .map(|l| {
            levy_total_value += l.levy;
            Line::new(format!("levy:{}", l.tax_code_id))
                .put("code", text(&l.code))
                .put("name", text(&l.name))
                .put("rate", ReportValue::Int(l.rate_bp))
                .put("turnover", ReportValue::Int(l.turnover))
                .put("levy", ReportValue::Int(l.levy))
        })
        .collect();
    Ok(Frame {
        report: ReportId::TurnoverLevy,
        title_key: "rep.name.turnover_levy",
        title: "Turnover levy",
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: to.unwrap_or(today).format(),
        filters: range_lines(from, to),
        options: BTreeMap::new(),
        cols: vec![
            col(
                "code",
                "report.col.taxCode",
                "Levy code",
                ReportColumnType::Mono,
            ),
            col("name", "report.col.name", "Name", ReportColumnType::Text),
            col("rate", "report.col.rate", "Rate %", ReportColumnType::Pct),
            money_col("turnover", "Turnover"),
            money_col("levy", "Levy"),
        ],
        lines,
        totals: BTreeMap::from([("levy".to_string(), ReportValue::Int(levy_total_value))]),
    }
    .finish())
}
