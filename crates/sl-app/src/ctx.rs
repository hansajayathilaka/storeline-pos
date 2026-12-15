//! Request context, the acting user and authorisation (SEC-006).
//!
//! Live sessions are kept in memory (token → session); the `sessions` table
//! keeps the history (backend plan D-6). Every service method first calls
//! [`App::authorize`], which resolves the token, applies the idle timeout
//! (SEC-005), reloads the user's roles and checks the permission.

use crate::app::App;
use crate::error::{AppError, AppResult};
use crate::ports::{EndReason, RoleRow, UserRow};
use parking_lot::Mutex;
use sl_contract::ErrorCode;
use sl_domain::auth::PermissionSet;
use sl_domain::date::Timestamp;
use std::collections::HashMap;

/// What the adapter knows about the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ctx {
    /// Session token (`Authorization: Bearer …` over HTTP).
    pub token: Option<String>,
    /// PC name or client label, recorded in the audit trail.
    pub client: Option<String>,
}

impl Ctx {
    #[must_use]
    pub fn anonymous() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_token(token: impl Into<String>) -> Self {
        Self {
            token: Some(token.into()),
            client: None,
        }
    }
}

/// The logged-in user behind a request.
#[derive(Debug, Clone)]
pub struct Actor {
    pub user_id: i64,
    pub code: String,
    pub full_name: String,
    pub session_id: i64,
    pub roles: Vec<String>,
    pub permissions: PermissionSet,
    pub idle_minutes: i64,
}

impl Actor {
    #[must_use]
    pub fn allows(&self, permission: &str) -> bool {
        self.permissions.allows(permission)
    }

    pub fn require(&self, permission: &str) -> AppResult<()> {
        if self.allows(permission) {
            Ok(())
        } else {
            Err(AppError::forbidden(format!(
                "You do not have the permission `{permission}`"
            )))
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct LiveSession {
    pub session_id: i64,
    pub user_id: i64,
    pub last_seen: Timestamp,
    /// When `sessions.last_seen_at` was last written (throttled to 1/min).
    pub persisted: Timestamp,
}

#[derive(Debug, Default)]
pub(crate) struct SessionStore {
    live: Mutex<HashMap<String, LiveSession>>,
}

impl SessionStore {
    pub(crate) fn insert(&self, token: String, session: LiveSession) {
        self.live.lock().insert(token, session);
    }

    pub(crate) fn get(&self, token: &str) -> Option<LiveSession> {
        self.live.lock().get(token).cloned()
    }

    pub(crate) fn remove(&self, token: &str) -> Option<LiveSession> {
        self.live.lock().remove(token)
    }

    pub(crate) fn set_seen(&self, token: &str, at: Timestamp, persisted: bool) {
        if let Some(s) = self.live.lock().get_mut(token) {
            s.last_seen = at;
            if persisted {
                s.persisted = at;
            }
        }
    }

    /// Remove every live session of a user; returns their session ids.
    pub(crate) fn remove_user(&self, user_id: i64) -> Vec<i64> {
        let mut live = self.live.lock();
        let ids = live
            .values()
            .filter(|s| s.user_id == user_id)
            .map(|s| s.session_id)
            .collect();
        live.retain(|_, s| s.user_id != user_id);
        ids
    }
}

/// Permissions (union over roles, F01-BR-004) and the idle timeout (the
/// longest of the user's roles, SEC-005) of a set of roles.
pub(crate) fn role_summary(roles: &[RoleRow]) -> (Vec<String>, PermissionSet, i64) {
    let codes = roles.iter().map(|r| r.code.clone()).collect();
    let set = PermissionSet::union(roles.iter().map(|r| r.permissions.clone()));
    let idle = roles.iter().map(|r| r.idle_minutes).max().unwrap_or(60);
    (codes, set, idle)
}

pub(crate) fn actor_for(user: &UserRow, roles: &[RoleRow], session_id: i64) -> Actor {
    let (codes, permissions, idle_minutes) = role_summary(roles);
    Actor {
        user_id: user.id,
        code: user.code.clone(),
        full_name: user.full_name.clone(),
        session_id,
        roles: codes,
        permissions,
        idle_minutes,
    }
}

impl App {
    /// Resolve the session and check `permission` (`None` = any logged-in user).
    pub fn authorize(&self, ctx: &Ctx, permission: Option<&str>) -> AppResult<Actor> {
        let actor = self.session_actor(ctx)?;
        if let Some(p) = permission {
            actor.require(p)?;
        }
        Ok(actor)
    }

    /// Like [`App::authorize`], but any one of `permissions` is enough.
    pub fn authorize_any(&self, ctx: &Ctx, permissions: &[&str]) -> AppResult<Actor> {
        let actor = self.session_actor(ctx)?;
        if permissions.iter().any(|p| actor.allows(p)) {
            Ok(actor)
        } else {
            Err(AppError::forbidden(format!(
                "You need one of the permissions {permissions:?}"
            )))
        }
    }

    fn session_actor(&self, ctx: &Ctx) -> AppResult<Actor> {
        let token = ctx
            .token
            .as_deref()
            .ok_or_else(|| AppError::auth_required("Please log in"))?;
        let live = self
            .sessions
            .get(token)
            .ok_or_else(|| AppError::auth_required("Your session has ended. Please log in"))?;

        let (user, roles) = self.read(|tx| {
            let user = tx.users().get(live.user_id)?;
            let roles = tx.roles().for_user(live.user_id)?;
            Ok((user, roles))
        })?;
        let now = self.clock.now();
        let Some(user) = user.filter(|u| u.is_active && !u.is_system) else {
            self.end_session(token, &live, EndReason::Logout)?;
            return Err(AppError::auth_required("Your account is no longer active"));
        };
        let actor = actor_for(&user, &roles, live.session_id);

        // SEC-005: idle timeout per role.
        if now.minutes_since(live.last_seen) >= actor.idle_minutes {
            self.end_session(token, &live, EndReason::Idle)?;
            return Err(AppError::new(
                ErrorCode::AuthRequired,
                "Your session ended after a period of no activity. Please log in again",
            )
            .with_details(serde_json::json!({ "reason": "IDLE" })));
        }

        let persist = now.minutes_since(live.persisted) >= 1;
        if persist {
            let at = now.to_iso8601();
            self.write(|tx| tx.sessions().touch(live.session_id, &at))?;
        }
        self.sessions.set_seen(token, now, persist);
        Ok(actor)
    }

    pub(crate) fn end_session(
        &self,
        token: &str,
        live: &LiveSession,
        reason: EndReason,
    ) -> AppResult<()> {
        self.sessions.remove(token);
        let at = self.now_iso();
        self.write(|tx| tx.sessions().end(live.session_id, &at, reason))
    }

    /// End every live session of a user (deactivated, secret reset).
    pub(crate) fn end_user_sessions(
        &self,
        tx: &dyn crate::ports::Tx,
        user_id: i64,
    ) -> AppResult<()> {
        let at = self.now_iso();
        for id in self.sessions.remove_user(user_id) {
            tx.sessions().end(id, &at, EndReason::Logout)?;
        }
        Ok(())
    }
}
