//! F09 insurance claim bills (F09 §5): priced parts bills for vehicle insurance
//! claims. A bill is a claim document, so it has no price floor and no effect on
//! stock, receivables, the ledger or commission (F09-FR-002, F09-AC-001). Lines are
//! priced by the same rules as quotations ([`crate::quotations::price_lines`]).

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::number_series::allocate_number;
use crate::ports::{InsuranceBillRow, InsuranceSearch, PricedLine, Tx};
use crate::quotations::{PriceOpts, doc_line_of, price_lines, refuse_first};
use crate::settings::require_module;
use sl_contract::common::FieldError;
use sl_contract::dto::*;
use sl_contract::permissions::{SALES_INSURANCE_BILL_ALL, SALES_QUOTATION_ALL};
use sl_domain::date::DateYmd;
use sl_domain::settings::SettingKey;

/// The document type of an insurance bill in the number series (`INS-`).
const SERIES: &str = "INS";

/// F09-BR-001: no new bill while the insurance module is off. Existing bills are
/// not affected.
fn require_insurance(tx: &dyn Tx) -> AppResult<()> {
    require_module(
        tx,
        SettingKey::ModulesInsurance,
        "Insurance claim bills are switched off",
    )
}

fn trimmed(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

fn text(s: Option<&str>) -> String {
    trimmed(s).unwrap_or_default()
}

fn field(name: &str, code: &str, message: &str) -> FieldError {
    FieldError {
        field: name.to_string(),
        line_no: None,
        code: code.to_string(),
        message: message.to_string(),
    }
}

/// Resolved header values of a bill.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BillValues {
    business_date: String,
    customer_id: Option<i64>,
    claimant_name: Option<String>,
    claimant_address: Option<String>,
    claimant_phone: Option<String>,
    insurer_name: Option<String>,
    policy_no: Option<String>,
    claim_no: Option<String>,
    vehicle_no: Option<String>,
    vehicle_model: Option<String>,
    salesperson_user_id: i64,
    notes: Option<String>,
}

/// Resolves a header. A chosen customer supplies the claimant's name, address and
/// phone unless the claimant is typed (F09-FR-001). Problems are returned as errors.
fn resolve_header(
    tx: &dyn Tx,
    h: &InsuranceBillHeaderInput,
    actor_id: i64,
    today: DateYmd,
) -> AppResult<(BillValues, Vec<FieldError>)> {
    let mut errors = Vec::new();
    let business = match &h.business_date {
        Some(d) => DateYmd::parse(d).unwrap_or_else(|_| {
            errors.push(field("business_date", "INVALID_DATE", "Use YYYY-MM-DD"));
            today
        }),
        None => today,
    };
    let (mut name, mut address, mut phone) = (None, None, None);
    let mut customer_id = None;
    if let Some(cid) = h.customer_id {
        match tx.customers().get(cid)? {
            Some(c) => {
                if !c.is_active {
                    errors.push(field(
                        "customer_id",
                        "INACTIVE",
                        "This customer is inactive",
                    ));
                }
                let addr = [c.address1, c.address2, c.address3]
                    .into_iter()
                    .flatten()
                    .filter(|a| !a.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                name = Some(c.name);
                address = (!addr.is_empty()).then_some(addr);
                phone = c.mobile.or(c.phone);
                customer_id = Some(cid);
            }
            None => errors.push(field("customer_id", "NOT_FOUND", "Customer not found")),
        }
    }
    let salesperson = match h.salesperson_user_id {
        Some(sp) => {
            if tx.users().get(sp)?.is_none() {
                errors.push(field(
                    "salesperson_user_id",
                    "NOT_FOUND",
                    "Salesperson not found",
                ));
            }
            sp
        }
        None => actor_id,
    };
    Ok((
        BillValues {
            business_date: business.format(),
            customer_id,
            claimant_name: trimmed(h.claimant_name.as_deref()).or(name),
            claimant_address: trimmed(h.claimant_address.as_deref()).or(address),
            claimant_phone: trimmed(h.claimant_phone.as_deref()).or(phone),
            insurer_name: trimmed(h.insurer_name.as_deref()),
            policy_no: trimmed(h.policy_no.as_deref()),
            claim_no: trimmed(h.claim_no.as_deref()),
            vehicle_no: trimmed(h.vehicle_no.as_deref()),
            vehicle_model: trimmed(h.vehicle_model.as_deref()),
            salesperson_user_id: salesperson,
            notes: trimmed(h.notes.as_deref()),
        },
        errors,
    ))
}

fn apply(row: &mut InsuranceBillRow, v: &BillValues) {
    row.business_date = v.business_date.clone();
    row.customer_id = v.customer_id;
    row.claimant_name = v.claimant_name.clone();
    row.claimant_address = v.claimant_address.clone();
    row.claimant_phone = v.claimant_phone.clone();
    row.insurer_name = v.insurer_name.clone();
    row.policy_no = v.policy_no.clone();
    row.claim_no = v.claim_no.clone();
    row.vehicle_no = v.vehicle_no.clone();
    row.vehicle_model = v.vehicle_model.clone();
    row.salesperson_user_id = v.salesperson_user_id;
    row.notes = v.notes.clone();
}

fn new_row(
    v: &BillValues,
    by: i64,
    at: &str,
    number: Option<String>,
    revision: i64,
) -> InsuranceBillRow {
    let mut row = InsuranceBillRow {
        id: 0,
        number,
        revision,
        status: "DRAFT".to_string(),
        business_date: String::new(),
        customer_id: None,
        claimant_name: None,
        claimant_address: None,
        claimant_phone: None,
        insurer_name: None,
        policy_no: None,
        claim_no: None,
        vehicle_no: None,
        vehicle_model: None,
        salesperson_user_id: v.salesperson_user_id,
        gross: 0,
        discount: 0,
        net_total: 0,
        notes: None,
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
    };
    apply(&mut row, v);
    row
}

fn load(tx: &dyn Tx, id: i64) -> AppResult<InsuranceBillRow> {
    tx.insurance()
        .bill(id)?
        .ok_or_else(|| AppError::not_found("Insurance bill not found"))
}

fn load_draft(tx: &dyn Tx, id: i64) -> AppResult<InsuranceBillRow> {
    let row = load(tx, id)?;
    if row.status != "DRAFT" {
        return Err(AppError::conflict("Only a draft can be changed"));
    }
    Ok(row)
}

fn status_of(text: &str) -> InsuranceBillStatus {
    match text {
        "ISSUED" => InsuranceBillStatus::Issued,
        "CANCELLED" => InsuranceBillStatus::Cancelled,
        _ => InsuranceBillStatus::Draft,
    }
}

fn status_text(s: InsuranceBillStatus) -> &'static str {
    match s {
        InsuranceBillStatus::Draft => "DRAFT",
        InsuranceBillStatus::Issued => "ISSUED",
        InsuranceBillStatus::Cancelled => "CANCELLED",
    }
}

/// Whether `row` is the latest revision of its number (or has none yet).
fn is_latest(tx: &dyn Tx, row: &InsuranceBillRow) -> AppResult<bool> {
    match &row.number {
        None => Ok(true),
        Some(n) => Ok(tx
            .insurance()
            .search(&InsuranceSearch {
                query: Some(n.clone()),
                insurer_name: None,
                customer_id: None,
                salesperson_user_id: None,
                status: None,
                from: None,
                to: None,
                limit: 500,
            })?
            .iter()
            .any(|r| r.id == row.id)),
    }
}

/// The contract detail of a bill.
pub(crate) fn bill_detail(tx: &dyn Tx, row: &InsuranceBillRow) -> AppResult<InsuranceBillDetail> {
    let stored = tx.insurance().lines(row.id)?;
    let salesperson_name = tx
        .users()
        .get(row.salesperson_user_id)?
        .map(|u| u.full_name)
        .unwrap_or_default();
    let issued = row.status == "ISSUED";
    let latest = is_latest(tx, row)?;
    Ok(InsuranceBillDetail {
        id: row.id,
        number: row.number.clone(),
        revision: row.revision,
        status: status_of(&row.status),
        business_date: row.business_date.clone(),
        customer_id: row.customer_id,
        claimant_name: text(row.claimant_name.as_deref()),
        claimant_address: text(row.claimant_address.as_deref()),
        claimant_phone: text(row.claimant_phone.as_deref()),
        insurer_name: text(row.insurer_name.as_deref()),
        policy_no: text(row.policy_no.as_deref()),
        claim_no: text(row.claim_no.as_deref()),
        vehicle_no: text(row.vehicle_no.as_deref()),
        vehicle_model: text(row.vehicle_model.as_deref()),
        salesperson_user_id: row.salesperson_user_id,
        salesperson_name,
        gross: row.gross,
        discount: row.discount,
        net_total: row.net_total,
        notes: text(row.notes.as_deref()),
        superseded_by: row.superseded_by,
        cancel_reason: row.cancel_reason.clone(),
        invoice_ids: tx.insurance().invoice_ids(row.id)?,
        printed_count: row.printed_count,
        lines: stored.iter().map(|l| doc_line_of(&l.line, 0)).collect(),
        editable: row.status == "DRAFT",
        can_revise: issued && latest,
        can_cancel: (issued && latest) || row.status == "DRAFT",
        row_version: row.row_version,
    })
}

fn summary(row: &InsuranceBillRow) -> InsuranceBillSummary {
    InsuranceBillSummary {
        id: row.id,
        number: row.number.clone(),
        revision: row.revision,
        status: status_of(&row.status),
        business_date: row.business_date.clone(),
        claimant_name: text(row.claimant_name.as_deref()),
        insurer_name: text(row.insurer_name.as_deref()),
        claim_no: text(row.claim_no.as_deref()),
        salesperson_user_id: row.salesperson_user_id,
        net_total: row.net_total,
    }
}

/// Stores priced lines and their totals on a bill row.
fn store_lines(
    tx: &dyn Tx,
    row: &mut InsuranceBillRow,
    lines: &[PricedLine],
    totals: DocTotals,
) -> AppResult<()> {
    tx.insurance().replace_lines(row.id, lines)?;
    row.gross = totals.gross;
    row.discount = totals.discount;
    row.net_total = totals.net_total;
    Ok(())
}

fn audit(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    action: &str,
    row: &InsuranceBillRow,
) -> AppResult<()> {
    let mut rec = app.audit_record(ctx, actor.user_id, action, "insurance_bill");
    rec.entity_id = Some(row.id);
    rec.entity_code = row.number.clone();
    rec.summary = Some(format!(
        "{action} {} revision {}",
        row.number.clone().unwrap_or_else(|| "(draft)".to_string()),
        row.revision
    ));
    tx.audit().insert(&rec).map(|_| ())
}

impl App {
    /// F09-FR-001 `insurance_bill_create`: a new DRAFT bill with its lines.
    pub fn insurance_bill_create(
        &self,
        ctx: &Ctx,
        req: InsuranceBillCreateRequest,
    ) -> AppResult<InsuranceBillDetail> {
        let actor = self.authorize(ctx, Some(SALES_INSURANCE_BILL_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "insurance_bill_create",
                actor.user_id,
                &at,
                || {
                    require_insurance(tx)?;
                    let (values, errors) = resolve_header(tx, &req.header, actor.user_id, today)?;
                    refuse_first(&errors)?;
                    let priced = price_lines(
                        tx,
                        &req.lines,
                        PriceOpts {
                            floor_and_stock: false,
                        },
                    )?;
                    refuse_first(&priced.errors)?;
                    let mut row = new_row(&values, actor.user_id, &at, None, 1);
                    row.id = tx.insurance().insert_bill(&row)?;
                    store_lines(tx, &mut row, &priced.lines, priced.totals)?;
                    tx.insurance().save_bill(&row)?;
                    bill_detail(tx, &row)
                },
            )
        })
    }

    /// `insurance_bill_update`: replaces the header and lines of a DRAFT bill.
    pub fn insurance_bill_update(
        &self,
        ctx: &Ctx,
        req: InsuranceBillUpdateRequest,
    ) -> AppResult<InsuranceBillDetail> {
        let actor = self.authorize(ctx, Some(SALES_INSURANCE_BILL_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            let mut row = load_draft(tx, req.bill_id)?;
            let (values, errors) = resolve_header(tx, &req.header, actor.user_id, today)?;
            refuse_first(&errors)?;
            let priced = price_lines(
                tx,
                &req.lines,
                PriceOpts {
                    floor_and_stock: false,
                },
            )?;
            refuse_first(&priced.errors)?;
            apply(&mut row, &values);
            row.updated_at = Some(at.clone());
            row.updated_by = Some(actor.user_id);
            store_lines(tx, &mut row, &priced.lines, priced.totals)?;
            tx.insurance().save_bill(&row)?;
            bill_detail(tx, &row)
        })
    }

    /// F09-FR-004 `insurance_bill_issue`: a DRAFT takes its INS- number.
    pub fn insurance_bill_issue(
        &self,
        ctx: &Ctx,
        req: InsuranceBillIdRequest,
    ) -> AppResult<InsuranceBillDetail> {
        let actor = self.authorize(ctx, Some(SALES_INSURANCE_BILL_ALL))?;
        let at = self.now_iso();
        let year = self.clock.now().colombo_year();
        self.write(|tx| {
            let mut row = load_draft(tx, req.bill_id)?;
            if tx.insurance().lines(row.id)?.is_empty() {
                return Err(AppError::invalid(
                    "lines",
                    "NO_LINES",
                    "Add at least one line",
                ));
            }
            let previous = match (&row.number, row.revision) {
                (Some(n), r) if r > 1 => tx.insurance().bill_at_revision(n, r - 1)?,
                _ => None,
            };
            if row.number.is_none() {
                row.number = Some(allocate_number(tx, SERIES, year)?);
            }
            row.status = "ISSUED".to_string();
            row.issued_at = Some(at.clone());
            row.issued_by = Some(actor.user_id);
            row.updated_at = Some(at.clone());
            row.updated_by = Some(actor.user_id);
            tx.insurance().save_bill(&row)?;
            if let Some(mut prev) = previous {
                prev.superseded_by = Some(row.id);
                tx.insurance().save_bill(&prev)?;
            }
            audit(self, tx, ctx, &actor, "insurance_bill.issued", &row)?;
            bill_detail(tx, &row)
        })
    }

    /// F09-FR-004 `insurance_bill_revise`: a new DRAFT revision of the latest issued bill
    /// with the same header and lines.
    pub fn insurance_bill_revise(
        &self,
        ctx: &Ctx,
        req: InsuranceBillIdRequest,
    ) -> AppResult<InsuranceBillDetail> {
        let actor = self.authorize(ctx, Some(SALES_INSURANCE_BILL_ALL))?;
        let at = self.now_iso();
        self.write(|tx| {
            let prev = load(tx, req.bill_id)?;
            if prev.status != "ISSUED" {
                return Err(AppError::conflict("Only an issued bill can be revised"));
            }
            let number = prev
                .number
                .clone()
                .ok_or_else(|| AppError::internal("issued bill without a number"))?;
            if !is_latest(tx, &prev)? {
                return Err(AppError::conflict("A newer revision of this bill exists"));
            }
            let stored = tx.insurance().lines(prev.id)?;
            let revision = tx.insurance().max_revision(&number)? + 1;
            let mut row = prev.clone();
            row.id = 0;
            row.revision = revision;
            row.status = "DRAFT".to_string();
            row.superseded_by = None;
            row.issued_at = None;
            row.issued_by = None;
            row.printed_count = 0;
            row.created_at = at.clone();
            row.created_by = actor.user_id;
            row.updated_at = None;
            row.updated_by = None;
            row.row_version = 1;
            row.id = tx.insurance().insert_bill(&row)?;
            let lines: Vec<PricedLine> = stored.iter().map(|l| l.line.clone()).collect();
            tx.insurance().replace_lines(row.id, &lines)?;
            tx.insurance().save_bill(&row)?;
            bill_detail(tx, &row)
        })
    }

    /// F09-FR-004 `insurance_bill_cancel`: a DRAFT or the latest issued bill. The
    /// reason is required.
    pub fn insurance_bill_cancel(
        &self,
        ctx: &Ctx,
        req: InsuranceBillCancelRequest,
    ) -> AppResult<InsuranceBillDetail> {
        let actor = self.authorize(ctx, Some(SALES_INSURANCE_BILL_ALL))?;
        let at = self.now_iso();
        let reason = trimmed(Some(&req.reason)).ok_or_else(|| {
            AppError::invalid("reason", "REQUIRED", "Give a reason for the cancel")
        })?;
        self.write(|tx| {
            let mut row = load(tx, req.bill_id)?;
            let cancellable =
                row.status == "DRAFT" || (row.status == "ISSUED" && is_latest(tx, &row)?);
            if !cancellable {
                return Err(AppError::conflict("This bill cannot be cancelled"));
            }
            row.status = "CANCELLED".to_string();
            row.cancel_reason = Some(reason.clone());
            row.cancelled_at = Some(at.clone());
            row.cancelled_by = Some(actor.user_id);
            row.updated_at = Some(at.clone());
            row.updated_by = Some(actor.user_id);
            tx.insurance().save_bill(&row)?;
            audit(self, tx, ctx, &actor, "insurance_bill.cancelled", &row)?;
            bill_detail(tx, &row)
        })
    }

    /// `insurance_bill_get`.
    pub fn insurance_bill_get(
        &self,
        ctx: &Ctx,
        req: InsuranceBillIdRequest,
    ) -> AppResult<InsuranceBillDetail> {
        self.authorize_any(ctx, &[SALES_INSURANCE_BILL_ALL, SALES_QUOTATION_ALL])?;
        self.read(|tx| bill_detail(tx, &load(tx, req.bill_id)?))
    }

    /// F09-FR-006 `insurance_bill_search`: filters by number, insurer, date and more.
    /// The latest revision of each number only.
    pub fn insurance_bill_search(
        &self,
        ctx: &Ctx,
        req: InsuranceBillSearchRequest,
    ) -> AppResult<InsuranceBillSearchResponse> {
        self.authorize(ctx, Some(SALES_INSURANCE_BILL_ALL))?;
        let q = InsuranceSearch {
            query: trimmed(req.query.as_deref()),
            insurer_name: trimmed(req.insurer_name.as_deref()),
            customer_id: req.customer_id,
            salesperson_user_id: req.salesperson_user_id,
            status: req.status.map(|s| status_text(s).to_string()),
            from: req.from,
            to: req.to,
            limit: req.limit.unwrap_or(100).clamp(1, 500),
        };
        self.read(|tx| {
            let rows = tx.insurance().search(&q)?.iter().map(summary).collect();
            Ok(InsuranceBillSearchResponse { rows })
        })
    }

    /// F09-FR-005 `insurance_bill_print`: titled INSURANCE CLAIM BILL.
    pub fn insurance_bill_print(
        &self,
        ctx: &Ctx,
        req: InsuranceBillIdRequest,
    ) -> AppResult<DocumentTextResponse> {
        self.document_text_print(ctx, DocType::InsuranceBill, req.bill_id)
    }

    /// F09-FR-003 `insurance_bill_from_invoice`: a new DRAFT bill with the lines of a
    /// posted sales invoice, linked to it. The invoice is unchanged.
    pub fn insurance_bill_from_invoice(
        &self,
        ctx: &Ctx,
        req: InsuranceBillFromInvoiceRequest,
    ) -> AppResult<InsuranceBillDetail> {
        let actor = self.authorize(ctx, Some(SALES_INSURANCE_BILL_ALL))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "insurance_bill_from_invoice",
                actor.user_id,
                &at,
                || {
                    require_insurance(tx)?;
                    let invoice = tx
                        .sales()
                        .invoice(req.invoice_id)?
                        .ok_or_else(|| AppError::not_found("Invoice not found"))?;
                    if invoice.status != "POSTED" {
                        return Err(AppError::conflict(
                            "Only a posted invoice can be used for a claim bill",
                        ));
                    }
                    let mut inputs = Vec::new();
                    for l in tx.sales().lines(invoice.id)? {
                        let sundry = tx.items().get(l.item_id)?.is_some_and(|it| it.is_sundry);
                        inputs.push(sl_contract::dto::DocLineInput {
                            item_id: (!sundry).then_some(l.item_id),
                            description: Some(l.description.clone()),
                            qty: l.qty,
                            unit_price: Some(l.unit_price),
                            discount_bp: (l.discount_bp > 0).then_some(l.discount_bp as i32),
                            discount_amount: (l.discount_bp == 0 && l.discount_amount > 0)
                                .then_some(l.discount_amount),
                            price_reason: l.price_reason.clone(),
                        });
                    }
                    let priced = price_lines(
                        tx,
                        &inputs,
                        PriceOpts {
                            floor_and_stock: false,
                        },
                    )?;
                    refuse_first(&priced.errors)?;

                    let values = BillValues {
                        business_date: today.format(),
                        customer_id: invoice.customer_id,
                        claimant_name: invoice.customer_name.clone(),
                        claimant_address: invoice.customer_address.clone(),
                        claimant_phone: invoice.customer_phone.clone(),
                        insurer_name: None,
                        policy_no: None,
                        claim_no: None,
                        vehicle_no: invoice.vehicle_no.clone(),
                        vehicle_model: None,
                        salesperson_user_id: actor.user_id,
                        notes: None,
                    };
                    let mut row = new_row(&values, actor.user_id, &at, None, 1);
                    row.id = tx.insurance().insert_bill(&row)?;
                    store_lines(tx, &mut row, &priced.lines, priced.totals)?;
                    tx.insurance().save_bill(&row)?;
                    tx.insurance()
                        .insert_link(row.id, invoice.id, &at, actor.user_id)?;
                    bill_detail(tx, &row)
                },
            )
        })
    }
}
