//! F18 purchasing reports (catalogue §4, Purchasing): the GRN register, purchases by
//! supplier, item or category, the purchase returns register and the price change
//! report.
//!
//! Purchase values are net of purchase returns (F13-BR-006) in the grouped reports, so
//! the purchase totals tie to the stock receipts and returns. Cost and value columns are
//! left out, not blanked, for a user without `items.view_cost` (F18-AC-004).

use std::collections::BTreeMap;

use sl_contract::permissions::ITEMS_VIEW_COST;
use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportValue};
use sl_domain::date::DateYmd;

use super::{
    Built, FilterLine, Frame, Line, NO_NAME, Stamp, chosen, col, opt_text, period, period_lines,
    supplier_options, text,
};
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::ports::{ReportPurchaseReturnRow, Tx};

/// The grouping of a purchases report.
#[derive(Clone, Copy)]
enum Group {
    Supplier,
    Item,
    Category,
}

/// Builds one purchasing report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::GrnRegister => grn_register(tx, actor, f, today, stamp),
        ReportId::PurchasesBySupplier => purchases(tx, actor, f, today, stamp, Group::Supplier),
        ReportId::PurchasesByItem => purchases(tx, actor, f, today, stamp, Group::Item),
        ReportId::PurchasesByCategory => purchases(tx, actor, f, today, stamp, Group::Category),
        ReportId::PurchaseReturns => purchase_returns(tx, actor, f, today, stamp),
        ReportId::PriceChange => price_change(tx, actor, f, today, stamp),
        _ => Err(AppError::internal("not a purchasing report")),
    }
}

/// `CODE · description`, or the description alone for a line without a code.
fn item_label(code: &str, description: &str) -> String {
    if code.is_empty() {
        description.to_string()
    } else {
        format!("{code} · {description}")
    }
}

/// F18 GRN register: every posted GRN line with its supplier invoice, supplier price,
/// discount, margin, selling price, cost and value (F13).
fn grn_register(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let suppliers = supplier_options(tx)?;
    let rows = tx
        .reports()
        .grn_lines(Some(&from.format()), Some(&to.format()), f.supplier_id)?;

    let mut qty_total = 0i64;
    let mut value_total = 0i64;
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        qty_total += r.qty;
        value_total += r.value;
        let mut line = Line::new(format!("l{}", r.line_id))
            .put("date", text(&r.business_date))
            .put("grn", opt_text(r.grn_no))
            .put("supplier_invoice", text(&r.supplier_invoice_no))
            .put("item", text(&item_label(&r.item_code, &r.item_description)))
            .put("qty", ReportValue::Int(r.qty))
            .put("selling_price", ReportValue::Int(r.selling_price))
            .put("margin", ReportValue::Int(r.margin_bp));
        if show_cost {
            line = line
                .put("supplier_price", ReportValue::Int(r.supplier_price))
                .put("discount", ReportValue::Int(r.discount_bp))
                .put("cost", ReportValue::Int(r.unit_cost))
                .put("value", ReportValue::Int(r.value));
        }
        lines.push(line);
    }

    let mut cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col("grn", "report.col.grn", "GRN", ReportColumnType::Mono),
        col(
            "supplier_invoice",
            "report.col.supplierInvoice",
            "Supplier invoice",
            ReportColumnType::Mono,
        ),
        col("item", "report.col.item", "Item", ReportColumnType::Text),
        col("qty", "report.col.qty", "Quantity", ReportColumnType::Qty),
    ];
    let mut totals = BTreeMap::from([("qty".to_string(), ReportValue::Int(qty_total))]);
    if show_cost {
        cols.push(col(
            "supplier_price",
            "report.col.supplierPrice",
            "Supplier price",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "discount",
            "report.col.discount",
            "Discount %",
            ReportColumnType::Pct,
        ));
    }
    cols.push(col(
        "margin",
        "report.col.margin",
        "Margin %",
        ReportColumnType::Pct,
    ));
    cols.push(col(
        "selling_price",
        "report.col.sellingPrice",
        "Selling price",
        ReportColumnType::Money,
    ));
    if show_cost {
        cols.push(col(
            "cost",
            "report.col.cost",
            "Cost",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_total));
    }

    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.supplier",
        label: "Supplier",
        value: chosen(&suppliers, f.supplier_id, "All suppliers"),
    });
    let mut options = BTreeMap::new();
    options.insert(
        "suppliers".to_string(),
        suppliers.into_iter().map(|(_, _, o)| o).collect(),
    );
    Ok(Frame {
        report: ReportId::GrnRegister,
        title_key: "rep.name.grn_register",
        title: "GRN register",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options,
        cols,
        lines,
        totals,
    }
    .finish())
}

/// F18 purchases by supplier, item or category: the quantity and value received on GRNs
/// less the quantity and value returned to suppliers in the period.
fn purchases(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
    group: Group,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let (from_text, to_text) = (from.format(), to.format());
    let received = tx
        .reports()
        .grn_lines(Some(&from_text), Some(&to_text), f.supplier_id)?;
    let returned =
        tx.reports()
            .purchase_return_lines(Some(&from_text), Some(&to_text), f.supplier_id)?;

    // Keyed by (label, id): the report sorts by name.
    let mut groups: BTreeMap<(String, i64), (i64, i64)> = BTreeMap::new();
    for r in &received {
        let key = match group {
            Group::Supplier => (r.supplier_name.clone(), r.supplier_id),
            Group::Item => (item_label(&r.item_code, &r.item_description), r.item_id),
            Group::Category => (
                r.category_name
                    .clone()
                    .unwrap_or_else(|| NO_NAME.to_string()),
                0,
            ),
        };
        let e = groups.entry(key).or_insert((0, 0));
        e.0 += r.qty;
        e.1 += r.value;
    }
    for r in &returned {
        let key = match group {
            Group::Supplier => (r.supplier_name.clone(), r.supplier_id),
            Group::Item => (item_label(&r.item_code, &r.item_description), r.item_id),
            Group::Category => (
                r.category_name
                    .clone()
                    .unwrap_or_else(|| NO_NAME.to_string()),
                0,
            ),
        };
        let e = groups.entry(key).or_insert((0, 0));
        e.0 -= r.qty;
        e.1 -= r.value;
    }

    let (mut qty_total, mut value_total) = (0i64, 0i64);
    let mut lines = Vec::with_capacity(groups.len());
    for (i, ((label, _), (qty, value))) in groups.iter().enumerate() {
        qty_total += qty;
        value_total += value;
        let mut line = Line::new(format!("g{i}"))
            .put("label", text(label))
            .put("qty", ReportValue::Int(*qty));
        if show_cost {
            line = line.put("value", ReportValue::Int(*value));
        }
        lines.push(line);
    }

    let (label_key, label_text, title_key, title, report) = match group {
        Group::Supplier => (
            "report.col.supplier",
            "Supplier",
            "rep.name.purchases_by_supplier",
            "Purchases by supplier",
            ReportId::PurchasesBySupplier,
        ),
        Group::Item => (
            "report.col.item",
            "Item",
            "rep.name.purchases_by_item",
            "Purchases by item",
            ReportId::PurchasesByItem,
        ),
        Group::Category => (
            "report.col.category",
            "Category",
            "rep.name.purchases_by_category",
            "Purchases by category",
            ReportId::PurchasesByCategory,
        ),
    };
    let mut cols = vec![
        col("label", label_key, label_text, ReportColumnType::Text),
        col("qty", "report.col.qty", "Quantity", ReportColumnType::Qty),
    ];
    let mut totals = BTreeMap::from([("qty".to_string(), ReportValue::Int(qty_total))]);
    if show_cost {
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_total));
    }

    let suppliers = supplier_options(tx)?;
    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.supplier",
        label: "Supplier",
        value: chosen(&suppliers, f.supplier_id, "All suppliers"),
    });
    let mut options = BTreeMap::new();
    options.insert(
        "suppliers".to_string(),
        suppliers.into_iter().map(|(_, _, o)| o).collect(),
    );
    Ok(Frame {
        report,
        title_key,
        title,
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options,
        cols,
        lines,
        totals,
    }
    .finish())
}

/// F18 purchase returns register: each posted purchase return with its supplier,
/// value and reason (F13-BR-006).
fn purchase_returns(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let suppliers = supplier_options(tx)?;
    let rows = tx.reports().purchase_return_lines(
        Some(&from.format()),
        Some(&to.format()),
        f.supplier_id,
    )?;

    // One row per return: the lines only feed the return's header (the first line of
    // each return carries the same header as the rest).
    let mut returns: BTreeMap<(String, i64), ReportPurchaseReturnRow> = BTreeMap::new();
    for r in rows {
        returns
            .entry((r.business_date.clone(), r.return_id))
            .or_insert(r);
    }
    let mut total = 0i64;
    let mut lines = Vec::with_capacity(returns.len());
    for r in returns.into_values() {
        total += r.total;
        let mut line = Line::new(format!("r{}", r.return_id))
            .put("date", text(&r.business_date))
            .put("number", opt_text(r.return_no))
            .put("supplier", text(&r.supplier_name))
            .put("reason", text(&r.reason));
        if show_cost {
            line = line.put("amount", ReportValue::Int(r.total));
        }
        lines.push(line);
    }

    let mut cols = vec![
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
    ];
    let mut totals = BTreeMap::new();
    if show_cost {
        cols.push(col(
            "amount",
            "report.col.amount",
            "Amount",
            ReportColumnType::Money,
        ));
        totals.insert("amount".to_string(), ReportValue::Int(total));
    }
    cols.push(col(
        "reason",
        "report.col.reason",
        "Reason",
        ReportColumnType::Text,
    ));

    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.supplier",
        label: "Supplier",
        value: chosen(&suppliers, f.supplier_id, "All suppliers"),
    });
    let mut options = BTreeMap::new();
    options.insert(
        "suppliers".to_string(),
        suppliers.into_iter().map(|(_, _, o)| o).collect(),
    );
    Ok(Frame {
        report: ReportId::PurchaseReturns,
        title_key: "rep.name.purchase_returns",
        title: "Purchase returns register",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options,
        cols,
        lines,
        totals,
    }
    .finish())
}

/// One selling price or cost change, from a GRN or a manual edit, before it is shaped.
struct PriceChange {
    date: String,
    item: String,
    old_selling: Option<i64>,
    new_selling: Option<i64>,
    old_cost: Option<i64>,
    new_cost: Option<i64>,
    /// The GRN number, `None` for a manual edit.
    grn: Option<String>,
}

/// F18 price change report: selling price and cost changes from GRNs (a cost that
/// differs from the item's previous purchase, or a selling price updated on the GRN) and
/// manual edits of the item (F04 §6). Cost columns need `items.view_cost`.
fn price_change(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let (from_text, to_text) = (from.format(), to.format());
    let mut changes: Vec<PriceChange> = Vec::new();
    for g in tx
        .reports()
        .grn_price_changes(Some(&from_text), Some(&to_text))?
    {
        changes.push(PriceChange {
            date: g.business_date,
            item: item_label(&g.item_code, &g.item_description),
            old_selling: if g.selling_updated {
                g.previous_selling_price
            } else {
                None
            },
            new_selling: g.selling_updated.then_some(g.selling_price),
            old_cost: g.previous_unit_cost,
            new_cost: Some(g.unit_cost),
            grn: g.grn_no,
        });
    }
    for m in tx
        .reports()
        .manual_price_changes(Some(&from_text), Some(&to_text))?
    {
        changes.push(PriceChange {
            date: m.changed_at.get(0..10).unwrap_or("").to_string(),
            item: item_label(&m.item_code, &m.item_description),
            old_selling: m.old_selling_price,
            new_selling: m.new_selling_price,
            old_cost: m.old_cost,
            new_cost: m.new_cost,
            grn: None,
        });
    }
    changes.sort_by(|a, b| {
        (
            a.date.as_str(),
            a.grn.as_deref().unwrap_or(""),
            a.item.as_str(),
        )
            .cmp(&(
                b.date.as_str(),
                b.grn.as_deref().unwrap_or(""),
                b.item.as_str(),
            ))
    });

    let mut lines = Vec::with_capacity(changes.len());
    for (i, c) in changes.into_iter().enumerate() {
        let source = if c.grn.is_some() {
            "report.source.grn"
        } else {
            "report.source.manual"
        };
        let mut line = Line::new(format!("p{i}"))
            .put("date", text(&c.date))
            .put("item", text(&c.item))
            .put("old_selling", opt_int(c.old_selling))
            .put("new_selling", opt_int(c.new_selling))
            .put("reference", opt_text(c.grn.clone()))
            .put("source", text(source))
            .show(
                "source",
                text(if c.grn.is_some() {
                    "GRN"
                } else {
                    "Manual edit"
                }),
            );
        if show_cost {
            line = line
                .put("old_cost", opt_int(c.old_cost))
                .put("new_cost", opt_int(c.new_cost));
        }
        lines.push(line);
    }

    let mut cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col("item", "report.col.item", "Item", ReportColumnType::Text),
        col(
            "old_selling",
            "report.col.oldSelling",
            "Old selling price",
            ReportColumnType::Money,
        ),
        col(
            "new_selling",
            "report.col.newSelling",
            "New selling price",
            ReportColumnType::Money,
        ),
    ];
    if show_cost {
        cols.push(col(
            "old_cost",
            "report.col.oldCost",
            "Old cost",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "new_cost",
            "report.col.newCost",
            "New cost",
            ReportColumnType::Money,
        ));
    }
    cols.push(col(
        "reference",
        "report.col.reference",
        "GRN",
        ReportColumnType::Mono,
    ));
    cols.push(col(
        "source",
        "report.col.source",
        "Source",
        ReportColumnType::Label,
    ));

    Ok(Frame {
        report: ReportId::PriceChange,
        title_key: "rep.name.price_change",
        title: "Price change report",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters: period_lines(from, to),
        options: Default::default(),
        cols,
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}

/// A money cell that is empty when the value is not known.
fn opt_int(v: Option<i64>) -> ReportValue {
    v.map_or(ReportValue::Null, ReportValue::Int)
}
