//! F01-FR-004 roles: list, create and edit by ticking catalogue permissions.

use crate::app::{App, Diff, idempotent};
use crate::auth::{OWNER_ROLE, require_text};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{RoleFields, RoleRow, Tx};
use sl_contract::dto::{
    Empty, PermissionDef, PermissionsCatalogueResponse, Role, RoleCodeRequest, RolesCreateRequest,
    RolesListResponse, RolesUpdateRequest,
};
use sl_contract::permissions::{self, PERMISSIONS, ROLES_EDIT, ROLES_VIEW, USERS_VIEW};
use sl_domain::code::{BusinessCode, CodeKind};
use std::collections::BTreeSet;

fn to_dto(r: &RoleRow) -> Role {
    let mut perms = r.permissions.clone();
    perms.sort();
    Role {
        id: r.id,
        code: r.code.clone(),
        name: r.name.clone(),
        is_system: r.is_system,
        permissions: perms,
        allows_pin: r.allow_pin_login,
        idle_minutes: r.idle_minutes,
        backdate_days: r.backdate_days,
        is_active: r.is_active,
        row_version: r.row_version,
    }
}

fn load_role(tx: &dyn Tx, code: &str) -> AppResult<RoleRow> {
    tx.roles()
        .by_code(code)?
        .ok_or_else(|| AppError::not_found(format!("Role {code} not found")))
}

/// Every permission must be in the catalogue; duplicates collapse.
fn validate_permissions(list: &[String]) -> AppResult<Vec<String>> {
    let mut set = BTreeSet::new();
    for p in list {
        let p = p.trim();
        if !permissions::is_known(p) {
            return Err(AppError::invalid(
                "permissions",
                "UNKNOWN_PERMISSION",
                format!("`{p}` is not in the permission catalogue"),
            ));
        }
        set.insert(p.to_string());
    }
    Ok(set.into_iter().collect())
}

/// Owner-only rights (F04-BR-003, users-and-roles §2) belong to the Owner role
/// alone. A custom role cannot hold them, whether by name or through a wildcard:
/// `items.*` covers `items.last_cost.approve`, so the wildcard is refused too.
/// Checked after [`ensure_can_grant`], so a caller who lacks the permissions
/// still gets the grant error. Called only for roles other than the Owner.
fn reject_owner_only_grants(perms: &[String]) -> AppResult<()> {
    for p in perms {
        let owner_only_name = sl_domain::auth::OWNER_ONLY_PERMISSIONS.contains(&p.as_str());
        let owner_only_wildcard =
            p.ends_with(".*") && sl_domain::auth::wildcard_covers_owner_only(p);
        if owner_only_name || owner_only_wildcard {
            return Err(AppError::invalid(
                "permissions",
                "OWNER_ONLY",
                format!("`{p}` is held by the Owner role only and cannot be given to another role"),
            ));
        }
    }
    Ok(())
}

/// A user cannot give a role a permission they do not hold themselves
/// (users-and-roles §2): otherwise `roles.edit` would be a way to the Owner's
/// rights. Holding `area.*` covers every permission under the area.
pub(crate) fn ensure_can_grant<'a>(
    actor: &crate::ctx::Actor,
    perms: impl IntoIterator<Item = &'a String>,
) -> AppResult<()> {
    for p in perms {
        if !actor.allows(p) {
            return Err(AppError::forbidden(format!(
                "You cannot grant `{p}` because you do not hold it yourself"
            )));
        }
    }
    Ok(())
}

fn validate_limits(idle: i64, backdate: i64) -> AppResult<()> {
    if !(1..=1440).contains(&idle) {
        return Err(AppError::invalid(
            "idle_minutes",
            "OUT_OF_RANGE",
            "Idle timeout must be 1 to 1440 minutes",
        ));
    }
    if !(0..=365).contains(&backdate) {
        return Err(AppError::invalid(
            "backdate_days",
            "OUT_OF_RANGE",
            "Back-dating window must be 0 to 365 days",
        ));
    }
    Ok(())
}

impl App {
    pub fn roles_list(&self, ctx: &Ctx, _req: Empty) -> AppResult<RolesListResponse> {
        self.authorize_any(ctx, &[ROLES_VIEW, USERS_VIEW])?;
        self.read(|tx| {
            Ok(RolesListResponse {
                roles: tx.roles().list()?.iter().map(to_dto).collect(),
            })
        })
    }

    pub fn roles_get(&self, ctx: &Ctx, req: RoleCodeRequest) -> AppResult<Role> {
        self.authorize_any(ctx, &[ROLES_VIEW, USERS_VIEW])?;
        let code = req.code.trim().to_uppercase();
        self.read(|tx| load_role(tx, &code).map(|r| to_dto(&r)))
    }

    pub fn roles_create(&self, ctx: &Ctx, req: RolesCreateRequest) -> AppResult<Role> {
        let actor = self.authorize(ctx, Some(ROLES_EDIT))?;
        let code = BusinessCode::parse(CodeKind::User, &req.code)
            .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("Role code: {e}")))?;
        let code = code.as_str().to_string();
        let name = require_text("name", &req.name, "Role name")?;
        let perms = validate_permissions(&req.permissions)?;
        ensure_can_grant(&actor, &perms)?;
        reject_owner_only_grants(&perms)?;
        let idle = req.idle_minutes.unwrap_or(60);
        let backdate = req.backdate_days.unwrap_or(0);
        validate_limits(idle, backdate)?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "roles_create",
                actor.user_id,
                &at,
                || {
                    if tx.roles().by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!("Role {code} already exists")));
                    }
                    let fields = RoleFields {
                        name: &name,
                        allow_pin_login: req.allows_pin.unwrap_or(true),
                        idle_minutes: idle,
                        backdate_days: backdate,
                    };
                    let id = tx.roles().insert(&code, &fields, &at, actor.user_id)?;
                    tx.roles().set_permissions(id, &perms)?;
                    let mut diff = Diff::default();
                    diff.set("name", &name);
                    diff.set("permissions", &perms);
                    let mut rec = self.audit_record(ctx, actor.user_id, "role.created", "role");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    load_role(tx, &code).map(|r| to_dto(&r))
                },
            )
        })
    }

    /// The Owner role keeps its permissions (it must always be able to manage
    /// users and roles, F01-BR-003); its name and timeouts can change.
    pub fn roles_update(&self, ctx: &Ctx, req: RolesUpdateRequest) -> AppResult<Role> {
        let actor = self.authorize(ctx, Some(ROLES_EDIT))?;
        let code = req.code.trim().to_uppercase();
        let perms = validate_permissions(&req.permissions)?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = load_role(tx, &code)?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("role"));
            }
            let mut old_perms = before.permissions.clone();
            old_perms.sort();
            if before.code == OWNER_ROLE && perms != old_perms {
                return Err(AppError::invalid(
                    "permissions",
                    "OWNER_ROLE_FIXED",
                    "The Owner role always holds every permission",
                ));
            }
            ensure_can_grant(&actor, perms.iter().filter(|p| !old_perms.contains(p)))?;
            // The Owner role keeps its own permissions (checked above: fixed set).
            if before.code != OWNER_ROLE {
                reject_owner_only_grants(&perms)?;
            }
            let name = match &req.name {
                Some(n) => require_text("name", n, "Role name")?,
                None => before.name.clone(),
            };
            let idle = req.idle_minutes.unwrap_or(before.idle_minutes);
            let backdate = req.backdate_days.unwrap_or(before.backdate_days);
            validate_limits(idle, backdate)?;
            let fields = RoleFields {
                name: &name,
                allow_pin_login: req.allows_pin.unwrap_or(before.allow_pin_login),
                idle_minutes: idle,
                backdate_days: backdate,
            };
            tx.roles().update(before.id, &fields, &at, actor.user_id)?;
            tx.roles().set_permissions(before.id, &perms)?;
            let after = load_role(tx, &code)?;

            let mut diff = Diff::default();
            diff.field("name", &before.name, &after.name);
            diff.field(
                "allows_pin",
                &before.allow_pin_login,
                &after.allow_pin_login,
            );
            diff.field("idle_minutes", &before.idle_minutes, &after.idle_minutes);
            diff.field("backdate_days", &before.backdate_days, &after.backdate_days);
            let added: Vec<&String> = perms.iter().filter(|p| !old_perms.contains(p)).collect();
            let removed: Vec<&String> = old_perms.iter().filter(|p| !perms.contains(p)).collect();
            if !added.is_empty() {
                diff.set("permissions_added", &added);
            }
            if !removed.is_empty() {
                diff.set("permissions_removed", &removed);
            }
            let mut rec = self.audit_record(ctx, actor.user_id, "role.updated", "role");
            rec.entity_id = Some(before.id);
            rec.entity_code = Some(code.clone());
            rec.diff_json = diff.to_json();
            tx.audit().insert(&rec)?;
            Ok(to_dto(&after))
        })
    }

    pub fn permissions_catalogue(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<PermissionsCatalogueResponse> {
        self.authorize_any(ctx, &[ROLES_VIEW, USERS_VIEW])?;
        Ok(PermissionsCatalogueResponse {
            permissions: PERMISSIONS.iter().map(PermissionDef::from).collect(),
        })
    }
}
