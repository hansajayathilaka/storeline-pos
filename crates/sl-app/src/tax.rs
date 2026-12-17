//! F17 tax engine: settings, enablement (F17-FR-001/009), tax codes and rates
//! (F17-FR-002/008), the per-line tax used by sales, returns and GRNs (F17-BR-001..003),
//! and the output, input and summary reports (F17-FR-007).
//!
//! With `tax.enabled` off nothing here writes a tax line or touches a tax account
//! (F17-AC-001). Tax lives in `document_tax_lines`, which is append-only; a reversal
//! is a new set of lines with negated amounts.

use crate::app::{App, idempotent};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{DocumentTaxLineRow, NewDocumentTaxLine, TaxCodeRow, TaxCodeWrite, Tx};
use serde_json::json;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    Empty, FieldError, TaxCode, TaxCodeCreateRequest, TaxCodeIdRequest, TaxCodeUpdateRequest,
    TaxCodesListRequest, TaxCodesResponse, TaxEnableRequest, TaxEnableResponse, TaxRate,
    TaxRateAddRequest, TaxReport, TaxReportLine, TaxReportRequest, TaxSettingsUpdateRequest,
    TaxSettingsView, TaxSummary,
};
use sl_contract::permissions::{GL_VIEW, SETTINGS_EDIT, SETTINGS_VIEW};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use sl_domain::tax::{self, LineTax, PriceBasis, TaxKind};
use std::collections::BTreeMap;

/// Which invoices become TAX INVOICEs for registered customers (`tax.invoice_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InvoiceMode {
    /// Every invoice to a tax-registered customer.
    All,
    /// Only when the cashier asks for one.
    OnRequest,
}

/// The tax settings a posting needs, read once per transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaxSettings {
    pub enabled: bool,
    pub basis: PriceBasis,
    pub invoice_mode: InvoiceMode,
    /// First day tax applies; `None` only if enabled by hand without a date.
    pub effective_from: Option<String>,
}

/// Read the `tax.*` settings (overrides, else catalogue defaults).
pub(crate) fn settings(tx: &dyn Tx) -> AppResult<TaxSettings> {
    let overrides = tx.settings().overrides()?;
    let v = crate::settings::current_values(&overrides);
    let text = |k: &str, d: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or(d)
            .to_string()
    };
    let enabled = v
        .get("tax.enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let basis =
        PriceBasis::parse(&text("tax.price_basis", "INCLUSIVE")).unwrap_or(PriceBasis::Inclusive);
    let invoice_mode = if text("tax.invoice_mode", "ON_REQUEST") == "ALL" {
        InvoiceMode::All
    } else {
        InvoiceMode::OnRequest
    };
    let from = text("tax.effective_from", "");
    Ok(TaxSettings {
        enabled,
        basis,
        invoice_mode,
        effective_from: (!from.is_empty()).then_some(from),
    })
}

/// Whether tax applies to a document dated `date` (ISO): tax is on and the date is
/// on or after the effective date (F17-FR-009).
pub(crate) fn applies_on(s: &TaxSettings, date: &str) -> bool {
    s.enabled && s.effective_from.as_deref().is_none_or(|f| date >= f)
}

/// The tax of one line for posting, with the code it used.
#[derive(Debug, Clone)]
pub(crate) struct LinePlan {
    pub code: TaxCodeRow,
    pub rate_bp: i64,
    pub taxable: Money,
    pub tax: Money,
}

/// Why a line cannot be taxed; the message is `problem_text`.
pub(crate) type TaxProblem = &'static str;

/// Tax for one line (F17-BR-001..002). `base` is the line amount after its discounts.
/// `Ok(Ok(None))` when tax does not apply; `Ok(Err(problem))` when it cannot be worked out.
pub(crate) fn plan_line(
    tx: &dyn Tx,
    s: &TaxSettings,
    date: &str,
    code_id: Option<i64>,
    base: Money,
) -> AppResult<Result<Option<LinePlan>, TaxProblem>> {
    if !applies_on(s, date) {
        return Ok(Ok(None));
    }
    let Some(code) = code_id.map(|id| tx.tax().code(id)).transpose()?.flatten() else {
        return Ok(Err("TAX_CODE_REQUIRED"));
    };
    if !code.is_active {
        return Ok(Err("TAX_CODE_INACTIVE"));
    }
    let kind = TaxKind::parse(&code.kind)
        .ok_or_else(|| AppError::internal("unknown tax kind in tax_codes"))?;
    if !kind.usable_on_lines() {
        return Ok(Err("TAX_CODE_LEVY"));
    }
    let rate_bp = if kind.carries_tax() {
        let rates = tx.tax().rates(code.id)?;
        let pairs: Vec<(&str, i64)> = rates.iter().map(|(d, r)| (d.as_str(), *r)).collect();
        match tax::rate_on(&pairs, date) {
            Some(r) => r,
            None => return Ok(Err("TAX_RATE_MISSING")),
        }
    } else {
        0
    };
    let LineTax { taxable, tax } = tax::line_tax(base, rate_bp, kind, s.basis)
        .map_err(|_| AppError::internal("tax rate out of range in tax_rates"))?;
    Ok(Ok(Some(LinePlan {
        code,
        rate_bp,
        taxable,
        tax,
    })))
}

/// The message for a [`TaxProblem`] (shown on the line).
pub(crate) fn problem_text(problem: TaxProblem) -> &'static str {
    match problem {
        "TAX_CODE_REQUIRED" => {
            "The item has no tax code. Set one (EXEMPT or OUT_OF_SCOPE if it carries no tax)"
        }
        "TAX_CODE_INACTIVE" => "The item's tax code is inactive",
        "TAX_CODE_LEVY" => "A turnover levy code is not a line tax; choose a line tax code",
        "TAX_RATE_MISSING" => "No tax rate is in force on this date for the item's tax code",
        _ => "The line's tax cannot be worked out",
    }
}

/// The posted document a tax line belongs to (`doc_type`, `doc_id`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct DocRef<'a> {
    pub doc_type: &'a str,
    pub doc_id: i64,
}

/// The business date and the timestamp written on a tax line.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stamp<'a> {
    pub business_date: &'a str,
    pub at: &'a str,
}

/// Write the document tax lines of posted lines (F17 §6). `entries` pairs each
/// document line with its plan.
pub(crate) fn record_lines(
    tx: &dyn Tx,
    doc: DocRef,
    direction: &str,
    basis: PriceBasis,
    stamp: Stamp,
    entries: &[(i64, &LinePlan)],
) -> AppResult<()> {
    let (Stamp { business_date, at }, DocRef { doc_type, doc_id }) = (stamp, doc);
    for (line_id, plan) in entries {
        tx.tax().insert_document_line(&NewDocumentTaxLine {
            doc_type,
            doc_id,
            doc_line_id: Some(*line_id),
            direction,
            tax_code_id: plan.code.id,
            business_date,
            rate_bp: plan.rate_bp,
            recoverable: plan.code.recoverable,
            price_basis: basis.as_str(),
            taxable: plan.taxable.cents(),
            tax: plan.tax.cents(),
            at,
        })?;
    }
    Ok(())
}

/// Tax lines of a return line (F17-BR-003): the share of the original line's tax and
/// taxable amount (of a sale or a GRN), written as negative amounts on the return.
pub(crate) fn record_return_line(
    tx: &dyn Tx,
    doc: DocRef,
    doc_line_id: i64,
    original: &DocumentTaxLineRow,
    stamp: Stamp,
    taxable: Money,
    tax: Money,
) -> AppResult<()> {
    let (Stamp { business_date, at }, DocRef { doc_type, doc_id }) = (stamp, doc);
    tx.tax().insert_document_line(&NewDocumentTaxLine {
        doc_type,
        doc_id,
        doc_line_id: Some(doc_line_id),
        direction: &original.direction,
        tax_code_id: original.tax_code_id,
        business_date,
        rate_bp: original.rate_bp,
        recoverable: original.recoverable,
        price_basis: &original.price_basis,
        taxable: -taxable.cents(),
        tax: -tax.cents(),
        at,
    })?;
    Ok(())
}

/// Reverse the tax of a document into a new document type (a void or a GRN reversal,
/// F17-BR-003): every line of `from_doc` is written again with negated amounts.
/// Returns the tax reversed.
pub(crate) fn reverse_lines(
    tx: &dyn Tx,
    from_doc: &str,
    to_doc: &str,
    doc_id: i64,
    business_date: &str,
    at: &str,
) -> AppResult<Money> {
    let mut total = 0i64;
    for r in tx.tax().document_lines(from_doc, doc_id)? {
        tx.tax().insert_document_line(&NewDocumentTaxLine {
            doc_type: to_doc,
            doc_id,
            doc_line_id: r.doc_line_id,
            direction: &r.direction,
            tax_code_id: r.tax_code_id,
            business_date,
            rate_bp: r.rate_bp,
            recoverable: r.recoverable,
            price_basis: &r.price_basis,
            taxable: -r.taxable,
            tax: -r.tax,
            at,
        })?;
        total += r.tax;
    }
    Ok(Money(total))
}

/// The field-level problems that stop tax being enabled (F17-FR-009): the company
/// tax registration no., the VAT code with valid output and input tax accounts and a
/// rate in force, and an open period on the effective date.
pub(crate) fn enable_problems(tx: &dyn Tx, effective_from: &str) -> AppResult<Vec<FieldError>> {
    let mut errors = Vec::new();
    let reg = tx
        .company()
        .get()?
        .map(|c| c.tax_registration_no)
        .unwrap_or_default();
    if reg.trim().is_empty() {
        errors.push(problem(
            "tax_registration_no",
            "TAX_REG_NO_MISSING",
            "Enter the tax registration no. in the company profile",
        ));
    }
    match tx.tax().code_by_code("VAT")? {
        None => errors.push(problem(
            "VAT",
            "VAT_CODE_MISSING",
            "The VAT tax code is missing",
        )),
        Some(vat) => {
            if !vat.is_active || vat.kind != TaxKind::Standard.as_str() {
                errors.push(problem(
                    "VAT",
                    "VAT_CODE_INVALID",
                    "The VAT code must be active and of kind Standard",
                ));
            }
            account_problem(
                tx,
                vat.output_account_id,
                "output_account",
                "LIABILITY",
                true,
                &mut errors,
            )?;
            account_problem(
                tx,
                vat.input_account_id,
                "input_account",
                "ASSET",
                true,
                &mut errors,
            )?;
            let rates = tx.tax().rates(vat.id)?;
            let pairs: Vec<(&str, i64)> = rates.iter().map(|(d, r)| (d.as_str(), *r)).collect();
            if tax::rate_on(&pairs, effective_from).is_none() {
                errors.push(problem(
                    "VAT",
                    "TAX_RATE_MISSING",
                    "Enter the VAT rate in force on the effective date",
                ));
            }
        }
    }
    match tx.gl().period_for_date(effective_from)? {
        None => errors.push(problem(
            "effective_from",
            "PERIOD_MISSING",
            "No accounting period covers the effective date",
        )),
        Some(p) if p.status != "OPEN" => errors.push(problem(
            "effective_from",
            "PERIOD_CLOSED",
            "The period of the effective date is closed",
        )),
        Some(_) => {}
    }
    Ok(errors)
}

fn problem(field: &str, code: &str, message: &str) -> FieldError {
    FieldError {
        field: field.to_string(),
        line_no: None,
        code: code.to_string(),
        message: message.to_string(),
    }
}

/// A tax account must exist, be active, be of the expected type and carry the TAX control kind.
fn account_problem(
    tx: &dyn Tx,
    id: Option<i64>,
    field: &str,
    expected_type: &str,
    required: bool,
    errors: &mut Vec<FieldError>,
) -> AppResult<()> {
    let Some(id) = id else {
        if required {
            errors.push(problem(field, "TAX_ACCOUNT_MISSING", "Map the tax account"));
        }
        return Ok(());
    };
    match tx.gl().account(id)? {
        None => errors.push(problem(
            field,
            "TAX_ACCOUNT_MISSING",
            "The tax account does not exist",
        )),
        Some(a)
            if !a.is_active
                || a.account_type != expected_type
                || a.control_kind.as_deref() != Some("TAX") =>
        {
            errors.push(problem(
                field,
                "TAX_ACCOUNT_INVALID",
                "The tax account must be an active tax control account of the right type",
            ));
        }
        Some(_) => {}
    }
    Ok(())
}

/// Parse an ISO date field, refusing bad text as an invalid field.
fn date_field(field: &str, text: &str) -> AppResult<DateYmd> {
    DateYmd::parse(text).map_err(|_| AppError::invalid(field, "INVALID_DATE", "Enter a valid date"))
}

fn optional_date(field: &str, text: Option<&str>) -> AppResult<Option<String>> {
    match text.map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(t) => Ok(Some(date_field(field, t)?.format())),
    }
}

fn view(tx: &dyn Tx) -> AppResult<TaxSettingsView> {
    let s = settings(tx)?;
    Ok(TaxSettingsView {
        enabled: s.enabled,
        price_basis: s.basis.as_str().to_string(),
        invoice_mode: match s.invoice_mode {
            InvoiceMode::All => "ALL",
            InvoiceMode::OnRequest => "ON_REQUEST",
        }
        .to_string(),
        effective_from: s.effective_from,
    })
}

/// Tax code DTO with its rates, oldest first.
fn code_dto(tx: &dyn Tx, row: TaxCodeRow) -> AppResult<TaxCode> {
    let mut rates: Vec<TaxRate> = tx
        .tax()
        .rates(row.id)?
        .into_iter()
        .map(|(effective_from, rate_bp)| TaxRate {
            effective_from,
            rate_bp,
        })
        .collect();
    rates.sort_by(|a, b| a.effective_from.cmp(&b.effective_from));
    Ok(TaxCode {
        id: row.id,
        code: row.code,
        name: row.name,
        kind: row.kind,
        output_account_id: row.output_account_id,
        input_account_id: row.input_account_id,
        recoverable: row.recoverable,
        is_active: row.is_active,
        rates,
    })
}

/// Validate the accounts of a code (F17-FR-002): output is a tax liability, input a tax asset.
/// Only a standard code posts tax, so only it must map them; a turnover levy, zero-rated,
/// exempt or out-of-scope code may leave them empty (a given account is still checked).
fn validate_accounts(
    tx: &dyn Tx,
    kind: &str,
    output: Option<i64>,
    input: Option<i64>,
) -> AppResult<()> {
    let required = TaxKind::parse(kind) == Some(TaxKind::Standard);
    let mut errors = Vec::new();
    account_problem(
        tx,
        output,
        "output_account_id",
        "LIABILITY",
        required,
        &mut errors,
    )?;
    account_problem(
        tx,
        input,
        "input_account_id",
        "ASSET",
        required,
        &mut errors,
    )?;
    if errors.is_empty() {
        Ok(())
    } else {
        Err(
            AppError::new(ErrorCode::Validation, "Check the tax accounts")
                .with_details(json!({ "errors": errors })),
        )
    }
}

fn valid_code(code: &str) -> bool {
    let c = code.trim();
    !c.is_empty()
        && c.len() <= 10
        && c.chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn kind_text(kind: &str) -> AppResult<String> {
    TaxKind::parse(kind)
        .map(|k| k.as_str().to_string())
        .ok_or_else(|| AppError::invalid("kind", "INVALID", "Choose a tax kind"))
}

/// Group the lines of one direction by code and rate (F17-FR-007).
pub(crate) fn report_of(
    tx: &dyn Tx,
    direction: &str,
    from: Option<String>,
    to: Option<String>,
) -> AppResult<TaxReport> {
    let rows: Vec<DocumentTaxLineRow> =
        tx.tax()
            .lines_between(direction, from.as_deref(), to.as_deref())?;
    let codes: BTreeMap<i64, TaxCodeRow> = tx
        .tax()
        .codes(true)?
        .into_iter()
        .map(|c| (c.id, c))
        .collect();
    let mut groups: BTreeMap<(i64, i64), (i64, i64, bool)> = BTreeMap::new();
    for r in &rows {
        let g = groups
            .entry((r.tax_code_id, r.rate_bp))
            .or_insert((0, 0, r.recoverable));
        g.0 += r.taxable;
        g.1 += r.tax;
    }
    let mut lines = Vec::with_capacity(groups.len());
    let (mut taxable_total, mut tax_total) = (0i64, 0i64);
    for ((code_id, rate_bp), (taxable, tax, recoverable)) in groups {
        let code = codes.get(&code_id);
        taxable_total += taxable;
        tax_total += tax;
        lines.push(TaxReportLine {
            tax_code_id: code_id,
            code: code.map_or_else(String::new, |c| c.code.clone()),
            kind: code.map_or_else(String::new, |c| c.kind.clone()),
            rate_bp,
            recoverable,
            taxable_total: taxable,
            tax_total: tax,
        });
    }
    Ok(TaxReport {
        direction: direction.to_string(),
        from,
        to,
        lines,
        taxable_total,
        tax_total,
    })
}

impl App {
    /// `tax_settings_get` (F02 / F17-FR-001). Needs `settings.view`.
    pub fn tax_settings_get(&self, ctx: &Ctx, _req: Empty) -> AppResult<TaxSettingsView> {
        self.authorize(ctx, Some(SETTINGS_VIEW))?;
        self.read(view)
    }

    /// `tax_settings_update`: price basis and invoice mode (F17-FR-003, F17-FR-005).
    pub fn tax_settings_update(
        &self,
        ctx: &Ctx,
        req: TaxSettingsUpdateRequest,
    ) -> AppResult<TaxSettingsView> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        if let Some(b) = &req.price_basis
            && PriceBasis::parse(b).is_none()
        {
            return Err(AppError::invalid(
                "price_basis",
                "INVALID",
                "Choose inclusive or exclusive prices",
            ));
        }
        if let Some(m) = &req.invoice_mode
            && !matches!(m.as_str(), "ALL" | "ON_REQUEST")
        {
            return Err(AppError::invalid(
                "invoice_mode",
                "INVALID",
                "Choose all invoices or on request",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            if let Some(b) = &req.price_basis {
                tx.settings().upsert(
                    "tax.price_basis",
                    &json!(b).to_string(),
                    &at,
                    actor.user_id,
                )?;
            }
            if let Some(m) = &req.invoice_mode {
                tx.settings().upsert(
                    "tax.invoice_mode",
                    &json!(m).to_string(),
                    &at,
                    actor.user_id,
                )?;
            }
            let mut rec =
                self.audit_record(ctx, actor.user_id, "tax.settings.updated", "tax_settings");
            rec.summary = Some(format!(
                "price_basis={:?} invoice_mode={:?}",
                req.price_basis, req.invoice_mode
            ));
            tx.audit().insert(&rec)?;
            view(tx)
        })
    }

    /// `tax_enable` (F17-FR-009): with `validate_only`, return the problems; otherwise
    /// switch tax on from the effective date, or refuse with the problems.
    pub fn tax_enable(&self, ctx: &Ctx, req: TaxEnableRequest) -> AppResult<TaxEnableResponse> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let from = date_field("effective_from", &req.effective_from)?.format();
        let at = self.now_iso();
        self.write(|tx| {
            let errors = enable_problems(tx, &from)?;
            if req.validate_only {
                return Ok(TaxEnableResponse {
                    enabled: settings(tx)?.enabled,
                    errors,
                    settings: view(tx)?,
                });
            }
            if !errors.is_empty() {
                return Err(
                    AppError::new(ErrorCode::Validation, "Tax cannot be enabled yet")
                        .with_details(json!({ "errors": errors })),
                );
            }
            tx.settings().upsert(
                "tax.effective_from",
                &json!(from).to_string(),
                &at,
                actor.user_id,
            )?;
            tx.settings()
                .upsert("tax.enabled", "true", &at, actor.user_id)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "tax.enabled", "tax_settings");
            rec.summary = Some(format!("Tax enabled from {from}"));
            tx.audit().insert(&rec)?;
            Ok(TaxEnableResponse {
                enabled: true,
                errors: Vec::new(),
                settings: view(tx)?,
            })
        })
    }

    /// `tax_disable`: switch tax off. Posted documents keep their tax (F17-BR-003).
    pub fn tax_disable(&self, ctx: &Ctx, _req: Empty) -> AppResult<TaxSettingsView> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            tx.settings()
                .upsert("tax.enabled", "false", &at, actor.user_id)?;
            let rec = self.audit_record(ctx, actor.user_id, "tax.disabled", "tax_settings");
            tx.audit().insert(&rec)?;
            view(tx)
        })
    }

    /// `tax_codes_list` (F17-FR-002).
    pub fn tax_codes_list(
        &self,
        ctx: &Ctx,
        req: TaxCodesListRequest,
    ) -> AppResult<TaxCodesResponse> {
        self.authorize(ctx, Some(SETTINGS_VIEW))?;
        self.read(|tx| {
            let codes = tx
                .tax()
                .codes(req.include_inactive)?
                .into_iter()
                .map(|c| code_dto(tx, c))
                .collect::<AppResult<Vec<_>>>()?;
            Ok(TaxCodesResponse { codes })
        })
    }

    /// `tax_codes_create` (Owner; `settings.edit`). Idempotent on `client_request_id`.
    pub fn tax_codes_create(&self, ctx: &Ctx, req: TaxCodeCreateRequest) -> AppResult<TaxCode> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        let code = req.code.trim().to_uppercase();
        if !valid_code(&code) {
            return Err(AppError::invalid(
                "code",
                "INVALID",
                "Use 1 to 10 letters, digits, - or _",
            ));
        }
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::invalid("name", "REQUIRED", "Enter a name"));
        }
        let kind = kind_text(&req.kind)?;
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "tax_codes_create",
                actor.user_id,
                &at,
                || {
                    if tx.tax().code_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(
                            "A tax code with this code already exists",
                        ));
                    }
                    validate_accounts(tx, &kind, req.output_account_id, req.input_account_id)?;
                    let id = tx.tax().insert_code(
                        &TaxCodeWrite {
                            code: &code,
                            name: &name,
                            kind: &kind,
                            output_account_id: req.output_account_id,
                            input_account_id: req.input_account_id,
                            recoverable: req.recoverable,
                            is_active: true,
                        },
                        &at,
                        actor.user_id,
                    )?;
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "tax_code.created", "tax_code");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(code.clone());
                    tx.audit().insert(&rec)?;
                    let row = tx
                        .tax()
                        .code(id)?
                        .ok_or_else(|| AppError::internal("tax code not saved"))?;
                    code_dto(tx, row)
                },
            )
        })
    }

    /// `tax_codes_update`: name, accounts, recoverable flag and active state.
    pub fn tax_codes_update(&self, ctx: &Ctx, req: TaxCodeUpdateRequest) -> AppResult<TaxCode> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::invalid("name", "REQUIRED", "Enter a name"));
        }
        self.write(|tx| {
            let row = tx
                .tax()
                .code(req.id)?
                .ok_or_else(|| AppError::not_found("Tax code not found"))?;
            validate_accounts(tx, &row.kind, req.output_account_id, req.input_account_id)?;
            tx.tax().update_code(
                row.id,
                &TaxCodeWrite {
                    code: &row.code,
                    name: &name,
                    kind: &row.kind,
                    output_account_id: req.output_account_id,
                    input_account_id: req.input_account_id,
                    recoverable: req.recoverable,
                    is_active: req.is_active,
                },
                &at,
                actor.user_id,
            )?;
            let mut rec = self.audit_record(ctx, actor.user_id, "tax_code.updated", "tax_code");
            rec.entity_id = Some(row.id);
            rec.entity_code = Some(row.code.clone());
            tx.audit().insert(&rec)?;
            let updated = tx
                .tax()
                .code(row.id)?
                .ok_or_else(|| AppError::internal("tax code missing"))?;
            code_dto(tx, updated)
        })
    }

    /// `tax_codes_deactivate`: a code stops being chosen; history keeps it.
    pub fn tax_codes_deactivate(&self, ctx: &Ctx, req: TaxCodeIdRequest) -> AppResult<TaxCode> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let row = tx
                .tax()
                .code(req.id)?
                .ok_or_else(|| AppError::not_found("Tax code not found"))?;
            tx.tax().update_code(
                row.id,
                &TaxCodeWrite {
                    code: &row.code,
                    name: &row.name,
                    kind: &row.kind,
                    output_account_id: row.output_account_id,
                    input_account_id: row.input_account_id,
                    recoverable: row.recoverable,
                    is_active: false,
                },
                &at,
                actor.user_id,
            )?;
            let mut rec = self.audit_record(ctx, actor.user_id, "tax_code.deactivated", "tax_code");
            rec.entity_id = Some(row.id);
            rec.entity_code = Some(row.code.clone());
            tx.audit().insert(&rec)?;
            let updated = tx
                .tax()
                .code(row.id)?
                .ok_or_else(|| AppError::internal("tax code missing"))?;
            code_dto(tx, updated)
        })
    }

    /// `tax_rates_add` (F17-FR-008): a rate from an effective date. Rates are never changed in place.
    pub fn tax_rates_add(&self, ctx: &Ctx, req: TaxRateAddRequest) -> AppResult<TaxCode> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        let from = date_field("effective_from", &req.effective_from)?.format();
        if !(0..=tax::FULL_BP).contains(&req.rate_bp) {
            return Err(AppError::invalid(
                "rate_bp",
                "RANGE",
                "The rate must be between 0 and 100 %",
            ));
        }
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "tax_rates_add",
                actor.user_id,
                &at,
                || {
                    let row = tx
                        .tax()
                        .code(req.tax_code_id)?
                        .ok_or_else(|| AppError::not_found("Tax code not found"))?;
                    let kind = TaxKind::parse(&row.kind)
                        .ok_or_else(|| AppError::internal("unknown tax kind"))?;
                    if !kind.takes_rate() {
                        return Err(AppError::invalid(
                            "tax_code_id",
                            "NO_RATE",
                            "This code carries no rate",
                        ));
                    }
                    if tx.tax().rates(row.id)?.iter().any(|(d, _)| *d == from) {
                        return Err(AppError::conflict("A rate already starts on this date"));
                    }
                    tx.tax()
                        .insert_rate(row.id, &from, req.rate_bp, &at, actor.user_id)?;
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "tax_rate.added", "tax_code");
                    rec.entity_id = Some(row.id);
                    rec.entity_code = Some(row.code.clone());
                    rec.summary = Some(format!("{} bp from {from}", req.rate_bp));
                    tx.audit().insert(&rec)?;
                    code_dto(tx, row)
                },
            )
        })
    }

    /// `tax_report_output` (F17-FR-007): tax on sales, net of returns and voids.
    pub fn tax_report_output(&self, ctx: &Ctx, req: TaxReportRequest) -> AppResult<TaxReport> {
        self.authorize(ctx, Some(GL_VIEW))?;
        let from = optional_date("from", req.from.as_deref())?;
        let to = optional_date("to", req.to.as_deref())?;
        self.read(|tx| report_of(tx, "OUTPUT", from, to))
    }

    /// `tax_report_input` (F17-FR-007): tax on purchases, net of returns and reversals.
    pub fn tax_report_input(&self, ctx: &Ctx, req: TaxReportRequest) -> AppResult<TaxReport> {
        self.authorize(ctx, Some(GL_VIEW))?;
        let from = optional_date("from", req.from.as_deref())?;
        let to = optional_date("to", req.to.as_deref())?;
        self.read(|tx| report_of(tx, "INPUT", from, to))
    }

    /// `tax_report_summary` (F17-FR-007): output tax less recoverable input tax.
    pub fn tax_report_summary(&self, ctx: &Ctx, req: TaxReportRequest) -> AppResult<TaxSummary> {
        self.authorize(ctx, Some(GL_VIEW))?;
        let from = optional_date("from", req.from.as_deref())?;
        let to = optional_date("to", req.to.as_deref())?;
        self.read(|tx| {
            let output = report_of(tx, "OUTPUT", from.clone(), to.clone())?.tax_total;
            let input = report_of(tx, "INPUT", from.clone(), to.clone())?;
            let recoverable: i64 = input
                .lines
                .iter()
                .filter(|l| l.recoverable)
                .map(|l| l.tax_total)
                .sum();
            let non_recoverable = input.tax_total - recoverable;
            let turnover_levy = levy_total(tx, from.as_deref(), to.as_deref())?;
            Ok(TaxSummary {
                from: from.clone(),
                to: to.clone(),
                output_tax: output,
                recoverable_input_tax: recoverable,
                non_recoverable_input_tax: non_recoverable,
                net_payable: output - recoverable,
                turnover_levy,
            })
        })
    }
}

/// Validate a party's tax status and tax number (F17-FR-004). A registered party needs its
/// tax number; the other statuses clear it.
pub(crate) fn party_tax(
    status: &str,
    tax_no: Option<&str>,
) -> AppResult<(&'static str, Option<String>)> {
    let status: &'static str = match status {
        "REGISTERED" => "REGISTERED",
        "UNREGISTERED" => "UNREGISTERED",
        "EXEMPT" => "EXEMPT",
        _ => {
            return Err(AppError::invalid(
                "tax_status",
                "INVALID",
                "Choose registered, unregistered or exempt",
            ));
        }
    };
    let no = tax_no
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    if status != "REGISTERED" {
        // Only a registered party has a tax number (F17-FR-004).
        return Ok((status, None));
    }
    if no.is_none() {
        return Err(AppError::invalid(
            "tax_no",
            "REQUIRED",
            "A registered party needs its tax number",
        ));
    }
    Ok((status, no))
}

/// The tax status and number a partial update leaves a party with (F17-FR-004). `None`
/// when the request names neither (the stored values stand). A request that names a
/// status uses the tax number it names (none clears it); a request that names only a
/// number keeps the stored status. Validated by [`party_tax`].
pub(crate) fn party_tax_change(
    current_status: &str,
    current_no: Option<&str>,
    status: Option<&str>,
    tax_no: Option<&str>,
) -> AppResult<Option<(&'static str, Option<String>)>> {
    if status.is_none() && tax_no.is_none() {
        return Ok(None);
    }
    let next_status = status.unwrap_or(current_status);
    let next_no = match (status, tax_no) {
        (Some(_), n) => n,
        (None, n) => n.or(current_no),
    };
    party_tax(next_status, next_no).map(Some)
}

/// An item's default tax code must exist and be active (F17-FR-004).
pub(crate) fn check_item_code(tx: &dyn Tx, id: Option<i64>) -> AppResult<()> {
    let Some(id) = id else { return Ok(()) };
    match tx.tax().code(id)? {
        Some(c) if c.is_active => Ok(()),
        _ => Err(AppError::invalid(
            "tax_code_id",
            "UNKNOWN_TAX_CODE",
            "Choose an active tax code",
        )),
    }
}

/// One line of the turnover levy report (F17-FR-002): a levy code, the rate in force on
/// the period end, the period turnover it is charged on and the levy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LevyLine {
    pub tax_code_id: i64,
    pub code: String,
    pub name: String,
    pub rate_bp: i64,
    pub turnover: i64,
    pub levy: i64,
}

/// The period turnover and the levy of every active turnover levy code (F17-FR-002).
///
/// Turnover is the ledger's sales revenue (REVENUE sub-type, net of returns): sales
/// tax posts to the tax payable account, so revenue excludes tax. Each levy code is
/// charged at the rate in force on `to`; a code with no rate in force on that day is
/// left out. No line carries a levy.
pub(crate) fn turnover_levy(
    tx: &dyn Tx,
    from: DateYmd,
    to: DateYmd,
) -> AppResult<(i64, Vec<LevyLine>)> {
    let turnover = crate::gl_reports::profit_and_loss_in(tx, from, to, None)?
        .revenue
        .total;
    let mut lines = Vec::new();
    for code in tx.tax().codes(false)? {
        if TaxKind::parse(&code.kind) != Some(TaxKind::TurnoverLevy) {
            continue;
        }
        let rates = tx.tax().rates(code.id)?;
        let pairs: Vec<(&str, i64)> = rates.iter().map(|(d, r)| (d.as_str(), *r)).collect();
        let Some(rate_bp) = tax::rate_on(&pairs, &to.format()) else {
            continue;
        };
        let levy = tax::turnover_levy(Money(turnover), rate_bp)
            .map_err(|_| AppError::internal("turnover levy rate out of range"))?;
        lines.push(LevyLine {
            tax_code_id: code.id,
            code: code.code.clone(),
            name: code.name.clone(),
            rate_bp,
            turnover,
            levy: levy.cents(),
        });
    }
    Ok((turnover, lines))
}

/// The total turnover levy of a period given as optional text dates. It is zero unless
/// both ends are given: a levy is charged on a period, not on all time.
pub(crate) fn levy_total(tx: &dyn Tx, from: Option<&str>, to: Option<&str>) -> AppResult<i64> {
    let (Some(from), Some(to)) = (from, to) else {
        return Ok(0);
    };
    let from = date_field("from", from)?;
    let to = date_field("to", to)?;
    let (_, lines) = turnover_levy(tx, from, to)?;
    Ok(lines.iter().map(|l| l.levy).sum())
}
