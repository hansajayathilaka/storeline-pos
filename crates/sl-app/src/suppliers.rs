//! F12 supplier master: search, get, create, update, deactivate and card.
//! Balance and open items are `0`/empty until M5.

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{SupplierPatch, SupplierRow};
use serde_json::json;
use sl_contract::dto::{
    Supplier, SupplierCard, SupplierCreateRequest, SupplierCreateResponse, SupplierIdRequest,
    SupplierSearchRequest, SupplierSearchResponse, SupplierUpdateRequest, SupplierUpdateResponse,
    Warning,
};
use sl_contract::permissions::SUPPLIERS_EDIT;
use sl_domain::code::{BusinessCode, CodeKind};
use std::collections::BTreeMap;

const SEARCH_LIMIT: usize = 50;
const DUP_SUPPLIER: &str = "DUPLICATE_SUPPLIER";

fn to_dto(s: &SupplierRow) -> Supplier {
    Supplier {
        id: s.id,
        code: s.code.clone(),
        name: s.name.clone(),
        short_name: s.short_name.clone(),
        address1: s.address1.clone(),
        address2: s.address2.clone(),
        address3: s.address3.clone(),
        city: s.city.clone(),
        contact_person: s.contact_person.clone(),
        mobile: s.mobile.clone(),
        phone: s.phone.clone(),
        email: s.email.clone(),
        terms_days: s.terms_days,
        bank_name: s.bank_name.clone(),
        bank_account_no: s.bank_account_no.clone(),
        notes: s.notes.clone(),
        is_active: s.is_active,
        row_version: s.row_version,
        tax_status: s.tax_status.clone(),
        tax_no: s.tax_no.clone(),
    }
}

fn parse_code(code: &str) -> AppResult<String> {
    BusinessCode::parse(CodeKind::Supplier, code)
        .map(|c| c.as_str().to_string())
        .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("Supplier code: {e}")))
}

fn dup_warning(existing_id: i64) -> Warning {
    Warning {
        code: DUP_SUPPLIER.to_string(),
        key: DUP_SUPPLIER.to_string(),
        message: "Another supplier already uses this phone number or name".to_string(),
        details: BTreeMap::from([("existing_supplier_id".to_string(), json!(existing_id))]),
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

fn short_name_from_code(code: &str) -> String {
    code.chars().take(8).collect()
}

impl App {
    pub fn suppliers_search(
        &self,
        ctx: &Ctx,
        req: SupplierSearchRequest,
    ) -> AppResult<SupplierSearchResponse> {
        self.authorize(ctx, None)?;
        let query = req.query.as_deref().unwrap_or_default();
        let limit = req.limit.map_or(SEARCH_LIMIT, |l| l.clamp(1, 200) as usize);
        let suppliers = self
            .read(|tx| {
                tx.suppliers()
                    .search(query, req.include_inactive.unwrap_or(false), limit)
            })?
            .iter()
            .map(to_dto)
            .collect();
        Ok(SupplierSearchResponse { suppliers })
    }

    pub fn suppliers_get(&self, ctx: &Ctx, req: SupplierIdRequest) -> AppResult<Supplier> {
        self.authorize(ctx, None)?;
        let row = self
            .read(|tx| tx.suppliers().get(req.id))?
            .ok_or_else(|| AppError::not_found("Supplier not found"))?;
        Ok(to_dto(&row))
    }

    pub fn suppliers_create(
        &self,
        ctx: &Ctx,
        req: SupplierCreateRequest,
    ) -> AppResult<SupplierCreateResponse> {
        let actor = self.authorize(ctx, Some(SUPPLIERS_EDIT))?;
        let code = parse_code(&req.code)?;
        let name = require_text("name", &req.name, "Name")?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "suppliers_create",
                actor.user_id,
                &at,
                || {
                    if tx.suppliers().find_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "Supplier code {code} is already used"
                        )));
                    }
                    let phone = req
                        .phone
                        .as_deref()
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty());
                    let mut warnings = Vec::new();
                    if let Some(p) = &phone
                        && let Some(other) = tx.suppliers().phone_owner(p)?
                    {
                        warnings.push(dup_warning(other));
                    }
                    require_acknowledged(&warnings, &req.acknowledged_warnings)?;

                    let short_name = req
                        .short_name
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| short_name_from_code(&code));
                    let row = SupplierRow {
                        id: 0,
                        code,
                        name: name.clone(),
                        short_name,
                        address1: req.address1.clone(),
                        address2: req.address2.clone(),
                        address3: req.address3.clone(),
                        city: req.city.clone(),
                        contact_person: req.contact_person.clone(),
                        mobile: req.mobile.clone(),
                        phone,
                        email: req.email.clone(),
                        terms_days: req.terms_days.unwrap_or(30),
                        bank_name: req.bank_name.clone(),
                        bank_account_no: req.bank_account_no.clone(),
                        notes: req.notes.clone(),
                        is_active: true,
                        row_version: 1,
                        tax_status: "UNREGISTERED".to_string(),
                        tax_no: None,
                    };
                    let id = tx.suppliers().insert(&row, &at, actor.user_id)?;
                    let mut diff = Diff::default();
                    diff.set("code", &row.code);
                    diff.set("name", &row.name);
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "supplier.created", "supplier");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(row.code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    let saved = tx
                        .suppliers()
                        .get(id)?
                        .ok_or_else(|| AppError::internal("new supplier vanished"))?;
                    Ok(SupplierCreateResponse {
                        supplier: to_dto(&saved),
                        warnings,
                    })
                },
            )
        })
    }

    pub fn suppliers_update(
        &self,
        ctx: &Ctx,
        req: SupplierUpdateRequest,
    ) -> AppResult<SupplierUpdateResponse> {
        let actor = self.authorize(ctx, Some(SUPPLIERS_EDIT))?;
        if let Some(n) = &req.name {
            require_text("name", n, "Name")?;
        }
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .suppliers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Supplier not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("supplier"));
            }
            let phone = req.phone.clone().or_else(|| before.phone.clone());
            let mut warnings = Vec::new();
            if let Some(p) = phone.as_deref().filter(|p| !p.is_empty())
                && let Some(other) = tx.suppliers().phone_owner(p)?
                && other != req.id
            {
                warnings.push(dup_warning(other));
            }
            require_acknowledged(&warnings, &req.acknowledged_warnings)?;

            let patch = SupplierPatch {
                name: req.name.clone(),
                short_name: req.short_name.clone(),
                address1: req.address1.clone(),
                address2: req.address2.clone(),
                address3: req.address3.clone(),
                city: req.city.clone(),
                contact_person: req.contact_person.clone(),
                mobile: req.mobile.clone(),
                phone: req.phone.clone(),
                email: req.email.clone(),
                terms_days: req.terms_days,
                bank_name: req.bank_name.clone(),
                bank_account_no: req.bank_account_no.clone(),
                notes: req.notes.clone(),
                is_active: req.is_active,
            };
            tx.suppliers().update(req.id, &patch, &at, actor.user_id)?;
            let after = tx
                .suppliers()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("supplier vanished"))?;

            let mut diff = Diff::default();
            diff.field("name", &before.name, &after.name);
            diff.field("short_name", &before.short_name, &after.short_name);
            diff.field("phone", &before.phone, &after.phone);
            diff.field("terms_days", &before.terms_days, &after.terms_days);
            diff.field("is_active", &before.is_active, &after.is_active);
            if !diff.is_empty() {
                let mut rec = self.audit_record(ctx, actor.user_id, "supplier.updated", "supplier");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(SupplierUpdateResponse {
                supplier: to_dto(&after),
                warnings,
            })
        })
    }

    pub fn suppliers_deactivate(&self, ctx: &Ctx, req: SupplierIdRequest) -> AppResult<Supplier> {
        let actor = self.authorize(ctx, Some(SUPPLIERS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .suppliers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Supplier not found"))?;
            if before.is_active {
                tx.suppliers()
                    .set_active(req.id, false, &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field("is_active", &true, &false);
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "supplier.deactivated", "supplier");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(before.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            let row = tx
                .suppliers()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("supplier vanished"))?;
            Ok(to_dto(&row))
        })
    }

    pub fn suppliers_card(&self, ctx: &Ctx, req: SupplierIdRequest) -> AppResult<SupplierCard> {
        self.authorize(ctx, None)?;
        let row = self
            .read(|tx| tx.suppliers().get(req.id))?
            .ok_or_else(|| AppError::not_found("Supplier not found"))?;
        Ok(SupplierCard {
            supplier: to_dto(&row),
            balance: 0,
            open_items: Vec::new(),
            ledger: Vec::new(),
        })
    }
}

impl App {
    /// `suppliers_tax_status_set` (F17-FR-004): tax status and tax number. Needs `suppliers.edit`.
    pub fn suppliers_tax_status_set(
        &self,
        ctx: &Ctx,
        req: sl_contract::dto::PartyTaxStatusRequest,
    ) -> AppResult<Supplier> {
        let actor = self.authorize(ctx, Some(SUPPLIERS_EDIT))?;
        let at = self.now_iso();
        let (status, tax_no) = crate::tax::party_tax(&req.tax_status, req.tax_no.as_deref())?;
        self.write(|tx| {
            let row = tx
                .suppliers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Supplier not found"))?;
            tx.suppliers()
                .set_tax_status(row.id, status, tax_no.as_deref(), &at, actor.user_id)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "supplier.tax_status", "supplier");
            rec.entity_id = Some(row.id);
            rec.entity_code = Some(row.code.clone());
            rec.summary = Some(format!("tax status {status}"));
            tx.audit().insert(&rec)?;
            let updated = tx
                .suppliers()
                .get(row.id)?
                .ok_or_else(|| AppError::internal("supplier missing after update"))?;
            Ok(to_dto(&updated))
        })
    }
}
