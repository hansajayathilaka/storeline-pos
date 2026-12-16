//! F18 supplier reports (catalogue §4, Suppliers; F12): supplier balances, overdue
//! balances, outstanding invoices, ageing, supplier statement, payments register,
//! payment proposal and issued cheques.
//!
//! The balances and ageing use the F12 payables rules, so each report ties to the
//! payables control (IC-4): the balances sum to the control account, and the ageing
//! buckets of a supplier add up to its balance.

use std::collections::BTreeMap;

use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportValue};
use sl_domain::date::DateYmd;
use sl_domain::payables::{AgeBucket, age_bucket};
use sl_domain::receivables::days_overdue;

use super::{
    Built, FilterLine, Frame, Line, Stamp, col, dmy, needs_choice, opt_text, period, period_lines,
    text,
};
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::ledger::parse_date;
use crate::payables::{item_status, open_of, stored_date, supplier_name};
use crate::ports::{ApEntryRow, Tx};

/// Builds one supplier report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::SupplierBalances => supplier_balances(tx, actor, f, today, stamp),
        ReportId::SupplierOverdue => supplier_overdue(tx, actor, f, today, stamp),
        ReportId::SupplierOutstandingInvoices => outstanding(tx, actor, f, today, stamp),
        ReportId::SupplierAgeing => supplier_ageing(tx, actor, f, today, stamp),
        ReportId::SupplierStatement => supplier_statement(tx, actor, f, today, stamp),
        ReportId::PaymentsRegister => payments_register(tx, actor, f, today, stamp),
        ReportId::PaymentProposal => payment_proposal(tx, actor, f, today, stamp),
        ReportId::IssuedCheques => issued_cheques(tx, actor, f, today, stamp),
        _ => Err(AppError::internal("not a supplier report")),
    }
}

/// The owed items of the filter (one supplier, or every supplier) that are open at a date.
fn open_items_at(tx: &dyn Tx, f: &ReportFilters, as_of: &str) -> AppResult<Vec<ApEntryRow>> {
    let items = match f.supplier_id {
        Some(s) => tx.payables().supplier_items(s)?,
        None => tx.payables().all_open_items()?,
    };
    Ok(items
        .into_iter()
        .filter(|i| i.business_date.as_str() <= as_of && open_of(i) != 0)
        .collect())
}

/// F18 supplier balances: what is owed to each supplier now (positive = owed). Totals
/// equal the payables control account (IC-4).
fn supplier_balances(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let mut total = 0i64;
    let mut rows: Vec<(String, Line)> = Vec::new();
    for s in tx.payables().suppliers_with_items()? {
        if f.supplier_id.is_some_and(|id| id != s) {
            continue;
        }
        let balance = tx.payables().supplier_balance(s)?;
        if balance == 0 {
            continue;
        }
        total += balance;
        let name = supplier_name(tx, s)?;
        rows.push((
            name.clone(),
            Line::new(s.to_string())
                .put("supplier", text(&name))
                .put("balance", ReportValue::Int(balance)),
        ));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let lines = rows.into_iter().map(|(_, l)| l).collect();
    let cols = vec![
        col(
            "supplier",
            "report.col.supplier",
            "Supplier",
            ReportColumnType::Text,
        ),
        col(
            "balance",
            "report.col.balance",
            "Balance",
            ReportColumnType::Money,
        ),
    ];
    let totals = BTreeMap::from([("balance".to_string(), ReportValue::Int(total))]);
    let filters = vec![FilterLine {
        label_key: "report.filter.control",
        label: "Payables control",
        value: crate::purchasing::money_text(tx.payables().ap_control_balance()?),
    }];
    Ok(frame(
        actor,
        stamp,
        today,
        ReportId::SupplierBalances,
        "rep.name.supplier_balances",
        "Supplier balances",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// F18 overdue supplier balances at a date: suppliers with owed items past their due
/// date, with the overdue amount, the oldest due date and the days overdue.
fn supplier_overdue(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = match &f.as_of {
        Some(d) => parse_date("as_of", d)?,
        None => today,
    };
    let mut overdue_total = 0i64;
    let mut rows: Vec<(i64, Line)> = Vec::new();
    for s in tx.payables().suppliers_with_items()? {
        if f.supplier_id.is_some_and(|id| id != s) {
            continue;
        }
        let mut overdue = 0i64;
        let mut oldest: Option<String> = None;
        let mut worst = 0i64;
        for i in tx.payables().supplier_items(s)? {
            if i.business_date.as_str() > as_of.format().as_str() {
                continue;
            }
            let open = open_of(&i);
            let Some(due_text) = i.due_date.clone() else {
                continue;
            };
            let due = stored_date(&due_text)?;
            if open <= 0 || i.amount <= 0 || due >= as_of {
                continue;
            }
            overdue += open;
            let days = days_overdue(due, as_of);
            worst = worst.max(days);
            if oldest.as_ref().is_none_or(|o| due_text < *o) {
                oldest = Some(due_text);
            }
        }
        if overdue == 0 {
            continue;
        }
        overdue_total += overdue;
        rows.push((
            worst,
            Line::new(s.to_string())
                .put("supplier", text(&supplier_name(tx, s)?))
                .put(
                    "balance",
                    ReportValue::Int(tx.payables().supplier_balance(s)?),
                )
                .put("overdue", ReportValue::Int(overdue))
                .put("oldest_due", opt_text(oldest.as_deref().map(dmy)))
                .put("days_overdue", ReportValue::Int(worst)),
        ));
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    let lines = rows.into_iter().map(|(_, l)| l).collect();
    let cols = vec![
        col(
            "supplier",
            "report.col.supplier",
            "Supplier",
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
    ];
    let totals = BTreeMap::from([("overdue".to_string(), ReportValue::Int(overdue_total))]);
    Ok(frame(
        actor,
        stamp,
        as_of,
        ReportId::SupplierOverdue,
        "rep.name.supplier_overdue",
        "Supplier overdue balances",
        vec![FilterLine {
            label_key: "report.filter.asOf",
            label: "As of",
            value: dmy(&as_of.format()),
        }],
        cols,
        lines,
        totals,
    ))
}

/// F18 outstanding supplier invoices as of a date: each owed item with its open amount,
/// the due date and the supplier's invoice number.
fn outstanding(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = match &f.as_of {
        Some(d) => parse_date("as_of", d)?,
        None => today,
    };
    let mut open_total = 0i64;
    let mut lines = Vec::new();
    for i in open_items_at(tx, f, &as_of.format())? {
        if i.amount <= 0 {
            continue;
        }
        let open = open_of(&i);
        open_total += open;
        lines.push(
            Line::new(format!("i{}", i.id))
                .put("date", text(&i.business_date))
                .put("due", opt_text(i.due_date.as_deref().map(dmy)))
                .put("supplier", text(&supplier_name(tx, i.supplier_id)?))
                .put("doc_no", text(&i.doc_no))
                .put("supplier_invoice", opt_text(i.supplier_invoice_no.clone()))
                .put("amount", ReportValue::Int(i.amount))
                .put("open", ReportValue::Int(open))
                .put("status", text(item_status(i.amount, open))),
        );
    }
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col("due", "report.col.due", "Due", ReportColumnType::Date),
        col(
            "supplier",
            "report.col.supplier",
            "Supplier",
            ReportColumnType::Text,
        ),
        col(
            "doc_no",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "supplier_invoice",
            "report.col.supplierInvoice",
            "Supplier invoice",
            ReportColumnType::Mono,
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
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
    ];
    let totals = BTreeMap::from([("open".to_string(), ReportValue::Int(open_total))]);
    Ok(frame(
        actor,
        stamp,
        as_of,
        ReportId::SupplierOutstandingInvoices,
        "rep.name.supplier_outstanding_invoices",
        "Outstanding supplier invoices",
        vec![FilterLine {
            label_key: "report.filter.asOf",
            label: "As of",
            value: dmy(&as_of.format()),
        }],
        cols,
        lines,
        totals,
    ))
}

/// The bucket labels of the supplier ageing (F12): not due, then days past due.
const AGEING_LABELS: [(&str, &str); 5] = [
    ("report.col.ageNotDue", "Not due"),
    ("report.col.age1To30", "1–30 days"),
    ("report.col.age31To60", "31–60 days"),
    ("report.col.age61To90", "61–90 days"),
    ("report.col.ageOver90", "Over 90 days"),
];

/// F18 supplier ageing (F12): each supplier's open owed items by days past due, in five
/// buckets. A settling item or an advance is in "not due", so each row adds up to its
/// balance and the totals tie to the payables control (IC-4).
fn supplier_ageing(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let as_of = match &f.as_of {
        Some(d) => parse_date("as_of", d)?,
        None => today,
    };
    let mut totals = vec![0i64; AGEING_LABELS.len()];
    let mut lines = Vec::new();
    for s in tx.payables().suppliers_with_items()? {
        if f.supplier_id.is_some_and(|id| id != s) {
            continue;
        }
        let mut buckets = vec![0i64; AGEING_LABELS.len()];
        for i in tx.payables().supplier_items(s)? {
            if i.business_date.as_str() > as_of.format().as_str() {
                continue;
            }
            let open = open_of(&i);
            if open == 0 {
                continue;
            }
            let bucket = match (i.amount > 0, i.due_date.as_deref()) {
                (true, Some(due)) => age_bucket(stored_date(due)?, as_of),
                _ => AgeBucket::NotDue,
            };
            buckets[bucket.index()] += open;
        }
        let total: i64 = buckets.iter().sum();
        if total == 0 {
            continue;
        }
        let mut line = Line::new(s.to_string())
            .put("supplier", text(&supplier_name(tx, s)?))
            .put("total", ReportValue::Int(total));
        for (i, v) in buckets.iter().enumerate() {
            totals[i] += v;
            line = line.put(&format!("bucket_{i}"), ReportValue::Int(*v));
        }
        lines.push(line);
    }
    let mut cols = vec![col(
        "supplier",
        "report.col.supplier",
        "Supplier",
        ReportColumnType::Text,
    )];
    let mut totals_map = BTreeMap::new();
    for (i, (key, label)) in AGEING_LABELS.iter().enumerate() {
        cols.push(col(
            &format!("bucket_{i}"),
            key,
            label,
            ReportColumnType::Money,
        ));
        totals_map.insert(format!("bucket_{i}"), ReportValue::Int(totals[i]));
    }
    cols.push(col(
        "total",
        "report.col.total",
        "Total",
        ReportColumnType::Money,
    ));
    totals_map.insert("total".to_string(), ReportValue::Int(totals.iter().sum()));
    Ok(frame(
        actor,
        stamp,
        as_of,
        ReportId::SupplierAgeing,
        "rep.name.supplier_ageing",
        "Supplier ageing",
        vec![FilterLine {
            label_key: "report.filter.asOf",
            label: "As of",
            value: dmy(&as_of.format()),
        }],
        cols,
        lines,
        totals_map,
    ))
}

/// F18 supplier statement (F12): the opening balance, each item in the period with the
/// amount owed and paid and the running balance, and the closing balance. Needs a supplier.
fn supplier_statement(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let Some(sid) = f.supplier_id else {
        return Ok(needs_choice(
            actor,
            stamp,
            today,
            ReportId::SupplierStatement,
            ("rep.name.supplier_statement", "Supplier statement"),
            (
                "suppliers",
                super::supplier_options(tx)?
                    .iter()
                    .map(|(_, _, o)| o.clone())
                    .collect(),
            ),
            vec![
                col("date", "report.col.date", "Date", ReportColumnType::Date),
                col("kind", "report.col.type", "Type", ReportColumnType::Status),
                col(
                    "doc_no",
                    "report.col.number",
                    "Number",
                    ReportColumnType::Mono,
                ),
                col("owed", "report.col.owed", "Owed", ReportColumnType::Money),
                col("paid", "report.col.paid", "Paid", ReportColumnType::Money),
                col(
                    "balance",
                    "report.col.balance",
                    "Balance",
                    ReportColumnType::Money,
                ),
            ],
            vec![FilterLine {
                label_key: "report.filter.supplier",
                label: "Supplier",
                value: "Choose a supplier".to_string(),
            }],
        ));
    };
    let name = supplier_name(tx, sid)?;
    let (from, to) = period(f, today)?;
    let (from_s, to_s) = (from.format(), to.format());
    let mut items = tx.payables().supplier_items(sid)?;
    items.sort_by(|a, b| (a.business_date.as_str(), a.id).cmp(&(b.business_date.as_str(), b.id)));
    let opening: i64 = items
        .iter()
        .filter(|i| i.business_date < from_s)
        .map(|i| i.amount)
        .sum();
    let mut running = opening;
    let (mut owed_sum, mut paid_sum) = (0i64, 0i64);
    let mut lines = vec![
        Line::new("opening")
            .put("kind", text("OPENING_BALANCE"))
            .put("balance", ReportValue::Int(opening)),
    ];
    for i in items
        .iter()
        .filter(|i| i.business_date >= from_s && i.business_date <= to_s)
    {
        running += i.amount;
        let owed = i.amount.max(0);
        let paid = (-i.amount).max(0);
        owed_sum += owed;
        paid_sum += paid;
        lines.push(
            Line::new(format!("i{}", i.id))
                .put("date", text(&i.business_date))
                .put("kind", text(&i.doc_type))
                .put("doc_no", text(&i.doc_no))
                .put("supplier_invoice", opt_text(i.supplier_invoice_no.clone()))
                .put("owed", ReportValue::Int(owed))
                .put("paid", ReportValue::Int(paid))
                .put("balance", ReportValue::Int(running)),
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
            "supplier_invoice",
            "report.col.supplierInvoice",
            "Supplier invoice",
            ReportColumnType::Mono,
        ),
        col("owed", "report.col.owed", "Owed", ReportColumnType::Money),
        col("paid", "report.col.paid", "Paid", ReportColumnType::Money),
        col(
            "balance",
            "report.col.balance",
            "Balance",
            ReportColumnType::Money,
        ),
    ];
    let totals = BTreeMap::from([
        ("owed".to_string(), ReportValue::Int(owed_sum)),
        ("paid".to_string(), ReportValue::Int(paid_sum)),
        ("balance".to_string(), ReportValue::Int(running)),
    ]);
    let mut filters = vec![FilterLine {
        label_key: "report.filter.supplier",
        label: "Supplier",
        value: name,
    }];
    filters.extend(period_lines(from, to));
    Ok(frame(
        actor,
        stamp,
        to,
        ReportId::SupplierStatement,
        "rep.name.supplier_statement",
        "Supplier statement",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// F18 payments register (F12): supplier payments in a period with the amount, the part
/// settled against owed items, and the advance held. Totals are posted payments only.
fn payments_register(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let rows =
        tx.reports()
            .payments_between(Some(&from.format()), Some(&to.format()), f.supplier_id)?;
    let (mut amount, mut allocated, mut advance) = (0i64, 0i64, 0i64);
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        if r.status == "POSTED" {
            amount += r.amount;
            allocated += r.allocated_total;
            advance += r.advance_amount;
        }
        lines.push(
            Line::new(format!("p{}", r.id))
                .put("date", text(&r.business_date))
                .put("number", text(&r.number))
                .put("supplier", text(&r.supplier_name))
                .put("method", text(&r.method))
                .put("status", text(&r.status))
                .put("amount", ReportValue::Int(r.amount))
                .put("allocated", ReportValue::Int(r.allocated_total))
                .put("advance", ReportValue::Int(r.advance_amount))
                .drill("suppliers.card", &[("id", ReportValue::Int(r.supplier_id))]),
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
            "supplier",
            "report.col.supplier",
            "Supplier",
            ReportColumnType::Text,
        ),
        col(
            "method",
            "report.col.method",
            "Method",
            ReportColumnType::Status,
        ),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        col(
            "amount",
            "report.col.amount",
            "Amount",
            ReportColumnType::Money,
        ),
        col(
            "allocated",
            "report.col.applied",
            "Applied to bills",
            ReportColumnType::Money,
        ),
        col(
            "advance",
            "report.col.advance",
            "Advance",
            ReportColumnType::Money,
        ),
    ];
    let totals = BTreeMap::from([
        ("amount".to_string(), ReportValue::Int(amount)),
        ("allocated".to_string(), ReportValue::Int(allocated)),
        ("advance".to_string(), ReportValue::Int(advance)),
    ]);
    let mut filters = period_lines(from, to);
    if let Some(s) = f.supplier_id {
        filters.push(FilterLine {
            label_key: "report.filter.supplier",
            label: "Supplier",
            value: supplier_name(tx, s)?,
        });
    }
    Ok(frame(
        actor,
        stamp,
        to,
        ReportId::PaymentsRegister,
        "rep.name.payments_register",
        "Payments register",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// F18 payment proposal (F12-FR-024): owed items due on or before a date, oldest due
/// first, each proposed for its whole open amount. The date is the filter `as_of`
/// (default today).
fn payment_proposal(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let due_by = match &f.as_of {
        Some(d) => parse_date("as_of", d)?,
        None => today,
    };
    let mut proposed_total = 0i64;
    let mut due_items: Vec<(String, ApEntryRow, i64)> = Vec::new();
    for i in open_items_at(tx, f, &due_by.format())? {
        if i.amount <= 0 {
            continue;
        }
        let due = i
            .due_date
            .clone()
            .unwrap_or_else(|| i.business_date.clone());
        if due.as_str() > due_by.format().as_str() {
            continue;
        }
        let open = open_of(&i);
        due_items.push((due, i, open));
    }
    due_items.sort_by(|a, b| (a.0.as_str(), a.1.id).cmp(&(b.0.as_str(), b.1.id)));
    let mut lines = Vec::with_capacity(due_items.len());
    for (due, i, open) in due_items {
        proposed_total += open;
        lines.push(
            Line::new(format!("i{}", i.id))
                .put("due", text(&due))
                .put("supplier", text(&supplier_name(tx, i.supplier_id)?))
                .put("doc_no", text(&i.doc_no))
                .put("supplier_invoice", opt_text(i.supplier_invoice_no.clone()))
                .put("open", ReportValue::Int(open))
                .put("proposed", ReportValue::Int(open)),
        );
    }
    let cols = vec![
        col("due", "report.col.due", "Due", ReportColumnType::Date),
        col(
            "supplier",
            "report.col.supplier",
            "Supplier",
            ReportColumnType::Text,
        ),
        col(
            "doc_no",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col(
            "supplier_invoice",
            "report.col.supplierInvoice",
            "Supplier invoice",
            ReportColumnType::Mono,
        ),
        col(
            "open",
            "report.col.openAmount",
            "Open amount",
            ReportColumnType::Money,
        ),
        col(
            "proposed",
            "report.col.proposed",
            "Proposed",
            ReportColumnType::Money,
        ),
    ];
    let totals = BTreeMap::from([("proposed".to_string(), ReportValue::Int(proposed_total))]);
    Ok(frame(
        actor,
        stamp,
        due_by,
        ReportId::PaymentProposal,
        "rep.name.payment_proposal",
        "Payment proposal",
        vec![FilterLine {
            label_key: "report.filter.dueBy",
            label: "Due by",
            value: dmy(&due_by.format()),
        }],
        cols,
        lines,
        totals,
    ))
}

/// F18 issued cheques (F11): cheques written to suppliers in a period by status
/// (`ALL`, `ISSUED`, `CLEARED`, `RETURNED`, `CANCELLED`, `CLOSED`).
fn issued_cheques(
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
    for rec in super::customers::cheques(tx, "OUT", None, f.supplier_id)? {
        if (state != "ALL" && rec.status != state)
            || rec.cheque_date < from.format()
            || rec.cheque_date > to.format()
        {
            continue;
        }
        total += rec.amount;
        let mut line = Line::new(format!("q{}", rec.id))
            .put("cheque_no", text(&rec.cheque_no))
            .put("cheque_date", text(&rec.cheque_date))
            .put(
                "supplier",
                opt_text(rec.supplier_name.clone().or_else(|| rec.payee.clone())),
            )
            .put(
                "bank",
                text(format!("{} {}", rec.bank_name, rec.branch).trim()),
            )
            .put("amount", ReportValue::Int(rec.amount))
            .put("status", text(&rec.status))
            .put("cleared", opt_text(rec.cleared_date.as_deref().map(dmy)))
            .put("return_reason", opt_text(rec.return_reason.clone()));
        if let Some(s) = rec.supplier_id {
            line = line.drill("suppliers.card", &[("id", ReportValue::Int(s))]);
        }
        lines.push(line);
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
            "supplier",
            "report.col.supplier",
            "Supplier",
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
    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.chequeState",
        label: "Status",
        value: state,
    });
    Ok(frame(
        actor,
        stamp,
        to,
        ReportId::IssuedCheques,
        "rep.name.issued_cheques",
        "Issued cheques",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// The shared frame of the supplier reports: the export flag and file date come from the run.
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
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: file_date.format(),
        filters,
        options: BTreeMap::new(),
        cols,
        lines,
        totals,
    }
    .finish()
}
