//! F15 mechanic master: search, get, create, update, deactivate and card.
//! Attributed sales and commission figures are `0` until M4.

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{MechanicPatch, MechanicRow};
use sl_contract::dto::{
    Mechanic, MechanicCard, MechanicCreateRequest, MechanicIdRequest, MechanicSearchRequest,
    MechanicSearchResponse, MechanicUpdateRequest,
};
use sl_contract::permissions::MECHANICS_MANAGE;
use sl_domain::code::{BusinessCode, CodeKind};

const SEARCH_LIMIT: usize = 50;

fn to_dto(m: &MechanicRow) -> Mechanic {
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
                    if tx.mechanics().find_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "Mechanic code {code} is already used"
                        )));
                    }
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
            diff.field("mobile", &before.mobile, &after.mobile);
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
        let row = self
            .read(|tx| tx.mechanics().get(req.id))?
            .ok_or_else(|| AppError::not_found("Mechanic not found"))?;
        Ok(MechanicCard {
            mechanic: to_dto(&row),
            attributed_sales: 0,
            commission_earned: 0,
            commission_paid: 0,
            balance_due: 0,
        })
    }
}
