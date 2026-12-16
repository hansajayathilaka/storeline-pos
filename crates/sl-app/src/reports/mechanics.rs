//! F18 mechanic reports (catalogue §4, Mechanics; F15): commission statement, commission
//! summary and sales by mechanic.
//!
//! The statement and the summary are the F15 rows (`commission::statement` and
//! `commission::summary`), so they tie to the F15 screens. Sales by mechanic is net of
//! posted returns; its cost and gross profit columns need `items.view_cost`.

use std::collections::BTreeMap;

use sl_contract::commission::{CommissionStatementRequest, CommissionSummaryRequest};
use sl_contract::permissions::{ITEMS_VIEW_COST, REPORTS_EXPORT};
use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportValue};
use sl_domain::date::DateYmd;

use super::{
    Built, FilterLine, Frame, Line, Stamp, col, dmy, mechanic_options, needs_choice, opt_text,
    period, period_lines, text,
};
use crate::commission::{statement, summary};
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::ports::Tx;

/// Builds one mechanic report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::CommissionStatement => commission_statement(tx, actor, f, today, stamp),
        ReportId::CommissionSummary => commission_summary(tx, actor, f, today, stamp),
        ReportId::SalesByMechanic => sales_by_mechanic(tx, actor, f, today, stamp),
        _ => Err(AppError::internal("not a mechanic report")),
    }
}

/// F18 commission statement (F15-FR-031): one mechanic's commission entries with the
/// base, the commission, the rate, the status and the payment date; the totals are the
/// statement totals. Needs a mechanic; the dates are optional.
fn commission_statement(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let Some(mechanic_id) = f.mechanic_id else {
        return Ok(needs_choice(
            actor,
            stamp,
            today,
            ReportId::CommissionStatement,
            ("rep.name.commission_statement", "Commission statement"),
            ("mechanics", mechanic_options(tx)?),
            vec![
                col("date", "report.col.date", "Date", ReportColumnType::Date),
                col(
                    "doc_no",
                    "report.col.number",
                    "Number",
                    ReportColumnType::Mono,
                ),
                col("kind", "report.col.type", "Type", ReportColumnType::Status),
                col(
                    "base",
                    "report.col.baseAmount",
                    "Base",
                    ReportColumnType::Money,
                ),
                col(
                    "commission",
                    "report.col.commission",
                    "Commission",
                    ReportColumnType::Money,
                ),
            ],
            vec![FilterLine {
                label_key: "report.filter.mechanic",
                label: "Mechanic",
                value: "Choose a mechanic".to_string(),
            }],
        ));
    };
    let st = statement(
        tx,
        &CommissionStatementRequest {
            mechanic_id,
            from: f.from.clone(),
            to: f.to.clone(),
        },
    )?;
    let lines = st
        .lines
        .iter()
        .map(|l| {
            let e = &l.entry;
            Line::new(format!("e{}", e.id))
                .put("date", text(&e.business_date))
                .put("doc_no", text(&e.doc_no))
                .put("kind", text(&e.kind))
                .put("base", ReportValue::Int(e.base_amount))
                .put("commission", ReportValue::Int(e.amount))
                .put("rate", ReportValue::Int(l.rate_bp))
                .put("status", text(&e.status))
                .put(
                    "paid_on",
                    opt_text(e.paid_at.as_deref().map(|p| dmy(p.get(0..10).unwrap_or(p)))),
                )
        })
        .collect();
    let cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "doc_no",
            "report.col.number",
            "Number",
            ReportColumnType::Mono,
        ),
        col("kind", "report.col.type", "Type", ReportColumnType::Status),
        col(
            "base",
            "report.col.baseAmount",
            "Base",
            ReportColumnType::Money,
        ),
        col(
            "commission",
            "report.col.commission",
            "Commission",
            ReportColumnType::Money,
        ),
        col("rate", "report.col.rate", "Rate %", ReportColumnType::Pct),
        col(
            "status",
            "report.col.status",
            "Status",
            ReportColumnType::Status,
        ),
        col(
            "paid_on",
            "report.col.paidOn",
            "Paid on",
            ReportColumnType::Date,
        ),
    ];
    let totals = BTreeMap::from([
        ("base".to_string(), ReportValue::Int(st.base_total)),
        (
            "commission".to_string(),
            ReportValue::Int(st.commission_total),
        ),
    ]);
    let filters = vec![
        FilterLine {
            label_key: "report.filter.mechanic",
            label: "Mechanic",
            value: format!("{} · {}", st.mechanic.code, st.mechanic.name),
        },
        FilterLine {
            label_key: "report.filter.period",
            label: "Period",
            value: span_text(f.from.as_deref(), f.to.as_deref()),
        },
        FilterLine {
            label_key: "report.filter.balanceDue",
            label: "Balance due",
            value: crate::purchasing::money_text(st.balance_due),
        },
        FilterLine {
            label_key: "report.filter.paid",
            label: "Paid",
            value: crate::purchasing::money_text(st.paid_total),
        },
    ];
    let file_date =
        f.to.as_deref()
            .and_then(|d| DateYmd::parse(d).ok())
            .unwrap_or(today);
    Ok(frame(
        actor,
        stamp,
        file_date,
        ReportId::CommissionStatement,
        "rep.name.commission_statement",
        "Commission statement",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// F18 commission summary (F15-FR-032): per mechanic, the sales attributed, the
/// commission earned, paid and outstanding (as of today), with the totals.
fn commission_summary(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let s = summary(
        tx,
        &CommissionSummaryRequest {
            from: f.from.clone(),
            to: f.to.clone(),
        },
    )?;
    let lines = s
        .rows
        .iter()
        .map(|r| {
            Line::new(r.mechanic_id.to_string())
                .put("code", text(&r.mechanic_code))
                .put("name", text(&r.mechanic_name))
                .put("sales", ReportValue::Int(r.sales_attributed))
                .put("earned", ReportValue::Int(r.earned))
                .put("paid", ReportValue::Int(r.paid))
                .put("outstanding", ReportValue::Int(r.outstanding))
                .drill("mechanics.card", &[("id", ReportValue::Int(r.mechanic_id))])
        })
        .collect();
    let cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "name",
            "report.col.mechanic",
            "Mechanic",
            ReportColumnType::Text,
        ),
        col(
            "sales",
            "report.col.salesAttributed",
            "Sales",
            ReportColumnType::Money,
        ),
        col(
            "earned",
            "report.col.earned",
            "Earned",
            ReportColumnType::Money,
        ),
        col("paid", "report.col.paid", "Paid", ReportColumnType::Money),
        col(
            "outstanding",
            "report.col.outstanding",
            "Outstanding",
            ReportColumnType::Money,
        ),
    ];
    let totals = BTreeMap::from([
        (
            "sales".to_string(),
            ReportValue::Int(s.total.sales_attributed),
        ),
        ("earned".to_string(), ReportValue::Int(s.total.earned)),
        ("paid".to_string(), ReportValue::Int(s.total.paid)),
        (
            "outstanding".to_string(),
            ReportValue::Int(s.total.outstanding),
        ),
    ]);
    let filters = vec![FilterLine {
        label_key: "report.filter.period",
        label: "Period",
        value: span_text(f.from.as_deref(), f.to.as_deref()),
    }];
    Ok(frame(
        actor,
        stamp,
        today,
        ReportId::CommissionSummary,
        "rep.name.commission_summary",
        "Commission summary",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// F18 sales by mechanic: net sales of the invoices each mechanic attended, with the
/// invoice count. Cost and gross profit (and the margin) need `items.view_cost`.
fn sales_by_mechanic(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let rows = tx
        .reports()
        .sales_by_mechanic(Some(&from.format()), Some(&to.format()))?;
    let (mut invoices_sum, mut sales_sum, mut cost_sum) = (0i64, 0i64, 0i64);
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        invoices_sum += r.invoices;
        sales_sum += r.amount;
        cost_sum += r.cost;
        let mut line = Line::new(
            r.mechanic_id
                .map_or("none".to_string(), |id| id.to_string()),
        )
        .put("mechanic", opt_text(r.mechanic_name.clone()))
        .put("invoices", ReportValue::Int(r.invoices))
        .put("sales", ReportValue::Int(r.amount));
        if show_cost {
            let gp = r.amount - r.cost;
            line = line
                .put("cost", ReportValue::Int(r.cost))
                .put("gross_profit", ReportValue::Int(gp))
                .put(
                    "margin",
                    ReportValue::Int(if r.amount == 0 {
                        0
                    } else {
                        gp * 10_000 / r.amount
                    }),
                );
        }
        if let Some(id) = r.mechanic_id {
            line = line.drill("mechanics.card", &[("id", ReportValue::Int(id))]);
        }
        lines.push(line);
    }
    let mut cols = vec![
        col(
            "mechanic",
            "report.col.mechanic",
            "Mechanic",
            ReportColumnType::Text,
        ),
        col(
            "invoices",
            "report.col.invoices",
            "Invoices",
            ReportColumnType::Int,
        ),
        col(
            "sales",
            "report.col.netSales",
            "Net sales",
            ReportColumnType::Money,
        ),
    ];
    let mut totals = BTreeMap::from([
        ("invoices".to_string(), ReportValue::Int(invoices_sum)),
        ("sales".to_string(), ReportValue::Int(sales_sum)),
    ]);
    if show_cost {
        cols.push(col(
            "cost",
            "report.col.cost",
            "Cost",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "gross_profit",
            "report.col.grossProfit",
            "Gross profit",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "margin",
            "report.col.gpPct",
            "GP %",
            ReportColumnType::Pct,
        ));
        totals.insert("cost".to_string(), ReportValue::Int(cost_sum));
        totals.insert(
            "gross_profit".to_string(),
            ReportValue::Int(sales_sum - cost_sum),
        );
        totals.insert(
            "margin".to_string(),
            ReportValue::Int(if sales_sum == 0 {
                0
            } else {
                (sales_sum - cost_sum) * 10_000 / sales_sum
            }),
        );
    }
    let filters = period_lines(from, to);
    Ok(frame(
        actor,
        stamp,
        to,
        ReportId::SalesByMechanic,
        "rep.name.sales_by_mechanic",
        "Sales by mechanic",
        filters,
        cols,
        lines,
        totals,
    ))
}

/// A period for the header: `dd-mm-yyyy – dd-mm-yyyy`, with `…` for an open end, or
/// "All dates" when neither end is given.
fn span_text(from: Option<&str>, to: Option<&str>) -> String {
    match (from, to) {
        (None, None) => "All dates".to_string(),
        _ => format!(
            "{} – {}",
            from.map_or("…".to_string(), dmy),
            to.map_or("…".to_string(), dmy)
        ),
    }
}

/// The shared frame of the mechanic reports: the export flag and file date come from the run.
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
