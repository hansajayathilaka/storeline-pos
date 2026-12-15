//! F01 authentication: first run, login, sessions, quick switch, approvals,
//! own secret change and Owner recovery.

use crate::app::{App, SYSTEM_USER_ID};
use crate::ctx::{Ctx, LiveSession, actor_for, role_summary};
use crate::error::{AppError, AppResult};
use crate::ports::{EndReason, NewApproval, NewUser, RoleRow, Tx, UserRow};
use crate::settings::visible_settings;
use serde_json::json;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    AppStatus, ApproveRequest, ApproveResponse, ChangeSecretRequest, Empty, LoginRequest,
    RecoverOwnerRequest, RecoverOwnerResponse, Session, SessionUser, SetupOwnerRequest,
    SetupOwnerResponse,
};
use sl_contract::permissions;
use sl_domain::auth::{LockoutPolicy, SecretError, SecretPolicy};
use sl_domain::code::{BusinessCode, CodeKind};
use sl_domain::date::Timestamp;

/// The seeded Owner role (migration 0012).
pub const OWNER_ROLE: &str = "OWNER";

/// F01-FR-007: an approval token is valid for 2 minutes.
pub const APPROVAL_MINUTES: i64 = 2;

/// Alphabet of recovery codes: no 0/O, 1/I (easy to read back from paper).
const RECOVERY_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// What a consumed approval grants (recorded on the document).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApprovalGrant {
    pub approval_id: i64,
    pub approver_id: i64,
}

pub(crate) fn secret_error(field: &str, e: SecretError) -> AppError {
    let code = match e {
        SecretError::PasswordTooShort => "PASSWORD_TOO_SHORT",
        SecretError::PinInvalidLength => "PIN_LENGTH",
        SecretError::PinNotNumeric => "PIN_NOT_NUMERIC",
        SecretError::PinEqualsUserCode => "PIN_EQUALS_CODE",
    };
    AppError::invalid(field, code, e.to_string())
}

pub(crate) fn parse_user_code(code: &str) -> AppResult<String> {
    BusinessCode::parse(CodeKind::User, code)
        .map(|c| c.as_str().to_string())
        .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("User code: {e}")))
}

pub(crate) fn require_text(field: &str, value: &str, label: &str) -> AppResult<String> {
    let v = value.trim();
    if v.is_empty() {
        Err(AppError::invalid(
            field,
            "REQUIRED",
            format!("{label} is required"),
        ))
    } else {
        Ok(v.to_string())
    }
}

fn parse_ts(s: Option<&str>) -> Option<Timestamp> {
    s.and_then(|s| Timestamp::from_iso8601(s).ok())
}

fn invalid_login() -> AppError {
    AppError::new(ErrorCode::AuthInvalid, "Wrong user code, password or PIN")
}

fn locked(until: &str) -> AppError {
    AppError::new(
        ErrorCode::AuthLocked,
        "Too many wrong attempts. The account is locked for 5 minutes",
    )
    .with_details(json!({ "locked_until": until }))
}

/// Normalise a typed recovery code: upper-case, no spaces or hyphens.
fn normalise_recovery(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

impl App {
    // ── first run ─────────────────────────────────────────────────────────────

    /// F01-AC-001: `setup_required` while no active Owner exists.
    pub fn app_status(&self, _ctx: &Ctx, _req: Empty) -> AppResult<AppStatus> {
        let (owners, schema_version) =
            self.read(|tx| Ok((tx.users().active_owner_ids()?.len(), tx.schema_version()?)))?;
        Ok(AppStatus {
            setup_required: owners == 0,
            app_version: self.app_version.clone(),
            schema_version,
        })
    }

    /// F01-FR-001 / SEC-004: create the first Owner and show a recovery code.
    pub fn auth_setup_owner(
        &self,
        ctx: &Ctx,
        req: SetupOwnerRequest,
    ) -> AppResult<SetupOwnerResponse> {
        let code = parse_user_code(&req.code)?;
        let full_name = require_text("full_name", &req.full_name, "Name")?;
        SecretPolicy::validate_password(&req.password).map_err(|e| secret_error("password", e))?;
        SecretPolicy::validate_pin(&req.pin, &code).map_err(|e| secret_error("pin", e))?;
        if !self.app_status(ctx, Empty {})?.setup_required {
            return Err(AppError::conflict("The Owner account already exists"));
        }

        let password_hash = self.hasher.hash(&req.password)?;
        let pin_hash = self.hasher.hash(&req.pin)?;
        let recovery_code = self.new_recovery_code()?;
        let recovery_hash = self.hasher.hash(&normalise_recovery(&recovery_code))?;
        let at = self.now_iso();

        let (user, roles, token, session_id) = self.write(|tx| {
            if !tx.users().active_owner_ids()?.is_empty() {
                return Err(AppError::conflict("The Owner account already exists"));
            }
            if tx.users().find_by_code(&code)?.is_some() {
                return Err(AppError::conflict(format!(
                    "User code {code} is already used"
                )));
            }
            let owner_role = tx
                .roles()
                .by_code(OWNER_ROLE)?
                .ok_or_else(|| AppError::internal("the OWNER role is missing"))?;
            let id = tx.users().insert(&NewUser {
                code: &code,
                full_name: &full_name,
                password_hash: Some(&password_hash),
                pin_hash: Some(&pin_hash),
                default_printer_profile_id: None,
                at: &at,
                by: SYSTEM_USER_ID,
            })?;
            tx.users().set_roles(id, &[owner_role.id])?;
            tx.recovery().mark_all_used(&at)?;
            tx.recovery().insert(&recovery_hash, &at)?;
            let mut rec = self.audit_record(ctx, id, "auth.setup_owner", "user");
            rec.entity_id = Some(id);
            rec.entity_code = Some(code.clone());
            rec.summary = Some(format!("Owner account {code} created"));
            tx.audit().insert(&rec)?;
            let user = tx
                .users()
                .get(id)?
                .ok_or_else(|| AppError::internal("new user vanished"))?;
            let roles = tx.roles().for_user(id)?;
            let (token, session_id) = self.open_session(tx, ctx, &user)?;
            Ok((user, roles, token, session_id))
        })?;
        self.remember_session(&token, session_id, user.id);
        let session = self.session_view(&token, &user, &roles)?;
        Ok(SetupOwnerResponse {
            recovery_code,
            session,
        })
    }

    // ── login / logout / session ──────────────────────────────────────────────

    /// F01-FR-002, SEC-001, SEC-003.
    pub fn auth_login(&self, ctx: &Ctx, req: LoginRequest) -> AppResult<Session> {
        let (user, roles) = self.verify_login(ctx, &req.user_code, &req.secret, "auth.login")?;
        let at = self.now_iso();
        let (token, session_id) = self.write(|tx| {
            tx.users().record_login(user.id, &at)?;
            let (token, session_id) = self.open_session(tx, ctx, &user)?;
            let mut rec = self.audit_record(ctx, user.id, "auth.login", "session");
            rec.entity_id = Some(session_id);
            rec.entity_code = Some(user.code.clone());
            tx.audit().insert(&rec)?;
            Ok((token, session_id))
        })?;
        self.remember_session(&token, session_id, user.id);
        self.session_view(&token, &user, &roles)
    }

    /// F01-FR-006 quick switch: another user logs in on the locked screen; the
    /// current session ends with `SWITCH` only when the new login succeeds.
    pub fn auth_switch_user(&self, ctx: &Ctx, req: LoginRequest) -> AppResult<Session> {
        let current = self.authorize(ctx, None)?;
        let session = self.auth_login(ctx, req)?;
        if let Some(token) = ctx.token.as_deref()
            && let Some(live) = self.sessions.get(token)
        {
            self.end_session(token, &live, EndReason::Switch)?;
            let at = self.now_iso();
            self.write(|tx| {
                let mut rec = self.audit_record(ctx, current.user_id, "auth.switch", "session");
                rec.entity_id = Some(current.session_id);
                rec.summary = Some(format!("Switched to {}", session.user.code));
                rec.at = at.clone();
                tx.audit().insert(&rec).map(|_| ())
            })?;
        }
        Ok(session)
    }

    pub fn auth_logout(&self, ctx: &Ctx, _req: Empty) -> AppResult<Empty> {
        let actor = self.authorize(ctx, None)?;
        if let Some(token) = ctx.token.as_deref()
            && let Some(live) = self.sessions.remove(token)
        {
            let at = self.now_iso();
            self.write(|tx| {
                tx.sessions().end(live.session_id, &at, EndReason::Logout)?;
                let mut rec = self.audit_record(ctx, actor.user_id, "auth.logout", "session");
                rec.entity_id = Some(live.session_id);
                rec.entity_code = Some(actor.code.clone());
                tx.audit().insert(&rec).map(|_| ())
            })?;
        }
        Ok(Empty {})
    }

    /// The current session (after a reload of the UI).
    pub fn auth_session(&self, ctx: &Ctx, _req: Empty) -> AppResult<Session> {
        let actor = self.authorize(ctx, None)?;
        let (user, roles) = self.read(|tx| {
            let user = tx
                .users()
                .get(actor.user_id)?
                .ok_or_else(|| AppError::auth_required("Please log in"))?;
            Ok((user, tx.roles().for_user(actor.user_id)?))
        })?;
        let token = ctx.token.clone().unwrap_or_default();
        self.session_view(&token, &user, &roles)
    }

    // ── approvals ─────────────────────────────────────────────────────────────

    /// F01-FR-007 / SEC-007: a holder of `action` approves it with code +
    /// PIN/password + reason. Returns a single-use token valid for 2 minutes.
    pub fn auth_approve(&self, ctx: &Ctx, req: ApproveRequest) -> AppResult<ApproveResponse> {
        let actor = self.authorize(ctx, None)?;
        let action = req.action.trim().to_string();
        if !permissions::is_known(&action) || action.ends_with(".*") {
            return Err(AppError::invalid(
                "action",
                "UNKNOWN_ACTION",
                format!("`{action}` is not an action that can be approved"),
            ));
        }
        let reason = require_text("reason", &req.reason, "A reason")?;
        let (approver, roles) =
            self.verify_login(ctx, &req.approver_code, &req.secret, "auth.approve")?;
        if approver.id == actor.user_id {
            return Err(AppError::forbidden(
                "You cannot approve your own request. Ask another supervisor",
            ));
        }
        let (bound_type, bound_id) = match (req.entity_type.as_deref(), req.entity_id) {
            (Some(t), Some(id)) if !t.trim().is_empty() => (Some(t.trim().to_string()), Some(id)),
            (None, None) => (None, None),
            _ => {
                return Err(AppError::invalid(
                    "entity_id",
                    "REQUIRED",
                    "Give both the entity type and its id, or neither",
                ));
            }
        };
        if action == permissions::ITEMS_LAST_COST_APPROVE && bound_id.is_none() {
            return Err(AppError::invalid(
                "entity_id",
                "REQUIRED",
                "A last-cost approval is for one item",
            ));
        }
        let (_, approver_perms, _) = role_summary(&roles);
        if !approver_perms.allows(&action) {
            return Err(AppError::forbidden(format!(
                "{} cannot approve `{action}`",
                approver.full_name
            )));
        }

        let token = self.random_hex(32)?;
        let now = self.clock.now();
        let created_at = now.to_iso8601();
        let expires_at = now.plus_minutes(APPROVAL_MINUTES).to_iso8601();
        self.write(|tx| {
            Self::clear_failures_on_success(tx, approver.id)?;
            let id = tx.approvals().insert(&NewApproval {
                token: &token,
                action: &action,
                approver_id: approver.id,
                requested_by: actor.user_id,
                reason: &reason,
                created_at: &created_at,
                expires_at: &expires_at,
                bound_type: bound_type.as_deref(),
                bound_id,
            })?;
            let mut rec = self.audit_record(ctx, actor.user_id, "auth.approved", "approval");
            rec.approver_id = Some(approver.id);
            rec.entity_id = Some(id);
            rec.entity_code = Some(action.clone());
            rec.summary = Some(reason.clone());
            tx.audit().insert(&rec).map(|_| ())
        })?;
        Ok(ApproveResponse {
            approval_token: token,
            approver_name: approver.full_name,
            expires_at,
        })
    }

    /// Use an approval token inside the transaction of the approved action.
    /// Fails with `APPROVAL_REQUIRED` when the token is unknown, already used,
    /// expired, for another action, requested by another user, or bound to a
    /// different entity than `source` (F01-FR-007).
    pub fn approval_consume(
        &self,
        tx: &dyn Tx,
        token: &str,
        action: &str,
        requested_by: i64,
        source: Option<(&str, i64)>,
    ) -> AppResult<ApprovalGrant> {
        let refused = || {
            AppError::new(
                ErrorCode::ApprovalRequired,
                "A valid supervisor approval is required",
            )
        };
        let row = tx.approvals().find_by_token(token)?.ok_or_else(refused)?;
        let now = self.clock.now();
        let expired = parse_ts(Some(&row.expires_at)).is_none_or(|exp| now >= exp);
        if row.used_at.is_some()
            || expired
            || row.action != action
            || row.requested_by != requested_by
        {
            return Err(refused());
        }
        if row.bound_type.is_some() || row.bound_id.is_some() {
            let same = source.is_some_and(|(t, id)| {
                row.bound_type.as_deref() == Some(t) && row.bound_id == Some(id)
            });
            if !same {
                return Err(refused());
            }
        }
        let at = now.to_iso8601();
        if !tx
            .approvals()
            .mark_used(row.id, &at, source.map(|s| s.0), source.map(|s| s.1))?
        {
            return Err(refused());
        }
        Ok(ApprovalGrant {
            approval_id: row.id,
            approver_id: row.approver_id,
        })
    }

    // ── own secrets and recovery ──────────────────────────────────────────────

    /// F01-FR-005: change my password and/or PIN.
    pub fn auth_change_secret(&self, ctx: &Ctx, req: ChangeSecretRequest) -> AppResult<Empty> {
        let actor = self.authorize(ctx, None)?;
        if req.new_password.is_none() && req.new_pin.is_none() {
            return Err(AppError::invalid(
                "new_password",
                "REQUIRED",
                "Enter a new password or PIN",
            ));
        }
        if let Some(p) = &req.new_password {
            SecretPolicy::validate_password(p).map_err(|e| secret_error("new_password", e))?;
        }
        if let Some(p) = &req.new_pin {
            SecretPolicy::validate_pin(p, &actor.code).map_err(|e| secret_error("new_pin", e))?;
        }
        let user = self
            .read(|tx| tx.users().get(actor.user_id))?
            .ok_or_else(|| AppError::auth_required("Please log in"))?;
        let ok = user
            .password_hash
            .as_deref()
            .is_some_and(|h| self.hasher.verify(&req.current_password, h));
        // A wrong current password counts towards the lockout (SEC-003).
        if let Some(refused) = self.settle_attempt(ctx, &user, ok, "auth.change_secret_failed")? {
            return Err(if refused.code == ErrorCode::AuthLocked {
                refused
            } else {
                AppError::new(ErrorCode::AuthInvalid, "The current password is wrong")
            });
        }
        let password_hash = req
            .new_password
            .as_deref()
            .map(|p| self.hasher.hash(p))
            .transpose()?;
        let pin_hash = req
            .new_pin
            .as_deref()
            .map(|p| self.hasher.hash(p))
            .transpose()?;
        let at = self.now_iso();
        self.write(|tx| {
            Self::clear_failures_on_success(tx, actor.user_id)?;
            if let Some(h) = &password_hash {
                tx.users()
                    .set_password_hash(actor.user_id, h, &at, actor.user_id)?;
            }
            if let Some(h) = &pin_hash {
                tx.users()
                    .set_pin_hash(actor.user_id, Some(h), &at, actor.user_id)?;
            }
            let mut rec = self.audit_record(ctx, actor.user_id, "auth.secret_changed", "user");
            rec.entity_id = Some(actor.user_id);
            rec.entity_code = Some(actor.code.clone());
            rec.summary = Some(
                match (password_hash.is_some(), pin_hash.is_some()) {
                    (true, true) => "Password and PIN changed",
                    (true, false) => "Password changed",
                    _ => "PIN changed",
                }
                .to_string(),
            );
            tx.audit().insert(&rec).map(|_| ())
        })?;
        Ok(Empty {})
    }

    /// F01-FR-010: reset the Owner password with the recovery code; a new
    /// code replaces it. Failures count towards the lockout (SEC-003).
    pub fn auth_recover_owner(
        &self,
        ctx: &Ctx,
        req: RecoverOwnerRequest,
    ) -> AppResult<RecoverOwnerResponse> {
        SecretPolicy::validate_password(&req.new_password)
            .map_err(|e| secret_error("new_password", e))?;
        let code = req.user_code.trim().to_uppercase();
        let (user, owner_ids, stored) = self.read(|tx| {
            Ok((
                tx.users().find_by_code(&code)?,
                tx.users().active_owner_ids()?,
                tx.recovery().latest_unused()?,
            ))
        })?;
        let Some(user) = user.filter(|u| owner_ids.contains(&u.id)) else {
            return Err(invalid_login());
        };
        let now = self.clock.now();
        if let Some(until) = user.locked_until.as_deref()
            && LockoutPolicy::is_locked(parse_ts(Some(until)), now)
        {
            return Err(locked(until));
        }
        let typed = normalise_recovery(&req.recovery_code);
        let matched = stored
            .as_ref()
            .is_some_and(|(_, hash)| self.hasher.verify(&typed, hash));
        if let Some(refused) = self.settle_attempt(ctx, &user, matched, "auth.recovery_failed")? {
            return Err(refused);
        }
        let stored_id = stored.as_ref().map(|(id, _)| *id);

        let password_hash = self.hasher.hash(&req.new_password)?;
        let new_code = self.new_recovery_code()?;
        let new_hash = self.hasher.hash(&normalise_recovery(&new_code))?;
        let at = now.to_iso8601();
        self.write(|tx| {
            // The code the caller proved must still be the live one.
            if tx.recovery().latest_unused()?.map(|(id, _)| id) != stored_id {
                return Err(invalid_login());
            }
            tx.users()
                .set_password_hash(user.id, &password_hash, &at, user.id)?;
            tx.users().set_lock_state(user.id, 0, None)?;
            // A reset password ends every session of the Owner.
            self.end_user_sessions(tx, user.id)?;
            tx.recovery().mark_all_used(&at)?;
            tx.recovery().insert(&new_hash, &at)?;
            let mut rec = self.audit_record(ctx, user.id, "auth.owner_recovered", "user");
            rec.entity_id = Some(user.id);
            rec.entity_code = Some(user.code.clone());
            rec.summary = Some("Owner password reset with the recovery code".to_string());
            tx.audit().insert(&rec).map(|_| ())
        })?;
        Ok(RecoverOwnerResponse {
            recovery_code: new_code,
        })
    }

    // ── helpers ───────────────────────────────────────────────────────────────

    /// Check code + secret with the lockout policy. A wrong secret counts a
    /// failure (and locks at 5); every failure is audited. Argon2 runs outside
    /// the write transaction; the lock state is then re-read and updated inside
    /// one `BEGIN IMMEDIATE`, so parallel attempts cannot all see the same
    /// counter ([`App::settle_attempt`]).
    fn verify_login(
        &self,
        ctx: &Ctx,
        user_code: &str,
        secret: &str,
        action: &str,
    ) -> AppResult<(UserRow, Vec<RoleRow>)> {
        let code = user_code.trim().to_uppercase();
        let (user, roles) = self.read(|tx| {
            let user = tx.users().find_by_code(&code)?;
            let roles = match &user {
                Some(u) => tx.roles().for_user(u.id)?,
                None => Vec::new(),
            };
            Ok((user, roles))
        })?;
        let Some(user) = user.filter(|u| u.is_active && !u.is_system) else {
            // Same Argon2 work as a real user, so timing does not reveal
            // whether the code exists.
            self.dummy_verify(secret)?;
            let at = self.now_iso();
            self.write(|tx| {
                let mut rec =
                    self.audit_record(ctx, SYSTEM_USER_ID, &format!("{action}_failed"), "user");
                rec.at = at.clone();
                rec.entity_code = Some(code.chars().take(20).collect());
                rec.summary = Some("Unknown or inactive user code".to_string());
                tx.audit().insert(&rec).map(|_| ())
            })?;
            return Err(invalid_login());
        };

        let now = self.clock.now();
        if let Some(until) = user.locked_until.as_deref()
            && LockoutPolicy::is_locked(parse_ts(Some(until)), now)
        {
            return Err(locked(until));
        }

        let pin_allowed = roles.iter().any(|r| r.allow_pin_login);
        let ok = user
            .password_hash
            .as_deref()
            .is_some_and(|h| self.hasher.verify(secret, h))
            || (pin_allowed
                && user
                    .pin_hash
                    .as_deref()
                    .is_some_and(|h| self.hasher.verify(secret, h)));
        if let Some(refused) = self.settle_attempt(ctx, &user, ok, &format!("{action}_failed"))? {
            return Err(refused);
        }
        if roles.is_empty() {
            return Err(AppError::forbidden("This user has no active role"));
        }
        Ok((user, roles))
    }

    /// A correct secret clears earlier wrong-secret failures (SEC-003), as a
    /// successful login does in `record_login`. Approvals and secret changes do
    /// the same, inside the caller's write transaction, so a supervisor who
    /// mistyped twice before a good approval is not one failure away from a lock.
    fn clear_failures_on_success(tx: &dyn Tx, user_id: i64) -> AppResult<()> {
        let fresh = tx.users().get(user_id)?.ok_or_else(invalid_login)?;
        if fresh.failed_attempts > 0 {
            tx.users().set_lock_state(user_id, 0, None)?;
        }
        Ok(())
    }

    /// Run one Argon2 verification against a throw-away hash.
    fn dummy_verify(&self, secret: &str) -> AppResult<()> {
        if self.dummy_hash.get().is_none() {
            let h = self.hasher.hash("storeline-timing-dummy")?;
            let _ = self.dummy_hash.set(h);
        }
        if let Some(h) = self.dummy_hash.get() {
            let _ = self.hasher.verify(secret, h);
        }
        Ok(())
    }

    /// Decide one login-like attempt inside a single write transaction: re-read
    /// the user's lock state, refuse when locked (even for a correct secret),
    /// and for a wrong secret count the failure (SEC-003). Returns the error to
    /// show, or `None` when the attempt may proceed.
    pub(crate) fn settle_attempt(
        &self,
        ctx: &Ctx,
        user: &UserRow,
        secret_ok: bool,
        fail_action: &str,
    ) -> AppResult<Option<AppError>> {
        self.write(|tx| {
            let fresh = tx.users().get(user.id)?.ok_or_else(invalid_login)?;
            let now = self.clock.now();
            if let Some(until) = fresh.locked_until.as_deref()
                && LockoutPolicy::is_locked(parse_ts(Some(until)), now)
            {
                return Ok(Some(locked(until)));
            }
            if secret_ok {
                return Ok(None);
            }
            let current = LockoutPolicy::effective_failed_attempts(
                now,
                u32::try_from(fresh.failed_attempts).unwrap_or(u32::MAX),
                parse_ts(fresh.locked_until.as_deref()),
            );
            let (count, lock) = LockoutPolicy::record_failure(now, current);
            let until = lock.map(Timestamp::to_iso8601);
            let at = now.to_iso8601();
            tx.users()
                .set_lock_state(user.id, i64::from(count), until.as_deref())?;
            let mut rec = self.audit_record(ctx, user.id, fail_action, "user");
            rec.at = at.clone();
            rec.entity_id = Some(user.id);
            rec.entity_code = Some(user.code.clone());
            rec.summary = Some(format!("Failed attempt {count}"));
            tx.audit().insert(&rec)?;
            if let Some(until) = &until {
                let mut rec = self.audit_record(ctx, user.id, "auth.locked", "user");
                rec.at = at.clone();
                rec.entity_id = Some(user.id);
                rec.entity_code = Some(user.code.clone());
                rec.summary = Some(format!("Locked until {until}"));
                tx.audit().insert(&rec)?;
            }
            Ok(Some(match until {
                Some(until) => locked(&until),
                None => invalid_login(),
            }))
        })
    }

    /// Insert the `sessions` row; the caller adds the live session after commit.
    fn open_session(&self, tx: &dyn Tx, ctx: &Ctx, user: &UserRow) -> AppResult<(String, i64)> {
        let token = self.random_hex(32)?;
        let at = self.now_iso();
        let id = tx
            .sessions()
            .insert(&token, user.id, ctx.client.as_deref(), &at)?;
        Ok((token, id))
    }

    fn remember_session(&self, token: &str, session_id: i64, user_id: i64) {
        let now = self.clock.now();
        self.sessions.insert(
            token.to_string(),
            LiveSession {
                session_id,
                user_id,
                last_seen: now,
                persisted: now,
            },
        );
    }

    fn session_view(&self, token: &str, user: &UserRow, roles: &[RoleRow]) -> AppResult<Session> {
        let actor = actor_for(user, roles, 0);
        let overrides = self.read(|tx| tx.settings().overrides())?;
        let settings = visible_settings(&overrides, &actor)
            .into_iter()
            .map(|d| (d.key, d.value))
            .collect();
        let mut permissions: Vec<String> = actor.permissions.iter().map(str::to_string).collect();
        permissions.sort();
        Ok(Session {
            token: token.to_string(),
            user: SessionUser {
                id: user.id,
                code: user.code.clone(),
                full_name: user.full_name.clone(),
                roles: actor.roles.clone(),
            },
            permissions,
            business_date: self.clock.business_date().format(),
            idle_minutes: actor.idle_minutes,
            settings,
        })
    }

    /// 16 characters from a 32-letter alphabet (80 bits), shown as 4 groups.
    fn new_recovery_code(&self) -> AppResult<String> {
        let bytes = self.ids.random_bytes(16)?;
        let chars: Vec<char> = bytes
            .iter()
            .map(|b| char::from(RECOVERY_ALPHABET[usize::from(b % 32)]))
            .collect();
        Ok(chars
            .chunks(4)
            .map(|c| c.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("-"))
    }
}
