//! F10 customer master: search, get, create, update, deactivate and card.
//! Balances, open items and the ledger are `0`/empty until M5.

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{CustomerPatch, CustomerRow};
use serde_json::json;
use sl_contract::dto::{
    Customer, CustomerCard, CustomerCreateRequest, CustomerCreateResponse, CustomerGroup,
    CustomerIdRequest, CustomerSearchRequest, CustomerSearchResponse, CustomerUpdateRequest,
    CustomerUpdateResponse, Warning,
};
use sl_contract::permissions::{CUSTOMERS_CREATE, CUSTOMERS_EDIT};
use sl_domain::code::{BusinessCode, CodeKind};
use std::collections::BTreeMap;

const SEARCH_LIMIT: usize = 50;
const DUP_MOBILE: &str = "DUPLICATE_MOBILE";

fn group_code(g: CustomerGroup) -> &'static str {
    match g {
        CustomerGroup::Retail => "RETAIL",
        CustomerGroup::Mechanic => "MECHANIC",
        CustomerGroup::Trade => "TRADE",
        CustomerGroup::Other => "OTHER",
    }
}

fn group_from(code: &str) -> CustomerGroup {
    match code {
        "MECHANIC" => CustomerGroup::Mechanic,
        "TRADE" => CustomerGroup::Trade,
        "OTHER" => CustomerGroup::Other,
        _ => CustomerGroup::Retail,
    }
}

fn to_dto(c: &CustomerRow) -> Customer {
    Customer {
        id: c.id,
        code: c.code.clone(),
        name: c.name.clone(),
        address1: c.address1.clone(),
        address2: c.address2.clone(),
        address3: c.address3.clone(),
        city: c.city.clone(),
        contact_person: c.contact_person.clone(),
        mobile: c.mobile.clone(),
        phone: c.phone.clone(),
        email: c.email.clone(),
        nic_br_no: c.nic_br_no.clone(),
        group: group_from(&c.group),
        credit_limit: c.credit_limit,
        credit_days: c.credit_days,
        on_hold: c.on_hold,
        notes: c.notes.clone(),
        is_active: c.is_active,
        row_version: c.row_version,
        tax_status: c.tax_status.clone(),
        tax_no: c.tax_no.clone(),
    }
}

fn parse_code(code: &str) -> AppResult<String> {
    BusinessCode::parse(CodeKind::Customer, code)
        .map(|c| c.as_str().to_string())
        .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("Customer code: {e}")))
}

fn dup_mobile(existing_id: i64) -> Warning {
    Warning {
        code: DUP_MOBILE.to_string(),
        key: DUP_MOBILE.to_string(),
        message: "Another customer already uses this mobile number".to_string(),
        details: BTreeMap::from([("existing_customer_id".to_string(), json!(existing_id))]),
    }
}

fn require_acknowledged(warnings: &[Warning], acknowledged: &[String]) -> AppResult<()> {
    let unack: Vec<&Warning> = warnings
        .iter()
        .filter(|w| !acknowledged.iter().any(|a| a == &w.key))
        .collect();
    if unack.is_empty() {
        Ok(())
    } else {
        Err(AppError::new(
            sl_contract::ErrorCode::Validation,
            "Please acknowledge the warnings",
        )
        .with_details(json!({ "warnings": unack })))
    }
}

/// Credit terms are a risk decision (F10): never negative, and only a user who
/// can edit customers sets them, not one who may only create a customer.
fn check_credit_terms(limit: Option<i64>, days: Option<i64>) -> AppResult<()> {
    if limit.is_some_and(|l| l < 0) {
        return Err(AppError::invalid(
            "credit_limit",
            "NEGATIVE",
            "The credit limit cannot be negative",
        ));
    }
    if days.is_some_and(|d| d < 0) {
        return Err(AppError::invalid(
            "credit_days",
            "NEGATIVE",
            "Credit days cannot be negative",
        ));
    }
    Ok(())
}

fn first_letter(name: &str) -> char {
    name.chars()
        .find(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('C')
}

impl App {
    pub fn customers_search(
        &self,
        ctx: &Ctx,
        req: CustomerSearchRequest,
    ) -> AppResult<CustomerSearchResponse> {
        self.authorize(ctx, None)?;
        let query = req.query.as_deref().unwrap_or_default();
        let limit = req.limit.map_or(SEARCH_LIMIT, |l| l.clamp(1, 200) as usize);
        let group = req.group.map(group_code);
        let customers = self
            .read(|tx| {
                tx.customers()
                    .search(query, group, req.include_inactive.unwrap_or(false), limit)
            })?
            .iter()
            .map(to_dto)
            .collect();
        Ok(CustomerSearchResponse { customers })
    }

    pub fn customers_get(&self, ctx: &Ctx, req: CustomerIdRequest) -> AppResult<Customer> {
        self.authorize(ctx, None)?;
        let row = self
            .read(|tx| tx.customers().get(req.id))?
            .ok_or_else(|| AppError::not_found("Customer not found"))?;
        Ok(to_dto(&row))
    }

    /// F10-FR-001: the code is auto-derived from the name when empty.
    pub fn customers_create(
        &self,
        ctx: &Ctx,
        req: CustomerCreateRequest,
    ) -> AppResult<CustomerCreateResponse> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_CREATE))?;
        let name = require_text("name", &req.name, "Name")?;
        check_credit_terms(req.credit_limit, req.credit_days)?;
        let sets_terms = req.credit_limit.is_some_and(|l| l != 0)
            || req.credit_days.is_some_and(|d| d != 0)
            || req.on_hold == Some(true);
        if sets_terms && !actor.allows(CUSTOMERS_EDIT) {
            return Err(AppError::forbidden(
                "You do not have the permission `customers.edit` to set credit terms",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "customers_create",
                actor.user_id,
                &at,
                || {
                    let code = match req.code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                        Some(c) => parse_code(c)?,
                        None => tx.customers().next_code(first_letter(&name))?,
                    };
                    if tx.customers().find_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "Customer code {code} is already used"
                        )));
                    }
                    let mobile = req
                        .mobile
                        .as_deref()
                        .map(|m| m.trim().to_string())
                        .filter(|m| !m.is_empty());
                    let mut warnings = Vec::new();
                    if let Some(m) = &mobile
                        && let Some(other) = tx.customers().mobile_owner(m)?
                    {
                        warnings.push(dup_mobile(other));
                    }
                    require_acknowledged(&warnings, &req.acknowledged_warnings)?;

                    let row = CustomerRow {
                        id: 0,
                        code,
                        name: name.clone(),
                        address1: req.address1.clone(),
                        address2: req.address2.clone(),
                        address3: req.address3.clone(),
                        city: req.city.clone(),
                        contact_person: req.contact_person.clone(),
                        mobile,
                        phone: req.phone.clone(),
                        email: req.email.clone(),
                        nic_br_no: req.nic_br_no.clone(),
                        group: group_code(req.group.unwrap_or(CustomerGroup::Retail)).to_string(),
                        credit_limit: req.credit_limit.unwrap_or(0),
                        credit_days: req.credit_days,
                        on_hold: req.on_hold.unwrap_or(false),
                        notes: req.notes.clone(),
                        is_active: true,
                        row_version: 1,
                        tax_status: "UNREGISTERED".to_string(),
                        tax_no: None,
                    };
                    let id = tx.customers().insert(&row, &at, actor.user_id)?;
                    let mut diff = Diff::default();
                    diff.set("code", &row.code);
                    diff.set("name", &row.name);
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "customer.created", "customer");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(row.code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    let saved = tx
                        .customers()
                        .get(id)?
                        .ok_or_else(|| AppError::internal("new customer vanished"))?;
                    Ok(CustomerCreateResponse {
                        customer: to_dto(&saved),
                        warnings,
                    })
                },
            )
        })
    }

    pub fn customers_update(
        &self,
        ctx: &Ctx,
        req: CustomerUpdateRequest,
    ) -> AppResult<CustomerUpdateResponse> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_EDIT))?;
        if let Some(n) = &req.name {
            require_text("name", n, "Name")?;
        }
        check_credit_terms(req.credit_limit, req.credit_days)?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("customer"));
            }
            let mobile = req.mobile.clone().or_else(|| before.mobile.clone());
            let mut warnings = Vec::new();
            if let Some(m) = mobile.as_deref().filter(|m| !m.is_empty())
                && let Some(other) = tx.customers().mobile_owner(m)?
                && other != req.id
            {
                warnings.push(dup_mobile(other));
            }
            require_acknowledged(&warnings, &req.acknowledged_warnings)?;

            let patch = CustomerPatch {
                name: req.name.clone(),
                address1: req.address1.clone(),
                address2: req.address2.clone(),
                address3: req.address3.clone(),
                city: req.city.clone(),
                contact_person: req.contact_person.clone(),
                mobile: req.mobile.clone(),
                phone: req.phone.clone(),
                email: req.email.clone(),
                nic_br_no: req.nic_br_no.clone(),
                group: req.group.map(group_code).map(str::to_string),
                credit_limit: req.credit_limit,
                credit_days: req.credit_days,
                on_hold: req.on_hold,
                notes: req.notes.clone(),
                is_active: req.is_active,
            };
            tx.customers().update(req.id, &patch, &at, actor.user_id)?;
            let after = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("customer vanished"))?;

            let mut diff = Diff::default();
            diff.field("name", &before.name, &after.name);
            diff.field("mobile", &before.mobile, &after.mobile);
            diff.field("phone", &before.phone, &after.phone);
            diff.field("group", &before.group, &after.group);
            diff.field("credit_limit", &before.credit_limit, &after.credit_limit);
            diff.field("on_hold", &before.on_hold, &after.on_hold);
            diff.field("is_active", &before.is_active, &after.is_active);
            if !diff.is_empty() {
                let mut rec = self.audit_record(ctx, actor.user_id, "customer.updated", "customer");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(CustomerUpdateResponse {
                customer: to_dto(&after),
                warnings,
            })
        })
    }

    pub fn customers_deactivate(&self, ctx: &Ctx, req: CustomerIdRequest) -> AppResult<Customer> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            if before.is_active {
                tx.customers()
                    .set_active(req.id, false, &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field("is_active", &true, &false);
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "customer.deactivated", "customer");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(before.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            let row = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("customer vanished"))?;
            Ok(to_dto(&row))
        })
    }

    /// F10-FR-004: master data now; balance, overdue and open items are
    /// `0`/empty until M5.
    pub fn customers_card(&self, ctx: &Ctx, req: CustomerIdRequest) -> AppResult<CustomerCard> {
        self.authorize(ctx, None)?;
        let row = self
            .read(|tx| tx.customers().get(req.id))?
            .ok_or_else(|| AppError::not_found("Customer not found"))?;
        let customer = to_dto(&row);
        let credit_available = customer.credit_limit.saturating_sub(0);
        Ok(CustomerCard {
            customer,
            balance: 0,
            overdue: 0,
            credit_available,
            open_items: Vec::new(),
            ledger: Vec::new(),
        })
    }
}

impl App {
    /// `customers_tax_status_set` (F17-FR-004): tax status and tax number. Needs `customers.edit`.
    pub fn customers_tax_status_set(
        &self,
        ctx: &Ctx,
        req: sl_contract::dto::PartyTaxStatusRequest,
    ) -> AppResult<Customer> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_EDIT))?;
        let at = self.now_iso();
        let (status, tax_no) = crate::tax::party_tax(&req.tax_status, req.tax_no.as_deref())?;
        self.write(|tx| {
            let row = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            tx.customers()
                .set_tax_status(row.id, status, tax_no.as_deref(), &at, actor.user_id)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "customer.tax_status", "customer");
            rec.entity_id = Some(row.id);
            rec.entity_code = Some(row.code.clone());
            rec.summary = Some(format!("tax status {status}"));
            tx.audit().insert(&rec)?;
            let updated = tx
                .customers()
                .get(row.id)?
                .ok_or_else(|| AppError::internal("customer missing after update"))?;
            Ok(to_dto(&updated))
        })
    }
}
