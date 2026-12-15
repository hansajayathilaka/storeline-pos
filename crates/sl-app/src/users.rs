//! F01-FR-003 user maintenance (Owner): create, edit, deactivate, unlock,
//! reset secrets. F01-BR-003: at least one active Owner always remains.

use crate::app::{App, Diff, idempotent};
use crate::auth::{OWNER_ROLE, parse_user_code, require_text, secret_error};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{NewUser, RoleRow, Tx, UserRow};
use sl_contract::ErrorCode;
use sl_contract::dto::{
    Empty, User, UserIdRequest, UsersCreateRequest, UsersListRequest, UsersListResponse,
    UsersResetSecretRequest, UsersUpdateRequest,
};
use sl_contract::permissions::{USERS_EDIT, USERS_VIEW};
use sl_domain::auth::{OwnerGuard, SecretPolicy};

fn last_owner() -> AppError {
    AppError::new(
        ErrorCode::LastOwner,
        "At least one active user must hold the Owner role",
    )
}

/// F01-BR-003: refuse a change that removes the last active Owner.
pub(crate) fn guard_last_owner(
    tx: &dyn Tx,
    user_id: i64,
    keeps_owner: bool,
    stays_active: bool,
) -> AppResult<()> {
    let owners = tx.users().active_owner_ids()?;
    let is_owner = owners.contains(&user_id);
    if is_owner && !(keeps_owner && stays_active) {
        OwnerGuard::ensure_not_last_owner(true, owners.len()).map_err(|_| last_owner())?;
    }
    Ok(())
}

fn to_dto(user: &UserRow, role_codes: Vec<String>) -> User {
    User {
        id: user.id,
        code: user.code.clone(),
        full_name: user.full_name.clone(),
        role_codes,
        is_active: user.is_active,
        has_pin: user.pin_hash.is_some(),
        locked_until: user.locked_until.clone(),
        last_login_at: user.last_login_at.clone(),
        default_printer_profile_id: user.default_printer_profile_id,
        row_version: user.row_version,
    }
}

pub(crate) fn load_user(tx: &dyn Tx, id: i64) -> AppResult<User> {
    let user = tx
        .users()
        .get(id)?
        .filter(|u| !u.is_system)
        .ok_or_else(|| AppError::not_found(format!("User {id} not found")))?;
    let codes = tx.users().role_codes(id)?;
    Ok(to_dto(&user, codes))
}

/// Resolve role codes to active roles; unknown or inactive codes are refused.
fn resolve_roles(tx: &dyn Tx, codes: &[String]) -> AppResult<Vec<RoleRow>> {
    if codes.is_empty() {
        return Err(AppError::invalid(
            "role_codes",
            "REQUIRED",
            "Give the user at least one role",
        ));
    }
    let mut roles = Vec::new();
    for code in codes {
        let code = code.trim().to_uppercase();
        match tx.roles().by_code(&code)? {
            Some(r) if r.is_active => {
                if !roles.iter().any(|x: &RoleRow| x.id == r.id) {
                    roles.push(r);
                }
            }
            _ => {
                return Err(AppError::invalid(
                    "role_codes",
                    "UNKNOWN_ROLE",
                    format!("Role {code} does not exist or is inactive"),
                ));
            }
        }
    }
    Ok(roles)
}

fn is_owner(actor: &crate::ctx::Actor) -> bool {
    actor.roles.iter().any(|r| r == OWNER_ROLE)
}

/// Only an Owner may hand out the Owner role, or change an Owner's account
/// (an Owner's password reset by a lesser user would be a take-over).
fn require_owner_for(actor: &crate::ctx::Actor, owner_involved: bool) -> AppResult<()> {
    if owner_involved && !is_owner(actor) {
        return Err(AppError::forbidden(
            "Only an Owner can assign the Owner role or change an Owner account",
        ));
    }
    Ok(())
}

/// Roles newly given to a user must not carry permissions the actor lacks.
fn ensure_can_assign(
    actor: &crate::ctx::Actor,
    roles: &[RoleRow],
    already: &[String],
) -> AppResult<()> {
    for r in roles.iter().filter(|r| !already.contains(&r.code)) {
        crate::roles::ensure_can_grant(actor, &r.permissions)?;
    }
    Ok(())
}

impl App {
    pub fn users_list(&self, ctx: &Ctx, req: UsersListRequest) -> AppResult<UsersListResponse> {
        self.authorize(ctx, Some(USERS_VIEW))?;
        self.read(|tx| {
            let rows = tx.users().list(req.include_inactive.unwrap_or(true))?;
            let users = rows
                .iter()
                .map(|u| Ok(to_dto(u, tx.users().role_codes(u.id)?)))
                .collect::<AppResult<Vec<_>>>()?;
            Ok(UsersListResponse { users })
        })
    }

    pub fn users_get(&self, ctx: &Ctx, req: UserIdRequest) -> AppResult<User> {
        self.authorize(ctx, Some(USERS_VIEW))?;
        self.read(|tx| load_user(tx, req.id))
    }

    pub fn users_create(&self, ctx: &Ctx, req: UsersCreateRequest) -> AppResult<User> {
        let actor = self.authorize(ctx, Some(USERS_EDIT))?;
        let code = parse_user_code(&req.code)?;
        let full_name = require_text("full_name", &req.full_name, "Name")?;
        SecretPolicy::validate_password(&req.password).map_err(|e| secret_error("password", e))?;
        if let Some(pin) = &req.pin {
            SecretPolicy::validate_pin(pin, &code).map_err(|e| secret_error("pin", e))?;
        }
        let password_hash = self.hasher.hash(&req.password)?;
        let pin_hash = req
            .pin
            .as_deref()
            .map(|p| self.hasher.hash(p))
            .transpose()?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "users_create",
                actor.user_id,
                &at,
                || {
                    if tx.users().find_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "User code {code} is already used"
                        )));
                    }
                    let roles = resolve_roles(tx, &req.role_codes)?;
                    require_owner_for(&actor, roles.iter().any(|r| r.code == OWNER_ROLE))?;
                    ensure_can_assign(&actor, &roles, &[])?;
                    let id = tx.users().insert(&NewUser {
                        code: &code,
                        full_name: &full_name,
                        password_hash: Some(&password_hash),
                        pin_hash: pin_hash.as_deref(),
                        default_printer_profile_id: req.default_printer_profile_id,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let role_ids: Vec<i64> = roles.iter().map(|r| r.id).collect();
                    tx.users().set_roles(id, &role_ids)?;
                    let mut diff = Diff::default();
                    diff.set("code", &code);
                    diff.set("full_name", &full_name);
                    diff.set(
                        "role_codes",
                        &roles.iter().map(|r| r.code.as_str()).collect::<Vec<_>>(),
                    );
                    let mut rec = self.audit_record(ctx, actor.user_id, "user.created", "user");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    load_user(tx, id)
                },
            )
        })
    }

    pub fn users_update(&self, ctx: &Ctx, req: UsersUpdateRequest) -> AppResult<User> {
        let actor = self.authorize(ctx, Some(USERS_EDIT))?;
        let full_name = require_text("full_name", &req.full_name, "Name")?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = load_user(tx, req.id)?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("user"));
            }
            let roles = resolve_roles(tx, &req.role_codes)?;
            require_owner_for(
                &actor,
                before.role_codes.iter().any(|r| r == OWNER_ROLE)
                    || roles.iter().any(|r| r.code == OWNER_ROLE),
            )?;
            ensure_can_assign(&actor, &roles, &before.role_codes)?;
            let is_active = req.is_active.unwrap_or(before.is_active);
            let keeps_owner = roles.iter().any(|r| r.code == OWNER_ROLE);
            guard_last_owner(tx, req.id, keeps_owner, is_active)?;
            let printer = req
                .default_printer_profile_id
                .or(before.default_printer_profile_id);
            tx.users().update_profile(
                req.id,
                &full_name,
                is_active,
                printer,
                &at,
                actor.user_id,
            )?;
            let role_ids: Vec<i64> = roles.iter().map(|r| r.id).collect();
            tx.users().set_roles(req.id, &role_ids)?;
            let after = load_user(tx, req.id)?;

            let mut diff = Diff::default();
            diff.field("full_name", &before.full_name, &after.full_name);
            diff.field("role_codes", &before.role_codes, &after.role_codes);
            diff.field("is_active", &before.is_active, &after.is_active);
            diff.field(
                "default_printer_profile_id",
                &before.default_printer_profile_id,
                &after.default_printer_profile_id,
            );
            let mut rec = self.audit_record(ctx, actor.user_id, "user.updated", "user");
            rec.entity_id = Some(req.id);
            rec.entity_code = Some(after.code.clone());
            rec.diff_json = diff.to_json();
            tx.audit().insert(&rec)?;
            if !after.is_active {
                self.end_user_sessions(tx, req.id)?;
            }
            Ok(after)
        })
    }

    /// F01-FR-003: users are deactivated, never deleted.
    pub fn users_deactivate(&self, ctx: &Ctx, req: UserIdRequest) -> AppResult<User> {
        let actor = self.authorize(ctx, Some(USERS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = load_user(tx, req.id)?;
            require_owner_for(&actor, before.role_codes.iter().any(|r| r == OWNER_ROLE))?;
            guard_last_owner(tx, req.id, true, false)?;
            if before.is_active {
                tx.users().update_profile(
                    req.id,
                    &before.full_name,
                    false,
                    before.default_printer_profile_id,
                    &at,
                    actor.user_id,
                )?;
                let mut diff = Diff::default();
                diff.field("is_active", &true, &false);
                let mut rec = self.audit_record(ctx, actor.user_id, "user.deactivated", "user");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(before.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            self.end_user_sessions(tx, req.id)?;
            load_user(tx, req.id)
        })
    }

    /// SEC-003: the Owner can unlock an account before the 5 minutes pass.
    pub fn users_unlock(&self, ctx: &Ctx, req: UserIdRequest) -> AppResult<User> {
        let actor = self.authorize(ctx, Some(USERS_EDIT))?;
        self.write(|tx| {
            let before = load_user(tx, req.id)?;
            require_owner_for(&actor, before.role_codes.iter().any(|r| r == OWNER_ROLE))?;
            tx.users().set_lock_state(req.id, 0, None)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "user.unlocked", "user");
            rec.entity_id = Some(req.id);
            rec.entity_code = Some(before.code.clone());
            tx.audit().insert(&rec)?;
            load_user(tx, req.id)
        })
    }

    /// The Owner sets a new password and/or PIN; the user's sessions end.
    pub fn users_reset_secret(&self, ctx: &Ctx, req: UsersResetSecretRequest) -> AppResult<Empty> {
        let actor = self.authorize(ctx, Some(USERS_EDIT))?;
        if req.password.is_none() && req.pin.is_none() {
            return Err(AppError::invalid(
                "password",
                "REQUIRED",
                "Enter a new password or PIN",
            ));
        }
        let user = self.read(|tx| load_user(tx, req.id))?;
        require_owner_for(&actor, user.role_codes.iter().any(|r| r == OWNER_ROLE))?;
        if let Some(p) = &req.password {
            SecretPolicy::validate_password(p).map_err(|e| secret_error("password", e))?;
        }
        if let Some(p) = &req.pin {
            SecretPolicy::validate_pin(p, &user.code).map_err(|e| secret_error("pin", e))?;
        }
        let password_hash = req
            .password
            .as_deref()
            .map(|p| self.hasher.hash(p))
            .transpose()?;
        let pin_hash = req
            .pin
            .as_deref()
            .map(|p| self.hasher.hash(p))
            .transpose()?;
        let at = self.now_iso();
        self.write(|tx| {
            if let Some(h) = &password_hash {
                tx.users()
                    .set_password_hash(req.id, h, &at, actor.user_id)?;
            }
            if let Some(h) = &pin_hash {
                tx.users()
                    .set_pin_hash(req.id, Some(h), &at, actor.user_id)?;
            }
            tx.users().set_lock_state(req.id, 0, None)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "user.secret_reset", "user");
            rec.entity_id = Some(req.id);
            rec.entity_code = Some(user.code.clone());
            rec.summary = Some(
                match (password_hash.is_some(), pin_hash.is_some()) {
                    (true, true) => "Password and PIN reset",
                    (true, false) => "Password reset",
                    _ => "PIN reset",
                }
                .to_string(),
            );
            tx.audit().insert(&rec)?;
            if req.id != actor.user_id {
                self.end_user_sessions(tx, req.id)?;
            }
            Ok(Empty {})
        })
    }
}
