//! F08 quotations and proforma invoices (F08 §7): drafts and validation, issue with
//! the QT-/PF- series, revisions, cancel, duplicate, conversion to a sales invoice
//! draft (F08-FR-004) and print. Nothing here moves stock, receivables, the ledger or
//! commission (F08-BR-001); price-floor and stock findings are information only
//! (F08-BR-002).
//!
//! The pricing of lines ([`price_lines`]) and the header rules ([`resolve_header`])
//! are shared with F09 insurance claim bills.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::number_series::allocate_number;
use crate::ports::{PricedLine, QuotationRow, QuotationSearch, StoredLine, Tx};
use crate::sales as csales;
use sl_contract::common::{FieldError, Warning};
use sl_contract::dto::*;
use sl_contract::permissions::{ITEMS_VIEW_COST, SALES_QUOTATION_ALL};
use sl_domain::date::DateYmd;
use sl_domain::line_math;
use sl_domain::money::Money;
use sl_domain::pct::Pct;
use sl_domain::qty::Qty;
use sl_domain::quotations::{self as dq, QuotationKind as DomainKind};
use sl_domain::sales::{self as dsales, LineDiscount};
use std::collections::BTreeSet;

/// Settings key of the default validity in days (F08-FR-001).
const VALID_DAYS_KEY: &str = "quotations.valid_days";

/// Lines and totals of a priced document.
pub(crate) struct Priced {
    pub lines: Vec<PricedLine>,
    pub errors: Vec<FieldError>,
    pub warnings: Vec<Warning>,
    pub totals: DocTotals,
}

/// What pricing looks at. Quotations check the floor and stock (information only);
/// insurance bills check neither (F09-FR-002).
#[derive(Clone, Copy)]
pub(crate) struct PriceOpts {
    pub floor_and_stock: bool,
}

fn field(name: &str, line_no: Option<i64>, code: &str, message: impl Into<String>) -> FieldError {
    FieldError {
        field: name.to_string(),
        line_no: line_no.map(|n| n as i32),
        code: code.to_string(),
        message: message.into(),
    }
}

fn info(code: &str, line_no: i64, message: &str) -> Warning {
    Warning {
        code: code.to_string(),
        key: format!("{code}:{line_no}"),
        message: message.to_string(),
        details: std::collections::BTreeMap::new(),
    }
}

fn trimmed(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

fn text(s: Option<&str>) -> String {
    trimmed(s).unwrap_or_default()
}

/// Contract kind to the stored text.
pub(crate) fn kind_text(kind: QuotationKind) -> &'static str {
    match kind {
        QuotationKind::Quote => "QUOTE",
        QuotationKind::Proforma => "PROFORMA",
    }
}

/// Stored text to the contract kind (unknown text reads as a quotation).
pub(crate) fn kind_of(text: &str) -> QuotationKind {
    match DomainKind::parse(text) {
        Some(DomainKind::Proforma) => QuotationKind::Proforma,
        _ => QuotationKind::Quote,
    }
}

/// The number series code of a kind (`QT` or `PF`).
fn series_of(kind: &str) -> &'static str {
    if kind == "PROFORMA" { "PF" } else { "QT" }
}

/// The effective status shown to users (F08-AC-003).
pub(crate) fn effective_status(row: &QuotationRow, today: DateYmd) -> QuotationStatus {
    match row.status.as_str() {
        "ISSUED" => match DateYmd::parse(&row.valid_until) {
            Ok(valid) if dq::is_expired("ISSUED", valid, today) => QuotationStatus::Expired,
            _ => QuotationStatus::Issued,
        },
        "CONVERTED" => QuotationStatus::Converted,
        "CANCELLED" => QuotationStatus::Cancelled,
        _ => QuotationStatus::Draft,
    }
}

fn status_filter(status: QuotationStatus) -> &'static str {
    match status {
        QuotationStatus::Draft => "DRAFT",
        QuotationStatus::Issued => "ISSUED",
        QuotationStatus::Converted => "CONVERTED",
        QuotationStatus::Expired => "EXPIRED",
        QuotationStatus::Cancelled => "CANCELLED",
    }
}

/// `quotations.valid_days` (default 7).
pub(crate) fn valid_days(tx: &dyn Tx) -> AppResult<i64> {
    let overrides = tx.settings().overrides()?;
    let values = crate::settings::current_values(&overrides);
    Ok(values
        .get(VALID_DAYS_KEY)
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(7))
}

/// Header values after resolution (customer snapshot, dates, people).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeaderValues {
    pub kind: String,
    pub business_date: String,
    pub valid_until: String,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_address: Option<String>,
    pub customer_phone: Option<String>,
    pub salesperson_user_id: i64,
    pub mechanic_id: Option<i64>,
    pub notes: Option<String>,
}

/// Resolves a header against the database. Problems come back as field errors so
/// validation can show them all; saving refuses the first one.
pub(crate) fn resolve_header(
    tx: &dyn Tx,
    h: &QuotationHeaderInput,
    actor_id: i64,
    current_salesperson: i64,
    today: DateYmd,
    valid_days: i64,
    kind_default: QuotationKind,
) -> AppResult<(HeaderValues, Vec<FieldError>)> {
    let mut errors = Vec::new();
    let business = match &h.business_date {
        Some(d) => match DateYmd::parse(d) {
            Ok(v) => v,
            Err(_) => {
                errors.push(field(
                    "business_date",
                    None,
                    "INVALID_DATE",
                    "Use YYYY-MM-DD",
                ));
                today
            }
        },
        None => today,
    };
    let valid = match &h.valid_until {
        Some(d) => match DateYmd::parse(d) {
            Ok(v) => v,
            Err(_) => {
                errors.push(field("valid_until", None, "INVALID_DATE", "Use YYYY-MM-DD"));
                business
            }
        },
        None => dq::default_valid_until(business, valid_days).unwrap_or(business),
    };
    if business.is_after(valid) {
        errors.push(field(
            "valid_until",
            None,
            "BEFORE_BUSINESS_DATE",
            "The valid-until date cannot be before the quotation date",
        ));
    }

    let (customer_id, customer_name, customer_address, customer_phone) = match h.customer_id {
        Some(cid) => match tx.customers().get(cid)? {
            Some(c) => {
                if !c.is_active {
                    errors.push(field(
                        "customer_id",
                        None,
                        "INACTIVE",
                        "This customer is inactive",
                    ));
                }
                let address = [c.address1, c.address2, c.address3]
                    .into_iter()
                    .flatten()
                    .filter(|a| !a.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                (
                    Some(cid),
                    Some(c.name),
                    (!address.is_empty()).then_some(address),
                    c.mobile.or(c.phone),
                )
            }
            None => {
                errors.push(field(
                    "customer_id",
                    None,
                    "NOT_FOUND",
                    "Customer not found",
                ));
                (None, None, None, None)
            }
        },
        None => (
            None,
            trimmed(h.customer_name.as_deref()),
            trimmed(h.customer_address.as_deref()),
            trimmed(h.customer_phone.as_deref()),
        ),
    };

    let salesperson = match h.salesperson_user_id {
        Some(sp) => {
            if tx.users().get(sp)?.is_none() {
                errors.push(field(
                    "salesperson_user_id",
                    None,
                    "NOT_FOUND",
                    "Salesperson not found",
                ));
            }
            sp
        }
        None if current_salesperson > 0 => current_salesperson,
        None => actor_id,
    };
    let mechanic_id = match h.mechanic_id {
        Some(m) => {
            if tx.mechanics().get(m)?.is_none() {
                errors.push(field(
                    "mechanic_id",
                    None,
                    "NOT_FOUND",
                    "Mechanic not found",
                ));
            }
            Some(m)
        }
        None => None,
    };

    let kind = match h.kind {
        Some(k) => kind_text(k),
        None => kind_text(kind_default),
    };
    Ok((
        HeaderValues {
            kind: kind.to_string(),
            business_date: business.format(),
            valid_until: valid.format(),
            customer_id,
            customer_name,
            customer_address,
            customer_phone,
            salesperson_user_id: salesperson,
            mechanic_id,
            notes: trimmed(h.notes.as_deref()),
        },
        errors,
    ))
}

/// Prices lines: unit price and discount per line, amount, totals; price-floor and
/// stock findings as information (when `opts.floor_and_stock`). Structural problems
/// (unknown or inactive item, missing description or price, bad quantity, conflicting
/// or out-of-range discount) are errors.
pub(crate) fn price_lines(
    tx: &dyn Tx,
    inputs: &[DocLineInput],
    opts: PriceOpts,
) -> AppResult<Priced> {
    let mut lines = Vec::with_capacity(inputs.len());
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut gross = Money::ZERO;
    let mut net_total = Money::ZERO;

    for (i, input) in inputs.iter().enumerate() {
        let line_no = (i + 1) as i64;
        let ln = Some(line_no);
        // A sundry item and a typed line are the same thing: no stock item.
        let item = match input.item_id {
            Some(id) => Some(
                tx.items()
                    .get(id)?
                    .ok_or_else(|| AppError::not_found("Item not found"))?,
            ),
            None => None,
        }
        .filter(|it| !it.is_sundry);

        let (item_id, item_code, unit, description, default_price, allows_decimal) = match &item {
            Some(it) => {
                if !it.is_active {
                    errors.push(field("item_id", ln, "INACTIVE", "This item is inactive"));
                }
                (
                    Some(it.id),
                    Some(it.code.clone()),
                    Some(it.unit.clone()),
                    trimmed(input.description.as_deref()).unwrap_or_else(|| it.description.clone()),
                    Some(it.selling_price),
                    tx.sales().unit_allows_decimal(&it.unit)?,
                )
            }
            None => {
                let description = trimmed(input.description.as_deref()).unwrap_or_default();
                if description.is_empty() {
                    errors.push(field(
                        "description",
                        ln,
                        "REQUIRED",
                        "Type a description for this line",
                    ));
                }
                (None, None, None, description, None, true)
            }
        };

        let unit_price = match (input.unit_price, default_price) {
            (Some(p), _) => p,
            (None, Some(p)) => p,
            (None, None) => {
                errors.push(field(
                    "unit_price",
                    ln,
                    "REQUIRED",
                    "Type the price of this line",
                ));
                0
            }
        };
        if unit_price < 0 {
            errors.push(field(
                "unit_price",
                ln,
                "NEGATIVE",
                "The price cannot be negative",
            ));
        }

        let qty = input.qty;
        if let Err(e) = dsales::check_line_qty(Qty(qty), allows_decimal) {
            errors.push(field("qty", ln, "QTY", e.to_string()));
        }

        let discount = match (input.discount_bp, input.discount_amount) {
            (Some(_), Some(_)) => {
                errors.push(field(
                    "discount_bp",
                    ln,
                    "CONFLICT",
                    "Give a discount percentage or an amount, not both",
                ));
                LineDiscount::None
            }
            (Some(bp), None) => LineDiscount::Percent(Pct::from_bp(bp)),
            (None, Some(amount)) => LineDiscount::Amount(Money(amount)),
            (None, None) => LineDiscount::None,
        };
        let pricing = match dsales::line_pricing(Money(unit_price.max(0)), discount) {
            Ok(p) => p,
            Err(e) => {
                errors.push(field("discount_bp", ln, "DISCOUNT_RANGE", e.to_string()));
                dsales::line_pricing(Money(unit_price.max(0)), LineDiscount::None).map_err(|e| {
                    AppError::internal(format!("pricing without discount failed: {e}"))
                })?
            }
        };
        let price_reason = trimmed(input.price_reason.as_deref());
        if !dsales::free_reason_ok(pricing.net_unit_price, price_reason.as_deref()) {
            errors.push(field(
                "price_reason",
                ln,
                "FREE_REASON_REQUIRED",
                "Give a reason for a free line",
            ));
        }
        let amount = line_math::line_amount(Qty(qty), pricing.net_unit_price);

        if opts.floor_and_stock
            && let Some(it) = &item
        {
            if dsales::below_floor(pricing.net_unit_price, Money(it.last_cost)) {
                warnings.push(info(
                    "PRICE_BELOW_COST",
                    line_no,
                    "This price is below the last cost of the item (for information)",
                ));
            }
            let on_hand = tx.stock().balance(it.id)?.qty;
            if qty > on_hand {
                warnings.push(info(
                    "STOCK_SHORT",
                    line_no,
                    "The quantity is more than the stock on hand (for information)",
                ));
            }
        }

        gross = gross
            .checked_add(Money(unit_price).mul_qty(Qty(qty)))
            .ok_or_else(|| AppError::invalid("lines", "OVERFLOW", "The total is too large"))?;
        net_total = net_total
            .checked_add(amount)
            .ok_or_else(|| AppError::invalid("lines", "OVERFLOW", "The total is too large"))?;

        lines.push(PricedLine {
            line_no,
            item_id,
            item_code,
            description,
            unit,
            qty,
            unit_price,
            discount_bp: i64::from(pricing.discount_bp.bp()),
            discount_amount: pricing.discount_amount.cents(),
            net_unit_price: pricing.net_unit_price.cents(),
            amount: amount.cents(),
            price_reason,
        });
    }

    let discount = gross.checked_sub(net_total).unwrap_or(Money::ZERO);
    Ok(Priced {
        lines,
        errors,
        warnings,
        totals: DocTotals {
            gross: gross.cents(),
            discount: discount.cents(),
            net_total: net_total.cents(),
        },
    })
}

/// A stored line as the contract shows it.
pub(crate) fn doc_line(l: &StoredLine) -> DocLineDetail {
    doc_line_of(&l.line, l.converted_qty)
}

/// A priced line as the contract shows it.
pub(crate) fn doc_line_of(l: &PricedLine, converted_qty: i64) -> DocLineDetail {
    DocLineDetail {
        line_no: l.line_no,
        item_id: l.item_id,
        item_code: l.item_code.clone(),
        description: l.description.clone(),
        unit: l.unit.clone(),
        qty: l.qty,
        unit_price: l.unit_price,
        discount_bp: l.discount_bp,
        discount_amount: l.discount_amount,
        net_unit_price: l.net_unit_price,
        amount: l.amount,
        price_reason: l.price_reason.clone(),
        converted_qty,
    }
}

/// The first error of a list, refused as a validation failure.
pub(crate) fn refuse_first(errors: &[FieldError]) -> AppResult<()> {
    match errors.first() {
        None => Ok(()),
        Some(e) => Err(AppError::invalid(&e.field, &e.code, e.message.clone())),
    }
}

/// The contract lines a stored set of lines becomes when copied (a new document).
pub(crate) fn copy_lines(stored: &[StoredLine]) -> Vec<PricedLine> {
    stored.iter().map(|l| l.line.clone()).collect()
}

fn load_row(tx: &dyn Tx, id: i64) -> AppResult<QuotationRow> {
    tx.quotations()
        .quotation(id)?
        .ok_or_else(|| AppError::not_found("Quotation not found"))
}

/// A DRAFT quotation, or an error: an issued quotation is changed by a revision.
fn load_draft(tx: &dyn Tx, id: i64) -> AppResult<QuotationRow> {
    let row = load_row(tx, id)?;
    if row.status != "DRAFT" {
        return Err(AppError::conflict("Only a draft can be changed"));
    }
    Ok(row)
}

/// Whether `row` is the latest revision of its number.
fn is_latest(tx: &dyn Tx, row: &QuotationRow) -> AppResult<bool> {
    match &row.number {
        None => Ok(true),
        Some(n) => Ok(tx
            .quotations()
            .quotation_by_number(n)?
            .is_some_and(|latest| latest.id == row.id)),
    }
}

/// The contract detail of a quotation row.
pub(crate) fn quotation_detail(
    tx: &dyn Tx,
    row: &QuotationRow,
    today: DateYmd,
) -> AppResult<QuotationDetail> {
    let stored = tx.quotations().lines(row.id)?;
    let converted = stored.iter().any(|l| l.converted_qty > 0);
    let salesperson_name = tx
        .users()
        .get(row.salesperson_user_id)?
        .map(|u| u.full_name)
        .unwrap_or_default();
    let status = effective_status(row, today);
    let latest = is_latest(tx, row)?;
    let issued = row.status == "ISSUED";
    Ok(QuotationDetail {
        id: row.id,
        number: row.number.clone(),
        kind: kind_of(&row.kind),
        revision: row.revision,
        status,
        business_date: row.business_date.clone(),
        valid_until: row.valid_until.clone(),
        customer_id: row.customer_id,
        customer_name: text(row.customer_name.as_deref()),
        customer_address: text(row.customer_address.as_deref()),
        customer_phone: text(row.customer_phone.as_deref()),
        salesperson_user_id: row.salesperson_user_id,
        salesperson_name,
        mechanic_id: row.mechanic_id,
        gross: row.gross,
        discount: row.discount,
        net_total: row.net_total,
        notes: text(row.notes.as_deref()),
        superseded_by: row.superseded_by,
        cancel_reason: row.cancel_reason.clone(),
        invoice_ids: tx.quotations().invoice_ids(row.id)?,
        printed_count: row.printed_count,
        lines: stored.iter().map(doc_line).collect(),
        editable: row.status == "DRAFT",
        can_revise: issued && latest && !converted,
        can_cancel: issued && latest && !converted,
        row_version: row.row_version,
    })
}

fn summary_of(row: &QuotationRow, today: DateYmd) -> QuotationSummary {
    QuotationSummary {
        id: row.id,
        number: row.number.clone(),
        kind: kind_of(&row.kind),
        revision: row.revision,
        status: effective_status(row, today),
        business_date: row.business_date.clone(),
        valid_until: row.valid_until.clone(),
        customer_name: text(row.customer_name.as_deref()),
        salesperson_user_id: row.salesperson_user_id,
        net_total: row.net_total,
    }
}

/// Writes an audit row for a quotation event.
fn audit(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    action: &str,
    row: &QuotationRow,
) -> AppResult<()> {
    let mut rec = app.audit_record(ctx, actor.user_id, action, "quotation");
    rec.entity_id = Some(row.id);
    rec.entity_code = row.number.clone();
    rec.summary = Some(format!(
        "{} {} revision {}",
        action,
        row.number.clone().unwrap_or_else(|| "(draft)".to_string()),
        row.revision
    ));
    tx.audit().insert(&rec).map(|_| ())
}

/// Frees the converted quantities of a quotation whose conversion draft was discarded:
/// a CONVERTED quotation with nothing left converted goes back to ISSUED (F08-FR-003).
pub(crate) fn reopen_after_release(tx: &dyn Tx, quotation_ids: &[i64]) -> AppResult<()> {
    for id in quotation_ids {
        let mut row = load_row(tx, *id)?;
        if row.status == "CONVERTED" {
            row.status = "ISSUED".to_string();
            tx.quotations().save_quotation(&row)?;
        }
    }
    Ok(())
}

impl App {
    /// F08-FR-001 `quotation_new_draft`: a DRAFT quotation of the given kind (default
    /// QUOTE), dated today, valid for `quotations.valid_days`.
    pub fn quotation_new_draft(
        &self,
        ctx: &Ctx,
        req: QuotationNewDraftRequest,
    ) -> AppResult<QuotationDetail> {
        let actor = self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "quotation_new_draft",
                actor.user_id,
                &at,
                || {
                    let header = QuotationHeaderInput {
                        customer_id: req.customer_id,
                        ..QuotationHeaderInput::default()
                    };
                    let days = valid_days(tx)?;
                    let (hv, errors) = resolve_header(
                        tx,
                        &header,
                        actor.user_id,
                        0,
                        today,
                        days,
                        req.kind.unwrap_or(QuotationKind::Quote),
                    )?;
                    refuse_first(&errors)?;
                    let row = new_row(&hv, actor.user_id, &at, None, 1);
                    let id = tx.quotations().insert_quotation(&row)?;
                    let saved = load_row(tx, id)?;
                    quotation_detail(tx, &saved, today)
                },
            )
        })
    }

    /// F08 §8 `quotation_validate`: prices a draft without saving it. Errors block
    /// issue; warnings (price floor, stock) are information only (F08-BR-002).
    pub fn quotation_validate(
        &self,
        ctx: &Ctx,
        req: QuotationValidateRequest,
    ) -> AppResult<QuotationValidateResponse> {
        self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let today = self.clock.now().colombo_date();
        self.read(|tx| {
            let days = valid_days(tx)?;
            let (_, mut header_errors) =
                resolve_header(tx, &req.header, 0, 0, today, days, QuotationKind::Quote)?;
            let priced = price_lines(
                tx,
                &req.lines,
                PriceOpts {
                    floor_and_stock: true,
                },
            )?;
            header_errors.extend(priced.errors);
            if req.lines.is_empty() {
                header_errors.push(field("lines", None, "NO_LINES", "Add at least one line"));
            }
            Ok(QuotationValidateResponse {
                lines: priced.lines.iter().map(|l| doc_line_of(l, 0)).collect(),
                totals: priced.totals,
                warnings: priced.warnings,
                errors: header_errors,
            })
        })
    }

    /// `quotation_save`: replaces the header and lines of a DRAFT quotation. Problems
    /// the validation reports are refused here.
    pub fn quotation_save(
        &self,
        ctx: &Ctx,
        req: QuotationSaveRequest,
    ) -> AppResult<QuotationDetail> {
        let actor = self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            let mut row = load_draft(tx, req.quotation_id)?;
            let days = valid_days(tx)?;
            let (hv, header_errors) = resolve_header(
                tx,
                &req.header,
                actor.user_id,
                row.salesperson_user_id,
                today,
                days,
                kind_of(&row.kind),
            )?;
            refuse_first(&header_errors)?;
            let priced = price_lines(
                tx,
                &req.lines,
                PriceOpts {
                    floor_and_stock: true,
                },
            )?;
            refuse_first(&priced.errors)?;

            apply_values(&mut row, &hv);
            row.gross = priced.totals.gross;
            row.discount = priced.totals.discount;
            row.net_total = priced.totals.net_total;
            row.updated_at = Some(self.now_iso());
            row.updated_by = Some(actor.user_id);
            tx.quotations().replace_lines(row.id, &priced.lines)?;
            tx.quotations().save_quotation(&row)?;
            quotation_detail(tx, &row, today)
        })
    }

    /// F08 §7 `quotation_list` (search, F08-FR-006). The latest revision of each number.
    pub fn quotation_list(
        &self,
        ctx: &Ctx,
        req: QuotationListRequest,
    ) -> AppResult<QuotationListResponse> {
        self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let today = self.clock.now().colombo_date();
        let q = QuotationSearch {
            query: trimmed(req.query.as_deref()),
            status: req.status.map(|s| status_filter(s).to_string()),
            from: req.from,
            to: req.to,
            customer_id: req.customer_id,
            min_amount: req.min_amount,
            max_amount: req.max_amount,
            today: today.format(),
            limit: req.limit.unwrap_or(100).clamp(1, 500),
        };
        self.read(|tx| {
            let rows = tx
                .quotations()
                .search(&q)?
                .iter()
                .map(|r| summary_of(r, today))
                .collect();
            Ok(QuotationListResponse { rows })
        })
    }

    /// `quotation_get`: by id, or by number (the latest revision).
    pub fn quotation_get(&self, ctx: &Ctx, req: QuotationGetRequest) -> AppResult<QuotationDetail> {
        self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let today = self.clock.now().colombo_date();
        self.read(|tx| {
            let row = match (req.quotation_id, req.number.as_deref()) {
                (Some(id), _) => load_row(tx, id)?,
                (None, Some(n)) => tx
                    .quotations()
                    .quotation_by_number(n.trim())?
                    .ok_or_else(|| AppError::not_found("Quotation not found"))?,
                (None, None) => {
                    return Err(AppError::invalid(
                        "quotation_id",
                        "REQUIRED",
                        "Give the quotation id or number",
                    ));
                }
            };
            quotation_detail(tx, &row, today)
        })
    }

    /// F08-FR-003 `quotation_issue`: a DRAFT becomes ISSUED and takes its number from
    /// the QT-/PF- series (a revision keeps its number and marks the revision before).
    pub fn quotation_issue(
        &self,
        ctx: &Ctx,
        req: QuotationIdRequest,
    ) -> AppResult<QuotationDetail> {
        let actor = self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let year = self.clock.now().colombo_year();
        self.write(|tx| {
            let mut row = load_draft(tx, req.quotation_id)?;
            if tx.quotations().lines(row.id)?.is_empty() {
                return Err(AppError::invalid(
                    "lines",
                    "NO_LINES",
                    "Add at least one line",
                ));
            }
            let previous = match (&row.number, row.revision) {
                (Some(n), r) if r > 1 => tx.quotations().quotation_at_revision(n, r - 1)?,
                _ => None,
            };
            if row.number.is_none() {
                row.number = Some(allocate_number(tx, series_of(&row.kind), year)?);
            }
            row.status = "ISSUED".to_string();
            row.issued_at = Some(at.clone());
            row.issued_by = Some(actor.user_id);
            row.updated_at = Some(at.clone());
            row.updated_by = Some(actor.user_id);
            tx.quotations().save_quotation(&row)?;
            if let Some(mut prev) = previous {
                prev.superseded_by = Some(row.id);
                tx.quotations().save_quotation(&prev)?;
            }
            audit(self, tx, ctx, &actor, "quotation.issued", &row)?;
            quotation_detail(tx, &row, today)
        })
    }

    /// F08-FR-003 `quotation_revise`: a new DRAFT revision of an issued quotation with
    /// the same lines. The issued revision stays as it was until the new one is issued.
    /// Refused once anything has been converted.
    pub fn quotation_revise(
        &self,
        ctx: &Ctx,
        req: QuotationIdRequest,
    ) -> AppResult<QuotationDetail> {
        let actor = self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            let prev = load_row(tx, req.quotation_id)?;
            if prev.status != "ISSUED" {
                return Err(AppError::conflict(
                    "Only an issued quotation can be revised",
                ));
            }
            let number = prev
                .number
                .clone()
                .ok_or_else(|| AppError::internal("issued quotation without a number"))?;
            if !is_latest(tx, &prev)? {
                return Err(AppError::conflict(
                    "A newer revision of this quotation exists",
                ));
            }
            let stored = tx.quotations().lines(prev.id)?;
            if stored.iter().any(|l| l.converted_qty > 0) {
                return Err(AppError::conflict(
                    "This quotation has been converted to an invoice and cannot be revised",
                ));
            }
            let revision = tx.quotations().max_revision(&number)? + 1;
            let mut row = prev.clone();
            row.id = 0;
            row.revision = revision;
            row.status = "DRAFT".to_string();
            row.superseded_by = None;
            row.issued_at = None;
            row.issued_by = None;
            row.printed_count = 0;
            row.cancel_reason = None;
            row.cancelled_at = None;
            row.cancelled_by = None;
            row.created_at = at.clone();
            row.created_by = actor.user_id;
            row.updated_at = None;
            row.updated_by = None;
            row.row_version = 1;
            let id = tx.quotations().insert_quotation(&row)?;
            tx.quotations().replace_lines(id, &copy_lines(&stored))?;
            let saved = load_row(tx, id)?;
            quotation_detail(tx, &saved, today)
        })
    }

    /// F08-FR-003 `quotation_cancel`: an issued quotation with nothing converted. The
    /// reason is required.
    pub fn quotation_cancel(
        &self,
        ctx: &Ctx,
        req: QuotationCancelRequest,
    ) -> AppResult<QuotationDetail> {
        let actor = self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let reason = trimmed(Some(&req.reason)).ok_or_else(|| {
            AppError::invalid("reason", "REQUIRED", "Give a reason for the cancel")
        })?;
        self.write(|tx| {
            let mut row = load_row(tx, req.quotation_id)?;
            if row.status == "DRAFT" {
                return Err(AppError::conflict(
                    "Discard a draft instead of cancelling it",
                ));
            }
            if row.status != "ISSUED" || !is_latest(tx, &row)? {
                return Err(AppError::conflict(
                    "Only the latest issued quotation can be cancelled",
                ));
            }
            if tx
                .quotations()
                .lines(row.id)?
                .iter()
                .any(|l| l.converted_qty > 0)
            {
                return Err(AppError::conflict(
                    "A converted quotation cannot be cancelled",
                ));
            }
            row.status = "CANCELLED".to_string();
            row.cancel_reason = Some(reason.clone());
            row.cancelled_at = Some(at.clone());
            row.cancelled_by = Some(actor.user_id);
            row.updated_at = Some(at.clone());
            row.updated_by = Some(actor.user_id);
            tx.quotations().save_quotation(&row)?;
            audit(self, tx, ctx, &actor, "quotation.cancelled", &row)?;
            quotation_detail(tx, &row, today)
        })
    }

    /// F08-FR-007 `quotation_duplicate`: a new DRAFT with the same kind, customer,
    /// lines and notes, dated today.
    pub fn quotation_duplicate(
        &self,
        ctx: &Ctx,
        req: QuotationDuplicateRequest,
    ) -> AppResult<QuotationDetail> {
        let actor = self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "quotation_duplicate",
                actor.user_id,
                &at,
                || {
                    let source = load_row(tx, req.quotation_id)?;
                    let stored = tx.quotations().lines(source.id)?;
                    let days = valid_days(tx)?;
                    let hv = HeaderValues {
                        kind: source.kind.clone(),
                        business_date: today.format(),
                        valid_until: dq::default_valid_until(today, days)
                            .unwrap_or(today)
                            .format(),
                        customer_id: source.customer_id,
                        customer_name: source.customer_name.clone(),
                        customer_address: source.customer_address.clone(),
                        customer_phone: source.customer_phone.clone(),
                        salesperson_user_id: actor.user_id,
                        mechanic_id: source.mechanic_id,
                        notes: source.notes.clone(),
                    };
                    let mut row = new_row(&hv, actor.user_id, &at, None, 1);
                    row.gross = source.gross;
                    row.discount = source.discount;
                    row.net_total = source.net_total;
                    let id = tx.quotations().insert_quotation(&row)?;
                    tx.quotations().replace_lines(id, &copy_lines(&stored))?;
                    let saved = load_row(tx, id)?;
                    quotation_detail(tx, &saved, today)
                },
            )
        })
    }

    /// `quotation_discard_draft`: removes a DRAFT (its lines go with it).
    pub fn quotation_discard_draft(
        &self,
        ctx: &Ctx,
        req: QuotationIdRequest,
    ) -> AppResult<QuotationDiscardResponse> {
        self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        self.write(|tx| {
            let row = load_draft(tx, req.quotation_id)?;
            tx.quotations().delete_draft(row.id)?;
            Ok(QuotationDiscardResponse { discarded: true })
        })
    }

    /// F08-FR-004 `quotation_convert_to_invoice`: opens a sales invoice DRAFT with the
    /// customer, the lines and the quoted prices (or today's prices with `reprice`).
    /// `lines` picks quantities (partial conversion). An expired quotation converts only
    /// with `reprice`. The quotation becomes CONVERTED once every line is converted.
    pub fn quotation_convert_to_invoice(
        &self,
        ctx: &Ctx,
        req: QuotationConvertRequest,
    ) -> AppResult<QuotationConvertResponse> {
        let actor = self.authorize(ctx, Some(SALES_QUOTATION_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let show_cost = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "quotation_convert_to_invoice",
                actor.user_id,
                &at,
                || {
                    let mut row = load_row(tx, req.quotation_id)?;
                    match effective_status(&row, today) {
                        QuotationStatus::Issued | QuotationStatus::Converted => {}
                        QuotationStatus::Expired if req.reprice => {}
                        QuotationStatus::Expired => {
                            return Err(AppError::invalid(
                                "quotation_id",
                                "QUOTATION_EXPIRED",
                                "This quotation has expired. Re-price it to convert",
                            ));
                        }
                        QuotationStatus::Draft => {
                            return Err(AppError::conflict(
                                "Issue the quotation before converting it",
                            ));
                        }
                        QuotationStatus::Cancelled => {
                            return Err(AppError::conflict(
                                "A cancelled quotation cannot be converted",
                            ));
                        }
                    }
                    let stored = tx.quotations().lines(row.id)?;
                    let picks = select_lines(&stored, req.lines.as_deref())?;

                    let inputs: Vec<DocLineInput> = picks
                        .iter()
                        .map(|(l, qty)| DocLineInput {
                            item_id: l.line.item_id,
                            description: Some(l.line.description.clone()),
                            qty: *qty,
                            // A re-priced stock line takes today's selling price.
                            unit_price: if req.reprice && l.line.item_id.is_some() {
                                None
                            } else {
                                Some(l.line.unit_price)
                            },
                            discount_bp: (l.line.discount_bp > 0)
                                .then_some(l.line.discount_bp as i32),
                            discount_amount: (l.line.discount_bp == 0
                                && l.line.discount_amount > 0)
                                .then_some(l.line.discount_amount),
                            price_reason: l.line.price_reason.clone(),
                        })
                        .collect();
                    let priced = price_lines(
                        tx,
                        &inputs,
                        PriceOpts {
                            floor_and_stock: false,
                        },
                    )?;
                    refuse_first(&priced.errors)?;

                    let sundry = tx.sales().sundry_item_id()?;
                    let invoice_id = tx.sales().insert_invoice(&crate::ports::NewSalesInvoice {
                        business_date: &today.format(),
                        customer_id: row.customer_id,
                        salesperson_user_id: actor.user_id,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let mut inv = tx.sales().invoice(invoice_id)?.ok_or_else(|| {
                        AppError::internal("invoice draft not found after insert")
                    })?;
                    inv.customer_name = row.customer_name.clone();
                    inv.customer_address = row.customer_address.clone();
                    inv.customer_phone = row.customer_phone.clone();
                    inv.mechanic_id = row.mechanic_id;
                    inv.notes = row.notes.clone();
                    tx.sales().save_invoice(&inv)?;
                    let new_lines: Vec<crate::ports::NewSalesLine> = priced
                        .lines
                        .iter()
                        .map(|l| crate::ports::NewSalesLine {
                            line_no: l.line_no,
                            item_id: l.item_id.unwrap_or(sundry),
                            description: l.description.clone(),
                            qty: l.qty,
                            unit_price: l.unit_price,
                            discount_bp: l.discount_bp,
                            discount_amount: l.discount_amount,
                            net_unit_price: l.net_unit_price,
                            amount: l.amount,
                            price_reason: l.price_reason.clone(),
                            approval_id: None,
                        })
                        .collect();
                    tx.sales().replace_lines(invoice_id, &new_lines)?;
                    let invoice = csales::refresh_draft_totals(tx, &actor, invoice_id, today)?;

                    for (line, qty) in &picks {
                        tx.quotations().insert_link(
                            row.id,
                            line.id,
                            invoice_id,
                            *qty,
                            &at,
                            actor.user_id,
                        )?;
                        tx.quotations()
                            .set_converted_qty(line.id, line.converted_qty + qty)?;
                    }
                    let after = tx.quotations().lines(row.id)?;
                    if dq::fully_converted(after.iter().map(|l| (l.line.qty, l.converted_qty)))
                        && row.status == "ISSUED"
                    {
                        row.status = "CONVERTED".to_string();
                        row.updated_at = Some(at.clone());
                        row.updated_by = Some(actor.user_id);
                        tx.quotations().save_quotation(&row)?;
                    }
                    audit(self, tx, ctx, &actor, "quotation.converted", &row)?;

                    let quotation = quotation_detail(tx, &row, today)?;
                    let invoice = csales::detail_of(tx, &invoice, show_cost)?;
                    Ok(QuotationConvertResponse { quotation, invoice })
                },
            )
        })
    }

    /// F08-FR-005 `quotation_print`: an issued quotation, as a document (A4, A5 or
    /// dot-matrix). Printing counts a copy.
    pub fn quotation_print(
        &self,
        ctx: &Ctx,
        req: QuotationIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        self.document_text_print(ctx, DocType::Quotation, req.quotation_id)
    }
}

/// Picks the lines to convert and the quantity of each (`None` = every open line).
fn select_lines(
    stored: &[StoredLine],
    lines: Option<&[QuotationConvertLine]>,
) -> AppResult<Vec<(StoredLine, i64)>> {
    let picks: Vec<(StoredLine, i64)> = match lines {
        None => stored
            .iter()
            .filter_map(|l| {
                let open = dq::remaining_qty(l.line.qty, l.converted_qty);
                (open > 0).then(|| (l.clone(), open))
            })
            .collect(),
        Some(sel) => {
            let mut seen = BTreeSet::new();
            let mut out = Vec::new();
            for pick in sel {
                if !seen.insert(pick.line_no) {
                    return Err(AppError::invalid(
                        "lines",
                        "DUPLICATE",
                        "A line is given twice",
                    ));
                }
                let line = stored
                    .iter()
                    .find(|l| l.line.line_no == pick.line_no)
                    .ok_or_else(|| AppError::invalid("lines", "NOT_FOUND", "No such line"))?;
                let open = dq::remaining_qty(line.line.qty, line.converted_qty);
                if pick.qty <= 0 || pick.qty > open {
                    return Err(AppError::invalid(
                        "qty",
                        "OPEN_QTY",
                        "The quantity is more than the open quantity of the line",
                    ));
                }
                out.push((line.clone(), pick.qty));
            }
            out
        }
    };
    if picks.is_empty() {
        return Err(AppError::conflict("Nothing is left to convert"));
    }
    Ok(picks)
}

/// A new row from resolved header values.
pub(crate) fn new_row(
    hv: &HeaderValues,
    by: i64,
    at: &str,
    number: Option<String>,
    revision: i64,
) -> QuotationRow {
    QuotationRow {
        id: 0,
        number,
        kind: hv.kind.clone(),
        revision,
        status: "DRAFT".to_string(),
        business_date: hv.business_date.clone(),
        valid_until: hv.valid_until.clone(),
        customer_id: hv.customer_id,
        customer_name: hv.customer_name.clone(),
        customer_address: hv.customer_address.clone(),
        customer_phone: hv.customer_phone.clone(),
        salesperson_user_id: hv.salesperson_user_id,
        mechanic_id: hv.mechanic_id,
        gross: 0,
        discount: 0,
        net_total: 0,
        notes: hv.notes.clone(),
        superseded_by: None,
        cancel_reason: None,
        cancelled_at: None,
        cancelled_by: None,
        issued_at: None,
        issued_by: None,
        printed_count: 0,
        created_at: at.to_string(),
        created_by: by,
        updated_at: None,
        updated_by: None,
        row_version: 1,
    }
}

/// Copies resolved header values onto a row.
fn apply_values(row: &mut QuotationRow, hv: &HeaderValues) {
    row.kind = hv.kind.clone();
    row.business_date = hv.business_date.clone();
    row.valid_until = hv.valid_until.clone();
    row.customer_id = hv.customer_id;
    row.customer_name = hv.customer_name.clone();
    row.customer_address = hv.customer_address.clone();
    row.customer_phone = hv.customer_phone.clone();
    row.salesperson_user_id = hv.salesperson_user_id;
    row.mechanic_id = hv.mechanic_id;
    row.notes = hv.notes.clone();
}
