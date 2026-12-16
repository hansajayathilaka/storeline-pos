//! F13 goods receiving (GRN): drafts and resume, line pricing, validation, posting
//! (stock, payables, GL, prices, number series, audit in one transaction), reversal,
//! print and the register. Business rules live here and in `sl_domain::purchasing`
//! (CLAUDE.md rules 1–5, 8–9, 11).

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::inventory::{self, NegativeGate, Source};
use crate::ledger::{self, LineAccount, PostEntry, PostLine};
use crate::number_series::allocate_number;
use crate::ports::{
    GrnExtraCostRow, GrnLineRow, GrnRow, GrnSearch, NewApEntry, NewGrn, NewGrnExtraCost,
    NewGrnLine, PriceHistoryRecord, PurchaseTerms, SupplierRow, Tx,
};
use crate::tax;
use sl_contract::common::{FieldError, Warning};
use sl_contract::dto::{
    ApOpenItem, DocumentTextResponse, ExtraCostPayee, GrnCalculateLineRequest,
    GrnCalculateLineResponse, GrnDetail, GrnExtraCostDetail, GrnIdRequest, GrnLabelLine,
    GrnLineDetail, GrnLineInput, GrnNewDraftRequest, GrnPaymentType, GrnPostRequest,
    GrnPostResponse, GrnRegisterRequest, GrnRegisterResponse, GrnRegisterRow, GrnReverseRequest,
    GrnSaveDraftRequest, GrnSearchRequest, GrnSearchResponse, GrnStatus, GrnSummary, GrnTotals,
    GrnValidateResponse, SupplierIdRequest, SupplierPayablesResponse,
};
use sl_contract::permissions::{
    ITEMS_EDIT_PRICE, ITEMS_VIEW_COST, PAYABLES_ADJUST, PAYABLES_PAYMENT, STOCK_RECEIVE,
    STOCK_RECEIVE_POST, STOCK_RECEIVE_REVERSE, STOCK_VIEW,
};
use sl_domain::date::DateYmd;
use sl_domain::gl::{self, PostingFlags};
use sl_domain::money::Money;
use sl_domain::pct::Pct;
use sl_domain::pricing::RetailRounding;
use sl_domain::purchasing::{self as pur, PurchasingError};
use sl_domain::qty::Qty;
use sl_domain::stock::MovementKind;
use std::collections::BTreeMap;

/// F13-AC-006 / F13-FR-007 warning keys (acknowledged through `acknowledged_warnings`).
pub const DUPLICATE_SUPPLIER_INVOICE: &str = "DUPLICATE_SUPPLIER_INVOICE";
pub const INVOICE_TOTAL_DIFFERENCE: &str = "INVOICE_TOTAL_DIFFERENCE";

/// One GRN line with its prices resolved (F13-FR-002..004).
#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub item_id: i64,
    pub qty: i64,
    pub supplier_price: i64,
    pub discount: Pct,
    pub margin: Pct,
    pub unit_cost: Money,
    pub value: Money,
    pub selling: Money,
    pub previous_selling: i64,
    pub update_price: bool,
    pub label_qty: i64,
}

fn not_found() -> AppError {
    AppError::not_found("GRN not found")
}

/// Tag a payables line with its supplier, so the ledger can run per-party views
/// later (F16 party lines).
pub(crate) fn with_party(mut line: PostLine, supplier_id: i64) -> PostLine {
    line.party = Some(("SUPPLIER".to_string(), supplier_id));
    line
}

fn map_pur(e: PurchasingError) -> AppError {
    match e {
        PurchasingError::Discount(_) => AppError::invalid(
            "discount_bp",
            "RANGE",
            "Discount must be between 0 % and 100 %",
        ),
        PurchasingError::NegativeAmount => {
            AppError::invalid("amount", "NEGATIVE", "An amount cannot be negative")
        }
        PurchasingError::NonPositiveQty => {
            AppError::invalid("qty", "NOT_POSITIVE", "Quantity must be positive")
        }
        PurchasingError::NoValueToAllocate => AppError::invalid(
            "extra_costs",
            "NO_VALUE",
            "Extra costs need lines with a value to spread over",
        ),
    }
}

fn parse_status(s: &str) -> AppResult<GrnStatus> {
    match s {
        "DRAFT" => Ok(GrnStatus::Draft),
        "POSTED" => Ok(GrnStatus::Posted),
        "REVERSED" => Ok(GrnStatus::Reversed),
        other => Err(AppError::internal(format!("unknown GRN status {other}"))),
    }
}

fn status_text(s: GrnStatus) -> &'static str {
    match s {
        GrnStatus::Draft => "DRAFT",
        GrnStatus::Posted => "POSTED",
        GrnStatus::Reversed => "REVERSED",
    }
}

fn payment_text(p: GrnPaymentType) -> &'static str {
    match p {
        GrnPaymentType::Credit => "CREDIT",
        GrnPaymentType::Cash => "CASH",
    }
}

fn parse_payment(s: &str) -> AppResult<GrnPaymentType> {
    match s {
        "CREDIT" => Ok(GrnPaymentType::Credit),
        "CASH" => Ok(GrnPaymentType::Cash),
        other => Err(AppError::internal(format!("unknown payment type {other}"))),
    }
}

fn payee_text(p: ExtraCostPayee) -> &'static str {
    match p {
        ExtraCostPayee::Supplier => "SUPPLIER",
        ExtraCostPayee::Other => "OTHER",
        ExtraCostPayee::Cash => "CASH",
    }
}

fn parse_payee(s: &str) -> AppResult<ExtraCostPayee> {
    match s {
        "SUPPLIER" => Ok(ExtraCostPayee::Supplier),
        "OTHER" => Ok(ExtraCostPayee::Other),
        "CASH" => Ok(ExtraCostPayee::Cash),
        other => Err(AppError::internal(format!(
            "unknown extra-cost payee {other}"
        ))),
    }
}

/// `pricing.retail_rounding` (F13-BR-003).
pub(crate) fn rounding(tx: &dyn Tx) -> AppResult<RetailRounding> {
    let overrides = tx.settings().overrides()?;
    let values = crate::settings::current_values(&overrides);
    let text = values
        .get("pricing.retail_rounding")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("NEAREST_5")
        .to_string();
    Ok(pur::rounding_from_setting(&text))
}

fn parse_date_field(field: &str, value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value).map_err(|_| AppError::invalid(field, "DATE", "Enter a valid date"))
}

fn stored_date(value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value).map_err(|e| AppError::internal(format!("stored date: {e}")))
}

/// A draft that can still change. Posted and reversed GRNs are never edited (F13-FR-012).
pub(crate) fn draft_grn(tx: &dyn Tx, id: i64) -> AppResult<GrnRow> {
    let row = tx.purchasing().grn(id)?.ok_or_else(not_found)?;
    if row.status != "DRAFT" {
        return Err(AppError::conflict("This GRN is posted and cannot change")
            .with_details(serde_json::json!({ "reason": "POSTED" })));
    }
    Ok(row)
}

fn supplier_row(tx: &dyn Tx, supplier_id: i64) -> AppResult<SupplierRow> {
    let s = tx
        .suppliers()
        .get(supplier_id)?
        .ok_or_else(|| AppError::not_found("Supplier not found"))?;
    if !s.is_active {
        return Err(AppError::invalid(
            "supplier_id",
            "INACTIVE",
            "This supplier is inactive",
        ));
    }
    Ok(s)
}

/// Resolve the lines of a draft. Omitted rates take the defaults of F13-FR-003: the
/// item's last supplier price, the previous line's discount and margin, and on the
/// first line the item's last discount and its category's default margin.
fn resolve_lines(
    tx: &dyn Tx,
    lines: &[GrnLineInput],
    rounding: RetailRounding,
) -> AppResult<Vec<Resolved>> {
    let mut out: Vec<Resolved> = Vec::with_capacity(lines.len());
    for l in lines {
        let item = tx
            .items()
            .get(l.item_id)?
            .ok_or_else(|| AppError::not_found("Item not found"))?;
        if !item.is_active {
            return Err(AppError::invalid(
                "item_id",
                "INACTIVE",
                "This item is inactive",
            ));
        }
        if l.qty <= 0 {
            return Err(AppError::invalid(
                "qty",
                "NOT_POSITIVE",
                "Quantity must be positive",
            ));
        }
        let defaults = tx.purchasing().purchase_defaults(l.item_id)?;
        let prev = out.last();
        let supplier_price = l
            .supplier_price
            .or(defaults.last_supplier_price)
            .unwrap_or(item.last_cost);
        let discount = match l.discount_bp {
            Some(bp) => Pct::from_bp(bp),
            None => Pct::from_bp(match prev {
                Some(p) => p.discount.bp(),
                None => i32::try_from(item.last_supplier_discount_bp).unwrap_or(0),
            }),
        };
        let margin = match l.margin_bp {
            Some(bp) => Pct::from_bp(bp),
            None => Pct::from_bp(match prev {
                Some(p) => p.margin.bp(),
                None => i32::try_from(defaults.category_margin_bp.unwrap_or(0)).unwrap_or(0),
            }),
        };
        let prices = pur::line_prices(
            Money(supplier_price),
            discount,
            margin,
            Money(item.selling_price),
            rounding,
        )
        .map_err(map_pur)?;
        let selling = l.selling_price.map_or(prices.selling, Money);
        if selling.cents() < 0 {
            return Err(AppError::invalid(
                "selling_price",
                "NEGATIVE",
                "A selling price cannot be negative",
            ));
        }
        let value = pur::line_value(prices.unit_cost, Qty(l.qty));
        let update_price = l
            .update_price
            .unwrap_or(selling.cents() != item.selling_price);
        out.push(Resolved {
            item_id: item.id,
            qty: l.qty,
            supplier_price,
            discount,
            margin,
            unit_cost: prices.unit_cost,
            value,
            selling,
            previous_selling: item.selling_price,
            update_price,
            // F13-FR-002: labels default to the quantity, in whole units (rounded up).
            label_qty: l.label_qty.unwrap_or((l.qty + 999) / 1000),
        });
    }
    Ok(out)
}

fn to_new_line(r: &Resolved, line_no: i64, share: i64) -> NewGrnLine {
    NewGrnLine {
        line_no,
        item_id: r.item_id,
        qty: r.qty,
        supplier_price: r.supplier_price,
        discount_bp: i64::from(r.discount.bp()),
        unit_cost: r.unit_cost.cents(),
        landed_unit_cost: landed_unit(r.value.cents() + share, r.qty),
        margin_bp: i64::from(r.margin.bp()),
        selling_price: r.selling.cents(),
        update_price: r.update_price,
        previous_selling_price: Some(r.previous_selling),
        value: r.value.cents(),
        label_qty: r.label_qty,
        extra_cost_share: share,
        tax_code_id: None,
        tax_amount: 0,
    }
}

/// Cents per unit of a landed value, rounded half up (informational; the layers hold
/// the exact split, see `landed_pieces`).
fn landed_unit(landed: i64, qty: i64) -> i64 {
    if qty <= 0 {
        return 0;
    }
    let q = i128::from(qty);
    let num = 1000 * i128::from(landed) * 2 + q;
    i64::try_from(num / (2 * q)).unwrap_or(0)
}

/// Why an account cannot take an extra cost paid to "OTHER" (F13-FR-006), or `None`.
/// The rule is the manual-line rule (F16-BR-002): a control account is system-only, so
/// a GRN may not credit AP or inventory directly, which would break IC-4 and IC-6. An
/// inactive account takes no postings. It is checked when the draft is saved and again
/// when the GRN is posted, so a row written past the service is still refused.
fn extra_cost_account_problem(tx: &dyn Tx, account_id: i64) -> AppResult<Option<String>> {
    let Some(account) = tx.gl().account(account_id)? else {
        return Ok(Some("GL account not found".to_string()));
    };
    Ok(gl::manual_line_allowed(PostingFlags {
        is_control: account.is_control,
        allow_manual: account.allow_manual,
        is_active: account.is_active,
    })
    .err()
    .map(|e| format!("Account {} cannot take an extra cost: {e}", account.code)))
}

fn new_extras(
    tx: &dyn Tx,
    supplier_id: i64,
    costs: &[sl_contract::dto::GrnExtraCostInput],
) -> AppResult<Vec<NewGrnExtraCost>> {
    let mut out = Vec::with_capacity(costs.len());
    for c in costs {
        if c.description.trim().is_empty() {
            return Err(AppError::invalid(
                "extra_costs",
                "REQUIRED",
                "Describe each extra cost",
            ));
        }
        if c.amount <= 0 {
            return Err(AppError::invalid(
                "extra_costs",
                "NOT_POSITIVE",
                "An extra cost must be positive",
            ));
        }
        let payee = match c.payable_to {
            ExtraCostPayee::Supplier => {
                let payee_id = c.payee_supplier_id.unwrap_or(supplier_id);
                supplier_row(tx, payee_id)?;
                (Some(payee_id), None)
            }
            ExtraCostPayee::Other => {
                let account = c.gl_account_id.ok_or_else(|| {
                    AppError::invalid(
                        "extra_costs",
                        "REQUIRED",
                        "Choose the account an extra cost is paid to",
                    )
                })?;
                if let Some(problem) = extra_cost_account_problem(tx, account)? {
                    return Err(AppError::invalid(
                        "extra_costs",
                        "ACCOUNT_NOT_ALLOWED",
                        problem,
                    ));
                }
                (None, Some(account))
            }
            ExtraCostPayee::Cash => (None, None),
        };
        out.push(NewGrnExtraCost {
            description: c.description.trim().to_string(),
            amount: c.amount,
            payable_to: payee_text(c.payable_to).to_string(),
            payee_supplier_id: payee.0,
            gl_account_id: payee.1,
        });
    }
    Ok(out)
}

/// Totals of the lines and extra costs (F13-FR-007). Tax is 0 while the tax engine is
/// off (F17).
fn totals_of(
    resolved: &[Resolved],
    extras: &[NewGrnExtraCost],
) -> AppResult<(Money, Money, Money, Money, Money, Money)> {
    let grosses: Vec<Money> = resolved
        .iter()
        .map(|r| Money(r.supplier_price).mul_qty(Qty(r.qty)))
        .collect();
    let values: Vec<Money> = resolved.iter().map(|r| r.value).collect();
    let extra = Money(extras.iter().map(|e| e.amount).sum());
    let t = pur::totals(&grosses, &values, extra, Money::ZERO)
        .ok_or_else(|| AppError::invalid("lines", "OVERFLOW", "The totals are too large"))?;
    Ok((t.gross, t.discount, t.net, t.extra, t.tax, t.grand))
}

/// The totals as a user may see them. Money fields are costs (SEC-009): without
/// `items.view_cost` they are absent, and so is the difference from the invoice.
fn totals_view(show: bool, money: [i64; 6], invoice_total: Option<i64>) -> GrnTotals {
    let [gross, discount, net, extra, tax, grand] = money;
    if !show {
        return GrnTotals {
            gross: None,
            discount_total: None,
            net_total: None,
            extra_cost_total: None,
            tax_total: None,
            grand_total: None,
            invoice_difference: None,
        };
    }
    GrnTotals {
        gross: Some(gross),
        discount_total: Some(discount),
        net_total: Some(net),
        extra_cost_total: Some(extra),
        tax_total: Some(tax),
        grand_total: Some(grand),
        invoice_difference: pur::invoice_difference(Money(grand), invoice_total.map(Money))
            .map(|m| m.cents()),
    }
}

fn warning(code: &str, message: String, details: serde_json::Value) -> Warning {
    let mut map = BTreeMap::new();
    if let serde_json::Value::Object(obj) = details {
        for (k, v) in obj {
            map.insert(k, v);
        }
    }
    Warning {
        code: code.to_string(),
        key: code.to_string(),
        message,
        details: map,
    }
}

fn line_detail(l: &GrnLineRow, show: bool) -> AppResult<GrnLineDetail> {
    let price_change_bp = l
        .previous_selling_price
        .filter(|p| *p > 0)
        .map(|p| pur::change_bp(Money(p), Money(l.selling_price)).bp());
    Ok(GrnLineDetail {
        id: l.id,
        line_no: l.line_no,
        item_id: l.item_id,
        item_code: l.item_code.clone(),
        item_description: l.item_description.clone(),
        unit: l.unit.clone(),
        qty: l.qty,
        supplier_price: show.then_some(l.supplier_price),
        discount_bp: show.then(|| i32::try_from(l.discount_bp).unwrap_or(0)),
        margin_bp: i32::try_from(l.margin_bp).unwrap_or(0),
        previous_selling_price: l.previous_selling_price,
        selling_price: l.selling_price,
        price_change_bp,
        update_price: l.update_price,
        label_qty: l.label_qty,
        unit_cost: show.then_some(l.unit_cost),
        landed_unit_cost: show.then_some(l.landed_unit_cost),
        value: show.then_some(l.value),
        extra_cost_share: show.then_some(l.extra_cost_share),
        last_cost: show.then_some(l.last_cost),
        stock_movement_id: l.stock_movement_id,
    })
}

fn extra_detail(c: &GrnExtraCostRow) -> AppResult<GrnExtraCostDetail> {
    Ok(GrnExtraCostDetail {
        id: c.id,
        description: c.description.clone(),
        amount: c.amount,
        payable_to: parse_payee(&c.payable_to)?,
        payee_supplier_id: c.payee_supplier_id,
        gl_account_id: c.gl_account_id,
    })
}

/// The GRN as the screens and print see it. Cost fields are `null` without
/// `items.view_cost` (SEC-009).
pub(crate) fn grn_detail(tx: &dyn Tx, id: i64, show: bool) -> AppResult<GrnDetail> {
    let row = tx.purchasing().grn(id)?.ok_or_else(not_found)?;
    let lines = tx.purchasing().grn_lines(id)?;
    let extras = tx.purchasing().grn_extra_costs(id)?;
    Ok(GrnDetail {
        id: row.id,
        number: row.number.clone(),
        status: parse_status(&row.status)?,
        business_date: row.business_date.clone(),
        supplier_id: row.supplier_id,
        supplier_name: row.supplier_name.clone(),
        supplier_invoice_no: row.supplier_invoice_no.clone(),
        supplier_invoice_date: row.supplier_invoice_date.clone(),
        supplier_invoice_total: row.supplier_invoice_total,
        payment_type: parse_payment_type(&row.payment_type)?,
        notes: row.notes.clone(),
        totals: totals_view(
            show,
            [
                row.gross,
                row.discount_total,
                row.net_total,
                row.extra_cost_total,
                row.tax_total,
                row.grand_total,
            ],
            row.supplier_invoice_total,
        ),
        lines: lines
            .iter()
            .map(|l| line_detail(l, show))
            .collect::<AppResult<Vec<_>>>()?,
        extra_costs: extras
            .iter()
            .map(extra_detail)
            .collect::<AppResult<Vec<_>>>()?,
        posted_at: row.posted_at.clone(),
        reversed_at: row.reversed_at.clone(),
        printed_count: row.printed_count,
    })
}

fn parse_payment_type(s: &str) -> AppResult<GrnPaymentType> {
    parse_payment(s)
}

/// Everything `grn_validate` and `grn_post` check, computed from the stored draft.
/// Errors block posting; warnings need acknowledging (F13-FR-007, F13-AC-006).
pub(crate) struct Check {
    pub totals: GrnTotals,
    pub warnings: Vec<Warning>,
    pub errors: Vec<FieldError>,
    pub resolved: Vec<GrnLineRow>,
    pub extras: Vec<GrnExtraCostRow>,
    /// Tax of each line, `None` where it carries none (F17).
    pub plans: Vec<Option<tax::LinePlan>>,
    /// Each line's net value, before tax (F17-FR-006).
    pub nets: Vec<Money>,
    /// The GRN totals with tax (F13-FR-007).
    pub grn_totals: pur::Totals,
    /// The price basis the GRN is priced on (F17-BR-003).
    pub basis: sl_domain::tax::PriceBasis,
}

fn field_error(field: &str, code: &str, message: &str) -> FieldError {
    FieldError {
        field: field.to_string(),
        line_no: None,
        code: code.to_string(),
        message: message.to_string(),
    }
}

pub(crate) fn check_grn(tx: &dyn Tx, row: &GrnRow, show: bool) -> AppResult<Check> {
    let lines = tx.purchasing().grn_lines(row.id)?;
    let extras = tx.purchasing().grn_extra_costs(row.id)?;
    let mut errors = Vec::new();
    if row.supplier_invoice_no.trim().is_empty() {
        errors.push(field_error(
            "supplier_invoice_no",
            "REQUIRED",
            "Enter the supplier invoice number",
        ));
    }
    if lines.is_empty() {
        errors.push(field_error("lines", "REQUIRED", "Enter at least one line"));
    }
    for l in &lines {
        if !tx.items().get(l.item_id)?.is_some_and(|i| i.is_stock) {
            errors.push(FieldError {
                field: "item_id".into(),
                line_no: Some(i32::try_from(l.line_no).unwrap_or(0)),
                code: "NOT_STOCK".into(),
                message: "Only stock items can be received".into(),
            });
        }
    }
    // Repeats the save-time check: a GRN posts only to accounts that take manual lines.
    for c in &extras {
        if c.payable_to == "OTHER" {
            let problem = match c.gl_account_id {
                Some(account) => extra_cost_account_problem(tx, account)?,
                None => Some("Choose the account an extra cost is paid to".to_string()),
            };
            if let Some(problem) = problem {
                errors.push(field_error("extra_costs", "ACCOUNT_NOT_ALLOWED", &problem));
            }
        }
    }
    // F17-FR-006: tax per line on the billed value (inside it when prices are inclusive, on top
    // when exclusive). Recoverable and non-recoverable tax are both kept on the line.
    let basis = tax::settings(tx)?;
    let grn_date = stored_date(&row.business_date)?.format();
    let mut plans: Vec<Option<tax::LinePlan>> = Vec::with_capacity(lines.len());
    for l in &lines {
        let code = tx.items().get(l.item_id)?.and_then(|i| i.tax_code_id);
        match tax::plan_line(tx, &basis, &grn_date, code, Money(l.value))? {
            Ok(plan) => plans.push(plan),
            Err(problem) => {
                errors.push(FieldError {
                    field: "tax_code".into(),
                    line_no: Some(i32::try_from(l.line_no).unwrap_or(0)),
                    code: problem.into(),
                    message: tax::problem_text(problem).into(),
                });
                plans.push(None);
            }
        }
    }
    let values: Vec<Money> = lines.iter().map(|l| Money(l.value)).collect();
    let nets: Vec<Money> = lines
        .iter()
        .zip(&plans)
        .map(|(l, p)| p.as_ref().map_or(Money(l.value), |p| p.taxable))
        .collect();
    let tax_total = Money::sum(plans.iter().flatten().map(|p| p.tax)).unwrap_or(Money::ZERO);
    let extra_total: i64 = extras.iter().map(|e| e.amount).sum();
    if extra_total > 0
        && let Err(e) = pur::extra_cost_shares(Money(extra_total), &nets)
    {
        errors.push(field_error(
            "extra_costs",
            "NO_VALUE",
            &map_pur(e).to_string(),
        ));
    }
    let grosses: Vec<Money> = lines
        .iter()
        .map(|l| Money(l.supplier_price).mul_qty(Qty(l.qty)))
        .collect();
    let t = pur::totals_taxed(&grosses, &values, &nets, Money(extra_total), tax_total)
        .ok_or_else(|| AppError::invalid("lines", "OVERFLOW", "The totals are too large"))?;
    if !lines.is_empty() && t.grand.cents() == 0 {
        errors.push(field_error(
            "lines",
            "ZERO_VALUE",
            "A GRN must have a value",
        ));
    }
    let totals = totals_view(
        show,
        [
            t.gross.cents(),
            t.discount.cents(),
            t.net.cents(),
            t.extra.cents(),
            t.tax.cents(),
            t.grand.cents(),
        ],
        row.supplier_invoice_total,
    );
    let mut warnings = Vec::new();
    if !row.supplier_invoice_no.trim().is_empty()
        && let Some(number) = tx.purchasing().duplicate_invoice(
            row.supplier_id,
            row.supplier_invoice_no.trim(),
            row.id,
        )?
    {
        warnings.push(warning(
            DUPLICATE_SUPPLIER_INVOICE,
            format!(
                "Supplier invoice {} was already received on {number}",
                row.supplier_invoice_no
            ),
            serde_json::json!({ "grn_number": number }),
        ));
    }
    if pur::needs_invoice_confirmation(pur::invoice_difference(
        t.grand,
        row.supplier_invoice_total.map(Money),
    )) {
        let diff = pur::invoice_difference(t.grand, row.supplier_invoice_total.map(Money))
            .map_or(0, |m| m.cents());
        warnings.push(warning(
            INVOICE_TOTAL_DIFFERENCE,
            format!(
                "The GRN total differs from the supplier invoice total by {}",
                money_text(diff)
            ),
            serde_json::json!({ "difference": diff }),
        ));
    }
    Ok(Check {
        totals,
        warnings,
        errors,
        resolved: lines,
        extras,
        plans,
        nets,
        grn_totals: t,
        basis: basis.basis,
    })
}

fn warnings_ack(warnings: &[Warning], acknowledged: &[String]) -> (Vec<Warning>, Vec<Warning>) {
    warnings
        .iter()
        .cloned()
        .partition(|w| acknowledged.iter().any(|a| a == &w.key))
}

fn label_lines(lines: &[GrnLineRow]) -> Vec<GrnLabelLine> {
    lines
        .iter()
        .map(|l| GrnLabelLine {
            item_id: l.item_id,
            item_code: l.item_code.clone(),
            item_description: l.item_description.clone(),
            label_qty: l.label_qty,
            selling_price: l.selling_price,
        })
        .collect()
}

impl App {
    /// F13-FR-010 / F12 §6: the supplier's open payables items and balance (Σ open amounts).
    pub fn supplier_payables_get(
        &self,
        ctx: &Ctx,
        req: SupplierIdRequest,
    ) -> AppResult<SupplierPayablesResponse> {
        // F12: supplier balances are a payables view (users-and-roles: payables.*).
        self.authorize_any(ctx, &[PAYABLES_PAYMENT, PAYABLES_ADJUST])?;
        self.read(|tx| {
            tx.suppliers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Supplier not found"))?;
            let entries = tx.purchasing().ap_entries(req.id)?;
            // A reversed GRN's rows net to zero: its GRN and extra-cost rows and the
            // GRN_REVERSAL row that offsets them are all dead, so none is open. (An
            // allocation cannot close them: `ap_allocations` takes positive amounts only.)
            let reversed: std::collections::BTreeSet<i64> = entries
                .iter()
                .filter(|e| e.doc_type == "GRN_REVERSAL")
                .map(|e| e.doc_id)
                .collect();
            let open_items = entries
                .into_iter()
                .filter(|e| match e.doc_type.as_str() {
                    "GRN_REVERSAL" => false,
                    "GRN" | "GRN_EXTRA_COST" => !reversed.contains(&e.doc_id),
                    _ => true,
                })
                .map(|e| ApOpenItem {
                    id: e.id,
                    business_date: e.business_date,
                    doc_type: e.doc_type,
                    doc_no: e.doc_no,
                    supplier_invoice_no: e.supplier_invoice_no,
                    amount: e.amount,
                    allocated: e.allocated,
                    open_amount: e.amount - e.allocated,
                })
                .filter(|i| i.open_amount != 0)
                .collect();
            Ok(SupplierPayablesResponse {
                supplier_id: req.id,
                balance: tx.purchasing().ap_balance(req.id)?,
                open_items,
            })
        })
    }

    /// F13-FR-001/008: start a draft for a supplier. The number is given on posting.
    pub fn grn_new_draft(&self, ctx: &Ctx, req: GrnNewDraftRequest) -> AppResult<GrnDetail> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE))?;
        let date = crate::gl_entries::document_date(
            self,
            &actor,
            "business_date",
            req.business_date.as_deref(),
        )?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "grn_new_draft",
                actor.user_id,
                &at,
                || {
                    let supplier = supplier_row(tx, req.supplier_id)?;
                    let id = tx.purchasing().insert_grn(&NewGrn {
                        business_date: &date.format(),
                        supplier_id: supplier.id,
                        supplier_name: &supplier.name,
                        supplier_invoice_no: "",
                        payment_type: "CREDIT",
                        client_request_id: Some(req.client_request_id.as_str()),
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let mut rec = self.audit_record(ctx, actor.user_id, "grn.draft_created", "grn");
                    rec.entity_id = Some(id);
                    tx.audit().insert(&rec)?;
                    grn_detail(tx, id, show)
                },
            )
        })
    }

    /// F13-FR-008: replace the header, lines and extra costs of a draft.
    pub fn grn_save_draft(&self, ctx: &Ctx, req: GrnSaveDraftRequest) -> AppResult<GrnDetail> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let mut row = draft_grn(tx, req.grn_id)?;
            let supplier = supplier_row(tx, req.supplier_id)?;
            if let Some(d) = req.business_date.as_deref() {
                let date = parse_date_field("business_date", d)?;
                row.business_date =
                    crate::gl_entries::check_document_date(self, &actor, "business_date", date)?
                        .format();
            }
            // A user without items.view_cost cannot read the draft's prices, so a save
            // that omits them keeps the stored price and discount of the same line (same
            // position and item) instead of re-pricing it from the item's defaults.
            let mut input = req.lines;
            if !show {
                let stored = tx.purchasing().grn_lines(row.id)?;
                for (line, prev) in input.iter_mut().zip(&stored) {
                    if line.item_id == prev.item_id {
                        line.supplier_price = line.supplier_price.or(Some(prev.supplier_price));
                        line.discount_bp =
                            line.discount_bp.or(i32::try_from(prev.discount_bp).ok());
                    }
                }
            }
            let resolved = resolve_lines(tx, &input, rounding(tx)?)?;
            let extras = new_extras(tx, supplier.id, &req.extra_costs)?;
            let (gross, discount, net, extra, tax, grand) = totals_of(&resolved, &extras)?;
            row.supplier_id = supplier.id;
            row.supplier_name = supplier.name.clone();
            row.supplier_invoice_no = req
                .supplier_invoice_no
                .unwrap_or_default()
                .trim()
                .to_string();
            row.supplier_invoice_date = match req.supplier_invoice_date.as_deref() {
                Some(d) => Some(parse_date_field("supplier_invoice_date", d)?.format()),
                None => None,
            };
            row.supplier_invoice_total = req.supplier_invoice_total;
            row.payment_type = payment_text(req.payment_type).to_string();
            row.notes = req
                .notes
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty());
            row.gross = gross.cents();
            row.discount_total = discount.cents();
            row.net_total = net.cents();
            row.extra_cost_total = extra.cents();
            row.tax_total = tax.cents();
            row.grand_total = grand.cents();
            let id = row.id;
            let lines: Vec<NewGrnLine> = resolved
                .iter()
                .enumerate()
                .map(|(i, r)| to_new_line(r, i64::try_from(i + 1).unwrap_or(i64::MAX), 0))
                .collect();
            tx.purchasing().replace_grn_lines(id, &lines)?;
            tx.purchasing().replace_grn_extra_costs(id, &extras)?;
            tx.purchasing().save_grn(&row)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "grn.draft_saved", "grn");
            rec.entity_id = Some(id);
            tx.audit().insert(&rec)?;
            grn_detail(tx, id, show)
        })
    }

    /// F13-FR-002..004: the prices of one line, from its supplier price and either a
    /// discount or the unit cost (editing the cost recalculates the discount).
    pub fn grn_calculate_line(
        &self,
        ctx: &Ctx,
        req: GrnCalculateLineRequest,
    ) -> AppResult<GrnCalculateLineResponse> {
        self.authorize(ctx, Some(STOCK_RECEIVE))?;
        self.read(|tx| {
            let rounding = rounding(tx)?;
            let price = Money(req.supplier_price);
            let discount = match (req.unit_cost, req.discount_bp) {
                (Some(cost), _) => pur::discount_for_cost(price, Money(cost)),
                (None, Some(bp)) => Pct::from_bp(bp),
                (None, None) => Pct::ZERO,
            };
            let margin = Pct::from_bp(req.margin_bp.unwrap_or(0));
            let current = Money(req.current_selling_price.unwrap_or(0));
            let p =
                pur::line_prices(price, discount, margin, current, rounding).map_err(map_pur)?;
            Ok(GrnCalculateLineResponse {
                unit_cost: p.unit_cost.cents(),
                discount_bp: p.discount.bp(),
                margin_bp: p.margin.bp(),
                selling_price: p.selling.cents(),
                price_change_bp: (current.cents() > 0)
                    .then(|| pur::change_bp(current, p.selling).bp()),
            })
        })
    }

    /// F13-AC-006 / F13-FR-007: the problems and warnings posting would raise.
    pub fn grn_validate(&self, ctx: &Ctx, req: GrnIdRequest) -> AppResult<GrnValidateResponse> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| {
            let row = tx.purchasing().grn(req.grn_id)?.ok_or_else(not_found)?;
            let check = check_grn(tx, &row, show)?;
            Ok(GrnValidateResponse {
                totals: check.totals,
                warnings: check.warnings,
                errors: check.errors,
            })
        })
    }

    pub fn grn_get(&self, ctx: &Ctx, req: GrnIdRequest) -> AppResult<GrnDetail> {
        let actor = self.authorize_any(ctx, &[STOCK_RECEIVE, STOCK_VIEW])?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| grn_detail(tx, req.grn_id, show))
    }

    pub fn grn_search(&self, ctx: &Ctx, req: GrnSearchRequest) -> AppResult<GrnSearchResponse> {
        self.authorize_any(ctx, &[STOCK_RECEIVE, STOCK_VIEW])?;
        let q = GrnSearch {
            query: req
                .query
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("%{s}%")),
            supplier_id: req.supplier_id,
            status: req.status.map(|s| status_text(s).to_string()),
            from: req
                .from
                .as_deref()
                .map(|d| parse_date_field("from", d))
                .transpose()?
                .map(|d| d.format()),
            to: req
                .to
                .as_deref()
                .map(|d| parse_date_field("to", d))
                .transpose()?
                .map(|d| d.format()),
            limit: req.limit.unwrap_or(100).clamp(1, 500),
        };
        self.read(|tx| {
            let rows = tx.purchasing().search_grns(&q)?;
            Ok(GrnSearchResponse {
                rows: rows
                    .into_iter()
                    .map(|r| {
                        Ok(GrnSummary {
                            id: r.id,
                            number: r.number,
                            status: parse_status(&r.status)?,
                            business_date: r.business_date,
                            supplier_id: r.supplier_id,
                            supplier_name: r.supplier_name,
                            supplier_invoice_no: r.supplier_invoice_no,
                            grand_total: r.grand_total,
                            line_count: r.line_count,
                        })
                    })
                    .collect::<AppResult<Vec<_>>>()?,
            })
        })
    }

    /// F13-FR-010: post a draft in one transaction. Stock (landed cost, F13-FR-006),
    /// item purchase terms (F13-BR-005), payables, the GL journal, the number and the
    /// audit row commit together or not at all.
    pub fn grn_post(&self, ctx: &Ctx, req: GrnPostRequest) -> AppResult<GrnPostResponse> {
        let actor: Actor = self.authorize(ctx, Some(STOCK_RECEIVE_POST))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "grn_post",
                actor.user_id,
                &at,
                || {
                    let mut row = draft_grn(tx, req.grn_id)?;
                    let check = check_grn(tx, &row, show)?;
                    if !check.errors.is_empty() {
                        return Err(AppError::invalid(
                            "grn",
                            "INVALID",
                            "The GRN cannot be posted yet",
                        )
                        .with_details(serde_json::json!({ "errors": check.errors })));
                    }
                    let (_, unacked) = warnings_ack(&check.warnings, &req.acknowledged_warnings);
                    if !unacked.is_empty() {
                        return Err(AppError::new(
                            sl_contract::ErrorCode::Validation,
                            "Please acknowledge the warnings",
                        )
                        .with_details(serde_json::json!({ "warnings": unacked })));
                    }
                    let (acknowledged, _) =
                        warnings_ack(&check.warnings, &req.acknowledged_warnings);
                    if check.resolved.iter().any(|l| l.update_price)
                        && !actor.allows(ITEMS_EDIT_PRICE)
                    {
                        return Err(AppError::forbidden(
                            "Changing selling prices needs items.edit_price",
                        ));
                    }
                    // The draft's date is checked again: its poster may not be allowed to
                    // back-date, and the date may have moved into the future.
                    let date = stored_date(&row.business_date)?;
                    let date = crate::gl_entries::check_document_date(
                        self,
                        &actor,
                        "business_date",
                        date,
                    )?;
                    let number = allocate_number(tx, "GRN", date.to_time().year())?;

                    // Landed cost: spread the extra costs over the lines by value (exact).
                    let values: Vec<Money> = check.nets.clone();
                    let extra_total: i64 = check.extras.iter().map(|e| e.amount).sum();
                    let shares: Vec<i64> = if extra_total > 0 {
                        pur::extra_cost_shares(Money(extra_total), &values)
                            .map_err(map_pur)?
                            .into_iter()
                            .map(|m| m.cents())
                            .collect()
                    } else {
                        vec![0; check.resolved.len()]
                    };
                    // F17: each line keeps its net; non-recoverable tax joins the cost (F17-BR-004).
                    let rewritten: Vec<NewGrnLine> = check
                        .resolved
                        .iter()
                        .enumerate()
                        .zip(&shares)
                        .map(|((i, l), share)| {
                            let plan = check.plans.get(i).and_then(Option::as_ref);
                            let tax_amount = plan.map_or(0, |p| p.tax.cents());
                            let recoverable = plan.is_none_or(|p| p.code.recoverable);
                            let net = check.nets.get(i).map_or(l.value, |m| m.cents());
                            let cost_value = if recoverable { net } else { net + tax_amount };
                            NewGrnLine {
                                line_no: l.line_no,
                                item_id: l.item_id,
                                qty: l.qty,
                                supplier_price: l.supplier_price,
                                discount_bp: l.discount_bp,
                                unit_cost: l.unit_cost,
                                landed_unit_cost: landed_unit(cost_value + share, l.qty),
                                margin_bp: l.margin_bp,
                                selling_price: l.selling_price,
                                update_price: l.update_price,
                                previous_selling_price: l.previous_selling_price,
                                value: cost_value,
                                label_qty: l.label_qty,
                                extra_cost_share: *share,
                                tax_code_id: plan.map(|p| p.code.id),
                                tax_amount,
                            }
                        })
                        .collect();
                    tx.purchasing().replace_grn_lines(row.id, &rewritten)?;
                    let t = check.grn_totals;
                    row.gross = t.gross.cents();
                    row.discount_total = t.discount.cents();
                    row.net_total = t.net.cents();
                    row.tax_total = t.tax.cents();
                    row.grand_total = t.grand.cents();
                    let stored = tx.purchasing().grn_lines(row.id)?;

                    // Stock in, one movement per line, at its landed value.
                    let mut inventory_total = 0i64;
                    let mut movements = 0i64;
                    for line in &stored {
                        let source = Source {
                            source_type: "GRN",
                            source_id: Some(row.id),
                            source_line_id: Some(line.id),
                        };
                        let posted = inventory::receive_landed(
                            tx,
                            line.item_id,
                            MovementKind::Grn,
                            line.qty,
                            Money(line.value + line.extra_cost_share),
                            date,
                            source,
                            actor.user_id,
                            &at,
                        )?
                        .ok_or_else(|| AppError::internal("GRN line is not a stock item"))?;
                        tx.purchasing()
                            .set_grn_line_movement(line.id, posted.movement_id)?;
                        inventory_total += posted.total_cost;
                        movements += 1;

                        // F13-BR-005: the newest purchase sets the item's cost and last supplier;
                        // the selling price and its history change only with update_price.
                        let item = tx
                            .items()
                            .get(line.item_id)?
                            .ok_or_else(|| AppError::not_found("Item not found"))?;
                        let write_price =
                            line.update_price && line.selling_price != item.selling_price;
                        tx.items().set_purchase_terms(
                            line.item_id,
                            &PurchaseTerms {
                                last_cost: line.unit_cost,
                                last_supplier_id: row.supplier_id,
                                last_supplier_price: line.supplier_price,
                                last_supplier_discount_bp: line.discount_bp,
                                margin_bp: line.margin_bp,
                                selling_price: write_price.then_some(line.selling_price),
                            },
                            &at,
                            actor.user_id,
                        )?;
                        if write_price {
                            tx.items().add_price_history(
                                line.item_id,
                                &PriceHistoryRecord {
                                    field: "SELLING_PRICE".to_string(),
                                    old_value: Some(item.selling_price),
                                    new_value: Some(line.selling_price),
                                    source: "GRN".to_string(),
                                    source_id: Some(row.id),
                                    at: at.clone(),
                                    by: actor.user_id,
                                },
                            )?;
                        }
                    }

                    // F17 §6: document tax lines (INPUT) for the tax reports.
                    let entries: Vec<(i64, &tax::LinePlan)> = stored
                        .iter()
                        .zip(&check.plans)
                        .filter_map(|(l, p)| p.as_ref().map(|p| (l.id, p)))
                        .collect();
                    tax::record_lines(
                        tx,
                        tax::DocRef {
                            doc_type: "GRN",
                            doc_id: row.id,
                        },
                        "INPUT",
                        check.basis,
                        tax::Stamp {
                            business_date: &date.format(),
                            at: &at,
                        },
                        &entries,
                    )?;

                    // Payables and the GL journal (F13 §8).
                    let goods = if row.payment_type == "CREDIT" {
                        row.net_total + row.tax_total
                    } else {
                        0
                    };
                    let cash_goods = if row.payment_type == "CASH" {
                        row.net_total + row.tax_total
                    } else {
                        0
                    };
                    let mut cash_extras = 0i64;
                    let mut lines = vec![PostLine::debit(
                        LineAccount::Event {
                            key: "GRN.INVENTORY".into(),
                            qualifier: None,
                        },
                        Money(inventory_total),
                    )];
                    // F17 §8: recoverable input tax goes to the code's input account (else TAX.INPUT).
                    // Non-recoverable tax is already in the inventory cost.
                    let mut input_tax: BTreeMap<i64, (Option<i64>, i64)> = BTreeMap::new();
                    for p in check.plans.iter().flatten() {
                        if p.code.recoverable && p.tax.cents() != 0 {
                            let e = input_tax
                                .entry(p.code.id)
                                .or_insert((p.code.input_account_id, 0));
                            e.1 += p.tax.cents();
                        }
                    }
                    let recoverable_total: i64 = input_tax.values().map(|(_, a)| a).sum();
                    for (account, amount) in input_tax.into_values() {
                        let account = match account {
                            Some(id) => LineAccount::Id(id),
                            None => LineAccount::Event {
                                key: "TAX.INPUT".into(),
                                qualifier: None,
                            },
                        };
                        lines.push(PostLine::debit(account, Money(amount)));
                    }
                    // Payables credit per supplier: the goods to the GRN's supplier, each
                    // supplier extra to its payee (F13 §8, F12 §6).
                    let mut supplier_extras = 0i64;
                    if goods > 0 {
                        lines.push(with_party(
                            PostLine::credit(
                                LineAccount::Event {
                                    key: "GRN.PAYABLE".into(),
                                    qualifier: None,
                                },
                                Money(goods),
                            ),
                            row.supplier_id,
                        ));
                    }
                    for c in &check.extras {
                        match c.payable_to.as_str() {
                            "SUPPLIER" => {
                                supplier_extras += c.amount;
                                lines.push(with_party(
                                    PostLine::credit(
                                        LineAccount::Event {
                                            key: "GRN.PAYABLE".into(),
                                            qualifier: None,
                                        },
                                        Money(c.amount),
                                    ),
                                    c.payee_supplier_id.unwrap_or(row.supplier_id),
                                ));
                            }
                            "CASH" => cash_extras += c.amount,
                            _ => lines.push(PostLine::credit(
                                LineAccount::Id(c.gl_account_id.unwrap_or_default()),
                                Money(c.amount),
                            )),
                        }
                    }
                    if cash_goods + cash_extras > 0 {
                        lines.push(PostLine::credit(
                            LineAccount::Event {
                                key: "GRN.CASH".into(),
                                qualifier: None,
                            },
                            Money(cash_goods + cash_extras),
                        ));
                    }
                    // Cent differences from rounding the inventory value go to the variance account.
                    let debits: i64 = inventory_total + recoverable_total;
                    let credits: i64 = goods
                        + cash_goods
                        + supplier_extras
                        + cash_extras
                        + check
                            .extras
                            .iter()
                            .filter(|c| c.payable_to == "OTHER")
                            .map(|c| c.amount)
                            .sum::<i64>();
                    let diff = credits - debits;
                    if diff > 0 {
                        lines.push(PostLine::debit(
                            LineAccount::Event {
                                key: "GRN.PPV".into(),
                                qualifier: None,
                            },
                            Money(diff),
                        ));
                    } else if diff < 0 {
                        lines.push(PostLine::credit(
                            LineAccount::Event {
                                key: "GRN.PPV".into(),
                                qualifier: None,
                            },
                            Money(-diff),
                        ));
                    }
                    let journal = ledger::post_entry(
                        tx,
                        &PostEntry {
                            number_series: "JE",
                            business_date: date,
                            narration: format!("GRN {number}: {}", row.supplier_name),
                            source_type: "GRN".to_string(),
                            source_id: Some(row.id),
                            reversal_of_id: None,
                            lines,
                            user_id: actor.user_id,
                            at: at.clone(),
                        },
                    )?;
                    // The GRN's own payable exists only for goods on credit: an amount must be
                    // non-zero (`ap_entries` CHECK). A cash GRN with supplier extras writes
                    // only the extra-cost rows below.
                    if goods > 0 {
                        let due =
                            crate::payables::due_for(tx, row.supplier_id, &row.business_date)?;
                        tx.purchasing().insert_ap_entry(&NewApEntry {
                            supplier_id: row.supplier_id,
                            business_date: &row.business_date,
                            due_date: Some(&due),
                            doc_type: "GRN",
                            doc_id: row.id,
                            doc_no: &number,
                            supplier_invoice_no: Some(&row.supplier_invoice_no),
                            amount: goods,
                            at: &at,
                            by: actor.user_id,
                        })?;
                    }
                    for c in check.extras.iter().filter(|c| c.payable_to == "SUPPLIER") {
                        let payee = c.payee_supplier_id.unwrap_or(row.supplier_id);
                        let due = crate::payables::due_for(tx, payee, &row.business_date)?;
                        tx.purchasing().insert_ap_entry(&NewApEntry {
                            supplier_id: payee,
                            business_date: &row.business_date,
                            due_date: Some(&due),
                            doc_type: "GRN_EXTRA_COST",
                            doc_id: row.id,
                            doc_no: &number,
                            supplier_invoice_no: Some(&row.supplier_invoice_no),
                            amount: c.amount,
                            at: &at,
                            by: actor.user_id,
                        })?;
                    }

                    row.status = "POSTED".to_string();
                    row.number = Some(number.clone());
                    row.journal_entry_id = Some(journal.entry_id);
                    row.posted_at = Some(at.clone());
                    row.posted_by = Some(actor.user_id);
                    tx.purchasing().save_grn(&row)?;

                    let mut rec = self.audit_record(ctx, actor.user_id, "grn.posted", "grn");
                    rec.entity_id = Some(row.id);
                    rec.entity_code = Some(number.clone());
                    tx.audit().insert(&rec)?;

                    Ok(GrnPostResponse {
                        grn: grn_detail(tx, row.id, show)?,
                        journal_number: journal.number,
                        movements,
                        label_lines: label_lines(&stored),
                        warnings: acknowledged,
                    })
                },
            )
        })
    }

    /// F13-FR-012: reverse a posted GRN when none of its stock is sold or returned and
    /// no payment is allocated to it. Stock, payables and the journal are reversed.
    pub fn grn_reverse(&self, ctx: &Ctx, req: GrnReverseRequest) -> AppResult<GrnDetail> {
        let actor = self.authorize(ctx, Some(STOCK_RECEIVE_REVERSE))?;
        let reason = req.reason.trim().to_string();
        if reason.is_empty() || reason.chars().count() > 200 {
            return Err(AppError::invalid(
                "reason",
                "REQUIRED",
                "Give a reason (up to 200 characters)",
            ));
        }
        let date = crate::gl_entries::document_date(
            self,
            &actor,
            "business_date",
            req.business_date.as_deref(),
        )?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(tx, &req.client_request_id, "grn_reverse", actor.user_id, &at, || {
                let mut row = tx.purchasing().grn(req.grn_id)?.ok_or_else(not_found)?;
                if row.status != "POSTED" {
                    return Err(AppError::conflict("Only a posted GRN can be reversed"));
                }
                if tx.purchasing().grn_has_allocations(row.id)? {
                    return Err(AppError::conflict("A payment is allocated to this GRN; it cannot be reversed")
                        .with_details(serde_json::json!({ "reason": "PAYMENT_ALLOCATED" })));
                }
                if tx.purchasing().grn_stock_sold(row.id)? {
                    return Err(AppError::conflict("Stock from this GRN has been sold or returned; reverse it by a purchase return")
                        .with_details(serde_json::json!({ "reason": "STOCK_SOLD" })));
                }
                let number = row.number.clone().unwrap_or_default();
                let lines = tx.purchasing().grn_lines(row.id)?;
                // The stock side is reversed movement by movement; its value is the
                // sum of those movements' cents, which can differ by a cent from the
                // GRN's own inventory line once other movements have run (rounding of
                // the balance). The journal therefore takes the value the stock ledger
                // actually removed, and any cent difference goes to purchase price
                // variance, so the inventory control account still equals stock (IC-6).
                let mut inventory_out = 0i64;
                for line in &lines {
                    if let Some(movement_id) = line.stock_movement_id {
                        let posted = inventory::reverse(
                            tx,
                            movement_id,
                            date,
                            actor.user_id,
                            &at,
                            NegativeGate::default(),
                        )?;
                        inventory_out -= posted.total_cost;
                    }
                }
                let original = tx
                    .gl()
                    .entry(row.journal_entry_id.ok_or_else(|| AppError::internal("posted GRN without journal"))?)?
                    .ok_or_else(|| AppError::internal("GRN journal is missing"))?;
                // The GRN's inventory line is the debit on the INVENTORY control account, so
                // its reversal is a credit there. It is found by the account's control kind,
                // not by today's posting map, which may have changed since the GRN posted
                // (MINOR: a remapped key left the inventory line at its old value, IC-6).
                let mut reversal_lines = ledger::reversed_lines(tx, &original)?;
                let mut inventory_lines = Vec::new();
                for (index, l) in reversal_lines.iter().enumerate() {
                    if let LineAccount::Id(account) = &l.account
                        && l.credit.cents() > 0
                        && tx.gl().account(*account)?.is_some_and(|a| {
                            a.control_kind.as_deref() == Some("INVENTORY")
                        })
                    {
                        inventory_lines.push(index);
                    }
                }
                match inventory_lines.as_slice() {
                    [index] => reversal_lines[*index].credit = Money(inventory_out),
                    // A GRN with no inventory value has no line to change.
                    [] if inventory_out == 0 => {}
                    _ => {
                        return Err(AppError::internal(
                            "GRN journal does not have exactly one inventory line",
                        ));
                    }
                }
                let debits: i64 = reversal_lines.iter().map(|l| l.debit.0).sum();
                let credits: i64 = reversal_lines.iter().map(|l| l.credit.0).sum();
                let diff = debits - credits;
                if diff > 0 {
                    reversal_lines.push(PostLine::credit(
                        LineAccount::Event {
                            key: "GRN.PPV".into(),
                            qualifier: None,
                        },
                        Money(diff),
                    ));
                } else if diff < 0 {
                    reversal_lines.push(PostLine::debit(
                        LineAccount::Event {
                            key: "GRN.PPV".into(),
                            qualifier: None,
                        },
                        Money(-diff),
                    ));
                }
                let reversal = ledger::post_reversal(
                    tx,
                    &original,
                    date,
                    &format!("Reversal of GRN {number}: {reason}"),
                    actor.user_id,
                    &at,
                    reversal_lines,
                )?;
                for e in tx.purchasing().grn_ap_entries(row.id)? {
                    tx.purchasing().insert_ap_entry(&NewApEntry {
                        supplier_id: e.supplier_id,
                        business_date: &date.format(),
                        due_date: None,
                        doc_type: "GRN_REVERSAL",
                        doc_id: row.id,
                        doc_no: &number,
                        supplier_invoice_no: e.supplier_invoice_no.as_deref(),
                        amount: -e.amount,
                        at: &at,
                        by: actor.user_id,
                    })?;
                }
                row.status = "REVERSED".to_string();
                row.reversed_at = Some(at.clone());
                row.reversed_by = Some(actor.user_id);
                row.reversal_reason = Some(reason.clone());
                row.reversal_journal_entry_id = Some(reversal.entry_id);
                // F17-BR-003: the GRN's input tax is reversed with it (negative lines).
                tax::reverse_lines(tx, "GRN", "GRN_REVERSAL", row.id, &date.format(), &at)?;
                tx.purchasing().save_grn(&row)?;
                let mut rec = self.audit_record(ctx, actor.user_id, "grn.reversed", "grn");
                rec.entity_id = Some(row.id);
                rec.entity_code = Some(number);
                rec.summary = Some(reason);
                tx.audit().insert(&rec)?;
                grn_detail(tx, row.id, show)
            })
        })
    }

    /// F13-FR-011: the GRN as plain text for printing (the dot-matrix template is F19).
    /// Printing a posted GRN counts a copy.
    pub fn grn_print(&self, ctx: &Ctx, req: GrnIdRequest) -> AppResult<DocumentTextResponse> {
        self.document_text_print(ctx, sl_contract::dto::DocType::Grn, req.grn_id)
    }

    /// F13 §3.4: GRN lines from `from` to `to` (inclusive), posted and reversed GRNs.
    pub fn grn_register(
        &self,
        ctx: &Ctx,
        req: GrnRegisterRequest,
    ) -> AppResult<GrnRegisterResponse> {
        let actor = self.authorize(ctx, Some(STOCK_VIEW))?;
        let show = actor.allows(ITEMS_VIEW_COST);
        let from = parse_date_field("from", &req.from)?.format();
        let to = parse_date_field("to", &req.to)?.format();
        if from > to {
            return Err(AppError::invalid(
                "to",
                "RANGE",
                "The end date is before the start date",
            ));
        }
        self.read(|tx| {
            let rows = tx.purchasing().grn_register(&from, &to, req.supplier_id)?;
            let mut total = 0i64;
            let out = rows
                .into_iter()
                .map(|r| {
                    total += r.value;
                    Ok(GrnRegisterRow {
                        grn_id: r.grn_id,
                        number: r.number,
                        business_date: r.business_date,
                        status: parse_status(&r.status)?,
                        supplier_name: r.supplier_name,
                        supplier_invoice_no: r.supplier_invoice_no,
                        item_code: r.item_code,
                        item_description: r.item_description,
                        qty: r.qty,
                        supplier_price: show.then_some(r.supplier_price),
                        discount_bp: show.then(|| i32::try_from(r.discount_bp).unwrap_or(0)),
                        margin_bp: i32::try_from(r.margin_bp).unwrap_or(0),
                        selling_price: r.selling_price,
                        unit_cost: show.then_some(r.unit_cost),
                        value: show.then_some(r.value),
                    })
                })
                .collect::<AppResult<Vec<_>>>()?;
            Ok(GrnRegisterResponse {
                rows: out,
                total_value: show.then_some(total),
            })
        })
    }
}

/// `LKR`-free money text with two decimals, integer arithmetic only.
pub(crate) fn money_text(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

/// Quantity text from thousandths, e.g. `2.500`.
pub(crate) fn qty_text(thousandths: i64) -> String {
    let sign = if thousandths < 0 { "-" } else { "" };
    let abs = thousandths.unsigned_abs();
    format!("{sign}{}.{:03}", abs / 1000, abs % 1000)
}

/// Basis-point text as a percentage, e.g. `1250` → `12.50`.
pub(crate) fn pct_text(bp: i64) -> String {
    let sign = if bp < 0 { "-" } else { "" };
    let abs = bp.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}
