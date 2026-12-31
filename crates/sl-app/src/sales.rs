//! F06 counter sales: draft invoices, validation, posting, lookup, search, void,
//! print and the day summary (backend plan §4.2, §6.3; F06 §7).
//!
//! Posting runs in one write transaction (CLAUDE.md rule 2): the invoice number,
//! stock issues at FIFO cost, cheque records, the receivables entry, the journal
//! entry, the audit row and the posted header all commit together or not at all.
//! A draft is an `sales_invoices` row in status DRAFT; posting flips it to POSTED.
//! Posted rows are protected by the triggers in migrations 0013 and 0022.
//!
//! The business rules are in one place, [`check_invoice`]. `sales_invoice_validate`
//! reports its output; `sales_invoice_post` runs it again (F06-BR-007) and refuses
//! any error that an approval token has not cleared.
use crate::app::{App, idempotent};
use crate::commission;
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::check_document_date;
use crate::inventory::{self, Issue, NegativeGate, Source};
use crate::ledger::{self, LineAccount, PostLine, auto_narration};
use crate::number_series::allocate_number;
use crate::ports::{
    ItemRow, NewArAllocation, NewArEntry, NewCheque, NewSalesInvoice, NewSalesLine, NewSalesTender,
    SalesInvoiceRow, SalesLineRow, SalesRepo, SalesSearch, SalesTenderRow, Tx,
};
use crate::tax;
use sl_contract::ErrorCode;
use sl_contract::common::{FieldError, Warning};
use sl_contract::dto::*;
use sl_contract::permissions::{
    DOCUMENTS_BACKDATE, ITEMS_VIEW_COST, REPORTS_SALES, REPORTS_SALES_OWN_DAY,
    SALES_DRAFT_VIEW_ALL, SALES_INVOICE_CREATE, SALES_INVOICE_DISCOUNT_ABOVE_MAX,
    SALES_INVOICE_PRICE_BELOW_COST, SALES_INVOICE_VOID, SALES_REPRINT, STOCK_ADJUST_APPROVE,
};
use sl_domain::date::DateYmd;
use sl_domain::line_math::{self, InvoiceRounding};
use sl_domain::money::Money;
use sl_domain::pct::Pct;
use sl_domain::qty::Qty;
use sl_domain::receivables;
use sl_domain::sales::{
    self, CreditIssue, CreditState, LineAmounts, LineDiscount, SalesError, TenderSums,
};
use sl_domain::stock::{self, MovementKind, NegativePolicy};
use std::collections::BTreeMap;

/// Approval-bound entity type and audit entity type of an invoice.
const INVOICE_ENTITY: &str = "SALES_INVOICE";
/// Error codes an approval token can clear at posting.
const APPROVABLE: &[&str] = &[
    "PRICE_BELOW_COST",
    "DISCOUNT_ABOVE_MAX",
    "NEGATIVE_STOCK_BLOCKED",
];

fn field_error(
    field: &str,
    line_no: Option<i64>,
    code: &str,
    message: impl Into<String>,
) -> FieldError {
    FieldError {
        field: field.to_string(),
        line_no: line_no.map(|n| n as i32),
        code: code.to_string(),
        message: message.into(),
    }
}

fn warning(code: &str, key: String, message: String) -> Warning {
    Warning {
        code: code.to_string(),
        key,
        message,
        details: BTreeMap::new(),
    }
}

fn sales_error(e: SalesError) -> AppError {
    AppError::invalid("lines", "INVALID", e.to_string())
}

fn tender_code(e: &SalesError) -> &'static str {
    match e {
        SalesError::OnAccountMismatch { .. } => "ON_ACCOUNT_MISMATCH",
        SalesError::ChangeNotFromCash => "CHANGE_NOT_FROM_CASH",
        _ => "TENDER",
    }
}

fn kind_text(k: SalesTenderKind) -> &'static str {
    match k {
        SalesTenderKind::Cash => "CASH",
        SalesTenderKind::Cheque => "CHEQUE",
        SalesTenderKind::Card => "CARD",
        SalesTenderKind::OnAccount => "ON_ACCOUNT",
    }
}

fn parse_kind(s: &str) -> SalesTenderKind {
    match s {
        "CHEQUE" => SalesTenderKind::Cheque,
        "CARD" => SalesTenderKind::Card,
        "ON_ACCOUNT" => SalesTenderKind::OnAccount,
        _ => SalesTenderKind::Cash,
    }
}

fn status_of(s: &str) -> SalesInvoiceStatus {
    match s {
        "POSTED" => SalesInvoiceStatus::Posted,
        "VOID" => SalesInvoiceStatus::Void,
        _ => SalesInvoiceStatus::Draft,
    }
}

fn stored_date(field: &str, value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value).map_err(|_| AppError::invalid(field, "INVALID_DATE", "Use YYYY-MM-DD"))
}

/// The `sales.*`, `pricing.*` and `credit.*` settings a sale reads, with defaults.
#[derive(Debug, Clone)]
pub(crate) struct SalesSettings {
    pub price_floor: String,
    pub max_discount_bp: i64,
    pub rounding: InvoiceRounding,
    pub copies_cash: i64,
    pub copies_credit: i64,
    pub card_enabled: bool,
    pub group_discounts: bool,
    pub credit_policy: String,
    pub default_credit_days: i64,
    pub require_mechanic: bool,
    pub negative: NegativePolicy,
}

pub(crate) fn sales_settings(tx: &dyn Tx) -> AppResult<SalesSettings> {
    let overrides = tx.settings().overrides()?;
    let v = crate::settings::current_values(&overrides);
    let text = |k: &str, d: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or(d)
            .to_string()
    };
    let int = |k: &str, d: i64| v.get(k).and_then(serde_json::Value::as_i64).unwrap_or(d);
    let flag = |k: &str, d: bool| v.get(k).and_then(serde_json::Value::as_bool).unwrap_or(d);
    Ok(SalesSettings {
        price_floor: text("sales.price_floor", "LAST_COST"),
        max_discount_bp: int("sales.max_invoice_discount_pct", 1000),
        rounding: sales::invoice_rounding_from_setting(&text("sales.invoice_rounding", "NONE")),
        copies_cash: int("sales.copies_cash", 1),
        copies_credit: int("sales.copies_credit", 2),
        card_enabled: flag("sales.card_payments_enabled", true),
        group_discounts: flag("pricing.group_discounts_enabled", false),
        credit_policy: text("credit.limit_policy", "WARN"),
        default_credit_days: int("credit.default_days", 30),
        // F15-BR-006: no mechanic can be asked for while the mechanics module is off.
        require_mechanic: flag("sales.require_mechanic", false) && flag("modules.mechanics", true),
        negative: inventory::negative_policy(tx)?,
    })
}

/// The result of checking a draft: the totals, the decided settlement, and every
/// error and warning. Validation and posting both use it.
struct Check {
    totals: sales::InvoiceTotals,
    settlement: Option<sales::Settlement>,
    errors: Vec<FieldError>,
    warnings: Vec<Warning>,
    /// Stock lines that take the item below its floor (F06-FR-004).
    below_floor: Vec<i64>,
    /// Estimated cost: last cost × quantity for the stock lines (F06-FR-009).
    cost_estimate: i64,
    qty_count: i64,
    line_count: i64,
    /// Tax per line, `None` where the line carries no tax (F17).
    tax_lines: Vec<Option<tax::LinePlan>>,
    /// Sum of the line taxes (F17-BR-001).
    tax_total: Money,
}

/// Check a draft against every F06 rule (F06-BR-001..007, plan §6.3).
#[allow(clippy::too_many_arguments)]
fn check_invoice(
    tx: &dyn Tx,
    actor: &Actor,
    inv: &SalesInvoiceRow,
    lines: &[SalesLineRow],
    tenders: &[SalesTenderRow],
    cfg: &SalesSettings,
    today: DateYmd,
) -> AppResult<Check> {
    let repo: &dyn SalesRepo = tx.sales();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut below_floor = Vec::new();
    let mut cost_estimate = 0i64;
    let mut qty_count = 0i64;
    let mut stock_qty: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
    let mut amounts = Vec::with_capacity(lines.len());

    if lines.is_empty() {
        errors.push(field_error(
            "lines",
            None,
            "NO_LINES",
            "Add at least one line",
        ));
    }
    for l in lines {
        let line_no = Some(l.line_no);
        let unit = Money(l.unit_price);
        let net = Money(l.net_unit_price);
        let qty = Qty(l.qty);
        let allows_decimal = repo.unit_allows_decimal(&l.unit)?;
        if let Err(e) = sales::check_line_qty(qty, allows_decimal) {
            errors.push(field_error("qty", line_no, "QTY", e.to_string()));
        }
        if !sales::free_reason_ok(net, l.price_reason.as_deref()) {
            errors.push(field_error(
                "price_reason",
                line_no,
                "FREE_REASON_REQUIRED",
                sales::SalesError::FreeReasonRequired.to_string(),
            ));
        }
        if l.is_stock {
            let floor = match cfg.price_floor.as_str() {
                "LAST_COST" => Some(l.last_cost),
                "FIFO_COST" => Some(oldest_layer_cost(tx, l.item_id)?.unwrap_or(l.last_cost)),
                _ => None,
            };
            if let Some(floor) = floor
                && sales::below_floor(net, Money(floor))
                && !actor.allows(SALES_INVOICE_PRICE_BELOW_COST)
            {
                below_floor.push(l.line_no);
                errors.push(field_error(
                    "unit_price",
                    line_no,
                    "PRICE_BELOW_COST",
                    "Price below cost",
                ));
            }
            let entry = stock_qty.entry(l.item_id).or_insert((0, l.line_no));
            entry.0 += l.qty;
            cost_estimate += Money(l.last_cost).mul_qty(qty).cents();
        }
        qty_count += l.qty;
        amounts.push(LineAmounts {
            gross: unit.mul_qty(qty),
            amount: Money(l.amount),
        });
    }

    let sub = Money::sum(amounts.iter().map(|a| a.amount)).unwrap_or(Money::ZERO);
    let discount = Money(inv.invoice_discount);
    let mut totals = match sales::invoice_totals(&amounts, discount, cfg.rounding) {
        Ok(t) => t,
        Err(e) => {
            errors.push(field_error(
                "invoice_discount",
                None,
                "INVOICE_DISCOUNT",
                e.to_string(),
            ));
            sales::invoice_totals(&amounts, Money::ZERO, cfg.rounding).map_err(sales_error)?
        }
    };
    // F17: tax per line on the amount after discounts (F17-BR-001..002). Exclusive
    // prices add the tax on top before the invoice rounding.
    let tax_settings = tax::settings(tx)?;
    let invoice_date = stored_date("business_date", &inv.business_date)?.format();
    let mut tax_lines: Vec<Option<tax::LinePlan>> = Vec::with_capacity(lines.len());
    let mut tax_total = Money::ZERO;
    for (i, l) in lines.iter().enumerate() {
        let base = totals.line_net.get(i).copied().unwrap_or(Money::ZERO);
        match tax::plan_line(tx, &tax_settings, &invoice_date, l.item_tax_code_id, base)? {
            Ok(plan) => {
                if let Some(p) = &plan {
                    tax_total = tax_total
                        .checked_add(p.tax)
                        .ok_or_else(|| AppError::internal("tax overflow"))?;
                }
                tax_lines.push(plan);
            }
            Err(problem) => {
                errors.push(field_error(
                    "tax_code",
                    Some(l.line_no),
                    problem,
                    tax::problem_text(problem),
                ));
                tax_lines.push(None);
            }
        }
    }
    if tax_settings.basis == sl_domain::tax::PriceBasis::Exclusive && tax_total.cents() != 0 {
        totals = sales::invoice_totals_with_tax(&amounts, discount, cfg.rounding, tax_total)
            .map_err(sales_error)?;
    }
    if discount.cents() > 0
        && sales::discount_above_max(discount, sub, cfg.max_discount_bp as i32)
        && !actor.allows(SALES_INVOICE_DISCOUNT_ABOVE_MAX)
    {
        errors.push(field_error(
            "invoice_discount",
            None,
            "DISCOUNT_ABOVE_MAX",
            "The invoice discount is above the maximum. A supervisor must approve it",
        ));
    }

    // Stock: negative stock under WARN (acknowledged) or BLOCK (approval token).
    if cfg.negative != NegativePolicy::Allow {
        for (item_id, (qty, line_no)) in &stock_qty {
            let on_hand = repo_on_hand(tx, *item_id)?;
            if let Some(short) = stock::shortfall(on_hand, *qty) {
                match cfg.negative {
                    NegativePolicy::Warn => warnings.push(inventory::negative_warning(
                        *item_id,
                        on_hand,
                        short,
                        format!("{}:{item_id}", inventory::NEGATIVE_STOCK),
                    )),
                    NegativePolicy::Block => errors.push(field_error(
                        "qty",
                        Some(*line_no),
                        "NEGATIVE_STOCK_BLOCKED",
                        "This sale would take stock below zero. A supervisor must approve it",
                    )),
                    NegativePolicy::Allow => {}
                }
            }
        }
    }

    // Tenders (plan §6.3): the server computes ON_ACCOUNT and the change.
    let mut sums = TenderSums::default();
    let mut client_on_account = None;
    for t in tenders {
        let amount = Money(t.amount);
        match t.kind.as_str() {
            "CASH" => sums.cash = sums.cash.checked_add(amount).unwrap_or(sums.cash),
            "CARD" => {
                if !cfg.card_enabled {
                    errors.push(field_error(
                        "tenders",
                        None,
                        "CARD_DISABLED",
                        "Card and transfer payments are switched off",
                    ));
                }
                sums.card = sums.card.checked_add(amount).unwrap_or(sums.card);
            }
            "CHEQUE" => {
                sums.cheque = sums.cheque.checked_add(amount).unwrap_or(sums.cheque);
                if let (Some(bank), Some(no)) = (t.bank_id, t.cheque_no.as_deref()) {
                    let dup = repo.duplicate_cheques(bank, no, 0)?;
                    if dup > 0 {
                        warnings.push(warning(
                            "DUPLICATE_CHEQUE",
                            format!("DUPLICATE_CHEQUE:{bank}:{no}"),
                            format!("A cheque with number {no} from this bank is already recorded"),
                        ));
                    }
                }
            }
            _ => client_on_account = Some(amount),
        }
    }

    let mut settlement = None;
    match sales::settle(totals.net_total, sums, client_on_account) {
        Ok(s) => settlement = Some(s),
        Err(e) => errors.push(field_error("tenders", None, tender_code(&e), e.to_string())),
    }

    if let Some(s) = settlement
        && s.on_account.cents() > 0
    {
        match inv.customer_id {
            None => errors.push(field_error(
                "customer_id",
                None,
                "ON_ACCOUNT_CUSTOMER",
                "Select an account customer for the balance",
            )),
            Some(cid) => {
                let customer = tx
                    .customers()
                    .get(cid)?
                    .ok_or_else(|| AppError::not_found("Customer not found"))?;
                if !customer.is_active {
                    errors.push(field_error(
                        "customer_id",
                        None,
                        "CUSTOMER_INACTIVE",
                        "This customer is inactive",
                    ));
                }
                let balance = tx.receivables().balance(cid)?;
                let has_overdue = tx.receivables().customer_entries(cid)?.iter().any(|o| {
                    o.entry.amount > 0
                        && o.open_amount > 0
                        && o.entry
                            .due_date
                            .as_deref()
                            .and_then(|d| DateYmd::parse(d).ok())
                            .is_some_and(|due| receivables::days_overdue(due, today) > 0)
                });
                let state = CreditState {
                    balance: Money(balance),
                    limit: Money(customer.credit_limit),
                    on_hold: customer.on_hold,
                    has_overdue,
                };
                for issue in sales::credit_issues(&state, s.on_account) {
                    let (code, message) = match issue {
                        CreditIssue::LimitExceeded => (
                            "CREDIT_LIMIT",
                            "This sale takes the customer over the credit limit",
                        ),
                        CreditIssue::Overdue => {
                            ("CREDIT_OVERDUE", "The customer has overdue items")
                        }
                        CreditIssue::OnHold => ("CREDIT_ON_HOLD", "The customer is on hold"),
                    };
                    match cfg.credit_policy.as_str() {
                        "WARN" => warnings.push(warning(
                            code,
                            format!("{code}:{cid}"),
                            message.to_string(),
                        )),
                        "BLOCK" => errors.push(field_error("customer_id", None, code, message)),
                        _ => {}
                    }
                }
            }
        }
    }

    if cfg.require_mechanic && inv.mechanic_id.is_none() {
        errors.push(field_error(
            "mechanic_id",
            None,
            "MECHANIC_REQUIRED",
            "Select the mechanic for this sale",
        ));
    }

    Ok(Check {
        totals,
        settlement,
        errors,
        warnings,
        below_floor,
        cost_estimate,
        qty_count,
        line_count: lines.len() as i64,
        tax_lines,
        tax_total,
    })
}

fn repo_on_hand(tx: &dyn Tx, item_id: i64) -> AppResult<i64> {
    Ok(tx.stock().balance(item_id)?.qty)
}

/// FIFO cost of the oldest open layer of an item (the `FIFO_COST` floor).
fn oldest_layer_cost(tx: &dyn Tx, item_id: i64) -> AppResult<Option<i64>> {
    let layers = tx.stock().open_layers(item_id)?;
    Ok(layers
        .iter()
        .min_by(|a, b| (a.business_date.as_str(), a.id).cmp(&(b.business_date.as_str(), b.id)))
        .map(|l| l.unit_cost))
}

fn to_totals(c: &Check, show_cost: bool) -> SalesTotals {
    let t = &c.totals;
    let on_account = c.settlement.map_or(0, |s| s.on_account.cents());
    let change = c.settlement.map_or(0, |s| s.change.cents());
    let paid = c.settlement.map_or(0, |s| s.paid.cents());
    let (cost, profit, margin) = if show_cost {
        let profit = t.net_total.cents() - c.cost_estimate;
        let margin = if t.net_total.cents() > 0 {
            Some(profit * 10_000 / t.net_total.cents())
        } else {
            None
        };
        (Some(c.cost_estimate), Some(profit), margin)
    } else {
        (None, None, None)
    };
    SalesTotals {
        gross: t.gross.cents(),
        line_discount_total: t.line_discount_total.cents(),
        invoice_discount: t.invoice_discount.cents(),
        rounding: t.rounding.cents(),
        tax_total: c.tax_total.cents(),
        net_total: t.net_total.cents(),
        on_account,
        change_given: change,
        paid_total: paid,
        item_count: c.line_count,
        qty_count: c.qty_count,
        cost_estimate: cost,
        profit_estimate: profit,
        margin_bp: margin,
    }
}

fn summary_of(tx: &dyn Tx, row: &SalesInvoiceRow) -> AppResult<SalesInvoiceSummary> {
    let salesperson_name = tx
        .users()
        .get(row.salesperson_user_id)?
        .map(|u| u.full_name)
        .unwrap_or_default();
    Ok(SalesInvoiceSummary {
        id: row.id,
        number: row.number.clone(),
        status: status_of(&row.status),
        business_date: row.business_date.clone(),
        customer_name: row.customer_name.clone(),
        salesperson_user_id: row.salesperson_user_id,
        salesperson_name,
        line_count: tx.sales().line_count(row.id)?,
        net_total: row.net_total,
        on_account: row.on_account,
        printed_count: row.printed_count,
        posted_at: row.posted_at.clone(),
    })
}

pub(crate) fn detail_of(
    tx: &dyn Tx,
    row: &SalesInvoiceRow,
    show_cost: bool,
) -> AppResult<SalesInvoiceDetail> {
    let repo: &dyn SalesRepo = tx.sales();
    let customer_code = match row.customer_id {
        Some(id) => tx.customers().get(id)?.map(|c| c.code),
        None => None,
    };
    let salesperson_name = tx
        .users()
        .get(row.salesperson_user_id)?
        .map(|u| u.full_name)
        .unwrap_or_default();
    let mechanic_name = match row.mechanic_id {
        Some(id) => tx.mechanics().get(id)?.map(|m| m.name),
        None => None,
    };
    let lines = repo
        .lines(row.id)?
        .into_iter()
        .map(|l| SalesLineDetail {
            line_no: l.line_no,
            item_id: l.item_id,
            item_code: l.item_code,
            description: l.description,
            is_stock: l.is_stock,
            unit: l.unit,
            qty: l.qty,
            unit_price: l.unit_price,
            discount_bp: l.discount_bp,
            discount_amount: l.discount_amount,
            net_unit_price: l.net_unit_price,
            amount: l.amount,
            price_reason: l.price_reason,
            cost_amount: if show_cost { l.cost_amount } else { None },
            approval_id: l.approval_id,
            stock_movement_id: l.stock_movement_id,
        })
        .collect();
    let tenders = repo
        .tenders(row.id)?
        .into_iter()
        .map(|t| SalesTenderDetail {
            kind: parse_kind(&t.kind),
            amount: t.amount,
            reference: t.reference,
            cheque_id: t.cheque_id,
            cheque_no: t.cheque_no,
            cheque_date: t.cheque_date,
        })
        .collect();
    Ok(SalesInvoiceDetail {
        id: row.id,
        number: row.number.clone(),
        status: status_of(&row.status),
        business_date: row.business_date.clone(),
        customer_id: row.customer_id,
        customer_code,
        customer_name: row.customer_name.clone(),
        customer_address: row.customer_address.clone(),
        customer_phone: row.customer_phone.clone(),
        salesperson_user_id: row.salesperson_user_id,
        salesperson_name,
        mechanic_id: row.mechanic_id,
        mechanic_name,
        vehicle_no: row.vehicle_no.clone(),
        notes: row.notes.clone(),
        gross: row.gross,
        line_discount_total: row.line_discount_total,
        invoice_discount: row.invoice_discount,
        tax_total: row.tax_total,
        rounding: row.rounding,
        net_total: row.net_total,
        paid_total: row.paid_total,
        on_account: row.on_account,
        change_given: row.change_given,
        cost_total: if show_cost { row.cost_total } else { None },
        printed_count: row.printed_count,
        posted_at: row.posted_at.clone(),
        void_reason: row.void_reason.clone(),
        voided_at: row.voided_at.clone(),
        lines,
        tenders,
    })
}

/// Plain-text invoice for printing (F19 layout is a later slice).
/// Refresh the header totals from the stored lines and the discount and tenders.
fn header_with_totals(inv: &mut SalesInvoiceRow, check: &Check) {
    let t = &check.totals;
    inv.gross = t.gross.cents();
    inv.line_discount_total = t.line_discount_total.cents();
    inv.invoice_discount = t.invoice_discount.cents();
    inv.tax_total = check.tax_total.cents();
    inv.rounding = t.rounding.cents();
    inv.net_total = t.net_total.cents();
    if let Some(s) = check.settlement {
        inv.on_account = s.on_account.cents();
        inv.change_given = s.change.cents();
        inv.paid_total = s.paid.cents();
    }
}

impl App {
    /// F06-FR-001: a new DRAFT invoice for today, the logged-in user as salesperson.
    pub fn sales_invoice_new_draft(
        &self,
        ctx: &Ctx,
        req: SalesNewDraftRequest,
    ) -> AppResult<SalesInvoiceDetail> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date().format();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "sales_invoice_new_draft",
                actor.user_id,
                &at,
                || {
                    if let Some(cid) = req.customer_id
                        && tx.customers().get(cid)?.is_none()
                    {
                        return Err(AppError::not_found("Customer not found"));
                    }
                    let id = tx.sales().insert_invoice(&NewSalesInvoice {
                        business_date: &today,
                        customer_id: req.customer_id,
                        salesperson_user_id: actor.user_id,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let row = tx
                        .sales()
                        .invoice(id)?
                        .ok_or_else(|| AppError::internal("draft not found after insert"))?;
                    detail_of(tx, &row, actor.allows(ITEMS_VIEW_COST))
                },
            )
        })
    }

    /// Replaces the header, lines and tenders of a DRAFT invoice (F06-FR-002..022).
    /// Problems the posting check reports (price, credit, stock) are not refused
    /// here; `sales_invoice_validate` shows them. Structural errors are refused.
    pub fn sales_invoice_save_draft(
        &self,
        ctx: &Ctx,
        req: SalesSaveDraftRequest,
    ) -> AppResult<SalesInvoiceDetail> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            let mut inv = load_draft(tx, req.invoice_id)?;
            ensure_owner(&actor, &inv)?;
            let cfg = sales_settings(tx)?;
            let repo: &dyn SalesRepo = tx.sales();

            // Header: a customer snapshot, or the typed walk-in details (F06-BR-005).
            let mut group_bp = 0;
            if let Some(cid) = req.header.customer_id {
                let c = tx
                    .customers()
                    .get(cid)?
                    .ok_or_else(|| AppError::not_found("Customer not found"))?;
                if !c.is_active {
                    return Err(AppError::invalid(
                        "customer_id",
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
                inv.customer_id = Some(cid);
                inv.customer_name = Some(c.name);
                inv.customer_address = (!address.is_empty()).then_some(address);
                inv.customer_phone = c.mobile.or(c.phone);
                if cfg.group_discounts {
                    group_bp = repo.group_discount_bp(&c.group)?;
                }
            } else {
                inv.customer_id = None;
                inv.customer_name = trimmed(req.header.customer_name.as_deref());
                inv.customer_address = None;
                inv.customer_phone = trimmed(req.header.customer_phone.as_deref());
            }
            if let Some(sp) = req.header.salesperson_user_id {
                if tx.users().get(sp)?.is_none() {
                    return Err(AppError::invalid(
                        "salesperson_user_id",
                        "NOT_FOUND",
                        "Salesperson not found",
                    ));
                }
                inv.salesperson_user_id = sp;
            }
            if let Some(m) = req.header.mechanic_id {
                if tx.mechanics().get(m)?.is_none() {
                    return Err(AppError::invalid(
                        "mechanic_id",
                        "NOT_FOUND",
                        "Mechanic not found",
                    ));
                }
                inv.mechanic_id = Some(m);
            } else {
                inv.mechanic_id = None;
            }
            inv.vehicle_no = trimmed(req.header.vehicle_no.as_deref());
            inv.notes = trimmed(req.header.notes.as_deref());

            // Lines (F06-FR-002, F06-FR-006, F06-FR-008).
            let sundry = repo.sundry_item_id()?;
            let mut new_lines = Vec::with_capacity(req.lines.len());
            for (i, input) in req.lines.iter().enumerate() {
                let line_no = (i + 1) as i64;
                let item_id = input.item_id.unwrap_or(sundry);
                let item: ItemRow = tx
                    .items()
                    .get(item_id)?
                    .ok_or_else(|| AppError::not_found("Item not found"))?;
                if !item.is_active {
                    return Err(AppError::invalid(
                        "item_id",
                        "INACTIVE",
                        "This item is inactive",
                    ));
                }
                let description = if item.is_stock {
                    item.description.clone()
                } else {
                    trimmed(input.description.as_deref()).ok_or_else(|| {
                        AppError::invalid(
                            "description",
                            "REQUIRED",
                            "Type a description for this line",
                        )
                    })?
                };
                let unit_price = match (item.is_stock, input.unit_price) {
                    (true, None) => item.selling_price,
                    (_, Some(p)) => p,
                    (false, None) => {
                        return Err(AppError::invalid(
                            "unit_price",
                            "REQUIRED",
                            "Type the price of this line",
                        ));
                    }
                };
                if unit_price < 0 {
                    return Err(AppError::invalid(
                        "unit_price",
                        "NEGATIVE",
                        "The price cannot be negative",
                    ));
                }
                let qty = input.qty;
                let allows_decimal = repo.unit_allows_decimal(&item.unit)?;
                sales::check_line_qty(Qty(qty), allows_decimal).map_err(sales_error)?;

                let discount = match (input.discount_bp, input.discount_amount) {
                    (Some(_), Some(_)) => {
                        return Err(AppError::invalid(
                            "discount_bp",
                            "CONFLICT",
                            "Give a discount percentage or an amount, not both",
                        ));
                    }
                    (Some(bp), None) => LineDiscount::Percent(Pct::from_bp(bp)),
                    (None, Some(amount)) => LineDiscount::Amount(Money(amount)),
                    (None, None) if group_bp > 0 => {
                        LineDiscount::Percent(Pct::from_bp(group_bp as i32))
                    }
                    (None, None) => LineDiscount::None,
                };
                let pricing =
                    sales::line_pricing(Money(unit_price), discount).map_err(sales_error)?;
                let amount = line_math_amount(Qty(qty), pricing.net_unit_price);
                new_lines.push(NewSalesLine {
                    line_no,
                    item_id,
                    description,
                    qty,
                    unit_price,
                    discount_bp: i64::from(pricing.discount_bp.bp()),
                    discount_amount: pricing.discount_amount.cents(),
                    net_unit_price: pricing.net_unit_price.cents(),
                    amount: amount.cents(),
                    price_reason: trimmed(input.price_reason.as_deref()),
                    approval_id: None,
                });
            }
            repo.replace_lines(inv.id, &new_lines)?;
            let stored_lines = repo.lines(inv.id)?;

            // Invoice discount: cents, or basis points of the line total.
            let sub =
                Money::sum(stored_lines.iter().map(|l| Money(l.amount))).unwrap_or(Money::ZERO);
            let discount = match (req.header.invoice_discount, req.header.invoice_discount_bp) {
                (Some(_), Some(_)) => {
                    return Err(AppError::invalid(
                        "invoice_discount",
                        "CONFLICT",
                        "Give an invoice discount in cents or in percent, not both",
                    ));
                }
                (Some(c), None) => c,
                (None, Some(bp)) => sub.apply_bp(Pct::from_bp(bp)).cents(),
                (None, None) => 0,
            };
            inv.invoice_discount = discount;

            // Tenders as entered. Cheque details are kept until posting writes the cheque.
            let mut tenders_in = Vec::with_capacity(req.tenders.len());
            let mut on_account_seen = 0;
            for t in &req.tenders {
                if t.kind == SalesTenderKind::OnAccount {
                    on_account_seen += 1;
                    if t.amount < 0 {
                        return Err(AppError::invalid(
                            "tenders",
                            "NEGATIVE",
                            "The on-account amount cannot be negative",
                        ));
                    }
                    if on_account_seen > 1 {
                        return Err(AppError::invalid(
                            "tenders",
                            "DUPLICATE",
                            "Only one on-account tender is allowed",
                        ));
                    }
                } else if t.amount <= 0 {
                    return Err(AppError::invalid(
                        "tenders",
                        "REQUIRED",
                        "A payment amount must be positive",
                    ));
                }
                if t.kind == SalesTenderKind::Cheque && t.cheque.is_none() {
                    return Err(AppError::invalid(
                        "tenders",
                        "REQUIRED",
                        "Give the bank, branch, number and date of the cheque",
                    ));
                }
                if t.kind == SalesTenderKind::Card && !cfg.card_enabled {
                    return Err(AppError::invalid(
                        "tenders",
                        "CARD_DISABLED",
                        "Card and transfer payments are switched off",
                    ));
                }
                tenders_in.push(OwnedTender::from_input(t));
            }
            let borrowed: Vec<NewSalesTender<'_>> =
                tenders_in.iter().map(OwnedTender::borrow).collect();
            repo.replace_tenders(inv.id, &borrowed)?;

            // Header totals follow the lines (the check gives the same numbers).
            let tenders = repo.tenders(inv.id)?;
            let check = check_invoice(tx, &actor, &inv, &stored_lines, &tenders, &cfg, today)?;
            header_with_totals(&mut inv, &check);
            repo.save_invoice(&inv)?;
            let row = repo
                .invoice(inv.id)?
                .ok_or_else(|| AppError::not_found("Invoice not found"))?;
            detail_of(tx, &row, actor.allows(ITEMS_VIEW_COST))
        })
    }

    /// Drafts to resume (F06-FR-010). A manager with `sales.draft.view_all` sees all.
    pub fn sales_invoice_list_drafts(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<SalesDraftsResponse> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        let only = if actor.allows(SALES_DRAFT_VIEW_ALL) {
            None
        } else {
            Some(actor.user_id)
        };
        self.read(|tx| {
            let mut drafts = Vec::new();
            for row in tx.sales().list_drafts(only)? {
                drafts.push(summary_of(tx, &row)?);
            }
            Ok(SalesDraftsResponse { drafts })
        })
    }

    /// Drops a parked draft (F06 Esc on a new invoice). Posted invoices are never
    /// removed.
    pub fn sales_invoice_discard_draft(
        &self,
        ctx: &Ctx,
        req: SalesInvoiceIdRequest,
    ) -> AppResult<SalesDiscardResponse> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        self.write(|tx| {
            let inv = load_draft(tx, req.invoice_id)?;
            ensure_owner(&actor, &inv)?;
            // F08-FR-004: a quotation's converted quantities go back when its draft goes.
            let released = tx.quotations().release_invoice_links(inv.id)?;
            crate::quotations::reopen_after_release(tx, &released)?;
            tx.sales().delete_draft(inv.id)?;
            Ok(SalesDiscardResponse { discarded: true })
        })
    }

    /// F06 §8 `sales_invoice_validate`: totals, warnings and errors of a draft.
    pub fn sales_invoice_validate(
        &self,
        ctx: &Ctx,
        req: SalesInvoiceIdRequest,
    ) -> AppResult<SalesValidateResponse> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        let today = self.clock.now().colombo_date();
        self.read(|tx| {
            let inv = load_draft(tx, req.invoice_id)?;
            let cfg = sales_settings(tx)?;
            let lines = tx.sales().lines(inv.id)?;
            let tenders = tx.sales().tenders(inv.id)?;
            let check = check_invoice(tx, &actor, &inv, &lines, &tenders, &cfg, today)?;
            Ok(SalesValidateResponse {
                totals: to_totals(&check, actor.allows(ITEMS_VIEW_COST)),
                warnings: check.warnings,
                errors: check.errors,
            })
        })
    }

    /// F06-FR-030 `sales_invoice_post`: re-validate (F06-BR-007), allocate the INV
    /// number, issue stock at FIFO cost, write cheques, the receivable, the journal
    /// and the audit row, then flip the header to POSTED. One transaction.
    pub fn sales_invoice_post(
        &self,
        ctx: &Ctx,
        req: SalesPostRequest,
    ) -> AppResult<SalesPostResponse> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "sales_invoice_post",
                actor.user_id,
                &at,
                || post_invoice(self, tx, ctx, &actor, &req, &at, show),
            )
        })
    }

    /// Reads one invoice (F06-FR-034, F07 view). Cost fields need `items.view_cost`.
    pub fn sales_invoice_get(
        &self,
        ctx: &Ctx,
        req: SalesInvoiceIdRequest,
    ) -> AppResult<SalesInvoiceDetail> {
        let actor = self.authorize_any(ctx, &[SALES_REPRINT, SALES_INVOICE_CREATE])?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| {
            let row = tx
                .sales()
                .invoice(req.invoice_id)?
                .ok_or_else(|| AppError::not_found("Invoice not found"))?;
            detail_of(tx, &row, show)
        })
    }

    /// Search by number, date, customer or amount (F06-FR-034). Drafts are excluded.
    pub fn sales_invoice_search(
        &self,
        ctx: &Ctx,
        req: SalesInvoiceSearchRequest,
    ) -> AppResult<SalesInvoiceSearchResponse> {
        self.authorize_any(ctx, &[SALES_REPRINT, SALES_INVOICE_CREATE])?;
        let q = SalesSearch {
            number: trimmed(req.number.as_deref()),
            from: req.from,
            to: req.to,
            customer_id: req.customer_id,
            amount_min: req.amount_min,
            amount_max: req.amount_max,
            status: req.status.map(|s| {
                match s {
                    SalesInvoiceStatus::Draft => "DRAFT",
                    SalesInvoiceStatus::Posted => "POSTED",
                    SalesInvoiceStatus::Void => "VOID",
                }
                .to_string()
            }),
            limit: req.limit.unwrap_or(100).clamp(1, 500),
        };
        self.read(|tx| {
            let mut rows = Vec::new();
            for row in tx.sales().search_invoices(&q)? {
                rows.push(summary_of(tx, &row)?);
            }
            Ok(SalesInvoiceSearchResponse { rows })
        })
    }

    /// F06-FR-033 `sales_invoice_void`: same business day, no receipt allocated, a
    /// reason. Stock is restocked, the journal and the receivable are reversed, the
    /// cheques are cancelled. The number is kept.
    pub fn sales_invoice_void(
        &self,
        ctx: &Ctx,
        req: SalesVoidRequest,
    ) -> AppResult<SalesInvoiceDetail> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_VOID))?;
        let reason = req.reason.trim().to_string();
        if reason.chars().count() < 3 {
            return Err(AppError::invalid(
                "reason",
                "REQUIRED",
                "Give a reason of at least 3 characters",
            ));
        }
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let repo: &dyn SalesRepo = tx.sales();
            let mut inv = repo
                .invoice(req.invoice_id)?
                .ok_or_else(|| AppError::not_found("Invoice not found"))?;
            if inv.status != "POSTED" {
                return Err(AppError::conflict("Only a posted invoice can be voided"));
            }
            if stored_date("business_date", &inv.business_date)? != today {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    "Only a sale of today can be voided. Use a return for an earlier sale",
                )
                .with_details(serde_json::json!({ "reason": "NOT_TODAY" })));
            }
            let number = inv.number.clone().unwrap_or_default();
            if tx.returns().posted_returns_of_invoice(inv.id)? > 0 {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    "This sale has a posted return. It cannot be voided",
                )
                .with_details(serde_json::json!({ "reason": "RETURNED" })));
            }
            if let Some(ar) = tx.receivables().entry_for_doc("SALE", inv.id)?
                && tx.receivables().allocated_on(ar.id)? != 0
            {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    "A receipt is allocated to this invoice. It cannot be voided",
                )
                .with_details(serde_json::json!({ "reason": "ALLOCATED" })));
            }
            let tenders = repo.tenders(inv.id)?;
            for t in tenders.iter().filter(|t| t.cheque_id.is_some()) {
                let cid = t.cheque_id.unwrap_or_default();
                let cheque = repo
                    .cheque(cid)?
                    .ok_or_else(|| AppError::not_found("Cheque not found"))?;
                if cheque.status != "RECEIVED" && cheque.status != "PDC" {
                    return Err(AppError::new(
                        ErrorCode::Conflict,
                        "A cheque of this sale has already been deposited. It cannot be voided",
                    )
                    .with_details(serde_json::json!({ "reason": "CHEQUE_DEPOSITED" })));
                }
            }

            // F15-BR-003: commission already paid blocks the void.
            commission::guard_void(tx, inv.id)?;

            // Restock every stock line (F05 reversal), then reverse the sale journal.
            for line in repo.lines(inv.id)? {
                if let Some(mv) = line.stock_movement_id {
                    inventory::reverse(tx, mv, today, actor.user_id, &at, NegativeGate::default())?;
                }
            }
            if let Some(entry_id) = inv.journal_entry_id {
                let entry = tx
                    .gl()
                    .entry(entry_id)?
                    .ok_or_else(|| AppError::internal("sale journal not found"))?;
                let posted = ledger::reverse_entry(tx, &entry, today, &reason, actor.user_id, &at)?;
                inv.void_journal_entry_id = Some(posted.entry_id);
            }
            // F17-BR-003: the sale's tax is reversed with the sale (new negative lines).
            tax::reverse_lines(tx, "SALE", "SALE_VOID", inv.id, &today.format(), &at)?;
            if inv.on_account > 0 {
                // The undo closes the sale's open item: the void is allocated to it.
                let sale = tx
                    .receivables()
                    .entry_for_doc("SALE", inv.id)?
                    .ok_or_else(|| AppError::internal("credit sale has no receivable"))?;
                let undo = tx.receivables().insert_entry(&NewArEntry {
                    customer_id: inv.customer_id.unwrap_or_default(),
                    business_date: &inv.business_date,
                    due_date: None,
                    doc_type: "SALE_VOID",
                    doc_id: inv.id,
                    doc_no: &number,
                    amount: -inv.on_account,
                    at: &at,
                    by: actor.user_id,
                })?;
                tx.receivables().insert_allocation(&NewArAllocation {
                    debit_entry_id: sale.id,
                    credit_entry_id: undo,
                    amount: inv.on_account,
                    discount_amount: 0,
                    source_type: "SALE_VOID",
                    source_id: inv.id,
                    business_date: &inv.business_date,
                    at: &at,
                    by: actor.user_id,
                })?;
            }
            for t in tenders.iter().filter(|t| t.cheque_id.is_some()) {
                repo.set_cheque_status(
                    t.cheque_id.unwrap_or_default(),
                    "CANCELLED",
                    &at,
                    actor.user_id,
                )?;
            }

            // F15-FR-023: the commission of the sale is reversed.
            commission::reverse_on_void(self, tx, ctx, &actor, &at, &inv, today)?;

            inv.status = "VOID".to_string();
            inv.void_reason = Some(reason.clone());
            inv.voided_by = Some(actor.user_id);
            inv.voided_at = Some(at.clone());
            repo.save_invoice(&inv)?;

            let mut rec =
                self.audit_record(ctx, actor.user_id, "sales_invoice.voided", "sales_invoice");
            rec.entity_id = Some(inv.id);
            rec.entity_code = Some(number.clone());
            rec.summary = Some(format!("Void {number}: {reason}"));
            tx.audit().insert(&rec)?;

            let row = repo
                .invoice(inv.id)?
                .ok_or_else(|| AppError::not_found("Invoice not found"))?;
            detail_of(tx, &row, show)
        })
    }

    /// Prints a posted invoice as text (F06-FR-034, F19 layout later). Each print
    /// of a posted invoice counts as a copy; a reprint is marked COPY. The print log
    /// is written in the same transaction as the count.
    pub fn sales_invoice_print(
        &self,
        ctx: &Ctx,
        req: SalesInvoiceIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        self.document_text_print(ctx, sl_contract::dto::DocType::Invoice, req.invoice_id)
    }

    /// F06-FR-040: the day's sales, returns, receipts and expected cash, for every user
    /// or for one user. Without `reports.sales` a user sees only their own figures.
    pub fn sales_day_summary(
        &self,
        ctx: &Ctx,
        req: SalesDaySummaryRequest,
    ) -> AppResult<SalesDaySummaryResponse> {
        let actor = self.authorize_any(ctx, &[REPORTS_SALES, REPORTS_SALES_OWN_DAY])?;
        let date = match req.date {
            Some(d) => stored_date("date", &d)?.format(),
            None => self.clock.now().colombo_date().format(),
        };
        let all_users = actor.allows(REPORTS_SALES);
        let only = if all_users {
            req.user_id
        } else {
            Some(actor.user_id)
        };
        self.read(|tx| {
            let user_name = match only {
                Some(id) => tx
                    .users()
                    .get(id)?
                    .map(|u| u.full_name)
                    .ok_or_else(|| AppError::not_found("User not found"))?,
                None => String::new(),
            };
            let t = tx.sales().day_totals(&date, only)?;
            let expected_cash = sl_domain::cash_up::expected_cash(
                t.cash_sales,
                t.change_given,
                t.cash_receipts,
                t.cash_refunds,
            );
            let available_users = if all_users {
                tx.users()
                    .list(false)?
                    .into_iter()
                    .map(|u| SalesDaySummaryUser {
                        id: u.id,
                        code: u.code,
                        full_name: u.full_name,
                    })
                    .collect()
            } else {
                let me = tx.users().get(actor.user_id)?;
                me.map(|u| SalesDaySummaryUser {
                    id: u.id,
                    code: u.code,
                    full_name: u.full_name,
                })
                .into_iter()
                .collect()
            };
            Ok(SalesDaySummaryResponse {
                business_date: date.clone(),
                user_id: only,
                user_name,
                invoice_count: t.invoice_count,
                gross_sales: t.gross,
                net_sales: t.net,
                cash_sales: t.cash_sales,
                credit_sales: t.credit_sales,
                returns: t.returns_net,
                cheques: t.cheques,
                card: t.card,
                receipts_on_account: t.receipts_total,
                cash_receipts: t.cash_receipts,
                expected_cash,
                available_users,
            })
        })
    }
}

/// The posting itself, inside the write transaction. See [`App::sales_invoice_post`].
fn post_invoice(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    req: &SalesPostRequest,
    at: &str,
    show: bool,
) -> AppResult<SalesPostResponse> {
    let repo: &dyn SalesRepo = tx.sales();
    let mut inv = load_draft(tx, req.invoice_id)?;
    ensure_owner(actor, &inv)?;
    let cfg = sales_settings(tx)?;

    // F06-BR-006: today, unless the user may back-date. The period must be open
    // (refused by the posting engine otherwise).
    let today = app.clock.now().colombo_date();
    let date = if actor.allows(DOCUMENTS_BACKDATE) {
        check_document_date(
            app,
            actor,
            "business_date",
            stored_date("business_date", &inv.business_date)?,
        )?
    } else {
        today
    };
    inv.business_date = date.format();

    let lines = repo.lines(inv.id)?;
    let tenders = repo.tenders(inv.id)?;
    let check = check_invoice(tx, actor, &inv, &lines, &tenders, &cfg, today)?;
    let settlement = check
        .settlement
        .ok_or_else(|| AppError::invalid("tenders", "INVALID", "The payment does not settle"))?;

    // Approval tokens clear the approvable errors (F06-AC-004, F06-FR-007, F05-FR-003).
    let mut cleared: Vec<&str> = Vec::new();
    let mut header_approval = None;
    let mut line_approval = None;
    let mut approvals: Vec<(&str, i64, i64)> = Vec::new();
    if check.errors.iter().any(|e| e.code == "PRICE_BELOW_COST")
        && let Some(token) = req.price_approval_token.as_deref()
    {
        let g = app.approval_consume(
            tx,
            token,
            SALES_INVOICE_PRICE_BELOW_COST,
            actor.user_id,
            Some((INVOICE_ENTITY, inv.id)),
        )?;
        cleared.push("PRICE_BELOW_COST");
        header_approval = Some(g.approval_id);
        line_approval = Some(g.approval_id);
        approvals.push(("price", g.approval_id, g.approver_id));
    }
    if check.errors.iter().any(|e| e.code == "DISCOUNT_ABOVE_MAX")
        && let Some(token) = req.discount_approval_token.as_deref()
    {
        let g = app.approval_consume(
            tx,
            token,
            SALES_INVOICE_DISCOUNT_ABOVE_MAX,
            actor.user_id,
            Some((INVOICE_ENTITY, inv.id)),
        )?;
        cleared.push("DISCOUNT_ABOVE_MAX");
        header_approval = header_approval.or(Some(g.approval_id));
        approvals.push(("discount", g.approval_id, g.approver_id));
    }
    let mut stock_approved = false;
    if check
        .errors
        .iter()
        .any(|e| e.code == "NEGATIVE_STOCK_BLOCKED")
        && let Some(token) = req.stock_approval_token.as_deref()
    {
        let g = app.approval_consume(
            tx,
            token,
            STOCK_ADJUST_APPROVE,
            actor.user_id,
            Some((INVOICE_ENTITY, inv.id)),
        )?;
        cleared.push("NEGATIVE_STOCK_BLOCKED");
        stock_approved = true;
        header_approval = header_approval.or(Some(g.approval_id));
        approvals.push(("stock", g.approval_id, g.approver_id));
    }

    let remaining: Vec<FieldError> = check
        .errors
        .iter()
        .filter(|e| !cleared.contains(&e.code.as_str()))
        .cloned()
        .collect();
    if !remaining.is_empty() {
        let approvable = remaining
            .iter()
            .all(|e| APPROVABLE.contains(&e.code.as_str()));
        let details = serde_json::json!({ "errors": remaining });
        return Err(if approvable {
            AppError::new(
                ErrorCode::ApprovalRequired,
                "A supervisor approval is required to post this invoice",
            )
            .with_details(details)
        } else {
            AppError::new(ErrorCode::Validation, "The invoice cannot be posted yet")
                .with_details(details)
        });
    }
    let unacked: Vec<Warning> = check
        .warnings
        .iter()
        .filter(|w| !req.acknowledged_warnings.contains(&w.key))
        .cloned()
        .collect();
    if !unacked.is_empty() {
        return Err(
            AppError::new(ErrorCode::Validation, "Please acknowledge the warnings")
                .with_details(serde_json::json!({ "warnings": unacked })),
        );
    }
    let acknowledged: Vec<Warning> = check.warnings.clone();

    // F17-FR-005: a tax-registered customer's invoice is a TAX INVOICE with a TAX- number
    // when `tax.invoice_mode` is ALL or the cashier asked for one. Otherwise INV- (F02).
    let tax_cfg = tax::settings(tx)?;
    let customer = match inv.customer_id {
        Some(cid) => tx.customers().get(cid)?,
        None => None,
    };
    let tax_invoice = tax::applies_on(&tax_cfg, &date.format())
        && customer
            .as_ref()
            .is_some_and(|c| c.tax_status == "REGISTERED")
        && (tax_cfg.invoice_mode == tax::InvoiceMode::All || req.tax_invoice);
    if tax_invoice
        && customer
            .as_ref()
            .and_then(|c| c.tax_no.as_deref())
            .is_none_or(str::is_empty)
    {
        return Err(AppError::invalid(
            "customer_id",
            "CUSTOMER_TAX_NO_MISSING",
            "The customer has no tax number for a TAX INVOICE",
        ));
    }
    let number = allocate_number(
        tx,
        if tax_invoice { "TAX" } else { "INV" },
        date.to_time().year(),
    )?;
    let customer_name = inv.customer_name.clone();

    // Stock: one issue per stock line at FIFO cost (F06 §7 step 3).
    let gate = NegativeGate {
        acknowledged: &req.acknowledged_warnings,
        approved: stock_approved,
    };
    let mut cost_total = 0i64;
    let mut moved_total = 0i64;
    for line in &lines {
        if !line.is_stock {
            continue;
        }
        let posted = inventory::issue(
            tx,
            &Issue {
                item_id: line.item_id,
                kind: MovementKind::Sale,
                qty: line.qty,
                business_date: date,
                source: Source {
                    source_type: "SALE",
                    source_id: Some(inv.id),
                    source_line_id: Some(line.id),
                },
                party_name: customer_name.as_deref(),
                unit_price: Some(line.net_unit_price),
                user_id: actor.user_id,
                at,
                gate,
            },
        )?
        .ok_or_else(|| AppError::internal("sale line is not a stock item"))?;
        let cost = -posted.total_cost;
        cost_total += cost;
        moved_total += posted.total_cost;
        let approval = if check.below_floor.contains(&line.line_no) {
            line_approval
        } else {
            None
        };
        repo.set_line_posting(line.id, Some(posted.movement_id), Some(cost), approval)?;
    }

    // F17 §6: the tax code and tax of each taxed line, and the document tax lines.
    let mut taxed: Vec<(i64, &tax::LinePlan)> = Vec::new();
    for (line, plan) in lines.iter().zip(&check.tax_lines) {
        if let Some(p) = plan {
            repo.set_line_tax(line.id, Some(p.code.id), p.tax.cents())?;
            taxed.push((line.id, p));
        }
    }
    tax::record_lines(
        tx,
        tax::DocRef {
            doc_type: "SALE",
            doc_id: inv.id,
        },
        "OUTPUT",
        tax_cfg.basis,
        tax::Stamp {
            business_date: &date.format(),
            at,
        },
        &taxed,
    )?;

    // Cheques (F11 minimal): one record per cheque tender, PDC when dated after today.
    let mut tender_rows: Vec<OwnedTender> = Vec::new();
    for t in &tenders {
        match t.kind.as_str() {
            "CHEQUE" => {
                let bank = t.bank_id.ok_or_else(|| {
                    AppError::invalid("tenders", "REQUIRED", "The cheque needs a bank")
                })?;
                let branch = t.branch.clone().unwrap_or_default();
                let no = t.cheque_no.clone().unwrap_or_default();
                let cdate = t.cheque_date.clone().unwrap_or_default();
                let status = if stored_date("cheque_date", &cdate)?.is_after(date) {
                    "PDC"
                } else {
                    "RECEIVED"
                };
                let id = repo.insert_cheque(&NewCheque {
                    status,
                    customer_id: inv.customer_id,
                    bank_id: bank,
                    branch: &branch,
                    cheque_no: &no,
                    cheque_date: &cdate,
                    amount: t.amount,
                    source_type: "SALE",
                    source_id: Some(inv.id),
                    at,
                    by: actor.user_id,
                })?;
                tender_rows.push(OwnedTender {
                    kind: "CHEQUE".into(),
                    amount: t.amount,
                    reference: t.reference.clone(),
                    cheque_id: Some(id),
                    bank_id: Some(bank),
                    branch: Some(branch),
                    cheque_no: Some(no),
                    cheque_date: Some(cdate),
                });
            }
            "ON_ACCOUNT" => {}
            _ => tender_rows.push(OwnedTender {
                kind: t.kind.clone(),
                amount: t.amount,
                reference: t.reference.clone(),
                cheque_id: None,
                bank_id: None,
                branch: None,
                cheque_no: None,
                cheque_date: None,
            }),
        }
    }
    if settlement.on_account.cents() > 0 {
        tender_rows.push(OwnedTender {
            kind: "ON_ACCOUNT".into(),
            amount: settlement.on_account.cents(),
            reference: None,
            cheque_id: None,
            bank_id: None,
            branch: None,
            cheque_no: None,
            cheque_date: None,
        });
    }
    let borrowed: Vec<NewSalesTender<'_>> = tender_rows.iter().map(OwnedTender::borrow).collect();
    repo.replace_tenders(inv.id, &borrowed)?;

    // Receivable (F10 ledger): the amount on account is the customer's open item.
    let net = check.totals.net_total.cents();
    if settlement.on_account.cents() > 0 {
        let cid = inv.customer_id.ok_or_else(|| {
            AppError::invalid(
                "customer_id",
                "ON_ACCOUNT_CUSTOMER",
                "Select an account customer for the balance",
            )
        })?;
        let customer = tx
            .customers()
            .get(cid)?
            .ok_or_else(|| AppError::not_found("Customer not found"))?;
        let days = customer.credit_days.unwrap_or(cfg.default_credit_days);
        let due = receivables::due_date(date, days)
            .ok_or_else(|| AppError::internal("due date out of range"))?;
        tx.receivables().insert_entry(&NewArEntry {
            customer_id: cid,
            business_date: &date.format(),
            due_date: Some(&due.format()),
            doc_type: "SALE",
            doc_id: inv.id,
            doc_no: &number,
            amount: settlement.on_account.cents(),
            at,
            by: actor.user_id,
        })?;
    }

    // Journal (F16 posting map, plan F06 §7 step 8).
    let mut lines_gl: Vec<PostLine> = Vec::new();
    let mut revenue: BTreeMap<(String, Option<String>), i64> = BTreeMap::new();
    for (i, l) in lines.iter().enumerate() {
        let net_i = check.totals.line_net.get(i).map_or(0, |m| m.cents());
        // F17: the revenue is the taxable amount; the tax goes to the tax payable below.
        let share_net = check
            .tax_lines
            .get(i)
            .and_then(Option::as_ref)
            .map_or(net_i, |p| p.taxable.cents());
        let key = if !l.is_stock {
            ("SALE.SERVICE".to_string(), None)
        } else {
            (
                "SALE.REVENUE".to_string(),
                l.category_id.map(|c| c.to_string()),
            )
        };
        *revenue.entry(key).or_insert(0) += share_net;
    }
    for ((key, qualifier), amount) in revenue {
        if amount != 0 {
            lines_gl.push(PostLine::credit(
                LineAccount::Event { key, qualifier },
                Money(amount),
            ));
        }
    }
    // F17 §8: output tax per code, credited to the code's output account (else TAX.OUTPUT).
    let mut output_tax: BTreeMap<i64, (Option<i64>, i64)> = BTreeMap::new();
    for p in check.tax_lines.iter().flatten() {
        let e = output_tax
            .entry(p.code.id)
            .or_insert((p.code.output_account_id, 0));
        e.1 += p.tax.cents();
    }
    for (account, amount) in output_tax.into_values() {
        if amount != 0 {
            let account = match account {
                Some(id) => LineAccount::Id(id),
                None => event("TAX.OUTPUT"),
            };
            lines_gl.push(PostLine::credit(account, Money(amount)));
        }
    }
    let rounding = check.totals.rounding.cents();
    if rounding > 0 {
        lines_gl.push(PostLine::credit(event("SALE.ROUNDING"), Money(rounding)));
    } else if rounding < 0 {
        lines_gl.push(PostLine::debit(event("SALE.ROUNDING"), Money(-rounding)));
    }
    let cash_in = tender_rows
        .iter()
        .filter(|r| r.kind == "CASH")
        .map(|r| r.amount)
        .sum::<i64>()
        - settlement.change.cents();
    if cash_in > 0 {
        lines_gl.push(PostLine::debit(event("SALE.TENDER.CASH"), Money(cash_in)));
    }
    let cheques: i64 = tender_rows
        .iter()
        .filter(|r| r.kind == "CHEQUE")
        .map(|r| r.amount)
        .sum();
    if cheques > 0 {
        lines_gl.push(PostLine::debit(event("SALE.TENDER.CHEQUE"), Money(cheques)));
    }
    let cards: i64 = tender_rows
        .iter()
        .filter(|r| r.kind == "CARD")
        .map(|r| r.amount)
        .sum();
    if cards > 0 {
        lines_gl.push(PostLine::debit(event("SALE.TENDER.CARD"), Money(cards)));
    }
    if settlement.on_account.cents() > 0 {
        let mut line = PostLine::debit(event("SALE.TENDER.ON_ACCOUNT"), settlement.on_account);
        line.party = Some(("CUSTOMER".to_string(), inv.customer_id.unwrap_or_default()));
        lines_gl.push(line);
    }
    lines_gl.extend(inventory::movement_lines(MovementKind::Sale, moved_total));
    let narration = auto_narration(
        "Invoice",
        &number,
        customer_name.as_deref().or(Some("Walk-in")),
    );
    let journal = inventory::post_journal(
        tx,
        date,
        narration,
        Source {
            source_type: "SALE",
            source_id: Some(inv.id),
            source_line_id: None,
        },
        lines_gl,
        actor.user_id,
        at,
    )?;

    // Header: POSTED with the totals, number and journal link.
    inv.number = Some(number.clone());
    inv.status = "POSTED".to_string();
    inv.posted_at = Some(at.to_string());
    inv.posted_by = Some(actor.user_id);
    inv.client_request_id = Some(req.client_request_id.clone());
    inv.journal_entry_id = journal.as_ref().map(|j| j.entry_id);
    inv.cost_total = Some(cost_total);
    inv.approval_id = header_approval;
    header_with_totals(&mut inv, &check);
    inv.on_account = settlement.on_account.cents();
    inv.change_given = settlement.change.cents();
    inv.paid_total = settlement.paid.cents();
    repo.save_invoice(&inv)?;

    for (kind, approval_id, approver_id) in &approvals {
        let mut rec = app.audit_record(
            ctx,
            actor.user_id,
            "sales_invoice.approved",
            "sales_invoice",
        );
        rec.approver_id = Some(*approver_id);
        rec.entity_id = Some(inv.id);
        rec.entity_code = Some(number.clone());
        rec.summary = Some(format!("{kind} approval {approval_id} used for {number}"));
        tx.audit().insert(&rec)?;
    }
    let mut rec = app.audit_record(ctx, actor.user_id, "sales_invoice.posted", "sales_invoice");
    rec.entity_id = Some(inv.id);
    rec.entity_code = Some(number.clone());
    rec.summary = Some(format!("Posted {number}: net {net} cents"));
    tx.audit().insert(&rec)?;

    // F15-FR-023/024: commission on the invoice, pending until it is settled (FULL_PAYMENT).
    // Re-read the lines: the FIFO cost is written by `set_line_posting` above.
    let costed_lines = repo.lines(inv.id)?;
    commission::accrue_on_post(
        app,
        tx,
        ctx,
        actor,
        at,
        &inv,
        &costed_lines,
        net - check.tax_total.cents(),
        settlement.on_account.cents() == 0,
    )?;

    let copies = if settlement.on_account.cents() > 0 {
        cfg.copies_credit
    } else {
        cfg.copies_cash
    };
    let row = repo
        .invoice(inv.id)?
        .ok_or_else(|| AppError::not_found("Invoice not found"))?;
    Ok(SalesPostResponse {
        invoice: detail_of(tx, &row, show)?,
        copies,
        warnings: acknowledged,
    })
}

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
    }
}

/// A tender as stored on a draft or as written on posting.
#[derive(Debug, Clone)]
struct OwnedTender {
    kind: String,
    amount: i64,
    reference: Option<String>,
    cheque_id: Option<i64>,
    bank_id: Option<i64>,
    branch: Option<String>,
    cheque_no: Option<String>,
    cheque_date: Option<String>,
}

impl OwnedTender {
    fn from_input(t: &SalesTenderInput) -> Self {
        let cheque = t.cheque.as_ref();
        Self {
            kind: kind_text(t.kind).to_string(),
            amount: t.amount,
            reference: trimmed(t.reference.as_deref()),
            cheque_id: None,
            bank_id: cheque.map(|c| c.bank_id),
            branch: cheque.map(|c| c.branch.trim().to_string()),
            cheque_no: cheque.map(|c| c.cheque_no.trim().to_string()),
            cheque_date: cheque.map(|c| c.cheque_date.clone()),
        }
    }

    fn borrow(&self) -> NewSalesTender<'_> {
        NewSalesTender {
            kind: &self.kind,
            amount: self.amount,
            reference: self.reference.as_deref(),
            cheque_id: self.cheque_id,
            bank_id: self.bank_id,
            branch: self.branch.as_deref(),
            cheque_no: self.cheque_no.as_deref(),
            cheque_date: self.cheque_date.as_deref(),
        }
    }
}

/// Trimmed text, or `None` when empty.
fn trimmed(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// `Qty × net` as a line amount (F06-BR-001).
fn line_math_amount(qty: Qty, net: Money) -> Money {
    line_math::line_amount(qty, net)
}

/// Recomputes and stores the header totals of a DRAFT invoice from its stored lines
/// and tenders. Used when another document (a quotation, F08-FR-004) fills a draft.
pub(crate) fn refresh_draft_totals(
    tx: &dyn Tx,
    actor: &Actor,
    invoice_id: i64,
    today: DateYmd,
) -> AppResult<SalesInvoiceRow> {
    let cfg = sales_settings(tx)?;
    let mut inv = tx
        .sales()
        .invoice(invoice_id)?
        .ok_or_else(|| AppError::not_found("Invoice not found"))?;
    let lines = tx.sales().lines(inv.id)?;
    let tenders = tx.sales().tenders(inv.id)?;
    let check = check_invoice(tx, actor, &inv, &lines, &tenders, &cfg, today)?;
    header_with_totals(&mut inv, &check);
    tx.sales().save_invoice(&inv)?;
    Ok(inv)
}

/// A draft (status DRAFT), or an error: a posted invoice is never edited.
fn load_draft(tx: &dyn Tx, id: i64) -> AppResult<SalesInvoiceRow> {
    let row = tx
        .sales()
        .invoice(id)?
        .ok_or_else(|| AppError::not_found("Invoice not found"))?;
    if row.status != "DRAFT" {
        return Err(AppError::conflict("Only a draft can be changed"));
    }
    Ok(row)
}

/// A cashier edits their own drafts; a manager with `sales.draft.view_all` any.
fn ensure_owner(actor: &Actor, inv: &SalesInvoiceRow) -> AppResult<()> {
    if inv.salesperson_user_id == actor.user_id || actor.allows(SALES_DRAFT_VIEW_ALL) {
        Ok(())
    } else {
        Err(AppError::forbidden("This draft belongs to another user"))
    }
}
