//! F18 stock reports (catalogue §4, Stock): price list, stock balance, reorder, sales
//! velocity and order suggestion, item stock ledger, negative and slow-moving stock,
//! stock count variance and the stock adjustments register.
//!
//! Quantities are thousandths and money is cents. Cost and value columns are left out,
//! not blanked, without `items.view_cost` (F18-FR-004, F18-AC-004). Every report is
//! built from the same rows as its export and print (F18-AC-003).

use std::collections::{BTreeMap, HashMap, HashSet};

use sl_contract::permissions::ITEMS_VIEW_COST;
use sl_contract::refdata::RefKind;
use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportValue};
use sl_domain::date::DateYmd;
use sl_domain::receivables as rules;
use sl_domain::stock;

use super::{
    Built, FilterLine, Frame, Line, Stamp, chosen, col, dmy, item_options, needs_choice, opt_text,
    options_of, period, period_lines, ref_options, text,
};
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::ledger::parse_date;
use crate::ports::{ItemSearchQuery, SalesMovementFilter, Tx, ValuationFilter};

/// Item searches run without a practical limit; the report shows every match.
const ALL_ITEMS: usize = 1_000_000;

/// Builds one stock report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::PriceList => price_list(tx, actor, f, today, stamp),
        ReportId::StockBalance => stock_balance(tx, actor, f, today, stamp),
        ReportId::Reorder => reorder(tx, actor, f, today, stamp),
        ReportId::SalesVelocity => sales_velocity(tx, actor, f, today, stamp),
        ReportId::ItemStockLedger => item_stock_ledger(tx, actor, f, today, stamp),
        ReportId::NegativeStock => negative_stock(tx, actor, f, today, stamp),
        ReportId::SlowMovingStock => slow_moving(tx, actor, f, today, stamp),
        ReportId::StockCountVariance => count_variance(tx, actor, f, today, stamp),
        ReportId::StockAdjustmentsRegister => adjustments(tx, actor, f, today, stamp),
        _ => Err(AppError::internal("not a stock report")),
    }
}

/// The category id and name of a category filter (`None` = all).
fn category_filter(tx: &dyn Tx, name: Option<&str>) -> AppResult<(Option<i64>, String)> {
    match name.map(str::trim) {
        Some(n) if !n.is_empty() => {
            let id = tx
                .refdata()
                .list(RefKind::Category, false)?
                .iter()
                .find(|c| c.name == n)
                .and_then(|c| c.id)
                .ok_or_else(|| {
                    AppError::invalid(
                        "category",
                        "NOT_FOUND",
                        format!("The category \"{n}\" is not in the list"),
                    )
                })?;
            Ok((Some(id), n.to_string()))
        }
        _ => Ok((None, "All categories".to_string())),
    }
}

/// The items that match the catalogue filters (category, make, vehicle model, text).
fn scope(tx: &dyn Tx, f: &ReportFilters, category_id: Option<i64>) -> AppResult<Vec<i64>> {
    let rows = tx.items().search(&ItemSearchQuery {
        query: f.query.clone().filter(|q| !q.trim().is_empty()),
        category_id,
        make_id: f.make_id,
        vehicle_model_id: f.vehicle_model_id,
        vehicle_brand_id: None,
        in_stock_only: false,
        include_inactive: false,
        limit: ALL_ITEMS,
    })?;
    Ok(rows.into_iter().map(|r| r.id).collect())
}

/// Whether a bin location contains the bin filter (case-insensitive; no filter = all).
fn bin_matches(bin: Option<&str>, filter: Option<&str>) -> bool {
    match filter.map(str::trim).filter(|s| !s.is_empty()) {
        None => true,
        Some(f) => bin.is_some_and(|b| b.to_lowercase().contains(&f.to_lowercase())),
    }
}

/// `CODE · description`.
fn item_label(code: &str, description: &str) -> String {
    format!("{code} · {description}")
}

/// The shared filter lines of the stock reports: category, make, vehicle model.
/// The filter panel lines of a stock report, and the make and model option lists.
type StockFilterSet = (
    Vec<FilterLine>,
    BTreeMap<String, Vec<sl_contract::reports::ReportOption>>,
);

fn stock_filter_lines(
    tx: &dyn Tx,
    f: &ReportFilters,
    category_name: String,
) -> AppResult<StockFilterSet> {
    let makes = ref_options(tx, RefKind::Make)?;
    let models = ref_options(tx, RefKind::VehicleModel)?;
    let mut lines = vec![FilterLine {
        label_key: "report.filter.category",
        label: "Category",
        value: category_name,
    }];
    if f.make_id.is_some() {
        lines.push(FilterLine {
            label_key: "report.filter.make",
            label: "Make",
            value: chosen(&makes, f.make_id, "All makes"),
        });
    }
    if f.vehicle_model_id.is_some() {
        lines.push(FilterLine {
            label_key: "report.filter.vehicleModel",
            label: "Vehicle model",
            value: chosen(&models, f.vehicle_model_id, "All models"),
        });
    }
    let mut options = BTreeMap::new();
    options.insert("makes".to_string(), options_of(&makes));
    options.insert("vehicle_models".to_string(), options_of(&models));
    Ok((lines, options))
}

/// F18 price list: every active item with its make, category, vehicle models, bin
/// location and selling price. No cost is shown.
fn price_list(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (category_id, category_name) = category_filter(tx, f.category.as_deref())?;
    let rows = tx.items().search(&ItemSearchQuery {
        query: f.query.clone().filter(|q| !q.trim().is_empty()),
        category_id,
        make_id: f.make_id,
        vehicle_model_id: f.vehicle_model_id,
        vehicle_brand_id: None,
        in_stock_only: false,
        include_inactive: false,
        limit: ALL_ITEMS,
    })?;
    let mut lines = Vec::new();
    for r in rows
        .iter()
        .filter(|r| bin_matches(r.bin_location.as_deref(), f.bin_location.as_deref()))
    {
        lines.push(
            Line::new(r.id.to_string())
                .put("code", text(&r.code))
                .put("part_no", opt_text(r.part_no.clone()))
                .put("description", text(&r.description))
                .put("make", opt_text(r.make.clone()))
                .put("category", opt_text(r.category.clone()))
                .put("vehicles", opt_text(r.vehicles.clone()))
                .put("bin", opt_text(r.bin_location.clone()))
                .put("selling_price", ReportValue::Int(r.selling_price))
                .drill("stock.history", &[("item_id", ReportValue::Int(r.id))]),
        );
    }
    let (mut filters, options) = stock_filter_lines(tx, f, category_name)?;
    filters.push(FilterLine {
        label_key: "report.filter.bin",
        label: "Bin location",
        value: f.bin_location.clone().unwrap_or_else(|| "All bins".into()),
    });
    let cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "part_no",
            "report.col.partNo",
            "Part no.",
            ReportColumnType::Mono,
        ),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col("make", "report.col.make", "Make", ReportColumnType::Text),
        col(
            "category",
            "report.col.category",
            "Category",
            ReportColumnType::Text,
        ),
        col(
            "vehicles",
            "report.col.vehicles",
            "Vehicle models",
            ReportColumnType::Text,
        ),
        col("bin", "report.col.bin", "Bin", ReportColumnType::Mono),
        col(
            "selling_price",
            "report.col.sellingPrice",
            "Selling price",
            ReportColumnType::Money,
        ),
    ];
    Ok(frame(
        tx,
        actor,
        stamp,
        today,
        ReportId::PriceList,
        "rep.name.price_list",
        "Price list",
        filters,
        options,
        cols,
        lines,
        BTreeMap::new(),
    ))
}

/// F18 stock balance: on hand and FIFO value of each stock item as of a date, grouped
/// by category with a subtotal row (item count, quantity and value) after each group.
/// The totals row is the sum of the item rows only.
fn stock_balance(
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
    let (category_id, category_name) = category_filter(tx, f.category.as_deref())?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let balances = tx.stock().valuation(
        &as_of.format(),
        &ValuationFilter {
            category_id,
            make_id: f.make_id,
            include_zero: false,
        },
    )?;
    let mut groups: BTreeMap<String, Vec<(String, Line, i64, i64)>> = BTreeMap::new();
    let (mut qty_sum, mut value_sum) = (0i64, 0i64);
    for b in balances {
        let item = tx.items().get(b.item_id)?;
        let (category, bin) = item
            .as_ref()
            .map(|i| {
                (
                    i.category_name.clone().unwrap_or_default(),
                    i.bin_location.clone(),
                )
            })
            .unwrap_or_default();
        if !bin_matches(bin.as_deref(), f.bin_location.as_deref()) {
            continue;
        }
        qty_sum += b.qty;
        value_sum += b.value;
        let unit_cost = if b.qty == 0 {
            0
        } else {
            stock::unit_cost_of(b.value, b.qty)
        };
        let mut line = Line::new(b.item_id.to_string())
            .put("code", text(&b.code))
            .put("description", text(&b.description))
            .put("bin", opt_text(bin))
            .put("qty", ReportValue::Int(b.qty))
            .drill("stock.history", &[("item_id", ReportValue::Int(b.item_id))]);
        if show_cost {
            line = line
                .put("unit_cost", ReportValue::Int(unit_cost))
                .put("value", ReportValue::Int(b.value));
        }
        groups
            .entry(category)
            .or_default()
            .push((b.code.clone(), line, b.qty, b.value));
    }
    let mut lines = Vec::new();
    for (category, mut items) in groups {
        items.sort_by(|a, b| a.0.cmp(&b.0));
        let (count, qty, value) = (
            items.len(),
            items.iter().map(|i| i.2).sum::<i64>(),
            items.iter().map(|i| i.3).sum::<i64>(),
        );
        for (_, line, _, _) in items {
            lines.push(line);
        }
        let mut sub = Line::new(format!("sub:{category}"))
            .put(
                "description",
                text(&format!("{} · {count} items", display_category(&category))),
            )
            .put("qty", ReportValue::Int(qty));
        if show_cost {
            sub = sub.put("value", ReportValue::Int(value));
        }
        lines.push(sub);
    }

    let mut cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col("bin", "report.col.bin", "Bin", ReportColumnType::Mono),
        col("qty", "report.col.qty", "Quantity", ReportColumnType::Qty),
    ];
    let mut totals = BTreeMap::from([("qty".to_string(), ReportValue::Int(qty_sum))]);
    if show_cost {
        cols.push(col(
            "unit_cost",
            "report.col.unitCost",
            "Unit cost",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_sum));
    }
    let (mut filters, options) = stock_filter_lines(tx, f, category_name)?;
    filters.insert(
        0,
        FilterLine {
            label_key: "report.filter.asOf",
            label: "As of",
            value: dmy(&as_of.format()),
        },
    );
    filters.push(FilterLine {
        label_key: "report.filter.bin",
        label: "Bin location",
        value: f.bin_location.clone().unwrap_or_else(|| "All bins".into()),
    });
    Ok(frame(
        tx,
        actor,
        stamp,
        as_of,
        ReportId::StockBalance,
        "rep.name.stock_balance",
        "Stock balance",
        filters,
        options,
        cols,
        lines,
        totals,
    ))
}

/// The label of a category group (the unnamed group is shown as "No category").
fn display_category(name: &str) -> String {
    if name.is_empty() {
        "No category".to_string()
    } else {
        name.to_string()
    }
}

/// F18 reorder report: items with reorder levels whose on hand is at or below the
/// level (F18-AC-002). Items with no reorder level (zero) are not listed.
/// Suggested order = max(0, reorder level + reorder quantity − on hand).
fn reorder(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (category_id, category_name) = category_filter(tx, f.category.as_deref())?;
    let in_scope: HashSet<i64> = scope(tx, f, category_id)?.into_iter().collect();
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let suppliers = super::supplier_options(tx)?;
    let mut lines = Vec::new();
    let mut suggested_sum = 0i64;
    for level in tx.reports().reorder_levels()? {
        if level.reorder_level <= 0
            || level.on_hand > level.reorder_level
            || !in_scope.contains(&level.item_id)
        {
            continue;
        }
        let Some(item) = tx.items().get(level.item_id)? else {
            continue;
        };
        if !item.is_stock {
            continue;
        }
        if f.supplier_id.is_some() && item.preferred_supplier_id != f.supplier_id {
            continue;
        }
        if !bin_matches(item.bin_location.as_deref(), f.bin_location.as_deref()) {
            continue;
        }
        let suggested = (level.reorder_level + item.reorder_qty - level.on_hand).max(0);
        suggested_sum += suggested;
        let supplier = item
            .preferred_supplier_id
            .and_then(|s| suppliers.iter().find(|(id, _, _)| *id == s))
            .map(|(_, name, _)| name.clone());
        let mut line = Line::new(item.id.to_string())
            .put("code", text(&item.code))
            .put("part_no", opt_text(item.part_no.clone()))
            .put("description", text(&item.description))
            .put("on_hand", ReportValue::Int(level.on_hand))
            .put("reorder_level", ReportValue::Int(level.reorder_level))
            .put("reorder_qty", ReportValue::Int(item.reorder_qty))
            .put("suggested", ReportValue::Int(suggested))
            .put("supplier", opt_text(supplier))
            .drill("stock.history", &[("item_id", ReportValue::Int(item.id))]);
        if show_cost {
            line = line.put("last_cost", ReportValue::Int(item.last_cost));
        }
        lines.push(line);
    }
    lines.sort_by(|a, b| a.key.cmp(&b.key));
    let mut cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "part_no",
            "report.col.partNo",
            "Part no.",
            ReportColumnType::Mono,
        ),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col(
            "on_hand",
            "report.col.onHand",
            "On hand",
            ReportColumnType::Qty,
        ),
        col(
            "reorder_level",
            "report.col.reorderLevel",
            "Reorder level",
            ReportColumnType::Qty,
        ),
        col(
            "reorder_qty",
            "report.col.reorderQty",
            "Reorder qty",
            ReportColumnType::Qty,
        ),
        col(
            "suggested",
            "report.col.suggestedQty",
            "Suggested qty",
            ReportColumnType::Qty,
        ),
    ];
    if show_cost {
        cols.push(col(
            "last_cost",
            "report.col.lastCost",
            "Last cost",
            ReportColumnType::Money,
        ));
    }
    cols.push(col(
        "supplier",
        "report.col.preferredSupplier",
        "Preferred supplier",
        ReportColumnType::Text,
    ));
    let totals = BTreeMap::from([("suggested".to_string(), ReportValue::Int(suggested_sum))]);
    let (mut filters, mut options) = stock_filter_lines(tx, f, category_name)?;
    options.insert("suppliers".to_string(), options_of(&suppliers));
    filters.push(FilterLine {
        label_key: "report.filter.supplier",
        label: "Preferred supplier",
        value: chosen(&suppliers, f.supplier_id, "All suppliers"),
    });
    filters.push(FilterLine {
        label_key: "report.filter.bin",
        label: "Bin location",
        value: f.bin_location.clone().unwrap_or_else(|| "All bins".into()),
    });
    Ok(frame(
        tx,
        actor,
        stamp,
        today,
        ReportId::Reorder,
        "rep.name.reorder",
        "Reorder report",
        filters,
        options,
        cols,
        lines,
        totals,
    ))
}

/// F18 sales velocity and order suggestion (F18-AC-001): for each stock item in scope,
/// qty sold in the period (sales less returns), forecast = sold × cover factor,
/// qty purchased in the period, on hand, and suggested order = max(0, forecast − on hand).
fn sales_velocity(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let factor = f.cover_factor.unwrap_or(1);
    if factor < 1 {
        return Err(AppError::invalid(
            "cover_factor",
            "RANGE",
            "The cover factor is at least 1 period",
        ));
    }
    let (category_id, category_name) = category_filter(tx, f.category.as_deref())?;
    let ids = scope(tx, f, category_id)?;
    let (from_s, to_s) = (from.format(), to.format());
    let mut sold: HashMap<i64, i64> = HashMap::new();
    for m in tx.reports().sales_movements(&SalesMovementFilter {
        from: Some(from_s.clone()),
        to: Some(to_s.clone()),
        category_id,
        make_id: f.make_id,
        vehicle_model_id: f.vehicle_model_id,
        preferred_supplier_id: f.supplier_id,
        customer_id: None,
        salesperson_user_id: None,
    })? {
        *sold.entry(m.item_id).or_default() += m.qty;
    }
    let mut bought: HashMap<i64, i64> = HashMap::new();
    for g in tx
        .reports()
        .grn_lines(Some(&from_s), Some(&to_s), f.supplier_id)?
    {
        *bought.entry(g.item_id).or_default() += g.qty;
    }
    let on_hand: HashMap<i64, i64> = tx
        .stock()
        .on_hand(&ids)?
        .into_iter()
        .map(|b| (b.item_id, b.qty))
        .collect();
    let to_order_only = f.to_order_only.unwrap_or(false);
    let (mut sold_sum, mut forecast_sum, mut bought_sum, mut on_hand_sum, mut suggested_sum) =
        (0i64, 0i64, 0i64, 0i64, 0i64);
    let mut lines = Vec::new();
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = tx.items().get(id)?
            && item.is_stock
        {
            items.push(item);
        }
    }
    items.sort_by(|a, b| a.code.cmp(&b.code));
    for item in items {
        let id = item.id;
        let s = sold.get(&id).copied().unwrap_or(0);
        let forecast = s * factor;
        let b = bought.get(&id).copied().unwrap_or(0);
        let oh = on_hand.get(&id).copied().unwrap_or(0);
        let suggested = (forecast - oh).max(0);
        if to_order_only && suggested == 0 {
            continue;
        }
        sold_sum += s;
        forecast_sum += forecast;
        bought_sum += b;
        on_hand_sum += oh;
        suggested_sum += suggested;
        lines.push(
            Line::new(id.to_string())
                .put("code", text(&item.code))
                .put("part_no", opt_text(item.part_no.clone()))
                .put("description", text(&item.description))
                .put("sold", ReportValue::Int(s))
                .put("forecast", ReportValue::Int(forecast))
                .put("bought", ReportValue::Int(b))
                .put("on_hand", ReportValue::Int(oh))
                .put("suggested", ReportValue::Int(suggested))
                .drill("stock.history", &[("item_id", ReportValue::Int(id))]),
        );
    }
    let cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "part_no",
            "report.col.partNo",
            "Part no.",
            ReportColumnType::Mono,
        ),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col(
            "sold",
            "report.col.soldInPeriod",
            "Sold in period",
            ReportColumnType::Qty,
        ),
        col(
            "forecast",
            "report.col.forecast",
            "Forecast",
            ReportColumnType::Qty,
        ),
        col(
            "bought",
            "report.col.boughtInPeriod",
            "Bought in period",
            ReportColumnType::Qty,
        ),
        col(
            "on_hand",
            "report.col.onHand",
            "On hand",
            ReportColumnType::Qty,
        ),
        col(
            "suggested",
            "report.col.suggestedOrder",
            "Suggested order",
            ReportColumnType::Qty,
        ),
    ];
    let totals = BTreeMap::from([
        ("sold".to_string(), ReportValue::Int(sold_sum)),
        ("forecast".to_string(), ReportValue::Int(forecast_sum)),
        ("bought".to_string(), ReportValue::Int(bought_sum)),
        ("on_hand".to_string(), ReportValue::Int(on_hand_sum)),
        ("suggested".to_string(), ReportValue::Int(suggested_sum)),
    ]);
    let (mut filters, mut options) = stock_filter_lines(tx, f, category_name)?;
    let mut lines_meta = period_lines(from, to);
    lines_meta.push(FilterLine {
        label_key: "report.filter.coverFactor",
        label: "Cover factor",
        value: factor.to_string(),
    });
    lines_meta.push(FilterLine {
        label_key: "report.filter.toOrderOnly",
        label: "Items to order only",
        value: if to_order_only { "Yes" } else { "No" }.to_string(),
    });
    filters.splice(0..0, lines_meta);
    let suppliers = super::supplier_options(tx)?;
    options.insert("suppliers".to_string(), options_of(&suppliers));
    Ok(frame(
        tx,
        actor,
        stamp,
        to,
        ReportId::SalesVelocity,
        "rep.name.sales_velocity",
        "Sales velocity and order suggestion",
        filters,
        options,
        cols,
        lines,
        totals,
    ))
}

/// F18 item stock ledger: one item's movements in a period with the running quantity
/// and, with `items.view_cost`, the value of each movement. Needs an item.
fn item_stock_ledger(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let Some(item_id) = f.item_id else {
        return Ok(needs_choice(
            actor,
            stamp,
            today,
            ReportId::ItemStockLedger,
            ("rep.name.item_stock_ledger", "Item stock ledger"),
            ("items", item_options(tx)?),
            vec![
                col("date", "report.col.date", "Date", ReportColumnType::Date),
                col(
                    "kind",
                    "report.col.movement",
                    "Movement",
                    ReportColumnType::Status,
                ),
                col(
                    "qty",
                    "report.col.qtyIn",
                    "Quantity in / (out)",
                    ReportColumnType::Qty,
                ),
                col(
                    "balance",
                    "report.col.runningQty",
                    "Running quantity",
                    ReportColumnType::Qty,
                ),
            ],
            vec![FilterLine {
                label_key: "report.filter.item",
                label: "Item",
                value: "Choose an item".to_string(),
            }],
        ));
    };
    let item = tx
        .items()
        .get(item_id)?
        .ok_or_else(|| AppError::not_found("Item not found"))?;
    let (from, to) = period(f, today)?;
    let (from_s, to_s) = (from.format(), to.format());
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let mut movements = tx.stock().item_movements(item_id)?;
    movements.sort_by_key(|m| (m.business_date.clone(), m.id));
    let opening: i64 = movements
        .iter()
        .filter(|m| m.business_date < from_s)
        .map(|m| m.qty)
        .sum();
    let mut balance = opening;
    let (mut net_qty, mut net_value) = (0i64, 0i64);
    let mut lines = vec![
        Line::new("opening")
            .put("kind", text("OPENING_BALANCE"))
            .put("qty", ReportValue::Int(opening))
            .put("balance", ReportValue::Int(opening)),
    ];
    for m in movements
        .iter()
        .filter(|m| m.business_date >= from_s && m.business_date <= to_s)
    {
        balance += m.qty;
        net_qty += m.qty;
        let value = m.total_cost + m.settlement_cost;
        net_value += value;
        let mut line = Line::new(format!("m{}", m.id))
            .put("date", text(&m.business_date))
            .put("kind", text(&m.kind))
            .put(
                "reference",
                text(&format!("{} #{}", m.source_type, m.source_id.unwrap_or(0))),
            )
            .put("party", opt_text(m.party_name.clone()))
            .put("qty", ReportValue::Int(m.qty))
            .put("balance", ReportValue::Int(balance));
        if show_cost {
            line = line
                .put("unit_cost", ReportValue::Int(m.unit_cost))
                .put("value", ReportValue::Int(value));
        }
        lines.push(line);
    }
    let mut cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "kind",
            "report.col.movement",
            "Movement",
            ReportColumnType::Status,
        ),
        col(
            "reference",
            "report.col.reference",
            "Reference",
            ReportColumnType::Mono,
        ),
        col("party", "report.col.party", "Party", ReportColumnType::Text),
        col(
            "qty",
            "report.col.qtyIn",
            "Quantity in / (out)",
            ReportColumnType::Qty,
        ),
        col(
            "balance",
            "report.col.runningQty",
            "Running quantity",
            ReportColumnType::Qty,
        ),
    ];
    let mut totals = BTreeMap::from([("qty".to_string(), ReportValue::Int(net_qty))]);
    if show_cost {
        cols.push(col(
            "unit_cost",
            "report.col.unitCost",
            "Unit cost",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(net_value));
    }
    let mut filters = vec![FilterLine {
        label_key: "report.filter.item",
        label: "Item",
        value: item_label(&item.code, &item.description),
    }];
    filters.extend(period_lines(from, to));
    Ok(frame(
        tx,
        actor,
        stamp,
        to,
        ReportId::ItemStockLedger,
        "rep.name.item_stock_ledger",
        "Item stock ledger",
        filters,
        BTreeMap::new(),
        cols,
        lines,
        totals,
    ))
}

/// F18 negative stock exceptions as of a date: items on hand below zero, with the
/// quantity still unfunded by cost layers and the last sale.
fn negative_stock(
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
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let last_sale: HashMap<i64, String> = tx
        .reports()
        .last_sale_dates(&as_of.format())?
        .into_iter()
        .collect();
    let (mut qty_sum, mut unfunded_sum, mut value_sum) = (0i64, 0i64, 0i64);
    let mut lines = Vec::new();
    for b in tx.stock().valuation(
        &as_of.format(),
        &ValuationFilter {
            category_id: None,
            make_id: None,
            include_zero: true,
        },
    )? {
        if b.qty >= 0 {
            continue;
        }
        let unfunded: i64 = tx
            .stock()
            .unfunded_outstanding(b.item_id)?
            .iter()
            .map(|u| u.qty - u.settled_qty)
            .sum();
        qty_sum += b.qty;
        unfunded_sum += unfunded;
        value_sum += b.value;
        let mut line = Line::new(b.item_id.to_string())
            .put("code", text(&b.code))
            .put("description", text(&b.description))
            .put("on_hand", ReportValue::Int(b.qty))
            .put("unfunded", ReportValue::Int(unfunded))
            .put(
                "last_sale",
                opt_text(last_sale.get(&b.item_id).map(|d| dmy(d))),
            )
            .drill("stock.history", &[("item_id", ReportValue::Int(b.item_id))]);
        if show_cost {
            line = line.put("value", ReportValue::Int(b.value));
        }
        lines.push(line);
    }
    let mut cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col(
            "on_hand",
            "report.col.onHand",
            "On hand",
            ReportColumnType::Qty,
        ),
        col(
            "unfunded",
            "report.col.unfunded",
            "Unfunded qty",
            ReportColumnType::Qty,
        ),
        col(
            "last_sale",
            "report.col.lastSale",
            "Last sale",
            ReportColumnType::Date,
        ),
    ];
    let mut totals = BTreeMap::from([
        ("on_hand".to_string(), ReportValue::Int(qty_sum)),
        ("unfunded".to_string(), ReportValue::Int(unfunded_sum)),
    ]);
    if show_cost {
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_sum));
    }
    Ok(frame(
        tx,
        actor,
        stamp,
        as_of,
        ReportId::NegativeStock,
        "rep.name.negative_stock",
        "Negative stock exceptions",
        vec![FilterLine {
            label_key: "report.filter.asOf",
            label: "As of",
            value: dmy(&as_of.format()),
        }],
        BTreeMap::new(),
        cols,
        lines,
        totals,
    ))
}

/// F18 slow-moving stock: items on hand with no sale for at least `days` days as of a
/// date (default 90). Items never sold are listed too.
fn slow_moving(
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
    let days = f.days.unwrap_or(90);
    if days < 0 {
        return Err(AppError::invalid(
            "days",
            "RANGE",
            "The number of days is zero or more",
        ));
    }
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let last_sale: HashMap<i64, String> = tx
        .reports()
        .last_sale_dates(&as_of.format())?
        .into_iter()
        .collect();
    let (mut qty_sum, mut value_sum) = (0i64, 0i64);
    let mut lines = Vec::new();
    for b in tx.stock().valuation(
        &as_of.format(),
        &ValuationFilter {
            category_id: None,
            make_id: None,
            include_zero: false,
        },
    )? {
        if b.qty <= 0 {
            continue;
        }
        let last = last_sale.get(&b.item_id).cloned();
        let since = match &last {
            Some(d) => Some(rules::days_overdue(parse_date("last_sale", d)?, as_of)),
            None => None,
        };
        if since.is_some_and(|s| s < days) {
            continue;
        }
        qty_sum += b.qty;
        value_sum += b.value;
        let mut line = Line::new(b.item_id.to_string())
            .put("code", text(&b.code))
            .put("description", text(&b.description))
            .put("on_hand", ReportValue::Int(b.qty))
            .put("last_sale", opt_text(last.as_deref().map(dmy)))
            .put(
                "days_since",
                since.map_or(ReportValue::Null, ReportValue::Int),
            )
            .drill("stock.history", &[("item_id", ReportValue::Int(b.item_id))]);
        if show_cost {
            line = line.put("value", ReportValue::Int(b.value));
        }
        lines.push(line);
    }
    let mut cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col(
            "on_hand",
            "report.col.onHand",
            "On hand",
            ReportColumnType::Qty,
        ),
        col(
            "last_sale",
            "report.col.lastSale",
            "Last sale",
            ReportColumnType::Date,
        ),
        col(
            "days_since",
            "report.col.daysSinceSale",
            "Days since sale",
            ReportColumnType::Int,
        ),
    ];
    let mut totals = BTreeMap::from([("on_hand".to_string(), ReportValue::Int(qty_sum))]);
    if show_cost {
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_sum));
    }
    Ok(frame(
        tx,
        actor,
        stamp,
        as_of,
        ReportId::SlowMovingStock,
        "rep.name.slow_moving_stock",
        "Slow-moving stock",
        vec![
            FilterLine {
                label_key: "report.filter.asOf",
                label: "As of",
                value: dmy(&as_of.format()),
            },
            FilterLine {
                label_key: "report.filter.days",
                label: "Days without a sale",
                value: days.to_string(),
            },
        ],
        BTreeMap::new(),
        cols,
        lines,
        totals,
    ))
}

/// F18 stock count variance: the counted lines of a stock count whose counted quantity
/// differs from the system quantity. Uses the count in the filter, else the latest posted.
fn count_variance(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let count_id = match f.count_id {
        Some(id) => Some(id),
        None => tx.reports().latest_posted_count()?,
    };
    let (count_no, count_date) = match count_id {
        Some(id) => {
            let c = tx
                .stock_docs()
                .count(id)?
                .ok_or_else(|| AppError::not_found("Stock count not found"))?;
            (
                c.number.clone().unwrap_or_else(|| format!("#{id}")),
                c.business_date.clone(),
            )
        }
        None => ("No posted count".to_string(), today.format()),
    };
    let (mut diff_sum, mut value_sum) = (0i64, 0i64);
    let mut lines = Vec::new();
    if let Some(id) = count_id {
        for l in tx.stock_docs().count_lines(id)? {
            let Some(counted) = l.counted_qty else {
                continue;
            };
            let diff = counted - l.system_qty;
            if diff == 0 {
                continue;
            }
            let unit_cost = l.unit_cost.unwrap_or(l.last_cost);
            let value = stock::qty_value_cents(diff, unit_cost);
            diff_sum += diff;
            value_sum += value;
            let mut line = Line::new(format!("c{}", l.id))
                .put("code", text(&l.item_code))
                .put("description", text(&l.item_description))
                .put("bin", opt_text(l.bin_location.clone()))
                .put("system_qty", ReportValue::Int(l.system_qty))
                .put("counted_qty", ReportValue::Int(counted))
                .put("difference", ReportValue::Int(diff))
                .drill("stock.history", &[("item_id", ReportValue::Int(l.item_id))]);
            if show_cost {
                line = line
                    .put("unit_cost", ReportValue::Int(unit_cost))
                    .put("value", ReportValue::Int(value));
            }
            lines.push(line);
        }
    }
    let mut cols = vec![
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col("bin", "report.col.bin", "Bin", ReportColumnType::Mono),
        col(
            "system_qty",
            "report.col.systemQty",
            "System qty",
            ReportColumnType::Qty,
        ),
        col(
            "counted_qty",
            "report.col.countedQty",
            "Counted qty",
            ReportColumnType::Qty,
        ),
        col(
            "difference",
            "report.col.difference",
            "Difference",
            ReportColumnType::Qty,
        ),
    ];
    let mut totals = BTreeMap::from([("difference".to_string(), ReportValue::Int(diff_sum))]);
    if show_cost {
        cols.push(col(
            "unit_cost",
            "report.col.unitCost",
            "Unit cost",
            ReportColumnType::Money,
        ));
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_sum));
    }
    Ok(frame(
        tx,
        actor,
        stamp,
        DateYmd::parse(&count_date).unwrap_or(today),
        ReportId::StockCountVariance,
        "rep.name.stock_count_variance",
        "Stock count variance",
        vec![
            FilterLine {
                label_key: "report.filter.count",
                label: "Stock count",
                value: count_no,
            },
            FilterLine {
                label_key: "report.filter.countDate",
                label: "Count date",
                value: dmy(&count_date),
            },
        ],
        BTreeMap::new(),
        cols,
        lines,
        totals,
    ))
}

/// F18 stock adjustments register: posted adjustment lines in a period, optionally
/// limited to one reason (DAMAGED, LOST, FOUND, WARRANTY_REPLACEMENT, OWN_USE, OTHER).
fn adjustments(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let reason = f.reason.as_deref().filter(|r| !r.is_empty());
    let rows = tx
        .reports()
        .adjustment_lines(Some(&from.format()), Some(&to.format()), reason)?;
    let (mut qty_sum, mut value_sum) = (0i64, 0i64);
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        qty_sum += r.qty;
        value_sum += r.value;
        let mut line = Line::new(format!("a{}", r.adjustment_id))
            .put("date", text(&r.business_date))
            .put("number", opt_text(r.number.clone()))
            .put("code", text(&r.item_code))
            .put("description", text(&r.item_description))
            .put("reason", text(&r.reason))
            .put("qty", ReportValue::Int(r.qty))
            .put("note", opt_text(r.note.clone()))
            .drill("stock.history", &[("item_id", ReportValue::Int(r.item_id))]);
        if show_cost {
            line = line.put("value", ReportValue::Int(r.value));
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
        col("code", "report.col.code", "Code", ReportColumnType::Mono),
        col(
            "description",
            "report.col.description",
            "Description",
            ReportColumnType::Text,
        ),
        col(
            "reason",
            "report.col.reason",
            "Reason",
            ReportColumnType::Status,
        ),
        col("qty", "report.col.qty", "Quantity", ReportColumnType::Qty),
    ];
    let mut totals = BTreeMap::from([("qty".to_string(), ReportValue::Int(qty_sum))]);
    if show_cost {
        cols.push(col(
            "value",
            "report.col.value",
            "Value",
            ReportColumnType::Money,
        ));
        totals.insert("value".to_string(), ReportValue::Int(value_sum));
    }
    cols.push(col(
        "note",
        "report.col.note",
        "Note",
        ReportColumnType::Text,
    ));
    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.reason",
        label: "Reason",
        value: reason.unwrap_or("All reasons").to_string(),
    });
    Ok(frame(
        tx,
        actor,
        stamp,
        to,
        ReportId::StockAdjustmentsRegister,
        "rep.name.stock_adjustments_register",
        "Stock adjustments register",
        filters,
        BTreeMap::new(),
        cols,
        lines,
        totals,
    ))
}

/// The shared frame: the export flag and file date come from the run.
#[allow(clippy::too_many_arguments)]
fn frame(
    _tx: &dyn Tx,
    actor: &Actor,
    stamp: &Stamp,
    file_date: DateYmd,
    report: ReportId,
    title_key: &'static str,
    title: &'static str,
    filters: Vec<FilterLine>,
    options: BTreeMap<String, Vec<sl_contract::reports::ReportOption>>,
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
        options,
        cols,
        lines,
        totals,
    }
    .finish()
}
