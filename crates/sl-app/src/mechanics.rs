//! F15 mechanic master: search, get, create, update, deactivate, card and bulk
//! attribution of invoices (F15-FR-011). Commission figures come from `commission`.

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::commission;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{MechanicPatch, MechanicRow, SalesSearch};
use crate::settings::require_module;
use sl_contract::dto::{
    Mechanic, MechanicCard, MechanicCreateRequest, MechanicIdRequest, MechanicSearchRequest,
    MechanicSearchResponse, MechanicUpdateRequest,
};
use sl_contract::dto::{MechanicBulkAssignRequest, MechanicBulkAssignResponse};
use sl_contract::permissions::MECHANICS_MANAGE;
use sl_domain::code::{BusinessCode, CodeKind};
use sl_domain::date::DateYmd;
use sl_domain::settings::SettingKey;

const SEARCH_LIMIT: usize = 50;

pub(crate) fn to_dto(m: &MechanicRow) -> Mechanic {
    Mechanic {
        id: m.id,
        code: m.code.clone(),
        name: m.name.clone(),
        garage_name: m.garage_name.clone(),
        area: m.area.clone(),
        mobile: m.mobile.clone(),
        nic: m.nic.clone(),
        scheme_id: m.scheme_id,
        commission_rate_bp: m.commission_rate_bp,
        customer_id: m.customer_id,
        notes: m.notes.clone(),
        is_active: m.is_active,
        row_version: m.row_version,
    }
}

/// A scheme the mechanic is attached to must exist and be active (F15-FR-001).
fn check_scheme(tx: &dyn crate::ports::Tx, scheme_id: Option<i64>) -> AppResult<()> {
    let Some(id) = scheme_id else {
        return Ok(());
    };
    match tx.commission().scheme(id)? {
        Some(s) if s.is_active => Ok(()),
        Some(_) => Err(AppError::invalid(
            "scheme_id",
            "INACTIVE",
            "This commission scheme is inactive",
        )),
        None => Err(AppError::invalid(
            "scheme_id",
            "NOT_FOUND",
            "Commission scheme not found",
        )),
    }
}

fn parse_code(code: &str) -> AppResult<String> {
    BusinessCode::parse(CodeKind::Mechanic, code)
        .map(|c| c.as_str().to_string())
        .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("Mechanic code: {e}")))
}

impl App {
    pub fn mechanics_search(
        &self,
        ctx: &Ctx,
        req: MechanicSearchRequest,
    ) -> AppResult<MechanicSearchResponse> {
        self.authorize(ctx, None)?;
        let query = req.query.as_deref().unwrap_or_default();
        let limit = req.limit.map_or(SEARCH_LIMIT, |l| l.clamp(1, 200) as usize);
        let mechanics = self
            .read(|tx| {
                tx.mechanics()
                    .search(query, req.include_inactive.unwrap_or(false), limit)
            })?
            .iter()
            .map(to_dto)
            .collect();
        Ok(MechanicSearchResponse { mechanics })
    }

    pub fn mechanics_get(&self, ctx: &Ctx, req: MechanicIdRequest) -> AppResult<Mechanic> {
        self.authorize(ctx, None)?;
        let row = self
            .read(|tx| tx.mechanics().get(req.id))?
            .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
        Ok(to_dto(&row))
    }

    pub fn mechanics_create(&self, ctx: &Ctx, req: MechanicCreateRequest) -> AppResult<Mechanic> {
        let actor = self.authorize(ctx, Some(MECHANICS_MANAGE))?;
        let code = parse_code(&req.code)?;
        let name = require_text("name", &req.name, "Name")?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "mechanics_create",
                actor.user_id,
                &at,
                || {
                    // F15-BR-006: existing mechanics are not affected.
                    require_module(
                        tx,
                        SettingKey::ModulesMechanics,
                        "Mechanics are switched off",
                    )?;
                    if tx.mechanics().find_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "Mechanic code {code} is already used"
                        )));
                    }
                    check_scheme(tx, req.scheme_id)?;
                    let row = MechanicRow {
                        id: 0,
                        code,
                        name: name.clone(),
                        garage_name: req.garage_name.clone(),
                        area: req.area.clone(),
                        mobile: req.mobile.clone(),
                        nic: req.nic.clone(),
                        scheme_id: req.scheme_id,
                        commission_rate_bp: 0,
                        customer_id: req.customer_id,
                        notes: req.notes.clone(),
                        is_active: true,
                        row_version: 1,
                    };
                    let id = tx.mechanics().insert(&row, &at, actor.user_id)?;
                    let mut diff = Diff::default();
                    diff.set("code", &row.code);
                    diff.set("name", &row.name);
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "mechanic.created", "mechanic");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(row.code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    let saved = tx
                        .mechanics()
                        .get(id)?
                        .ok_or_else(|| AppError::internal("new mechanic vanished"))?;
                    Ok(to_dto(&saved))
                },
            )
        })
    }

    pub fn mechanics_update(&self, ctx: &Ctx, req: MechanicUpdateRequest) -> AppResult<Mechanic> {
        let actor = self.authorize(ctx, Some(MECHANICS_MANAGE))?;
        if let Some(n) = &req.name {
            require_text("name", n, "Name")?;
        }
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .mechanics()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("mechanic"));
            }
            check_scheme(tx, req.scheme_id)?;
            let patch = MechanicPatch {
                name: req.name.clone(),
                garage_name: req.garage_name.clone(),
                area: req.area.clone(),
                mobile: req.mobile.clone(),
                nic: req.nic.clone(),
                scheme_id: req.scheme_id,
                customer_id: req.customer_id,
                notes: req.notes.clone(),
                is_active: req.is_active,
            };
            tx.mechanics().update(req.id, &patch, &at, actor.user_id)?;
            let after = tx
                .mechanics()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("mechanic vanished"))?;

            let mut diff = Diff::default();
            diff.field("name", &before.name, &after.name);
            diff.field("garage_name", &before.garage_name, &after.garage_name);
            diff.field("area", &before.area, &after.area);
            diff.field("mobile", &before.mobile, &after.mobile);
            diff.field("nic", &before.nic, &after.nic);
            diff.field("scheme_id", &before.scheme_id, &after.scheme_id);
            diff.field("customer_id", &before.customer_id, &after.customer_id);
            diff.field("notes", &before.notes, &after.notes);
            diff.field("is_active", &before.is_active, &after.is_active);
            if !diff.is_empty() {
                let mut rec = self.audit_record(ctx, actor.user_id, "mechanic.updated", "mechanic");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(to_dto(&after))
        })
    }

    pub fn mechanics_deactivate(&self, ctx: &Ctx, req: MechanicIdRequest) -> AppResult<Mechanic> {
        let actor = self.authorize(ctx, Some(MECHANICS_MANAGE))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .mechanics()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
            if before.is_active {
                tx.mechanics()
                    .set_active(req.id, false, &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field("is_active", &true, &false);
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "mechanic.deactivated", "mechanic");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(before.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            let row = tx
                .mechanics()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("mechanic vanished"))?;
            Ok(to_dto(&row))
        })
    }

    pub fn mechanics_card(&self, ctx: &Ctx, req: MechanicIdRequest) -> AppResult<MechanicCard> {
        self.authorize(ctx, None)?;
        self.read(|tx| {
            let row = tx
                .mechanics()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
            let (attributed_sales, commission_earned, commission_paid, balance_due) =
                commission::card_figures(tx, req.id)?;
            Ok(MechanicCard {
                mechanic: to_dto(&row),
                attributed_sales,
                commission_earned,
                commission_paid,
                balance_due,
            })
        })
    }

    /// F15-FR-011: sets the mechanic on the posted invoices dated in `[from, to]`. Invoices
    /// whose commission is paid are skipped (F15-BR-003). One transaction; audited.
    pub fn mechanics_bulk_assign(
        &self,
        ctx: &Ctx,
        req: MechanicBulkAssignRequest,
    ) -> AppResult<MechanicBulkAssignResponse> {
        let actor = self.authorize(ctx, Some(MECHANICS_MANAGE))?;
        let from = DateYmd::parse(&req.from)
            .map_err(|_| AppError::invalid("from", "INVALID_DATE", "Use YYYY-MM-DD"))?;
        let to = DateYmd::parse(&req.to)
            .map_err(|_| AppError::invalid("to", "INVALID_DATE", "Use YYYY-MM-DD"))?;
        if from > to {
            return Err(AppError::invalid(
                "to",
                "PERIOD",
                "The end date is before the start date",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            crate::app::idempotent(
                tx,
                &req.client_request_id,
                "mechanics_bulk_assign",
                actor.user_id,
                &at,
                || {
                    let mechanic = tx
                        .mechanics()
                        .get(req.mechanic_id)?
                        .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
                    if !mechanic.is_active {
                        return Err(AppError::invalid(
                            "mechanic_id",
                            "INACTIVE",
                            "This mechanic is inactive",
                        ));
                    }
                    let invoices = tx.sales().search_invoices(&SalesSearch {
                        number: None,
                        from: Some(from.format()),
                        to: Some(to.format()),
                        customer_id: None,
                        amount_min: None,
                        amount_max: None,
                        status: Some("POSTED".to_string()),
                        limit: i64::from(i32::MAX),
                    })?;
                    let mut out = MechanicBulkAssignResponse {
                        reassigned: Vec::new(),
                        skipped_paid: Vec::new(),
                        unchanged: 0,
                    };
                    for inv in invoices {
                        let number = inv.number.clone().unwrap_or_default();
                        if inv.mechanic_id == Some(req.mechanic_id)
                            || (req.unassigned_only && inv.mechanic_id.is_some())
                        {
                            out.unchanged += 1;
                            continue;
                        }
                        let outcome = commission::reassign(
                            self,
                            tx,
                            ctx,
                            &actor,
                            &at,
                            inv.id,
                            req.mechanic_id,
                        );
                        match outcome {
                            Ok(commission::ReassignOutcome::Reassigned) => {
                                out.reassigned.push(number)
                            }
                            Ok(commission::ReassignOutcome::Unchanged) => out.unchanged += 1,
                            Err(e) if commission::is_paid_refusal(&e) => {
                                out.skipped_paid.push(number)
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "mechanics.bulk_assigned",
                        "mechanic",
                    );
                    rec.entity_id = Some(mechanic.id);
                    rec.entity_code = Some(mechanic.code.clone());
                    rec.summary = Some(format!(
                        "{} invoice(s) to {} ({} to {}); {} paid skipped",
                        out.reassigned.len(),
                        mechanic.code,
                        from.format(),
                        to.format(),
                        out.skipped_paid.len()
                    ));
                    tx.audit().insert(&rec)?;
                    Ok(out)
                },
            )
        })
    }
}
