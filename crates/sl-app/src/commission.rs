//! F15 commission: schemes (Owner), the commission ledger that the invoice, return and
//! void posting hooks write, payable transitions, commission payments (CP-), statements
//! and the summary.
//!
//! Every event writes its commission rows and its GL journal in the caller's transaction
//! (one business event = one transaction). Entries are append-only; a return, void or
//! reassignment adds offsetting rows. Commission GL: Dr COMMISSION.EXPENSE / Cr
//! COMMISSION.PAYABLE (party: mechanic) when earned, the reverse when reversed, and
//! Dr COMMISSION.PAYABLE / Cr cash, bank or (set-off) receivables when paid.
//!
//! TIERED schemes (F15-FR-021, F15-FR-025): each posted invoice earns a provisional amount
//! at the band rate of the mechanic's running month total; the month-end settlement
//! (`commission_tier_settle`) posts one `TIER_ADJUST` entry for the difference between the
//! tier total of the month and what the month's entries already carry.

use crate::app::{App, Diff, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::check_document_date;
use crate::inventory::{self, Source};
use crate::ledger::{LineAccount, PostLine, auto_narration};
use crate::number_series::allocate_number;
use crate::ports::{
    ChequeStateUpdate, CommissionEntryRow, NewArAllocation, NewArEntry, NewChequeEvent,
    NewCommissionEntry, NewIssuedCheque, NewPayment, NewReversal, PaymentRow, RuleRow, RuleWrite,
    SalesInvoiceRow, SalesLineRow, SchemeRow, SchemeWrite, TierRow, TierWrite, Tx,
};
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CommissionEntry, CommissionPayable, CommissionPayableRequest, CommissionPayment,
    CommissionPaymentIdRequest, CommissionPaymentMethod, CommissionPaymentPostRequest,
    CommissionPaymentReversal, CommissionPaymentReverseRequest, CommissionRule,
    CommissionRuleInput, CommissionScheme, CommissionSchemeCreateRequest,
    CommissionSchemeIdRequest, CommissionSchemeListRequest, CommissionSchemeListResponse,
    CommissionSchemeUpdateRequest, CommissionStatement, CommissionStatementLine,
    CommissionStatementRequest, CommissionSummary, CommissionSummaryRequest, CommissionSummaryRow,
    CommissionTier, CommissionTierInput, CommissionTierSettleRequest, CommissionTierSettlement,
    DocType, DocumentTextResponse, Mechanic,
};
use sl_contract::permissions::{
    COMMISSION_PAY, COMMISSION_SCHEMES, DOCUMENTS_BACKDATE, REPORTS_SALES,
};
use sl_domain::cheques::{ChequeStatus, ChequeStep};
use sl_domain::commission::{
    CommissionBase, CommissionError, CommissionLine, EntryStatus, PayableOn, RuleSpec, SchemeSpec,
    SchemeType, TierSpec, invoice_commission, month_commission, provisional_tier_commission,
    scaled, status_for, validate_tiers,
};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use std::collections::BTreeMap;

pub(crate) const SCHEME_ENTITY: &str = "commission_scheme";

/// The `commission.enabled` setting (F02 catalogue, default on).
pub(crate) fn enabled(tx: &dyn Tx) -> AppResult<bool> {
    let overrides = tx.settings().overrides()?;
    let v = crate::settings::current_values(&overrides);
    Ok(v.get("commission.enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true))
}

fn invalid(field: &str, code: &str, message: impl Into<String>) -> AppError {
    AppError::invalid(field, code, message)
}

fn stored_date(field: &str, value: &str) -> AppResult<DateYmd> {
    DateYmd::parse(value).map_err(|_| invalid(field, "INVALID_DATE", "Use YYYY-MM-DD"))
}

/// A scheme as the calculation reads it.
#[derive(Debug, Clone)]
pub(crate) struct SchemeSetup {
    pub id: i64,
    pub spec: SchemeSpec,
    pub rules: Vec<RuleSpec>,
    /// The bands of a TIERED scheme, lowest first.
    pub tiers: Vec<TierSpec>,
    pub payable_on: PayableOn,
}

fn tier_spec(t: &TierRow) -> TierSpec {
    TierSpec {
        from_amount: t.from_amount,
        to_amount: t.to_amount,
        rate_bp: t.rate_bp,
        fixed_amount: t.fixed_amount,
    }
}

fn parse_scheme(row: &SchemeRow, rules: &[RuleRow], tiers: &[TierRow]) -> AppResult<SchemeSetup> {
    let corrupt = |_: CommissionError| AppError::internal("stored commission scheme is invalid");
    let scheme_type: SchemeType = row.scheme_type.parse().map_err(corrupt)?;
    let base: CommissionBase = row.base.parse().map_err(corrupt)?;
    let payable_on: PayableOn = row.payable_on.parse().map_err(corrupt)?;
    Ok(SchemeSetup {
        id: row.id,
        spec: SchemeSpec {
            scheme_type,
            base,
            include_non_stock: row.include_non_stock,
            default_rate_bp: row.default_rate_bp,
        },
        rules: rules
            .iter()
            .map(|r| RuleSpec {
                item_id: r.item_id,
                make_id: r.make_id,
                category_id: r.category_id,
                rate_bp: r.rate_bp,
                fixed_amount: r.fixed_amount,
            })
            .collect(),
        tiers: tiers.iter().map(tier_spec).collect(),
        payable_on,
    })
}

/// The active scheme of a mechanic, if it has one (F15-AC-005: no scheme, no commission).
pub(crate) fn mechanic_scheme(tx: &dyn Tx, mechanic_id: i64) -> AppResult<Option<SchemeSetup>> {
    let Some(mechanic) = tx.mechanics().get(mechanic_id)? else {
        return Ok(None);
    };
    let Some(scheme_id) = mechanic.scheme_id else {
        return Ok(None);
    };
    let row = tx
        .commission()
        .scheme(scheme_id)?
        .ok_or_else(|| AppError::internal("mechanic scheme missing"))?;
    if !row.is_active {
        return Ok(None);
    }
    let rules = tx.commission().rules(scheme_id)?;
    let tiers = tx.commission().tiers(scheme_id)?;
    Ok(Some(parse_scheme(&row, &rules, &tiers)?))
}

/// The commission a scheme earns on one invoice (`base` cents of net sales), for the posting
/// hooks. A TIERED scheme gives its provisional amount at the band of the month's running
/// total (`base_before` is the mechanic's attributed sales in the month before the invoice).
fn invoice_amount(
    setup: &SchemeSetup,
    lines: &[CommissionLine],
    base: i64,
    base_before: i64,
) -> AppResult<i64> {
    if setup.spec.scheme_type == SchemeType::Tiered {
        return Ok(provisional_tier_commission(&setup.tiers, base_before, base));
    }
    invoice_commission(&setup.spec, &setup.rules, lines)
        .map_err(|e| invalid("scheme", "UNSUPPORTED", e.to_string()))
}

/// The attributed sales of a mechanic on a scheme in one month (`YYYY-MM`): the base of every
/// sale and return row dated in the month. Tier adjustments carry no sales and are left out.
pub(crate) fn month_base(
    tx: &dyn Tx,
    mechanic_id: i64,
    scheme_id: i64,
    month: &str,
) -> AppResult<i64> {
    Ok(tx
        .commission()
        .entries_of_mechanic(mechanic_id)?
        .iter()
        .filter(|r| {
            r.scheme_id == scheme_id
                && r.kind != "TIER_ADJUST"
                && r.business_date.starts_with(month)
        })
        .map(|r| r.base_amount)
        .sum())
}

/// The commission lines of an invoice. The line nets are the posted line amounts scaled so
/// that they add up to `net` (the invoice net, which carries the invoice discount share).
/// Each line's FIFO cost is the cost stored on the line.
pub(crate) fn invoice_lines(
    tx: &dyn Tx,
    lines: &[SalesLineRow],
    net: i64,
) -> AppResult<Vec<CommissionLine>> {
    let total: i64 = lines.iter().map(|l| l.amount).sum();
    let mut out = Vec::with_capacity(lines.len());
    let mut allocated = 0i64;
    for (i, line) in lines.iter().enumerate() {
        let item = tx.items().get(line.item_id)?;
        let share = if i + 1 == lines.len() {
            net - allocated
        } else if total == 0 {
            0
        } else {
            let n = i128::from(line.amount) * i128::from(net) * 2 + i128::from(total);
            i64::try_from(n / (i128::from(total) * 2)).unwrap_or(0)
        };
        allocated += share;
        out.push(CommissionLine {
            is_stock: line.is_stock,
            item_id: line.item_id,
            make_id: item.as_ref().and_then(|i| i.make_id),
            category_id: line
                .category_id
                .or_else(|| item.as_ref().and_then(|i| i.category_id)),
            qty: line.qty,
            net: share,
            cost: line.cost_amount.unwrap_or(0),
        });
    }
    Ok(out)
}

/// Whether an invoice is settled: no open balance on account (F10). A cash sale is settled.
pub(crate) fn invoice_settled(tx: &dyn Tx, inv: &SalesInvoiceRow) -> AppResult<bool> {
    if inv.on_account <= 0 {
        return Ok(true);
    }
    match tx.receivables().entry_for_doc("SALE", inv.id)? {
        Some(entry) => Ok(tx.receivables().allocated_on(entry.id)? >= entry.amount),
        None => Ok(true),
    }
}

/// `YYYY-MM` of a `YYYY-MM-DD` date.
pub(crate) fn month_of(date: &str) -> &str {
    date.get(..7).unwrap_or(date)
}

/// The GL journal of one commission row: Dr expense / Cr payable (party: the mechanic) when
/// earned, and the reverse for a negative row. The journal is linked to the row.
#[allow(clippy::too_many_arguments)]
fn post_row_journal(
    tx: &dyn Tx,
    row_id: i64,
    mechanic_id: i64,
    amount: i64,
    date: DateYmd,
    narration: String,
    user_id: i64,
    at: &str,
) -> AppResult<()> {
    let cents = Money(amount.abs());
    let mut payable_line = if amount > 0 {
        PostLine::credit(event("COMMISSION.PAYABLE"), cents)
    } else {
        PostLine::debit(event("COMMISSION.PAYABLE"), cents)
    };
    payable_line.party = Some(("MECHANIC".to_string(), mechanic_id));
    let expense_line = if amount > 0 {
        PostLine::debit(event("COMMISSION.EXPENSE"), cents)
    } else {
        PostLine::credit(event("COMMISSION.EXPENSE"), cents)
    };
    let journal = inventory::post_journal(
        tx,
        date,
        narration,
        Source {
            source_type: "COMMISSION",
            source_id: Some(row_id),
            source_line_id: None,
        },
        vec![expense_line, payable_line],
        user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a commission entry must post a journal"))?;
    tx.commission().set_entry_journal(row_id, journal.entry_id)
}

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
    }
}

/// All commission rows of one invoice for one mechanic (the current mechanic).
fn rows_of(tx: &dyn Tx, invoice_id: i64, mechanic_id: i64) -> AppResult<Vec<CommissionEntryRow>> {
    Ok(tx
        .commission()
        .entries_of_invoice(invoice_id)?
        .into_iter()
        .filter(|r| r.mechanic_id == mechanic_id)
        .collect())
}

/// The status a reversing row takes: payable if any row of the invoice is payable or paid,
/// otherwise pending (F15-BR-003: a reversal after payment is deducted from the next payment).
fn reversal_status(rows: &[CommissionEntryRow]) -> EntryStatus {
    if rows.iter().any(|r| r.status != "PENDING") {
        EntryStatus::Payable
    } else {
        EntryStatus::Pending
    }
}

/// F15-FR-023: an invoice posted with a mechanic earns the scheme's commission.
#[allow(clippy::too_many_arguments)]
pub(crate) fn accrue_on_post(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    at: &str,
    inv: &SalesInvoiceRow,
    lines: &[SalesLineRow],
    net: i64,
    settled: bool,
) -> AppResult<()> {
    let Some(mechanic_id) = inv.mechanic_id else {
        return Ok(());
    };
    if !enabled(tx)? {
        return Ok(());
    }
    let Some(setup) = mechanic_scheme(tx, mechanic_id)? else {
        return Ok(());
    };
    let commission_lines = if setup.spec.scheme_type == SchemeType::Tiered {
        Vec::new()
    } else {
        invoice_lines(tx, lines, net)?
    };
    let base_before = if setup.spec.scheme_type == SchemeType::Tiered {
        month_base(tx, mechanic_id, setup.id, month_of(&inv.business_date))?
    } else {
        0
    };
    let amount = invoice_amount(&setup, &commission_lines, net, base_before)?;
    if amount == 0 {
        return Ok(());
    }
    let number = inv.number.clone().unwrap_or_default();
    let status = status_for(setup.payable_on, settled);
    let id = tx.commission().insert_entry(&NewCommissionEntry {
        mechanic_id,
        scheme_id: setup.id,
        invoice_id: Some(inv.id),
        tier_month: None,
        kind: "ACCRUAL",
        source_type: "SALE",
        source_id: inv.id,
        doc_no: &number,
        business_date: &inv.business_date,
        base_amount: net,
        amount,
        status: status.as_str(),
        at,
        by: actor.user_id,
    })?;
    let date = stored_date("business_date", &inv.business_date)?;
    post_row_journal(
        tx,
        id,
        mechanic_id,
        amount,
        date,
        auto_narration("Commission", &number, None),
        actor.user_id,
        at,
    )?;
    let mut rec = app.audit_record(ctx, actor.user_id, "commission.accrued", "commission_entry");
    rec.entity_id = Some(id);
    rec.entity_code = Some(number.clone());
    rec.summary = Some(format!("Commission {amount} cents on {number}"));
    tx.audit().insert(&rec)?;
    Ok(())
}

/// F07-FR-007 and F15-AC-002: a posted return reverses its share of the commission
/// (`return value / value still open on the invoice`). The share is cumulative, so the last
/// return reverses exactly what is left.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reverse_on_return(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    at: &str,
    return_id: i64,
    return_no: &str,
    return_date: DateYmd,
    invoice_id: i64,
    return_value: i64,
) -> AppResult<()> {
    let Some(inv) = tx.sales().invoice(invoice_id)? else {
        return Ok(());
    };
    let Some(mechanic_id) = inv.mechanic_id else {
        return Ok(());
    };
    let rows = rows_of(tx, invoice_id, mechanic_id)?;
    if rows.is_empty() {
        return Ok(());
    }
    let commission: i64 = rows.iter().map(|r| r.amount).sum();
    let prior = tx.commission().posted_return_value(invoice_id, return_id)?;
    let open = inv.net_total - prior;
    let reversal = scaled(commission, return_value, open);
    if reversal <= 0 {
        return Ok(());
    }
    let status = reversal_status(&rows);
    let scheme_id = rows[0].scheme_id;
    let id = tx.commission().insert_entry(&NewCommissionEntry {
        mechanic_id,
        scheme_id,
        invoice_id: Some(invoice_id),
        tier_month: None,
        kind: "RETURN",
        source_type: "SALE_RETURN",
        source_id: return_id,
        doc_no: return_no,
        business_date: &return_date.format(),
        base_amount: -return_value,
        amount: -reversal,
        status: status.as_str(),
        at,
        by: actor.user_id,
    })?;
    post_row_journal(
        tx,
        id,
        mechanic_id,
        -reversal,
        return_date,
        auto_narration("Commission reversal", return_no, None),
        actor.user_id,
        at,
    )?;
    let mut rec = app.audit_record(
        ctx,
        actor.user_id,
        "commission.reversed",
        "commission_entry",
    );
    rec.entity_id = Some(id);
    rec.entity_code = Some(return_no.to_string());
    rec.summary = Some(format!("Return {return_no}: commission -{reversal} cents"));
    tx.audit().insert(&rec)?;
    Ok(())
}

/// Whether an error is the refusal for paid commission (F15-BR-003).
pub(crate) fn is_paid_refusal(e: &AppError) -> bool {
    e.details
        .as_ref()
        .and_then(|d| d.get("reason"))
        .and_then(serde_json::Value::as_str)
        == Some("COMMISSION_PAID")
}

/// Refuses a void while commission of the invoice is paid (F15-BR-003).
pub(crate) fn guard_void(tx: &dyn Tx, invoice_id: i64) -> AppResult<()> {
    let paid = tx
        .commission()
        .entries_of_invoice(invoice_id)?
        .iter()
        .any(|r| r.status == "PAID");
    if paid {
        return Err(AppError::new(
            ErrorCode::Conflict,
            "The commission on this sale has been paid. It cannot be voided",
        )
        .with_details(serde_json::json!({ "reason": "COMMISSION_PAID" })));
    }
    Ok(())
}

/// A void reverses the commission of the invoice (F15-FR-023).
pub(crate) fn reverse_on_void(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    at: &str,
    inv: &SalesInvoiceRow,
    date: DateYmd,
) -> AppResult<()> {
    let Some(mechanic_id) = inv.mechanic_id else {
        return Ok(());
    };
    let rows = rows_of(tx, inv.id, mechanic_id)?;
    let commission: i64 = rows.iter().map(|r| r.amount).sum();
    if commission == 0 {
        return Ok(());
    }
    let base: i64 = rows.iter().map(|r| r.base_amount).sum();
    let number = inv.number.clone().unwrap_or_default();
    let status = reversal_status(&rows);
    let id = tx.commission().insert_entry(&NewCommissionEntry {
        mechanic_id,
        scheme_id: rows[0].scheme_id,
        invoice_id: Some(inv.id),
        tier_month: None,
        kind: "VOID",
        source_type: "SALE_VOID",
        source_id: inv.id,
        doc_no: &number,
        business_date: &date.format(),
        base_amount: -base,
        amount: -commission,
        status: status.as_str(),
        at,
        by: actor.user_id,
    })?;
    post_row_journal(
        tx,
        id,
        mechanic_id,
        -commission,
        date,
        auto_narration("Commission void", &number, None),
        actor.user_id,
        at,
    )?;
    let mut rec = app.audit_record(ctx, actor.user_id, "commission.voided", "commission_entry");
    rec.entity_id = Some(id);
    rec.entity_code = Some(number.clone());
    rec.summary = Some(format!("Void {number}: commission -{commission} cents"));
    tx.audit().insert(&rec)?;
    Ok(())
}

/// F15-FR-011 and F15-BR-003: moves a posted invoice to another mechanic. The old mechanic's
/// commission is reversed, and the new mechanic earns the scheme's commission on what is still
/// open on the invoice. Refused before any change when commission on the invoice is paid.
pub(crate) fn reassign(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    at: &str,
    invoice_id: i64,
    new_mechanic_id: i64,
) -> AppResult<ReassignOutcome> {
    let mut inv = tx
        .sales()
        .invoice(invoice_id)?
        .ok_or_else(|| AppError::not_found("Invoice not found"))?;
    if inv.status != "POSTED" {
        return Err(AppError::conflict(
            "Only a posted invoice can be reassigned",
        ));
    }
    if inv.mechanic_id == Some(new_mechanic_id) {
        return Ok(ReassignOutcome::Unchanged);
    }
    guard_void_paid_for_reassign(tx, invoice_id)?;
    let number = inv.number.clone().unwrap_or_default();
    let date = app.clock.now().colombo_date();

    // Reverse the old mechanic's commission and base.
    if let Some(old) = inv.mechanic_id {
        let rows = rows_of(tx, invoice_id, old)?;
        let commission: i64 = rows.iter().map(|r| r.amount).sum();
        let base: i64 = rows.iter().map(|r| r.base_amount).sum();
        if !rows.is_empty() && (commission != 0 || base != 0) && commission > 0 {
            let status = reversal_status(&rows);
            let id = tx.commission().insert_entry(&NewCommissionEntry {
                mechanic_id: old,
                scheme_id: rows[0].scheme_id,
                invoice_id: Some(invoice_id),
                tier_month: None,
                kind: "REASSIGN_OUT",
                source_type: "SALE_REASSIGN",
                source_id: invoice_id,
                doc_no: &number,
                business_date: &date.format(),
                base_amount: -base,
                amount: -commission,
                status: status.as_str(),
                at,
                by: actor.user_id,
            })?;
            post_row_journal(
                tx,
                id,
                old,
                -commission,
                date,
                auto_narration("Commission reassigned", &number, None),
                actor.user_id,
                at,
            )?;
        }
    }

    // Point the invoice at the new mechanic (allowed by 0026 until commission is paid).
    inv.mechanic_id = Some(new_mechanic_id);
    tx.sales().save_invoice(&inv)?;

    // The new mechanic earns on what is still open on the invoice.
    let mut earned = 0i64;
    if enabled(tx)?
        && let Some(setup) = mechanic_scheme(tx, new_mechanic_id)?
    {
        let commission_lines = if setup.spec.scheme_type == SchemeType::Tiered {
            Vec::new()
        } else {
            let lines = tx.sales().lines(invoice_id)?;
            invoice_lines(tx, &lines, inv.net_total)?
        };
        // A tiered scheme earns on the new mechanic's running month total (today's month).
        let base_before = if setup.spec.scheme_type == SchemeType::Tiered {
            month_base(tx, new_mechanic_id, setup.id, month_of(&date.format()))?
        } else {
            0
        };
        let full = invoice_amount(&setup, &commission_lines, inv.net_total, base_before)?;
        let prior = tx.commission().posted_return_value(invoice_id, 0)?;
        let open = inv.net_total - prior;
        let amount = scaled(full, open, inv.net_total);
        if amount > 0 && open > 0 {
            let settled = invoice_settled(tx, &inv)?;
            let status = status_for(setup.payable_on, settled);
            let id = tx.commission().insert_entry(&NewCommissionEntry {
                mechanic_id: new_mechanic_id,
                scheme_id: setup.id,
                invoice_id: Some(invoice_id),
                tier_month: None,
                kind: "REASSIGN_IN",
                source_type: "SALE_REASSIGN",
                source_id: invoice_id,
                doc_no: &number,
                business_date: &date.format(),
                base_amount: open,
                amount,
                status: status.as_str(),
                at,
                by: actor.user_id,
            })?;
            post_row_journal(
                tx,
                id,
                new_mechanic_id,
                amount,
                date,
                auto_narration("Commission", &number, None),
                actor.user_id,
                at,
            )?;
            earned = amount;
        }
    }

    let mut rec = app.audit_record(
        ctx,
        actor.user_id,
        "sales_invoice.reassigned",
        "sales_invoice",
    );
    rec.entity_id = Some(invoice_id);
    rec.entity_code = Some(number.clone());
    let mut diff = Diff::default();
    diff.set("mechanic_id", &new_mechanic_id);
    rec.diff_json = diff.to_json();
    rec.summary = Some(format!(
        "{number} reassigned; new commission {earned} cents"
    ));
    tx.audit().insert(&rec)?;
    Ok(ReassignOutcome::Reassigned)
}

/// What [`reassign`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReassignOutcome {
    Unchanged,
    Reassigned,
}

fn guard_void_paid_for_reassign(tx: &dyn Tx, invoice_id: i64) -> AppResult<()> {
    let paid = tx
        .commission()
        .entries_of_invoice(invoice_id)?
        .iter()
        .any(|r| r.status == "PAID");
    if paid {
        return Err(AppError::new(
            ErrorCode::Conflict,
            "The commission on this sale has been paid. Its mechanic cannot be changed",
        )
        .with_details(serde_json::json!({ "reason": "COMMISSION_PAID" })));
    }
    Ok(())
}

/// Whether the invoice's commission is now payable on an entry status (F15-FR-024).
pub(crate) fn sync_customer(tx: &dyn Tx, customer_id: i64) -> AppResult<()> {
    for invoice_id in tx.commission().open_invoices_of_customer(customer_id)? {
        let Some(inv) = tx.sales().invoice(invoice_id)? else {
            continue;
        };
        let settled = invoice_settled(tx, &inv)?;
        for row in tx.commission().entries_of_invoice(invoice_id)? {
            if row.status == "PAID" {
                continue;
            }
            let scheme = tx
                .commission()
                .scheme(row.scheme_id)?
                .ok_or_else(|| AppError::internal("commission scheme missing"))?;
            let payable_on: PayableOn = scheme
                .payable_on
                .parse()
                .map_err(|_| AppError::internal("stored payable rule is invalid"))?;
            let desired = status_for(payable_on, settled);
            tx.commission().set_status(row.id, desired.as_str())?;
        }
        if let Some(mechanic_id) = inv.mechanic_id {
            promote_adjustments(tx, mechanic_id)?;
        }
    }
    Ok(())
}

/// A tier adjustment waits, like the sales it trues up, until every sale row of its month is
/// no longer pending (F15-FR-024); then it becomes payable.
fn promote_adjustments(tx: &dyn Tx, mechanic_id: i64) -> AppResult<()> {
    let rows = tx.commission().entries_of_mechanic(mechanic_id)?;
    for adj in rows
        .iter()
        .filter(|r| r.kind == "TIER_ADJUST" && r.status == "PENDING")
    {
        let month = adj.tier_month.as_deref().unwrap_or_default();
        let waiting = rows.iter().any(|r| {
            r.kind != "TIER_ADJUST"
                && r.scheme_id == adj.scheme_id
                && r.status == "PENDING"
                && r.business_date.starts_with(month)
        });
        if !waiting {
            tx.commission().set_status(adj.id, "PAYABLE")?;
        }
    }
    Ok(())
}

// ── Payments (F15-FR-030) ─────────────────────────────────────────────────────

pub(crate) fn payment_detail(tx: &dyn Tx, p: &PaymentRow) -> AppResult<CommissionPayment> {
    let mechanic = tx
        .mechanics()
        .get(p.mechanic_id)?
        .ok_or_else(|| AppError::internal("mechanic of a payment is missing"))?;
    let cheque_no = match p.cheque_id {
        Some(id) => tx.cheques().cheque_record(id)?.map(|c| c.cheque_no),
        None => None,
    };
    let journal_number = match p.journal_entry_id {
        Some(id) => tx.gl().entry(id)?.map(|e| e.number),
        None => None,
    };
    let entries = tx
        .commission()
        .payment_entries(p.id)?
        .into_iter()
        .map(|e| entry_dto(&e))
        .collect();
    let reversal = match tx.commission().payment_reversal(p.id)? {
        Some(r) => Some(CommissionPaymentReversal {
            business_date: r.business_date.clone(),
            reason: r.reason.clone(),
            journal_number: match r.journal_entry_id {
                Some(id) => tx.gl().entry(id)?.map(|e| e.number),
                None => None,
            },
        }),
        None => None,
    };
    Ok(CommissionPayment {
        id: p.id,
        number: p.number.clone(),
        business_date: p.business_date.clone(),
        mechanic_id: p.mechanic_id,
        mechanic_name: mechanic.name,
        amount: p.amount,
        method: method_of(&p.method)?,
        cash_account_id: p.cash_account_id,
        bank_account_id: p.bank_account_id,
        cheque_id: p.cheque_id,
        cheque_no,
        journal_number,
        notes: p.notes.clone(),
        printed_count: p.printed_count,
        reversal,
        entries,
    })
}

fn method_of(text: &str) -> AppResult<CommissionPaymentMethod> {
    match text {
        "CASH" => Ok(CommissionPaymentMethod::Cash),
        "BANK_TRANSFER" => Ok(CommissionPaymentMethod::BankTransfer),
        "CHEQUE" => Ok(CommissionPaymentMethod::Cheque),
        "SETOFF" => Ok(CommissionPaymentMethod::Setoff),
        _ => Err(AppError::internal("stored payment method is invalid")),
    }
}

fn method_text(m: CommissionPaymentMethod) -> &'static str {
    match m {
        CommissionPaymentMethod::Cash => "CASH",
        CommissionPaymentMethod::BankTransfer => "BANK_TRANSFER",
        CommissionPaymentMethod::Cheque => "CHEQUE",
        CommissionPaymentMethod::Setoff => "SETOFF",
    }
}

pub(crate) fn entry_dto(e: &CommissionEntryRow) -> CommissionEntry {
    CommissionEntry {
        id: e.id,
        mechanic_id: e.mechanic_id,
        invoice_id: e.invoice_id,
        kind: e.kind.clone(),
        source_type: e.source_type.clone(),
        doc_no: e.doc_no.clone(),
        business_date: e.business_date.clone(),
        tier_month: e.tier_month.clone(),
        base_amount: e.base_amount,
        amount: e.amount,
        status: e.status.clone(),
        payment_id: e.payment_id,
        paid_at: e.paid_at.clone(),
    }
}

pub(crate) fn payment_row(tx: &dyn Tx, id: i64) -> AppResult<PaymentRow> {
    tx.commission()
        .payment(id)?
        .ok_or_else(|| AppError::not_found("Commission payment not found"))
}

fn mechanic_row_dto(tx: &dyn Tx, id: i64) -> AppResult<Mechanic> {
    let row = tx
        .mechanics()
        .get(id)?
        .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
    Ok(crate::mechanics::to_dto(&row))
}

/// F15-FR-030: pays the chosen payable entries of one mechanic. The amount is their sum.
#[allow(clippy::too_many_arguments)]
pub(crate) fn post_payment(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    at: &str,
    req: &CommissionPaymentPostRequest,
) -> AppResult<CommissionPayment> {
    let mechanic = tx
        .mechanics()
        .get(req.mechanic_id)?
        .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
    if !mechanic.is_active {
        return Err(invalid(
            "mechanic_id",
            "INACTIVE",
            "This mechanic is inactive",
        ));
    }

    // The entries paid: the chosen ones, or every payable entry (F15-FR-030).
    let payable = tx.commission().payable_entries(req.mechanic_id)?;
    let selected: Vec<CommissionEntryRow> = match &req.entry_ids {
        Some(ids) => {
            if ids.is_empty() {
                return Err(invalid(
                    "entry_ids",
                    "REQUIRED",
                    "Select the entries to pay",
                ));
            }
            let mut picked = Vec::new();
            for id in ids {
                if picked.iter().any(|p: &CommissionEntryRow| p.id == *id) {
                    continue;
                }
                let row = payable.iter().find(|r| r.id == *id).cloned().ok_or_else(|| {
                    AppError::new(ErrorCode::Validation, "An entry is not payable")
                        .with_details(serde_json::json!({ "reason": "ENTRY_NOT_PAYABLE", "entry_id": id }))
                })?;
                picked.push(row);
            }
            picked
        }
        None => payable,
    };
    if selected.is_empty() {
        return Err(
            AppError::new(ErrorCode::Validation, "No commission is payable")
                .with_details(serde_json::json!({ "reason": "NOTHING_PAYABLE" })),
        );
    }
    let amount: i64 = selected.iter().map(|r| r.amount).sum();
    if amount <= 0 {
        return Err(invalid(
            "amount",
            "NOT_POSITIVE",
            "The commission to pay must be more than zero",
        ));
    }

    // The date: today, or a back-dated one with `documents.backdate`.
    let today = app.clock.now().colombo_date();
    let date = match &req.business_date {
        Some(text) if actor.allows(DOCUMENTS_BACKDATE) => check_document_date(
            app,
            actor,
            "business_date",
            stored_date("business_date", text)?,
        )?,
        Some(text) if stored_date("business_date", text)? != today => {
            return Err(AppError::new(
                ErrorCode::Forbidden,
                "Back-dating needs documents.backdate",
            ));
        }
        _ => today,
    };
    let date_text = date.format();

    // The money out, and the issued cheque for a cheque payment (F11).
    let setoff_customer = match req.method {
        CommissionPaymentMethod::Setoff => Some(mechanic.customer_id.ok_or_else(|| {
            AppError::new(
                ErrorCode::Validation,
                "This mechanic has no customer account to set the commission off against",
            )
            .with_details(serde_json::json!({ "reason": "NO_CUSTOMER_ACCOUNT" }))
        })?),
        _ => None,
    };
    let (cash_account_id, bank_account_id, cash_gl, cheque_id) = match req.method {
        CommissionPaymentMethod::Cash => {
            let id = req
                .cash_account_id
                .ok_or_else(|| invalid("cash_account_id", "REQUIRED", "Choose the cash account"))?;
            let gl = tx
                .gl()
                .cash_account(id)?
                .ok_or_else(|| AppError::not_found("Cash account not found"))?
                .gl_account_id;
            (Some(id), None, Some(gl), None)
        }
        CommissionPaymentMethod::BankTransfer | CommissionPaymentMethod::Cheque => {
            let id = req
                .bank_account_id
                .ok_or_else(|| invalid("bank_account_id", "REQUIRED", "Choose the bank account"))?;
            let bank = tx
                .gl()
                .bank_account(id)?
                .ok_or_else(|| AppError::not_found("Bank account not found"))?;
            let cheque_id = if req.method == CommissionPaymentMethod::Cheque {
                let cheque = req
                    .cheque
                    .as_ref()
                    .ok_or_else(|| invalid("cheque", "REQUIRED", "Give the cheque details"))?;
                let cheque_no = cheque.cheque_no.trim();
                if cheque_no.is_empty() {
                    return Err(invalid("cheque", "NO_NUMBER", "The cheque has no number"));
                }
                let cheque_date = stored_date("cheque_date", &cheque.cheque_date)?.format();
                let bank_id = bank.bank_id.ok_or_else(|| {
                    invalid("bank_account_id", "NO_BANK", "The bank account has no bank")
                })?;
                let branch = cheque
                    .branch
                    .as_deref()
                    .map(str::trim)
                    .filter(|b| !b.is_empty())
                    .map(str::to_string)
                    .or_else(|| bank.branch.clone())
                    .unwrap_or_default();
                Some(tx.cheques().insert_issued_cheque(&NewIssuedCheque {
                    supplier_id: None,
                    source_type: "COMMISSION_PAYMENT",
                    payee: &mechanic.name,
                    bank_id,
                    bank_account_id: bank.id,
                    branch: &branch,
                    cheque_no,
                    cheque_date: &cheque_date,
                    amount,
                    source_id: None,
                    at,
                    by: actor.user_id,
                })?)
            } else {
                None
            };
            (None, Some(id), Some(bank.gl_account_id), cheque_id)
        }
        // Set-off: no money moves; the mechanic's customer account is credited (F15-FR-030).
        CommissionPaymentMethod::Setoff => (None, None, None, None),
    };

    let number = allocate_number(tx, "CP", date.to_time().year())?;
    let payment_id = tx.commission().insert_payment(&NewPayment {
        number: &number,
        business_date: &date_text,
        mechanic_id: mechanic.id,
        amount,
        method: method_text(req.method),
        cash_account_id,
        bank_account_id,
        cheque_id,
        entry_count: selected.len() as i64,
        notes: req
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
        client_request_id: &req.client_request_id,
        at,
        by: actor.user_id,
    })?;
    for row in &selected {
        tx.commission().mark_paid(row.id, payment_id, at)?;
    }

    // A set-off is a credit item on the customer account (doc COMMISSION_SETOFF, F10): the
    // customer's balance falls by the amount. It is applied to invoices by `ar_apply_credits`.
    if let Some(customer_id) = setoff_customer {
        tx.receivables().insert_entry(&NewArEntry {
            customer_id,
            business_date: &date_text,
            due_date: None,
            doc_type: "COMMISSION_SETOFF",
            doc_id: payment_id,
            doc_no: &number,
            amount: -amount,
            at,
            by: actor.user_id,
        })?;
    }

    // Dr commission payable (party: the mechanic), Cr cash, bank or the customer's receivable.
    let mut debit = PostLine::debit(event("COMMISSION.PAYABLE"), Money(amount));
    debit.party = Some(("MECHANIC".to_string(), mechanic.id));
    let credit = match (setoff_customer, cash_gl) {
        (Some(customer_id), _) => {
            let mut line = PostLine::credit(event("RECEIPT.AR"), Money(amount));
            line.party = Some(("CUSTOMER".to_string(), customer_id));
            line
        }
        (None, Some(gl)) => PostLine::credit(LineAccount::Id(gl), Money(amount)),
        (None, None) => {
            return Err(AppError::internal("a commission payment needs an account"));
        }
    };
    let lines = vec![debit, credit];
    let journal = inventory::post_journal(
        tx,
        date,
        auto_narration("Commission payment", &number, Some(mechanic.name.as_str())),
        Source {
            source_type: "COMMISSION_PAYMENT",
            source_id: Some(payment_id),
            source_line_id: None,
        },
        lines,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a commission payment must post a journal"))?;
    tx.commission()
        .set_payment_journal(payment_id, journal.entry_id)?;

    let mut rec = app.audit_record(
        ctx,
        actor.user_id,
        "commission_payment.posted",
        "commission_payment",
    );
    rec.entity_id = Some(payment_id);
    rec.entity_code = Some(number.clone());
    rec.summary = Some(format!(
        "Posted {number} to {}: {amount} cents over {} entries",
        mechanic.code,
        selected.len()
    ));
    tx.audit().insert(&rec)?;

    payment_detail(tx, &payment_row(tx, payment_id)?)
}

// ── Statements and summary (F15-FR-031, F15-FR-032) ───────────────────────────

fn in_period(date: &str, from: Option<&str>, to: Option<&str>) -> bool {
    from.is_none_or(|f| date >= f) && to.is_none_or(|t| date <= t)
}

pub(crate) fn statement(
    tx: &dyn Tx,
    req: &CommissionStatementRequest,
) -> AppResult<CommissionStatement> {
    let mechanic = mechanic_row_dto(tx, req.mechanic_id)?;
    let from = req.from.clone();
    let to = req.to.clone();
    if let (Some(f), Some(t)) = (&from, &to)
        && f > t
    {
        return Err(invalid(
            "to",
            "PERIOD",
            "The end date is before the start date",
        ));
    }
    let all = tx.commission().entries_between(None, None)?;
    let mine: Vec<&CommissionEntryRow> = all
        .iter()
        .filter(|r| r.mechanic_id == req.mechanic_id)
        .collect();
    let mut lines = Vec::new();
    let (mut base_total, mut commission_total, mut paid_total) = (0i64, 0i64, 0i64);
    for row in mine
        .iter()
        .filter(|r| in_period(&r.business_date, from.as_deref(), to.as_deref()))
    {
        base_total += row.base_amount;
        commission_total += row.amount;
        if row.status == "PAID" {
            paid_total += row.amount;
        }
        let rate_bp = if row.base_amount == 0 {
            0
        } else {
            scaled_rate(row.amount, row.base_amount)
        };
        lines.push(CommissionStatementLine {
            entry: entry_dto(row),
            rate_bp,
        });
    }
    let balance_due: i64 = mine
        .iter()
        .filter(|r| r.status != "PAID")
        .map(|r| r.amount)
        .sum();
    Ok(CommissionStatement {
        mechanic,
        from,
        to,
        lines,
        base_total,
        commission_total,
        paid_total,
        balance_due,
    })
}

/// `amount / base` in basis points, rounded half away from zero.
fn scaled_rate(amount: i64, base: i64) -> i64 {
    let n = i128::from(amount) * 10_000;
    let d = i128::from(base);
    let half = d.abs() / 2;
    let q = if (n >= 0) == (d > 0) {
        (n.abs() + half) / d.abs()
    } else {
        -((n.abs() + half) / d.abs())
    };
    i64::try_from(q).unwrap_or(0)
}

pub(crate) fn summary(tx: &dyn Tx, req: &CommissionSummaryRequest) -> AppResult<CommissionSummary> {
    let from = req.from.as_deref();
    let to = req.to.as_deref();
    let all = tx.commission().entries_between(None, None)?;
    let mechanics = tx.mechanics().search("", true, 100_000)?;
    let mut rows: BTreeMap<i64, CommissionSummaryRow> = BTreeMap::new();
    for m in &mechanics {
        rows.insert(
            m.id,
            CommissionSummaryRow {
                mechanic_id: m.id,
                mechanic_code: m.code.clone(),
                mechanic_name: m.name.clone(),
                sales_attributed: 0,
                earned: 0,
                paid: 0,
                outstanding: 0,
            },
        );
    }
    for row in &all {
        let Some(line) = rows.get_mut(&row.mechanic_id) else {
            continue;
        };
        if row.status != "PAID" {
            line.outstanding += row.amount;
        }
        if in_period(&row.business_date, from, to) {
            line.sales_attributed += row.base_amount;
            line.earned += row.amount;
            if row.status == "PAID" {
                line.paid += row.amount;
            }
        }
    }
    let rows: Vec<CommissionSummaryRow> = rows
        .into_values()
        .filter(|r| r.sales_attributed != 0 || r.earned != 0 || r.paid != 0 || r.outstanding != 0)
        .collect();
    let total = CommissionSummaryRow {
        mechanic_id: 0,
        mechanic_code: String::new(),
        mechanic_name: "Total".to_string(),
        sales_attributed: rows.iter().map(|r| r.sales_attributed).sum(),
        earned: rows.iter().map(|r| r.earned).sum(),
        paid: rows.iter().map(|r| r.paid).sum(),
        outstanding: rows.iter().map(|r| r.outstanding).sum(),
    };
    Ok(CommissionSummary { rows, total })
}

/// Mechanic card figures: sales and commission for all time, and what is still owed.
pub(crate) fn card_figures(tx: &dyn Tx, mechanic_id: i64) -> AppResult<(i64, i64, i64, i64)> {
    let all = tx.commission().entries_between(None, None)?;
    let mine = all.iter().filter(|r| r.mechanic_id == mechanic_id);
    let (mut sales, mut earned, mut paid, mut due) = (0i64, 0i64, 0i64, 0i64);
    for r in mine {
        sales += r.base_amount;
        earned += r.amount;
        if r.status == "PAID" {
            paid += r.amount;
        } else {
            due += r.amount;
        }
    }
    Ok((sales, earned, paid, due))
}

// ── Schemes (Owner, F15-FR-021..022, F15-FR-024) ──────────────────────────────

fn rule_dto(r: &RuleRow) -> CommissionRule {
    CommissionRule {
        id: r.id,
        category_id: r.category_id,
        make_id: r.make_id,
        item_id: r.item_id,
        rate_bp: r.rate_bp,
        fixed_amount: r.fixed_amount,
    }
}

pub(crate) fn scheme_dto(tx: &dyn Tx, row: &SchemeRow) -> AppResult<CommissionScheme> {
    let mechanic_count = tx
        .mechanics()
        .search("", true, 100_000)?
        .iter()
        .filter(|m| m.scheme_id == Some(row.id))
        .count() as i64;
    Ok(CommissionScheme {
        id: row.id,
        name: row.name.clone(),
        scheme_type: row.scheme_type.clone(),
        base: row.base.clone(),
        include_non_stock: row.include_non_stock,
        payable_on: row.payable_on.clone(),
        default_rate_bp: row.default_rate_bp,
        is_active: row.is_active,
        row_version: row.row_version,
        rules: tx
            .commission()
            .rules(row.id)?
            .iter()
            .map(rule_dto)
            .collect(),
        tiers: tx
            .commission()
            .tiers(row.id)?
            .iter()
            .map(|t| CommissionTier {
                from_amount: t.from_amount,
                to_amount: t.to_amount,
                rate_bp: t.rate_bp,
                fixed_amount: t.fixed_amount,
            })
            .collect(),
        mechanic_count,
    })
}

/// The validated form of a scheme write: name, type, rule rows and tier rows.
pub(crate) struct SchemeCheck {
    pub name: String,
    pub scheme_type: SchemeType,
    pub rules: Vec<RuleWrite>,
    pub tiers: Vec<TierWrite>,
}

/// Validates a scheme and turns its rules and tiers into write rows (F15-FR-021).
#[allow(clippy::too_many_arguments)]
fn check_scheme(
    name: &str,
    scheme_type: &str,
    base: &str,
    include_non_stock: bool,
    payable_on: &str,
    default_rate_bp: i64,
    rules: &[CommissionRuleInput],
    tiers: &[CommissionTierInput],
) -> AppResult<SchemeCheck> {
    let name = crate::auth::require_text("name", name, "Name")?;
    let scheme_type: SchemeType = scheme_type
        .parse()
        .map_err(|e: CommissionError| invalid("scheme_type", "INVALID", e.to_string()))?;
    let base_kind: CommissionBase = base
        .parse()
        .map_err(|e: CommissionError| invalid("base", "INVALID", e.to_string()))?;
    payable_on
        .parse::<PayableOn>()
        .map_err(|e| invalid("payable_on", "INVALID", e.to_string()))?;
    if !(0..=10_000).contains(&default_rate_bp) {
        return Err(invalid(
            "default_rate_bp",
            "RANGE",
            "The rate must be 0 to 100 %",
        ));
    }
    if scheme_type == SchemeType::Tiered {
        // A tiered scheme is calculated on the month's net sales, so it has no per-line
        // base, no non-stock switch and no rules; its bands carry the rates.
        if base_kind != CommissionBase::Sales {
            return Err(invalid(
                "base",
                "NOT_ALLOWED",
                "A tiered scheme earns on net sales",
            ));
        }
        if include_non_stock {
            return Err(invalid(
                "include_non_stock",
                "NOT_ALLOWED",
                "A tiered scheme does not take a non-stock switch",
            ));
        }
        if default_rate_bp != 0 || !rules.is_empty() {
            return Err(invalid(
                "rules",
                "NOT_ALLOWED",
                "A tiered scheme has bands, not a default rate or rules",
            ));
        }
    } else if !tiers.is_empty() {
        return Err(invalid(
            "tiers",
            "NOT_ALLOWED",
            "Only a tiered scheme has bands",
        ));
    }
    let mut tier_writes = Vec::with_capacity(tiers.len());
    for t in tiers {
        tier_writes.push(TierWrite {
            from_amount: t.from_amount,
            to_amount: t.to_amount,
            rate_bp: t.rate_bp,
            fixed_amount: t.fixed_amount,
        });
    }
    if scheme_type == SchemeType::Tiered {
        let specs: Vec<TierSpec> = tier_writes
            .iter()
            .map(|t| TierSpec {
                from_amount: t.from_amount,
                to_amount: t.to_amount,
                rate_bp: t.rate_bp,
                fixed_amount: t.fixed_amount,
            })
            .collect();
        validate_tiers(&specs).map_err(|e| invalid("tiers", "INVALID", e.to_string()))?;
    }
    if scheme_type == SchemeType::Flat && !rules.is_empty() {
        return Err(invalid(
            "rules",
            "NOT_ALLOWED",
            "A flat scheme has no rules",
        ));
    }
    let mut writes = Vec::with_capacity(rules.len());
    for r in rules {
        let ids = [
            r.category_id.is_some(),
            r.make_id.is_some(),
            r.item_id.is_some(),
        ]
        .iter()
        .filter(|b| **b)
        .count();
        if ids != 1 {
            return Err(invalid(
                "rules",
                "ONE_TARGET",
                "A rule names one category, make or item",
            ));
        }
        if !(0..=10_000).contains(&r.rate_bp) {
            return Err(invalid("rules", "RANGE", "A rule rate must be 0 to 100 %"));
        }
        if r.fixed_amount < 0 {
            return Err(invalid(
                "rules",
                "NEGATIVE",
                "A fixed amount cannot be negative",
            ));
        }
        writes.push(RuleWrite {
            category_id: r.category_id,
            make_id: r.make_id,
            item_id: r.item_id,
            rate_bp: if scheme_type == SchemeType::Category {
                r.rate_bp
            } else {
                0
            },
            fixed_amount: if scheme_type == SchemeType::FixedPerItem {
                r.fixed_amount
            } else {
                0
            },
        });
    }
    Ok(SchemeCheck {
        name,
        scheme_type,
        rules: writes,
        tiers: tier_writes,
    })
}

impl App {
    /// `commission_schemes_list`: every scheme with its rules (any signed-in user; the
    /// mechanic form shows them).
    pub fn commission_schemes_list(
        &self,
        ctx: &Ctx,
        req: CommissionSchemeListRequest,
    ) -> AppResult<CommissionSchemeListResponse> {
        self.authorize(ctx, None)?;
        let schemes = self.read(|tx| {
            tx.commission()
                .schemes(req.include_inactive.unwrap_or(false))?
                .iter()
                .map(|r| scheme_dto(tx, r))
                .collect::<AppResult<Vec<_>>>()
        })?;
        Ok(CommissionSchemeListResponse { schemes })
    }

    pub fn commission_schemes_get(
        &self,
        ctx: &Ctx,
        req: CommissionSchemeIdRequest,
    ) -> AppResult<CommissionScheme> {
        self.authorize(ctx, None)?;
        self.read(|tx| {
            let row = tx
                .commission()
                .scheme(req.id)?
                .ok_or_else(|| AppError::not_found("Commission scheme not found"))?;
            scheme_dto(tx, &row)
        })
    }

    /// `commission_schemes_create` (Owner).
    pub fn commission_schemes_create(
        &self,
        ctx: &Ctx,
        req: CommissionSchemeCreateRequest,
    ) -> AppResult<CommissionScheme> {
        let actor = self.authorize(ctx, Some(COMMISSION_SCHEMES))?;
        let SchemeCheck {
            name,
            scheme_type,
            rules: writes,
            tiers,
        } = check_scheme(
            &req.name,
            &req.scheme_type,
            &req.base,
            req.include_non_stock,
            &req.payable_on,
            req.default_rate_bp,
            &req.rules,
            &req.tiers,
        )?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "commission_schemes_create",
                actor.user_id,
                &at,
                || {
                    let id = tx.commission().insert_scheme(
                        &SchemeWrite {
                            name: &name,
                            scheme_type: scheme_type.as_str(),
                            base: &req.base,
                            include_non_stock: req.include_non_stock,
                            payable_on: &req.payable_on,
                            default_rate_bp: req.default_rate_bp,
                            is_active: true,
                        },
                        &at,
                        actor.user_id,
                    )?;
                    tx.commission().replace_rules(id, &writes)?;
                    tx.commission().replace_tiers(id, &tiers)?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "commission_scheme.created",
                        SCHEME_ENTITY,
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(name.clone());
                    rec.summary = Some(format!("Scheme {name} ({})", scheme_type.as_str()));
                    tx.audit().insert(&rec)?;
                    let row = tx
                        .commission()
                        .scheme(id)?
                        .ok_or_else(|| AppError::internal("new scheme vanished"))?;
                    scheme_dto(tx, &row)
                },
            )
        })
    }

    /// `commission_schemes_update` (Owner). Rules are replaced as a whole.
    pub fn commission_schemes_update(
        &self,
        ctx: &Ctx,
        req: CommissionSchemeUpdateRequest,
    ) -> AppResult<CommissionScheme> {
        let actor = self.authorize(ctx, Some(COMMISSION_SCHEMES))?;
        let SchemeCheck {
            name,
            scheme_type,
            rules: writes,
            tiers,
        } = check_scheme(
            &req.name,
            &req.scheme_type,
            &req.base,
            req.include_non_stock,
            &req.payable_on,
            req.default_rate_bp,
            &req.rules,
            &req.tiers,
        )?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .commission()
                .scheme(req.id)?
                .ok_or_else(|| AppError::not_found("Commission scheme not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("commission scheme"));
            }
            tx.commission().update_scheme(
                req.id,
                &SchemeWrite {
                    name: &name,
                    scheme_type: scheme_type.as_str(),
                    base: &req.base,
                    include_non_stock: req.include_non_stock,
                    payable_on: &req.payable_on,
                    default_rate_bp: req.default_rate_bp,
                    is_active: req.is_active,
                },
                &at,
                actor.user_id,
            )?;
            tx.commission().replace_rules(req.id, &writes)?;
            tx.commission().replace_tiers(req.id, &tiers)?;
            let after = tx
                .commission()
                .scheme(req.id)?
                .ok_or_else(|| AppError::internal("scheme vanished"))?;
            let mut diff = Diff::default();
            diff.field("scheme_type", &before.scheme_type, &after.scheme_type);
            diff.field("base", &before.base, &after.base);
            diff.field("payable_on", &before.payable_on, &after.payable_on);
            diff.field(
                "default_rate_bp",
                &before.default_rate_bp,
                &after.default_rate_bp,
            );
            diff.field("is_active", &before.is_active, &after.is_active);
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "commission_scheme.updated",
                SCHEME_ENTITY,
            );
            rec.entity_id = Some(req.id);
            rec.entity_code = Some(after.name.clone());
            rec.diff_json = diff.to_json();
            tx.audit().insert(&rec)?;
            scheme_dto(tx, &after)
        })
    }

    /// `commission_payable` (F15-FR-030): what a mechanic is owed and what is pending.
    pub fn commission_payable(
        &self,
        ctx: &Ctx,
        req: CommissionPayableRequest,
    ) -> AppResult<CommissionPayable> {
        self.authorize(ctx, Some(COMMISSION_PAY))?;
        self.read(|tx| {
            let mechanic = mechanic_row_dto(tx, req.mechanic_id)?;
            let payable: Vec<CommissionEntry> = tx
                .commission()
                .payable_entries(req.mechanic_id)?
                .iter()
                .map(entry_dto)
                .collect();
            let (_, _, _, due) = card_figures(tx, req.mechanic_id)?;
            let payable_total: i64 = payable.iter().map(|e| e.amount).sum();
            Ok(CommissionPayable {
                mechanic,
                payable,
                payable_total,
                pending_total: due - payable_total,
            })
        })
    }

    /// `commission_payment_post` (F15-FR-030).
    pub fn commission_payment_post(
        &self,
        ctx: &Ctx,
        req: CommissionPaymentPostRequest,
    ) -> AppResult<CommissionPayment> {
        let actor = self.authorize(ctx, Some(COMMISSION_PAY))?;
        if req.method == CommissionPaymentMethod::Cash && req.cash_account_id.is_none() {
            return Err(invalid(
                "cash_account_id",
                "REQUIRED",
                "Choose the cash account",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "commission_payment_post",
                actor.user_id,
                &at,
                || post_payment(self, tx, ctx, &actor, &at, &req),
            )
        })
    }

    /// Prints a commission payment voucher (F15-FR-030). The print count is kept.
    pub fn commission_payment_print(
        &self,
        ctx: &Ctx,
        req: CommissionPaymentIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        self.document_text_print(ctx, DocType::CommissionPayment, req.payment_id)
    }

    /// `commission_statement` (F15-FR-031).
    pub fn commission_statement(
        &self,
        ctx: &Ctx,
        req: CommissionStatementRequest,
    ) -> AppResult<CommissionStatement> {
        self.authorize(ctx, Some(REPORTS_SALES))?;
        self.read(|tx| statement(tx, &req))
    }

    /// `commission_summary` (F15-FR-032).
    pub fn commission_summary(
        &self,
        ctx: &Ctx,
        req: CommissionSummaryRequest,
    ) -> AppResult<CommissionSummary> {
        self.authorize(ctx, Some(REPORTS_SALES))?;
        self.read(|tx| summary(tx, &req))
    }
}

// ── Payment reversal (F15-FR-030) and month-end tier settlement (F15-FR-025) ─────

/// `YYYY-MM` with a month 01 to 12. Every byte is checked before slicing, so any input is safe.
fn valid_month(m: &str) -> bool {
    let bytes = m.as_bytes();
    bytes.len() == 7
        && bytes[4] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || b.is_ascii_digit())
        && matches!(m[5..].parse::<u32>(), Ok(1..=12))
}

/// F15-FR-030: reverses a CP- payment. The payment's journal is reversed, its entries become
/// payable again, and a set-off gives its credit back as a debit item (allocated against the
/// credit it undoes). A cheque still issued is cancelled; a cleared cheque refuses the
/// reversal (as F12 does). A set-off whose credit has been applied to an invoice refuses too.
pub(crate) fn reverse_payment(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    at: &str,
    req: &CommissionPaymentReverseRequest,
    reason: &str,
) -> AppResult<CommissionPayment> {
    let p = payment_row(tx, req.payment_id)?;
    if tx.commission().payment_reversal(p.id)?.is_some() {
        return Err(AppError::conflict("This payment has already been reversed")
            .with_details(serde_json::json!({ "reason": "ALREADY_REVERSED" })));
    }
    let today = app.clock.now().colombo_date();
    let today_text = today.format();

    // The cheque of a cheque payment: cancelled while issued, refused once cleared.
    if let Some(cheque_id) = p.cheque_id {
        let cheque = tx
            .cheques()
            .cheque_record(cheque_id)?
            .ok_or_else(|| AppError::internal("payment cheque not found"))?;
        match cheque.status.as_str() {
            "ISSUED" => {
                let from = ChequeStatus::parse(&cheque.status)
                    .ok_or_else(|| AppError::internal("unknown cheque status"))?;
                let to = sl_domain::cheques::next_status(from, ChequeStep::Cancel)
                    .map_err(|e| AppError::conflict(e.to_string()))?;
                tx.cheques().set_cheque_state(&ChequeStateUpdate {
                    id: cheque_id,
                    status: to.as_str(),
                    deposit_id: None,
                    bank_account_id: None,
                    cleared_date: None,
                    return_reason: None,
                    charges: None,
                    at,
                    by: actor.user_id,
                })?;
                tx.cheques().insert_cheque_event(&NewChequeEvent {
                    cheque_id,
                    event: "CANCELLED",
                    business_date: &today_text,
                    at,
                    by: actor.user_id,
                    deposit_id: None,
                    journal_entry_id: None,
                    ar_entry_id: None,
                    return_reason: None,
                    charges: 0,
                    recovered: None,
                    reason: Some(reason),
                })?;
            }
            "CLEARED" => {
                return Err(AppError::conflict(
                    "The cheque of this payment has cleared. The payment cannot be reversed",
                )
                .with_details(serde_json::json!({ "reason": "CHEQUE_CLEARED" })));
            }
            "CANCELLED" => {}
            other => {
                return Err(
                    AppError::conflict(format!("The cheque of this payment is {other}"))
                        .with_details(serde_json::json!({ "reason": "CHEQUE_STATE" })),
                );
            }
        }
    }

    // A set-off: its credit must still be unapplied, so the debit that undoes it can be
    // allocated against it in full.
    let setoff = if p.method == "SETOFF" {
        let credit = tx
            .receivables()
            .entry_for_doc("COMMISSION_SETOFF", p.id)?
            .ok_or_else(|| AppError::internal("set-off credit missing"))?;
        if tx.receivables().allocated_on(credit.id)? != 0 {
            return Err(AppError::conflict(
                "The set-off credit has been applied to invoices. Undo the application first",
            )
            .with_details(serde_json::json!({ "reason": "SETOFF_APPLIED" })));
        }
        Some(credit)
    } else {
        None
    };

    // The payment journal, reversed (F16).
    let original = p
        .journal_entry_id
        .ok_or_else(|| AppError::internal("payment has no journal"))?;
    let journal = tx
        .gl()
        .entry(original)?
        .ok_or_else(|| AppError::internal("payment journal not found"))?;
    let reversed = crate::ledger::reverse_entry(tx, &journal, today, reason, actor.user_id, at)?;

    // The reversal record first: the 0035 triggers release only the entries it lists.
    let reversal_id = tx.commission().insert_reversal(&NewReversal {
        payment_id: p.id,
        business_date: &today_text,
        reason,
        journal_entry_id: Some(reversed.entry_id),
        client_request_id: &req.client_request_id,
        at,
        by: actor.user_id,
    })?;
    for entry in tx.commission().payment_entries(p.id)? {
        tx.commission()
            .insert_reversal_entry(reversal_id, entry.id)?;
        tx.commission().release_paid(entry.id)?;
    }

    // A set-off: the customer owes the credit back (a debit item), allocated against it.
    if let Some(credit) = setoff {
        let debit = tx.receivables().insert_entry(&NewArEntry {
            customer_id: credit.customer_id,
            business_date: &today_text,
            due_date: Some(&today_text),
            doc_type: "COMMISSION_SETOFF_VOID",
            doc_id: reversal_id,
            doc_no: &p.number,
            amount: p.amount,
            at,
            by: actor.user_id,
        })?;
        tx.receivables().insert_allocation(&NewArAllocation {
            debit_entry_id: debit,
            credit_entry_id: credit.id,
            amount: p.amount,
            discount_amount: 0,
            source_type: "COMMISSION_SETOFF_VOID",
            source_id: reversal_id,
            business_date: &today_text,
            at,
            by: actor.user_id,
        })?;
    }

    let mut rec = app.audit_record(
        ctx,
        actor.user_id,
        "commission_payment.reversed",
        "commission_payment",
    );
    rec.entity_id = Some(p.id);
    rec.entity_code = Some(p.number.clone());
    rec.summary = Some(format!("Reversed {}: {reason}", p.number));
    tx.audit().insert(&rec)?;

    payment_detail(tx, &payment_row(tx, p.id)?)
}

/// F15-FR-025: trues a tiered mechanic's month up to what the tier bands earn on the month's
/// attributed sales. The difference from the entries the month already carries (provisional
/// amounts on each invoice, returns, and any earlier settlement of the month) becomes one
/// `TIER_ADJUST` entry dated today. Running it again with no new sales posts nothing.
pub(crate) fn tier_settle(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    at: &str,
    req: &CommissionTierSettleRequest,
) -> AppResult<CommissionTierSettlement> {
    let mechanic = tx
        .mechanics()
        .get(req.mechanic_id)?
        .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
    let month = req.month.trim().to_string();
    if !valid_month(&month) {
        return Err(invalid(
            "month",
            "INVALID_MONTH",
            "Use the month as YYYY-MM",
        ));
    }
    let today = app.clock.now().colombo_date();
    if month.as_str() >= month_of(&today.format()) {
        return Err(AppError::conflict("The month has not ended yet")
            .with_details(serde_json::json!({ "reason": "MONTH_OPEN" })));
    }
    let setup = mechanic_scheme(tx, mechanic.id)?
        .filter(|s| s.spec.scheme_type == SchemeType::Tiered)
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Validation,
                "This mechanic has no tiered commission scheme",
            )
            .with_details(serde_json::json!({ "reason": "NOT_TIERED" }))
        })?;

    let entries = tx.commission().entries_of_mechanic(mechanic.id)?;
    let sales: Vec<&CommissionEntryRow> = entries
        .iter()
        .filter(|r| {
            r.scheme_id == setup.id
                && r.kind != "TIER_ADJUST"
                && r.business_date.starts_with(month.as_str())
        })
        .collect();
    let base: i64 = sales.iter().map(|r| r.base_amount).sum();
    let sales_amount: i64 = sales.iter().map(|r| r.amount).sum();
    let prior: i64 = entries
        .iter()
        .filter(|r| {
            r.scheme_id == setup.id
                && r.kind == "TIER_ADJUST"
                && r.tier_month.as_deref() == Some(month.as_str())
        })
        .map(|r| r.amount)
        .sum();
    let commission = month_commission(&setup.tiers, base);
    let provisional = sales_amount + prior;
    let adjustment = commission - provisional;

    let mut entry = None;
    if adjustment != 0 {
        // The adjustment waits while any sale of the month is still pending (F15-FR-024).
        let waiting = sales.iter().any(|r| r.status == "PENDING");
        let status = if waiting {
            EntryStatus::Pending
        } else {
            EntryStatus::Payable
        };
        let date = today.format();
        let doc_no = format!("TIER {month}");
        let id = tx.commission().insert_entry(&NewCommissionEntry {
            mechanic_id: mechanic.id,
            scheme_id: setup.id,
            invoice_id: None,
            tier_month: Some(month.as_str()),
            kind: "TIER_ADJUST",
            source_type: "TIER_SETTLEMENT",
            source_id: mechanic.id,
            doc_no: &doc_no,
            business_date: &date,
            base_amount: 0,
            amount: adjustment,
            status: status.as_str(),
            at,
            by: actor.user_id,
        })?;
        post_row_journal(
            tx,
            id,
            mechanic.id,
            adjustment,
            today,
            auto_narration("Commission tier settlement", &doc_no, None),
            actor.user_id,
            at,
        )?;
        let mut rec = app.audit_record(
            ctx,
            actor.user_id,
            "commission.tier_settled",
            "commission_entry",
        );
        rec.entity_id = Some(id);
        rec.entity_code = Some(doc_no.clone());
        rec.summary = Some(format!(
            "{doc_no}: tier total {commission} cents, adjusted by {adjustment} cents"
        ));
        tx.audit().insert(&rec)?;
        let row = tx
            .commission()
            .entry(id)?
            .ok_or_else(|| AppError::internal("tier entry vanished"))?;
        entry = Some(entry_dto(&row));
    }

    Ok(CommissionTierSettlement {
        mechanic_id: mechanic.id,
        month,
        sales_base: base,
        commission,
        provisional,
        adjustment,
        entry,
    })
}

impl App {
    /// `commission_payment_reverse` (F15-FR-030). Needs `commission.pay`.
    pub fn commission_payment_reverse(
        &self,
        ctx: &Ctx,
        req: CommissionPaymentReverseRequest,
    ) -> AppResult<CommissionPayment> {
        let actor = self.authorize(ctx, Some(COMMISSION_PAY))?;
        let reason = crate::auth::require_text("reason", &req.reason, "Reason")?;
        if reason.chars().count() > 200 {
            return Err(invalid(
                "reason",
                "TOO_LONG",
                "The reason is at most 200 characters",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "commission_payment_reverse",
                actor.user_id,
                &at,
                || reverse_payment(self, tx, ctx, &actor, &at, &req, &reason),
            )
        })
    }

    /// `commission_tier_settle` (F15-FR-025). Needs `commission.pay`.
    pub fn commission_tier_settle(
        &self,
        ctx: &Ctx,
        req: CommissionTierSettleRequest,
    ) -> AppResult<CommissionTierSettlement> {
        let actor = self.authorize(ctx, Some(COMMISSION_PAY))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "commission_tier_settle",
                actor.user_id,
                &at,
                || tier_settle(self, tx, ctx, &actor, &at, &req),
            )
        })
    }
}
