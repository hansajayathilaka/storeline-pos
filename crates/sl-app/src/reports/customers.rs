//! F18 customer and cheque reports (catalogue §4, Customers; F10, F11): customer list,
//! customer balances, open invoices, customer statement, receipts register, overdue
//! follow-up, post-dated cheques register and deposited or returned cheques.
//!
//! The balances, the open items and the ledger come from the same helpers as the F10
//! receivables screens, so the totals tie to the receivables control (IC-3).

use std::collections::BTreeMap;

use sl_contract::permissions::REPORTS_EXPORT;
use sl_contract::receivables::AgeingBasis;
use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportValue};
use sl_domain::date::DateYmd;
use sl_domain::receivables as rules;

use super::{
    Built, FilterLine, Frame, Line, Stamp, col, customer_options, dmy, needs_choice, opt_text,
    period, period_lines, text,
};
use crate::cheques::status_of;
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::ledger::parse_date;
use crate::ports::{ChequeRecord, ChequeSearch, Tx};
use crate::purchasing::money_text;
use crate::receivables::{ageing_as_of, item_of, ledger_lines, open_at, stored_date};

/// Builds one customer or cheque report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::CustomerList => customer_list(tx, actor, f, today, stamp),
        ReportId::CustomerBalances => customer_balances(tx, actor, f, today, stamp),
        ReportId::OpenInvoices => open_invoices(tx, actor, f, today, stamp),
        ReportId::CustomerStatement => customer_statement(tx, actor, f, today, stamp),
        ReportId::ReceiptsRegister => receipts_register(tx, actor, f, today, stamp),
        ReportId::OverdueFollowUp => overdue_follow_up(tx, actor, f, today, stamp),
        ReportId::PostdatedChequesRegister => postdated(tx, actor, f, today, stamp),
        ReportId::DepositedReturnedCheques => deposited_returned(tx, actor, f, today, stamp),
        _ => Err(AppError::internal("not a customer report")),
    }
}

/// The customer name of a filter or a row, with the code in front.
fn customer_label(code: &str, name: &str) -> String {
    format!("{code} · {name}")
}

/// The as-of date of a balance report (default today).
fn as_of_of(f: &ReportFilters, today: DateYmd) -> AppResult<DateYmd> {
    match &f.as_of {
        Some(d) => parse_date("as_of", d),
        None => Ok(today),
    }
}

/// F18 customer list: the customer master with group, credit terms and hold status.
/// The text filter matches code, name and mobile.
fn customer_list(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let query = f.query.as_deref().unwrap_or("").trim();
    let rows = tx.customers().search(query, None, false, 1_000_000)?;
    let mut lines = Vec::with_capacity(rows.len());
    for c in rows {
        lines.push(
            Line::new(c.id.to_string())
                .put("code", text(&c.code))
                .put("name", text(&c.name))
                .put("group", text(&c.group))
                .put("mobile", opt_text(c.mobile.clone()))
                .put("credit_limit", ReportValue::Int(c.credit_limit))
                .put(
                    "credit_days",
                    c.credit_days.map_or(ReportValue::Null, ReportValue::Int),
                )
                .put("on_hold", text(if c.on_hold { "YES" } else { "NO" }))
                .drill("customers.card", &[("id", ReportValue::Int(c.id))]),
        );
    }
    let cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "name",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col("group", "report.col.group", "Group", ReportColumnType::Mono),
        col(
            "mobile",
            "report.col.mobile",
            "Mobile",
            ReportColumnType::Mono,
        ),
        col(
            "credit_limit",
            "report.col.creditLimit",
            "Credit limit",
            ReportColumnType::Money,
        ),
        col(
            "credit_days",
            "report.col.creditDays",
            "Credit days",
            ReportColumnType::Int,
        ),
        col(
            "on_hold",
            "report.col.onHold",
            "On hold",
            ReportColumnType::Status,
        ),
    ];
    let mut filters = vec![];
    if !query.is_empty() {
        filters.push(FilterLine {
            label_key: "report.filter.query",
            label: "Search",
            value: query.to_string(),
        });
    }
    Ok(frame(
        actor,
        stamp,
        today,
        ReportId::CustomerList,
        "rep.name.customer_list",
        "Customer list",
        filters,
        cols,
        lines,
        BTreeMap::new(),
    ))
}

/// F18 customer balances as of a date (F10-FR-042): balance, overdue amount, credits,
/// credit limit and hold status. Totals tie to the receivables control (IC-3).
fn customer_balances(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = as_of_of(f, today)?;
    let ageing = ageing_as_of(tx, &as_of.format(), &today.format(), AgeingBasis::Due)?;
    let (mut balance_sum, mut overdue_sum, mut credit_sum) = (0i64, 0i64, 0i64);
    let mut lines = Vec::new();
    for row in &ageing.rows {
        if f.customer_id.is_some_and(|c| c != row.customer_id) {
            continue;
        }
        if row.total == 0 && row.credits == 0 {
            continue;
        }
        let overdue: i64 = row.columns.iter().skip(1).sum();
        let customer = tx.customers().get(row.customer_id)?;
        let (limit, on_hold) = customer
            .as_ref()
            .map_or((0, false), |c| (c.credit_limit, c.on_hold));
        balance_sum += row.total;
        overdue_sum += overdue;
        credit_sum += row.credits;
        lines.push(
            Line::new(row.customer_id.to_string())
                .put(
                    "customer",
                    text(&customer_label(&row.customer_code, &row.customer_name)),
                )
                .put("balance", ReportValue::Int(row.total))
                .put("overdue", ReportValue::Int(overdue))
                .put("credits", ReportValue::Int(row.credits))
                .put("credit_limit", ReportValue::Int(limit))
                .put("on_hold", text(if on_hold { "YES" } else { "NO" }))
                .drill(
                    "customers.card",
                    &[("id", ReportValue::Int(row.customer_id))],
                ),
        );
    }
    let cols = vec![
        col(
            "customer",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col(
            "balance",
            "report.col.balance",
            "Balance",
            ReportColumnType::Money,
        ),
        col(
            "overdue",
            "report.col.overdue",
            "Overdue",
            ReportColumnType::Money,
        ),
        col(
            "credits",
            "report.col.credits",
            "Credits",
            ReportColumnType::Money,
        ),
        col(
            "credit_limit",
            "report.col.creditLimit",
            "Credit limit",
            ReportColumnType::Money,
        ),
        col(
            "on_hold",
            "report.col.onHold",
            "On hold",
            ReportColumnType::Status,
        ),
    ];
    let totals = BTreeMap::from([
        ("balance".to_string(), ReportValue::Int(balance_sum)),
        ("overdue".to_string(), ReportValue::Int(overdue_sum)),
        ("credits".to_string(), ReportValue::Int(credit_sum)),
    ]);
    let mut filters = vec![FilterLine {
        label_key: "report.filter.asOf",
        label: "As of",
        value: dmy(&as_of.format()),
    }];
    if as_of >= today {
        filters.push(FilterLine {
            label_key: "report.filter.control",
            label: "Receivables control",
            value: money_text(ageing.control_balance),
        });
    }
    Ok(frame(
        actor,
        stamp,
        as_of,
        ReportId::CustomerBalances,
        "rep.name.customer_balances",
        "Customer balances",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// F18 open invoices (open receivable items) as of a date, with the open amount, the
/// due date and the days overdue. Credits (returns and advances) show as negatives.
fn open_invoices(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = as_of_of(f, today)?;
    let as_of_text = as_of.format();
    let today_text = today.format();
    let customers = match f.customer_id {
        Some(c) => vec![c],
        None => tx.receivables().customers_with_entries()?,
    };
    let mut open_sum = 0i64;
    let mut lines = Vec::new();
    for cid in customers {
        let Some(customer) = tx.customers().get(cid)? else {
            continue;
        };
        for e in tx.receivables().customer_entries(cid)? {
            if e.entry.business_date.as_str() > as_of_text.as_str() {
                continue;
            }
            let open = open_at(tx, &e, &as_of_text, &today_text)?;
            if open == 0 {
                continue;
            }
            let item = item_of(&e.entry, open, &as_of_text)?;
            open_sum += open;
            let mut line = Line::new(format!("e{}", e.entry.id))
                .put("date", text(&e.entry.business_date))
                .put("due", opt_text(e.entry.due_date.as_deref().map(dmy)))
                .put("doc_no", text(&e.entry.doc_no))
                .put(
                    "customer",
                    text(&customer_label(&customer.code, &customer.name)),
                )
                .put("amount", ReportValue::Int(e.entry.amount))
                .put("open", ReportValue::Int(open))
                .put(
                    "days_overdue",
                    item.overdue_days
                        .map_or(ReportValue::Null, ReportValue::Int),
                )
                .put("status", text(status_text(open, e.entry.amount)));
            if e.entry.doc_type == "SALE" {
                line = line.drill(
                    "sales.invoice.view",
                    &[("id", ReportValue::Int(e.entry.doc_id))],
                );
            }
            lines.push(line);
        }
    }
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col("due", "report.col.due", "Due", ReportColumnType::Date),
        col(
            "doc_no",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "customer",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col(
            "amount",
            "report.col.amount",
            "Amount",
            ReportColumnType::Money,
        ),
        col(
            "open",
            "report.col.openAmount",
            "Open amount",
            ReportColumnType::Money,
        ),
        col(
            "days_overdue",
            "report.col.daysOverdue",
            "Days overdue",
            ReportColumnType::Int,
        ),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
    ];
    let totals = BTreeMap::from([("open".to_string(), ReportValue::Int(open_sum))]);
    Ok(frame(
        actor,
        stamp,
        as_of,
        ReportId::OpenInvoices,
        "rep.name.open_invoices",
        "Open invoices",
        vec![FilterLine {
            label_key: "report.filter.asOf",
            label: "As of",
            value: dmy(&as_of_text),
        }],
        cols,
        lines,
        totals,
    ))
}

/// The status words of an open receivable item (`OPEN`, `PART_PAID`, `SETTLED`, or
/// `CREDIT` for a credit that is still open).
fn status_text(open: i64, amount: i64) -> &'static str {
    if amount < 0 {
        "CREDIT"
    } else if open == amount {
        "OPEN"
    } else if open == 0 {
        "SETTLED"
    } else {
        "PART_PAID"
    }
}

/// F18 customer statement (F10-FR-040): the opening balance, each entry in the period
/// with the running balance, and the closing balance. Needs a customer.
fn customer_statement(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let Some(cid) = f.customer_id else {
        return Ok(needs_choice(
            actor,
            stamp,
            today,
            ReportId::CustomerStatement,
            ("rep.name.customer_statement", "Customer statement"),
            ("customers", customer_options(tx)?),
            vec![
                col("date", "report.col.date", "Date", ReportColumnType::Date),
                col("kind", "report.col.type", "Type", ReportColumnType::Status),
                col(
                    "doc_no",
                    "report.col.number",
                    "Number",
                    ReportColumnType::Mono,
                ),
                col(
                    "debit",
                    "report.col.debit",
                    "Debit",
                    ReportColumnType::Money,
                ),
                col(
                    "credit",
                    "report.col.credit",
                    "Credit",
                    ReportColumnType::Money,
                ),
                col(
                    "balance",
                    "report.col.balance",
                    "Balance",
                    ReportColumnType::Money,
                ),
            ],
            vec![FilterLine {
                label_key: "report.filter.customer",
                label: "Customer",
                value: "Choose a customer".to_string(),
            }],
        ));
    };
    let customer = tx
        .customers()
        .get(cid)?
        .ok_or_else(|| AppError::not_found("Customer not found"))?;
    let (from, to) = period(f, today)?;
    let (opening, entries) = ledger_lines(tx, cid, &from.format(), &to.format())?;
    let (mut debit_sum, mut credit_sum) = (0i64, 0i64);
    let mut lines = vec![
        Line::new("opening")
            .put("kind", text("OPENING_BALANCE"))
            .put("balance", ReportValue::Int(opening)),
    ];
    let mut running = opening;
    for l in entries {
        debit_sum += l.debit;
        credit_sum += l.credit;
        running = l.running_balance;
        lines.push(
            Line::new(format!("e{}", l.entry_id))
                .put("date", text(&l.business_date))
                .put("kind", text(&l.doc_type))
                .put("doc_no", text(&l.doc_no))
                .put("debit", ReportValue::Int(l.debit))
                .put("credit", ReportValue::Int(l.credit))
                .put("balance", ReportValue::Int(l.running_balance)),
        );
    }
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col("kind", "report.col.type", "Type", ReportColumnType::Status),
        col(
            "doc_no",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "debit",
            "report.col.debit",
            "Debit",
            ReportColumnType::Money,
        ),
        col(
            "credit",
            "report.col.credit",
            "Credit",
            ReportColumnType::Money,
        ),
        col(
            "balance",
            "report.col.balance",
            "Balance",
            ReportColumnType::Money,
        ),
    ];
    let totals = BTreeMap::from([
        ("debit".to_string(), ReportValue::Int(debit_sum)),
        ("credit".to_string(), ReportValue::Int(credit_sum)),
        ("balance".to_string(), ReportValue::Int(running)),
    ]);
    let mut filters = vec![FilterLine {
        label_key: "report.filter.customer",
        label: "Customer",
        value: customer_label(&customer.code, &customer.name),
    }];
    filters.extend(period_lines(from, to));
    Ok(frame(
        actor,
        stamp,
        to,
        ReportId::CustomerStatement,
        "rep.name.customer_statement",
        "Customer statement",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// F18 receipts register: receipts in a period with the amount tendered, applied to
/// invoices, held on account and given as settlement discount. Totals are posted
/// receipts only; a reversed receipt is shown with its status.
fn receipts_register(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let rows =
        tx.reports()
            .receipts_between(Some(&from.format()), Some(&to.format()), f.customer_id)?;
    let (mut tender, mut allocated, mut on_account, mut discount) = (0i64, 0i64, 0i64, 0i64);
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        if r.status == "POSTED" {
            tender += r.tender_total;
            allocated += r.allocated_total;
            on_account += r.advance_amount;
            discount += r.settlement_discount;
        }
        lines.push(
            Line::new(format!("r{}", r.id))
                .put("date", text(&r.business_date))
                .put("number", text(&r.number))
                .put("customer", text(&r.customer_name))
                .put("status", text(&r.status))
                .put("tender", ReportValue::Int(r.tender_total))
                .put("allocated", ReportValue::Int(r.allocated_total))
                .put("on_account", ReportValue::Int(r.advance_amount))
                .put("discount", ReportValue::Int(r.settlement_discount))
                .drill("customers.card", &[("id", ReportValue::Int(r.customer_id))]),
        );
    }
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "number",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "customer",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        col(
            "tender",
            "report.col.tendered",
            "Tendered",
            ReportColumnType::Money,
        ),
        col(
            "allocated",
            "report.col.applied",
            "Applied to invoices",
            ReportColumnType::Money,
        ),
        col(
            "on_account",
            "report.col.onAccount",
            "On account",
            ReportColumnType::Money,
        ),
        col(
            "discount",
            "report.col.discount",
            "Settlement discount",
            ReportColumnType::Money,
        ),
    ];
    let totals = BTreeMap::from([
        ("tender".to_string(), ReportValue::Int(tender)),
        ("allocated".to_string(), ReportValue::Int(allocated)),
        ("on_account".to_string(), ReportValue::Int(on_account)),
        ("discount".to_string(), ReportValue::Int(discount)),
    ]);
    Ok(frame(
        actor,
        stamp,
        to,
        ReportId::ReceiptsRegister,
        "rep.name.receipts_register",
        "Receipts register",
        period_lines(from, to),
        cols,
        lines,
        totals,
    ))
}

/// F18 overdue follow-up: customers with an amount past its due date at a date, with
/// the oldest overdue item, the days overdue, the last receipt and the contact numbers.
/// Sorted by the most days overdue.
fn overdue_follow_up(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = as_of_of(f, today)?;
    let as_of_text = as_of.format();
    let today_text = today.format();
    let ageing = ageing_as_of(tx, &as_of_text, &today_text, AgeingBasis::Due)?;
    let mut rows: Vec<(i64, Line)> = Vec::new();
    let mut overdue_sum = 0i64;
    for row in &ageing.rows {
        if f.customer_id.is_some_and(|c| c != row.customer_id) {
            continue;
        }
        let overdue: i64 = row.columns.iter().skip(1).sum();
        if overdue <= 0 {
            continue;
        }
        let customer = tx.customers().get(row.customer_id)?;
        let mut oldest: Option<String> = None;
        let mut worst = 0i64;
        for e in tx.receivables().customer_entries(row.customer_id)? {
            if e.entry.business_date.as_str() > as_of_text.as_str() {
                continue;
            }
            let open = open_at(tx, &e, &as_of_text, &today_text)?;
            let Some(due) = e.entry.due_date.clone() else {
                continue;
            };
            if open <= 0 || due.as_str() >= as_of_text.as_str() {
                continue;
            }
            let days = rules::days_overdue(stored_date("due_date", &due)?, as_of);
            worst = worst.max(days);
            if oldest.as_ref().is_none_or(|o| due < *o) {
                oldest = Some(due);
            }
        }
        let last_receipt = tx
            .reports()
            .receipts_between(None, Some(&as_of_text), Some(row.customer_id))?
            .into_iter()
            .find(|r| r.status == "POSTED")
            .map(|r| r.business_date);
        overdue_sum += overdue;
        let line = Line::new(row.customer_id.to_string())
            .put(
                "customer",
                text(&customer_label(&row.customer_code, &row.customer_name)),
            )
            .put(
                "mobile",
                opt_text(customer.as_ref().and_then(|c| c.mobile.clone())),
            )
            .put("balance", ReportValue::Int(row.total))
            .put("overdue", ReportValue::Int(overdue))
            .put("oldest_due", opt_text(oldest.as_deref().map(dmy)))
            .put("days_overdue", ReportValue::Int(worst))
            .put("last_receipt", opt_text(last_receipt.as_deref().map(dmy)))
            .drill(
                "customers.card",
                &[("id", ReportValue::Int(row.customer_id))],
            );
        rows.push((worst, line));
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    let lines = rows.into_iter().map(|(_, l)| l).collect();
    let cols = vec![
        col(
            "customer",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col(
            "mobile",
            "report.col.mobile",
            "Mobile",
            ReportColumnType::Mono,
        ),
        col(
            "balance",
            "report.col.balance",
            "Balance",
            ReportColumnType::Money,
        ),
        col(
            "overdue",
            "report.col.overdue",
            "Overdue",
            ReportColumnType::Money,
        ),
        col(
            "oldest_due",
            "report.col.oldestDue",
            "Oldest due",
            ReportColumnType::Date,
        ),
        col(
            "days_overdue",
            "report.col.daysOverdue",
            "Days overdue",
            ReportColumnType::Int,
        ),
        col(
            "last_receipt",
            "report.col.lastReceipt",
            "Last receipt",
            ReportColumnType::Date,
        ),
    ];
    let totals = BTreeMap::from([("overdue".to_string(), ReportValue::Int(overdue_sum))]);
    Ok(frame(
        actor,
        stamp,
        as_of,
        ReportId::OverdueFollowUp,
        "rep.name.overdue_follow_up",
        "Overdue follow-up",
        vec![FilterLine {
            label_key: "report.filter.asOf",
            label: "As of",
            value: dmy(&as_of_text),
        }],
        cols,
        lines,
        totals,
    ))
}

/// The cheque filter of the post-dated register: `ALL`, `DUE_TODAY`, `OVERDUE` or
/// `NEXT_7_DAYS` (the next seven days after today).
fn due_matches(state: &str, due: DateYmd, today: DateYmd) -> AppResult<bool> {
    let next = today
        .add_days(7)
        .ok_or_else(|| AppError::internal("date out of range"))?;
    Ok(match state {
        "DUE_TODAY" => due == today,
        "OVERDUE" => due < today,
        "NEXT_7_DAYS" => due > today && due <= next,
        _ => true,
    })
}

/// F18 post-dated cheques register (F11): customer cheques held and not yet deposited,
/// filtered by due state. Totals are the face value of the cheques listed.
fn postdated(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let state = f.cheque_state.clone().unwrap_or_else(|| "ALL".to_string());
    let mut total = 0i64;
    let mut lines = Vec::new();
    for rec in cheques(tx, "IN", f.customer_id, None)? {
        if !status_of(&rec)?.is_held() {
            continue;
        }
        let due = stored_date("cheque_date", &rec.cheque_date)?;
        if !due_matches(&state, due, today)? {
            continue;
        }
        total += rec.amount;
        lines.push(cheque_line(&rec, due, today)?);
    }
    let cols = vec![
        col(
            "cheque_no",
            "report.col.chequeNo",
            "Cheque no.",
            ReportColumnType::Mono,
        ),
        col(
            "cheque_date",
            "report.col.chequeDate",
            "Cheque date",
            ReportColumnType::Date,
        ),
        col(
            "customer",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col("bank", "report.col.bank", "Bank", ReportColumnType::Text),
        col(
            "amount",
            "report.col.amount",
            "Amount",
            ReportColumnType::Money,
        ),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        col(
            "days_late",
            "report.col.daysLate",
            "Days overdue",
            ReportColumnType::Int,
        ),
    ];
    let totals = BTreeMap::from([("amount".to_string(), ReportValue::Int(total))]);
    Ok(frame(
        actor,
        stamp,
        today,
        ReportId::PostdatedChequesRegister,
        "rep.name.postdated_cheques_register",
        "Post-dated cheques register",
        vec![FilterLine {
            label_key: "report.filter.chequeState",
            label: "Due state",
            value: state,
        }],
        cols,
        lines,
        totals,
    ))
}

/// F18 deposited and returned cheques: customer cheques that were deposited, returned or
/// cleared, by cheque date in the period, with the return reason where there is one.
fn deposited_returned(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let state = f.cheque_state.clone().unwrap_or_else(|| "ALL".to_string());
    let mut total = 0i64;
    let mut lines = Vec::new();
    for rec in cheques(tx, "IN", f.customer_id, None)? {
        let wanted = match state.as_str() {
            "DEPOSITED" => rec.status == "DEPOSITED",
            "RETURNED" => rec.status == "RETURNED",
            "CLEARED" => rec.status == "CLEARED",
            _ => matches!(rec.status.as_str(), "DEPOSITED" | "RETURNED" | "CLEARED"),
        };
        if !wanted || rec.cheque_date < from.format() || rec.cheque_date > to.format() {
            continue;
        }
        total += rec.amount;
        let due = stored_date("cheque_date", &rec.cheque_date)?;
        lines.push(
            cheque_line(&rec, due, today)?
                .put("cleared", opt_text(rec.cleared_date.as_deref().map(dmy)))
                .put("return_reason", opt_text(rec.return_reason.clone())),
        );
    }
    let cols = vec![
        col(
            "cheque_no",
            "report.col.chequeNo",
            "Cheque no.",
            ReportColumnType::Mono,
        ),
        col(
            "cheque_date",
            "report.col.chequeDate",
            "Cheque date",
            ReportColumnType::Date,
        ),
        col(
            "customer",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col("bank", "report.col.bank", "Bank", ReportColumnType::Text),
        col(
            "amount",
            "report.col.amount",
            "Amount",
            ReportColumnType::Money,
        ),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        col(
            "cleared",
            "report.col.cleared",
            "Cleared on",
            ReportColumnType::Date,
        ),
        col(
            "return_reason",
            "report.col.returnReason",
            "Return reason",
            ReportColumnType::Text,
        ),
    ];
    let totals = BTreeMap::from([("amount".to_string(), ReportValue::Int(total))]);
    Ok(frame(
        actor,
        stamp,
        to,
        ReportId::DepositedReturnedCheques,
        "rep.name.deposited_returned_cheques",
        "Deposited and returned cheques",
        {
            let mut l = period_lines(from, to);
            l.push(FilterLine {
                label_key: "report.filter.chequeState",
                label: "Status",
                value: state,
            });
            l
        },
        cols,
        lines,
        totals,
    ))
}

/// One cheque row: number, date, party, bank, amount, status and days overdue.
fn cheque_line(rec: &ChequeRecord, due: DateYmd, today: DateYmd) -> AppResult<Line> {
    let days_late = if due < today {
        ReportValue::Int(rules::days_overdue(due, today))
    } else {
        ReportValue::Null
    };
    let mut line = Line::new(format!("q{}", rec.id))
        .put("cheque_no", text(&rec.cheque_no))
        .put("cheque_date", text(&rec.cheque_date))
        .put(
            "customer",
            opt_text(rec.customer_name.clone().or_else(|| rec.payee.clone())),
        )
        .put(
            "bank",
            text(format!("{} {}", rec.bank_name, rec.branch).trim()),
        )
        .put("amount", ReportValue::Int(rec.amount))
        .put("status", text(&rec.status))
        .put("days_late", days_late);
    if let Some(c) = rec.customer_id {
        line = line.drill("customers.card", &[("id", ReportValue::Int(c))]);
    }
    Ok(line)
}

/// Cheques in one direction for a party, with an optional date range on the cheque date.
pub(super) fn cheques(
    tx: &dyn Tx,
    direction: &str,
    customer_id: Option<i64>,
    supplier_id: Option<i64>,
) -> AppResult<Vec<ChequeRecord>> {
    tx.cheques().search_cheques(&ChequeSearch {
        direction: Some(direction.to_string()),
        status: None,
        customer_id,
        supplier_id,
        bank_account_id: None,
        deposit_id: None,
        cheque_no: None,
        limit: 1_000_000,
    })
}

/// The shared frame: the export flag and the file date come from the run.
#[allow(clippy::too_many_arguments)]
fn frame(
    actor: &Actor,
    stamp: &Stamp,
    file_date: DateYmd,
    report: ReportId,
    title_key: &'static str,
    title: &'static str,
    filters: Vec<FilterLine>,
    cols: Vec<super::Col>,
    lines: Vec<Line>,
    totals: BTreeMap<String, ReportValue>,
) -> Built {
    Frame {
        report,
        title_key,
        title,
        stamp,
        can_export: actor.allows(REPORTS_EXPORT),
        file_date: file_date.format(),
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals,
    }
    .finish()
}
