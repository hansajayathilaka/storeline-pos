//! F18 sales reports (catalogue §4, Sales): sales by item and by category, make,
//! customer or salesperson, gross profit by invoice, the sales returns register,
//! quotations, insurance claim bills and the price override log.
//!
//! The sales figures come from one signed movement set (invoice lines less return
//! lines, `SalesMovementRow`), so every sales report ties to the others (F18-AC-003).
//! Cost, profit and margin columns are left out, not blanked, for a user without
//! `items.view_cost` (F18-AC-004).

use std::collections::BTreeMap;

use sl_contract::permissions::{ITEMS_VIEW_COST, SALES_INVOICE_PRICE_BELOW_COST};
use sl_contract::refdata::RefKind;
use sl_contract::reports::{ReportColumnType, ReportFilters, ReportId, ReportOption, ReportValue};
use sl_domain::date::DateYmd;
use sl_domain::reports as rules;
use sl_domain::stock;

use super::{
    Built, FilterLine, Frame, Line, NO_NAME, Stamp, chosen, chosen_in, col, opt_text, options_of,
    period, period_lines, ref_options, supplier_options, text, user_options,
};
use crate::ctx::Actor;
use crate::error::{AppError, AppResult};
use crate::ports::{
    InsuranceReportFilter, QuotationReportFilter, SalesMovementFilter, SalesMovementRow, Tx,
};

/// The grouping of a sales-by-group report.
#[derive(Clone, Copy)]
enum Group {
    Category,
    Make,
    Customer,
    Salesperson,
}

/// Quotation statuses (F08) and insurance bill statuses (F09) a filter may name.
const QUOTATION_STATUSES: [&str; 4] = ["DRAFT", "ISSUED", "CONVERTED", "CANCELLED"];
const BILL_STATUSES: [&str; 3] = ["DRAFT", "ISSUED", "CANCELLED"];

/// Return reason codes (F07-FR-006) with their English labels.
const RETURN_REASONS: [(&str, &str); 5] = [
    ("WRONG_PART", "Wrong part"),
    ("DEFECTIVE", "Defective"),
    ("NOT_NEEDED", "Not needed"),
    ("WARRANTY", "Warranty"),
    ("OTHER", "Other"),
];

/// Sums of one report row: revenue and FIFO cost in cents.
#[derive(Default)]
struct Acc {
    qty: i64,
    revenue: i64,
    cost: i64,
}

impl Acc {
    fn add(&mut self, qty: i64, revenue: i64, cost: i64) {
        self.qty += qty;
        self.revenue += revenue;
        self.cost += cost;
    }

    /// Revenue less FIFO cost (the sales margin of the rows).
    fn profit(&self) -> i64 {
        self.revenue - self.cost
    }
}

/// The gross profit percentage of a row, `Null` without revenue.
fn gp_value(acc_profit: i64, revenue: i64) -> ReportValue {
    rules::gp_pct_bp(acc_profit, revenue).map_or(ReportValue::Null, ReportValue::Int)
}

/// The item's shown name: `CODE · description`.
fn item_label(code: &str, description: &str) -> String {
    if code.is_empty() {
        description.to_string()
    } else {
        format!("{code} · {description}")
    }
}

/// Builds one sales report.
pub(super) fn build(
    tx: &dyn Tx,
    actor: &Actor,
    report: ReportId,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    match report {
        ReportId::SalesByItem => sales_by_item(tx, actor, f, today, stamp),
        ReportId::SalesByCategory => sales_by_group(tx, actor, f, today, stamp, Group::Category),
        ReportId::SalesByMake => sales_by_group(tx, actor, f, today, stamp, Group::Make),
        ReportId::SalesByCustomer => sales_by_group(tx, actor, f, today, stamp, Group::Customer),
        ReportId::SalesBySalesperson => {
            sales_by_group(tx, actor, f, today, stamp, Group::Salesperson)
        }
        ReportId::GrossProfitByInvoice => gross_profit_by_invoice(tx, actor, f, today, stamp),
        ReportId::SalesReturns => sales_returns(tx, actor, f, today, stamp),
        ReportId::Quotations => quotations(tx, actor, f, today, stamp),
        ReportId::InsuranceBills => insurance_bills(tx, actor, f, today, stamp),
        ReportId::PriceOverrideLog => price_override_log(tx, actor, f, today, stamp),
        _ => Err(AppError::internal("not a sales report")),
    }
}

/// The category named by a filter, resolved to its id (`None` = all categories).
fn category_filter(tx: &dyn Tx, name: Option<&str>) -> AppResult<Option<i64>> {
    let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    tx.refdata()
        .list(RefKind::Category, false)?
        .iter()
        .find(|c| c.name == name)
        .and_then(|c| c.id)
        .map(Some)
        .ok_or_else(|| {
            AppError::invalid(
                "category",
                "NOT_FOUND",
                format!("The category \"{name}\" is not in the list"),
            )
        })
}

/// The movements of a period, one filter set (F18 sales reports).
fn movements(
    tx: &dyn Tx,
    from: DateYmd,
    to: DateYmd,
    f: &SalesMovementFilter,
) -> AppResult<Vec<SalesMovementRow>> {
    tx.reports().sales_movements(&SalesMovementFilter {
        from: Some(from.format()),
        to: Some(to.format()),
        ..f.clone()
    })
}

/// F18 sales by item: net quantity, revenue (sales less returns), FIFO cost and gross
/// profit of every item sold in the period.
fn sales_by_item(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let category_id = category_filter(tx, f.category.as_deref())?;
    let categories = tx.refdata().list(RefKind::Category, false)?;
    let makes = ref_options(tx, RefKind::Make)?;
    let models = ref_options(tx, RefKind::VehicleModel)?;
    let suppliers = supplier_options(tx)?;
    let filter = SalesMovementFilter {
        category_id,
        make_id: f.make_id,
        vehicle_model_id: f.vehicle_model_id,
        preferred_supplier_id: f.supplier_id,
        ..Default::default()
    };
    let rows = movements(tx, from, to, &filter)?;

    let mut items: BTreeMap<(String, i64), (String, String, Acc)> = BTreeMap::new();
    for m in &rows {
        let entry = items
            .entry((m.item_code.clone(), m.item_id))
            .or_insert_with(|| {
                (
                    m.item_code.clone(),
                    m.item_description.clone(),
                    Acc::default(),
                )
            });
        entry.2.add(m.qty, m.amount, m.cost);
    }

    let mut totals_acc = Acc::default();
    let mut lines = Vec::with_capacity(items.len());
    for ((_, item_id), (code, description, acc)) in &items {
        totals_acc.add(acc.qty, acc.revenue, acc.cost);
        let mut line = Line::new(item_id.to_string())
            .put("code", text(code))
            .put("description", text(description))
            .put("qty", ReportValue::Int(acc.qty))
            .put("revenue", ReportValue::Int(acc.revenue))
            .drill("items.card", &[("id", ReportValue::Int(*item_id))]);
        if show_cost {
            line = line
                .put("cost", ReportValue::Int(acc.cost))
                .put("gross_profit", ReportValue::Int(acc.profit()))
                .put("gp_pct", gp_value(acc.profit(), acc.revenue));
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
        col("qty", "report.col.qty", "Quantity", ReportColumnType::Qty),
        col(
            "revenue",
            "report.col.revenue",
            "Revenue",
            ReportColumnType::Money,
        ),
    ];
    let mut totals = BTreeMap::from([
        ("qty".to_string(), ReportValue::Int(totals_acc.qty)),
        ("revenue".to_string(), ReportValue::Int(totals_acc.revenue)),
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
            "gp_pct",
            "report.col.gpPct",
            "GP %",
            ReportColumnType::Pct,
        ));
        totals.insert("cost".to_string(), ReportValue::Int(totals_acc.cost));
        totals.insert(
            "gross_profit".to_string(),
            ReportValue::Int(totals_acc.profit()),
        );
        totals.insert(
            "gp_pct".to_string(),
            gp_value(totals_acc.profit(), totals_acc.revenue),
        );
    }

    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.category",
        label: "Category",
        value: chosen_name(&categories, category_id),
    });
    filters.push(FilterLine {
        label_key: "report.filter.make",
        label: "Make",
        value: chosen(&makes, f.make_id, "All makes"),
    });
    filters.push(FilterLine {
        label_key: "report.filter.vehicleModel",
        label: "Vehicle model",
        value: chosen(&models, f.vehicle_model_id, "All models"),
    });
    filters.push(FilterLine {
        label_key: "report.filter.supplier",
        label: "Supplier",
        value: chosen(&suppliers, f.supplier_id, "All suppliers"),
    });
    let mut options = BTreeMap::new();
    options.insert(
        "categories".to_string(),
        categories
            .iter()
            .filter(|c| c.is_active)
            .map(|c| ReportOption {
                value: text(&c.name),
                label: c.name.clone(),
            })
            .collect(),
    );
    options.insert("makes".to_string(), options_of(&makes));
    options.insert("vehicle_models".to_string(), options_of(&models));
    options.insert("suppliers".to_string(), options_of(&suppliers));

    Ok(Frame {
        report: ReportId::SalesByItem,
        title_key: "rep.name.sales_by_item",
        title: "Sales by item",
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

/// The name of a category id for the filter line (`All categories` without one).
fn chosen_name(categories: &[sl_contract::refdata::RefEntry], id: Option<i64>) -> String {
    id.and_then(|id| categories.iter().find(|c| c.id == Some(id)))
        .map_or_else(|| "All categories".to_string(), |c| c.name.clone())
}

/// F18 sales by category, make, customer or salesperson: net revenue, FIFO cost and
/// gross profit of each group in the period.
fn sales_by_group(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
    group: Group,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let rows = movements(tx, from, to, &SalesMovementFilter::default())?;

    // Keyed by (label, id) so the report sorts by name.
    let mut groups: BTreeMap<(String, i64), Acc> = BTreeMap::new();
    for m in &rows {
        let (label, id) = match group {
            Group::Category => (
                m.category_name
                    .clone()
                    .unwrap_or_else(|| NO_NAME.to_string()),
                0,
            ),
            Group::Make => (
                m.make_name.clone().unwrap_or_else(|| NO_NAME.to_string()),
                0,
            ),
            Group::Customer => (
                m.customer_name
                    .clone()
                    .unwrap_or_else(|| "Walk-in".to_string()),
                m.customer_id.unwrap_or(0),
            ),
            Group::Salesperson => (
                m.salesperson_name
                    .clone()
                    .unwrap_or_else(|| NO_NAME.to_string()),
                m.salesperson_user_id.unwrap_or(0),
            ),
        };
        groups
            .entry((label, id))
            .or_default()
            .add(m.qty, m.amount, m.cost);
    }

    let mut totals_acc = Acc::default();
    let mut lines = Vec::with_capacity(groups.len());
    for (i, ((label, _), acc)) in groups.iter().enumerate() {
        totals_acc.add(acc.qty, acc.revenue, acc.cost);
        let mut line = Line::new(format!("g{i}"))
            .put("label", text(label))
            .put("revenue", ReportValue::Int(acc.revenue));
        if show_cost {
            line = line
                .put("cost", ReportValue::Int(acc.cost))
                .put("gross_profit", ReportValue::Int(acc.profit()))
                .put("gp_pct", gp_value(acc.profit(), acc.revenue));
        }
        lines.push(line);
    }

    let (label_key, label_text, title_key, title) = match group {
        Group::Category => (
            "report.col.category",
            "Category",
            "rep.name.sales_by_category",
            "Sales by category",
        ),
        Group::Make => (
            "report.col.make",
            "Make",
            "rep.name.sales_by_make",
            "Sales by make",
        ),
        Group::Customer => (
            "report.col.customer",
            "Customer",
            "rep.name.sales_by_customer",
            "Sales by customer",
        ),
        Group::Salesperson => (
            "report.col.salesperson",
            "Salesperson",
            "rep.name.sales_by_salesperson",
            "Sales by salesperson",
        ),
    };
    let report = match group {
        Group::Category => ReportId::SalesByCategory,
        Group::Make => ReportId::SalesByMake,
        Group::Customer => ReportId::SalesByCustomer,
        Group::Salesperson => ReportId::SalesBySalesperson,
    };
    let mut cols = vec![
        col("label", label_key, label_text, ReportColumnType::Text),
        col(
            "revenue",
            "report.col.revenue",
            "Revenue",
            ReportColumnType::Money,
        ),
    ];
    let mut totals =
        BTreeMap::from([("revenue".to_string(), ReportValue::Int(totals_acc.revenue))]);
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
            "gp_pct",
            "report.col.gpPct",
            "GP %",
            ReportColumnType::Pct,
        ));
        totals.insert("cost".to_string(), ReportValue::Int(totals_acc.cost));
        totals.insert(
            "gross_profit".to_string(),
            ReportValue::Int(totals_acc.profit()),
        );
        totals.insert(
            "gp_pct".to_string(),
            gp_value(totals_acc.profit(), totals_acc.revenue),
        );
    }

    Ok(Frame {
        report,
        title_key,
        title,
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters: period_lines(from, to),
        options: Default::default(),
        cols,
        lines,
        totals,
    }
    .finish())
}

/// One document of the gross profit report: a sales invoice, or a return that has no
/// invoice (its own row, so the totals tie to the sales by item report).
#[derive(Default)]
struct Doc {
    number: Option<String>,
    customer: Option<String>,
    invoice_id: Option<i64>,
    acc: Acc,
}

/// F18 gross profit by invoice: net sales (after the returns against the invoice),
/// FIFO cost and gross profit of each invoice sold in the period.
fn gross_profit_by_invoice(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let rows = movements(tx, from, to, &SalesMovementFilter::default())?;

    // Ordered by date, then by document key.
    let mut docs: BTreeMap<(String, String), Doc> = BTreeMap::new();
    for m in &rows {
        let (date, key) = match m.invoice_id {
            Some(id) => (
                m.invoice_date
                    .clone()
                    .unwrap_or_else(|| m.business_date.clone()),
                format!("i{id}"),
            ),
            None => (m.business_date.clone(), format!("r{}", m.doc_id)),
        };
        let doc = docs.entry((date, key)).or_insert_with(|| Doc {
            number: if m.invoice_id.is_some() {
                m.invoice_no.clone()
            } else {
                m.doc_no.clone()
            },
            customer: m.customer_name.clone(),
            invoice_id: m.invoice_id,
            acc: Acc::default(),
        });
        doc.acc.add(0, m.amount, m.cost);
    }

    let mut totals_acc = Acc::default();
    let mut lines = Vec::with_capacity(docs.len());
    for ((date, key), doc) in &docs {
        totals_acc.add(0, doc.acc.revenue, doc.acc.cost);
        let mut line = Line::new(key.clone())
            .put("date", text(date))
            .put("number", opt_text(doc.number.clone()))
            .put("customer", opt_text(doc.customer.clone()))
            .put("net", ReportValue::Int(doc.acc.revenue));
        if let Some(id) = doc.invoice_id {
            line = line.drill("sales.invoice.view", &[("id", ReportValue::Int(id))]);
        }
        if show_cost {
            line = line
                .put("cost", ReportValue::Int(doc.acc.cost))
                .put("gross_profit", ReportValue::Int(doc.acc.profit()))
                .put("gp_pct", gp_value(doc.acc.profit(), doc.acc.revenue));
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
            "customer",
            "report.col.customer",
            "Customer",
            ReportColumnType::Text,
        ),
        col("net", "report.col.net", "Net", ReportColumnType::Money),
    ];
    let mut totals = BTreeMap::from([("net".to_string(), ReportValue::Int(totals_acc.revenue))]);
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
            "gp_pct",
            "report.col.gpPct",
            "GP %",
            ReportColumnType::Pct,
        ));
        totals.insert("cost".to_string(), ReportValue::Int(totals_acc.cost));
        totals.insert(
            "gross_profit".to_string(),
            ReportValue::Int(totals_acc.profit()),
        );
        totals.insert(
            "gp_pct".to_string(),
            gp_value(totals_acc.profit(), totals_acc.revenue),
        );
    }

    Ok(Frame {
        report: ReportId::GrossProfitByInvoice,
        title_key: "rep.name.gross_profit_by_invoice",
        title: "Gross profit by invoice",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters: period_lines(from, to),
        options: Default::default(),
        cols,
        lines,
        totals,
    }
    .finish())
}

/// F18 sales returns register: each posted return with its original invoice, value and
/// reason (F07).
fn sales_returns(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let reason = match f.reason.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        Some(code) => {
            let label = RETURN_REASONS
                .iter()
                .find(|(c, _)| *c == code)
                .map(|(_, l)| *l)
                .ok_or_else(|| AppError::invalid("reason", "NOT_FOUND", "Unknown return reason"))?;
            Some((code.to_string(), label))
        }
        None => None,
    };
    let rows = tx.reports().sales_returns(
        Some(&from.format()),
        Some(&to.format()),
        reason.as_ref().map(|(c, _)| c.as_str()),
    )?;

    let mut total = 0i64;
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        total += r.net_total;
        let reason_cell = r.reason_code.as_ref().map_or(ReportValue::Null, |c| {
            ReportValue::Text(format!("report.reason.{c}"))
        });
        let shown = r
            .reason_code
            .as_ref()
            .and_then(|c| RETURN_REASONS.iter().find(|(code, _)| code == c))
            .map(|(_, l)| (*l).to_string())
            .unwrap_or_default();
        lines.push(
            Line::new(r.id.to_string())
                .put("date", text(&r.business_date))
                .put("number", opt_text(r.number))
                .put("original_invoice", opt_text(r.original_invoice_no))
                .put("customer", opt_text(r.customer_name))
                .put("amount", ReportValue::Int(r.net_total))
                .put("reason", reason_cell)
                .show("reason", ReportValue::Text(shown)),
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
            "original_invoice",
            "report.col.originalInvoice",
            "Original invoice",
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
            "reason",
            "report.col.reason",
            "Reason",
            ReportColumnType::Label,
        ),
    ];
    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.reason",
        label: "Reason",
        value: reason.map_or_else(|| "All reasons".to_string(), |(_, l)| l.to_string()),
    });
    Ok(Frame {
        report: ReportId::SalesReturns,
        title_key: "rep.name.sales_returns",
        title: "Sales returns register",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options: Default::default(),
        cols,
        lines,
        totals: BTreeMap::from([("amount".to_string(), ReportValue::Int(total))]),
    }
    .finish())
}

/// Quotation statuses in English for files and print.
fn status_word(code: &str) -> &'static str {
    match code {
        "DRAFT" => "Draft",
        "ISSUED" => "Issued",
        "CONVERTED" => "Converted",
        "CANCELLED" => "Cancelled",
        _ => "Other",
    }
}

/// F18 quotations: one row per line of the current revision of each quotation (F08),
/// with the quantity, price and amount. Quotations post nothing (no stock, no journal).
fn quotations(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let status = match f
        .doc_status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(s) if QUOTATION_STATUSES.contains(&s) => Some(s.to_string()),
        Some(_) => {
            return Err(AppError::invalid(
                "doc_status",
                "NOT_FOUND",
                "Unknown quotation status",
            ));
        }
        None => None,
    };
    let query = f
        .query
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_string);
    let rows = tx.reports().quotation_lines(&QuotationReportFilter {
        from: Some(from.format()),
        to: Some(to.format()),
        status: status.clone(),
        query: query.clone(),
    })?;

    let mut total = 0i64;
    let mut lines = Vec::with_capacity(rows.len());
    for (i, r) in rows.into_iter().enumerate() {
        total += r.amount;
        let item = item_label(r.item_code.as_deref().unwrap_or(""), &r.description);
        lines.push(
            Line::new(format!("q{i}"))
                .put("date", text(&r.business_date))
                .put("number", opt_text(r.number))
                .put("customer", opt_text(r.customer_name))
                .put("item", text(&item))
                .put("qty", ReportValue::Int(r.qty))
                .put("price", ReportValue::Int(r.net_unit_price))
                .put("amount", ReportValue::Int(r.amount))
                .put("status", text(&r.status))
                .show("status", text(status_word(&r.status))),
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
        col("item", "report.col.item", "Item", ReportColumnType::Text),
        col("qty", "report.col.qty", "Quantity", ReportColumnType::Qty),
        col(
            "price",
            "report.col.price",
            "Price",
            ReportColumnType::Money,
        ),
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
    ];
    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.status",
        label: "Status",
        value: status.as_deref().map_or("All", status_word).to_string(),
    });
    if let Some(q) = query {
        filters.push(FilterLine {
            label_key: "report.filter.query",
            label: "Search",
            value: q,
        });
    }
    Ok(Frame {
        report: ReportId::Quotations,
        title_key: "rep.name.quotations",
        title: "Quotations",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options: Default::default(),
        cols,
        lines,
        totals: BTreeMap::from([("amount".to_string(), ReportValue::Int(total))]),
    }
    .finish())
}

/// F18 insurance claim bills: each bill of the current revision (F09) with its insurer,
/// claim, vehicle and amount.
fn insurance_bills(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let status = match f
        .doc_status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(s) if BILL_STATUSES.contains(&s) => Some(s.to_string()),
        Some(_) => {
            return Err(AppError::invalid(
                "doc_status",
                "NOT_FOUND",
                "Unknown insurance bill status",
            ));
        }
        None => None,
    };
    let insurer = f
        .insurer
        .as_deref()
        .map(str::trim)
        .filter(|i| !i.is_empty())
        .map(str::to_string);
    let salespeople = user_options(tx)?;
    let rows = tx.reports().insurance_bills(&InsuranceReportFilter {
        from: Some(from.format()),
        to: Some(to.format()),
        salesperson_user_id: f.salesperson_user_id,
        status: status.clone(),
        insurer: insurer.clone(),
    })?;

    let mut total = 0i64;
    let mut lines = Vec::with_capacity(rows.len());
    for r in rows {
        total += r.net_total;
        lines.push(
            Line::new(r.bill_id.to_string())
                .put("date", text(&r.business_date))
                .put("number", opt_text(r.number))
                .put("insurer", opt_text(r.insurer_name))
                .put("claim_no", opt_text(r.claim_no))
                .put("vehicle_no", opt_text(r.vehicle_no))
                .put("amount", ReportValue::Int(r.net_total))
                .put("status", text(&r.status))
                .show("status", text(status_word(&r.status))),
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
            "insurer",
            "report.col.insurer",
            "Insurer",
            ReportColumnType::Text,
        ),
        col(
            "claim_no",
            "report.col.claimNo",
            "Claim no.",
            ReportColumnType::Mono,
        ),
        col(
            "vehicle_no",
            "report.col.vehicleNo",
            "Vehicle no.",
            ReportColumnType::Mono,
        ),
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
    ];
    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.salesperson",
        label: "Salesperson",
        value: chosen_in(&salespeople, f.salesperson_user_id, "All salespeople"),
    });
    filters.push(FilterLine {
        label_key: "report.filter.status",
        label: "Status",
        value: status.as_deref().map_or("All", status_word).to_string(),
    });
    if let Some(i) = insurer {
        filters.push(FilterLine {
            label_key: "report.filter.insurer",
            label: "Insurer",
            value: i,
        });
    }
    let mut options = BTreeMap::new();
    options.insert("salespeople".to_string(), salespeople);
    Ok(Frame {
        report: ReportId::InsuranceBills,
        title_key: "rep.name.insurance_bills",
        title: "Insurance claim bills",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options,
        cols,
        lines,
        totals: BTreeMap::from([("amount".to_string(), ReportValue::Int(total))]),
    }
    .finish())
}

/// F18 price override log: lines sold below the cost floor under a supervisor approval
/// (F06-FR-007), with the approver and the reason. The minimum price is the cost floor
/// the line was checked against, so it needs `items.view_cost`.
fn price_override_log(
    tx: &dyn Tx,
    actor: &Actor,
    f: &ReportFilters,
    today: DateYmd,
    stamp: &Stamp,
) -> AppResult<Built> {
    let (from, to) = period(f, today)?;
    let show_cost = actor.allows(ITEMS_VIEW_COST);
    let users = user_options(tx)?;
    let rows = tx.reports().price_overrides(
        SALES_INVOICE_PRICE_BELOW_COST,
        Some(&from.format()),
        Some(&to.format()),
        f.user_id,
    )?;

    let mut lines = Vec::with_capacity(rows.len());
    for (i, r) in rows.into_iter().enumerate() {
        let mut line = Line::new(format!("o{i}"))
            .put("date", text(&r.business_date))
            .put("invoice", opt_text(r.invoice_no))
            .put("item", text(&item_label(&r.item_code, &r.item_description)))
            .put("price", ReportValue::Int(r.net_unit_price))
            .put("approver", opt_text(r.approver_name))
            .put("reason", text(&r.reason))
            .drill(
                "sales.invoice.view",
                &[("id", ReportValue::Int(r.invoice_id))],
            );
        if show_cost {
            line = line.put(
                "minimum_price",
                ReportValue::Int(stock::unit_cost_of(r.cost_amount, r.qty)),
            );
        }
        lines.push(line);
    }

    let mut cols = vec![
        col("date", "report.col.date", "Date", ReportColumnType::Date),
        col(
            "invoice",
            "report.col.invoice",
            "Invoice",
            ReportColumnType::Mono,
        ),
        col("item", "report.col.item", "Item", ReportColumnType::Text),
    ];
    if show_cost {
        cols.push(col(
            "minimum_price",
            "report.col.minimumPrice",
            "Minimum price",
            ReportColumnType::Money,
        ));
    }
    cols.push(col(
        "price",
        "report.col.priceGiven",
        "Price given",
        ReportColumnType::Money,
    ));
    cols.push(col(
        "approver",
        "report.col.approver",
        "Approver",
        ReportColumnType::Text,
    ));
    cols.push(col(
        "reason",
        "report.col.reason",
        "Reason",
        ReportColumnType::Text,
    ));

    let mut filters = period_lines(from, to);
    filters.push(FilterLine {
        label_key: "report.filter.user",
        label: "User",
        value: chosen_in(&users, f.user_id, "All users"),
    });
    let mut options = BTreeMap::new();
    options.insert("users".to_string(), users);
    Ok(Frame {
        report: ReportId::PriceOverrideLog,
        title_key: "rep.name.price_override_log",
        title: "Price override log",
        stamp,
        can_export: actor.allows(sl_contract::permissions::REPORTS_EXPORT),
        file_date: to.format(),
        filters,
        options,
        cols,
        lines,
        totals: BTreeMap::new(),
    }
    .finish())
}
