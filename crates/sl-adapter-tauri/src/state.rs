//! The Rust-side state of the Tauri adapter: the application, the session token
//! and the client label (backend plan §4.6, tech-stack §4 "State").
//!
//! The webview never holds a session token. Login commands store the token here,
//! the commands read it and pass it to the service as [`Ctx::token`]. The token is
//! blanked in the response that reaches the UI, so the same value never crosses the
//! IPC boundary. The stored token is forgotten when:
//! - `auth_logout` succeeds, or
//! - a session command answers `AUTH_REQUIRED` (expired, idle or inactive account), or
//! - a login replaces it: the replaced session is ended on the server with its own token
//!   (see `dispatch::run`).

use sl_app::App;
use std::sync::{Arc, Mutex, MutexGuard};

/// Managed by Tauri (`app.manage(ApiState::new(..))`) and taken by every command.
pub struct ApiState {
    app: Arc<App>,
    session: Mutex<Option<String>>,
    client: Option<String>,
}

/// What a successful command means for the stored session token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SessionChange {
    /// Keep the stored token.
    None,
    /// Store this token (a new session was opened).
    Set(String),
    /// Forget the token (the session was ended).
    Clear,
}

impl ApiState {
    /// `client` is the label written to the audit trail (`Ctx::client`), e.g. the PC name.
    #[must_use]
    pub fn new(app: Arc<App>, client: Option<String>) -> Self {
        Self {
            app,
            session: Mutex::new(None),
            client,
        }
    }

    #[must_use]
    pub fn app(&self) -> &Arc<App> {
        &self.app
    }

    #[must_use]
    pub fn client(&self) -> Option<&str> {
        self.client.as_deref()
    }

    /// The live session token, if a user is logged in through this window.
    #[must_use]
    pub fn token(&self) -> Option<String> {
        self.slot().clone()
    }

    pub(crate) fn apply(&self, change: SessionChange) {
        match change {
            SessionChange::None => {}
            SessionChange::Set(token) => *self.slot() = Some(token),
            SessionChange::Clear => *self.slot() = None,
        }
    }

    /// A poisoned lock still holds a valid `Option`, so recover the guard rather
    /// than panic (no `unwrap` outside tests, CLAUDE.md).
    fn slot(&self) -> MutexGuard<'_, Option<String>> {
        self.session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Decide the session effect of a successful command and blank any token in the
/// response value that goes back to the UI.
///
/// - `auth_setup_owner` returns `{ recovery_code, session: { token, … } }`.
/// - `auth_login` and `auth_switch_user` return a `Session` (`{ token, … }`), and
///   start a new session.
/// - `auth_session` returns the current `Session` again: the token is blanked, but
///   the stored one is already the right one, so nothing changes.
/// - `auth_logout` ends the session.
pub(crate) fn take_session(command: &str, value: &mut serde_json::Value) -> SessionChange {
    match command {
        "auth_setup_owner" => value
            .get_mut("session")
            .map_or(SessionChange::None, redact_token),
        "auth_login" | "auth_switch_user" => redact_token(value),
        "auth_session" => {
            redact_token(value);
            SessionChange::None
        }
        "auth_logout" => SessionChange::Clear,
        _ => SessionChange::None,
    }
}

fn redact_token(value: &mut serde_json::Value) -> SessionChange {
    let Some(slot) = value.get_mut("token") else {
        return SessionChange::None;
    };
    match slot.as_str().map(str::to_string) {
        Some(token) if !token.is_empty() => {
            *slot = serde_json::Value::String(String::new());
            SessionChange::Set(token)
        }
        _ => SessionChange::None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn login_response_token_is_captured_and_blanked() {
        let mut body = json!({ "token": "t0k", "user": { "code": "OWNER" } });
        let change = take_session("auth_login", &mut body);
        assert_eq!(change, SessionChange::Set("t0k".to_string()));
        assert_eq!(body["token"], "");
        assert_eq!(body["user"]["code"], "OWNER", "other fields are kept");
    }

    #[test]
    fn setup_owner_captures_the_nested_session_token() {
        let mut body = json!({ "recovery_code": "ABCD-EFGH", "session": { "token": "s1" } });
        let change = take_session("auth_setup_owner", &mut body);
        assert_eq!(change, SessionChange::Set("s1".to_string()));
        assert_eq!(body["session"]["token"], "");
        assert_eq!(
            body["recovery_code"], "ABCD-EFGH",
            "the recovery code is shown once, to the UI"
        );
    }

    #[test]
    fn recovery_and_other_commands_do_not_touch_the_session() {
        let mut body = json!({ "recovery_code": "X" });
        assert_eq!(
            take_session("auth_recover_owner", &mut body),
            SessionChange::None
        );
        let mut items = json!({ "token": "not-a-session" });
        assert_eq!(take_session("items_get", &mut items), SessionChange::None);
        assert_eq!(items["token"], "not-a-session");
    }

    #[test]
    fn current_session_response_never_carries_the_token() {
        let mut body = json!({ "token": "live", "user": { "code": "OWNER" } });
        assert_eq!(take_session("auth_session", &mut body), SessionChange::None);
        assert_eq!(body["token"], "");
        assert_eq!(body["user"]["code"], "OWNER");
    }

    #[test]
    fn logout_clears_the_token() {
        let mut body = json!({});
        assert_eq!(take_session("auth_logout", &mut body), SessionChange::Clear);
    }

    #[test]
    fn empty_or_missing_token_is_not_captured() {
        let mut body = json!({ "token": "" });
        assert_eq!(take_session("auth_login", &mut body), SessionChange::None);
        let mut missing = json!({ "user": {} });
        assert_eq!(
            take_session("auth_login", &mut missing),
            SessionChange::None
        );
    }
}
