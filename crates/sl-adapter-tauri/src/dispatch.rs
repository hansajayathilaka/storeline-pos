//! The command pipeline shared by every Tauri command (mirrors the HTTP adapter's
//! `dispatch`, backend plan §4.6): session check, JSON decode, the service call on
//! a blocking thread, panic capture, error mapping and session bookkeeping.

use crate::state::{ApiState, SessionChange, take_session};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use sl_app::ctx::Ctx;
use sl_app::error::{AppError, AppResult};
use sl_contract::dto::Empty;
use sl_contract::{Access, ApiError, ErrorCode};
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// The generic message for an `INTERNAL` error: database or panic text never
/// reaches the UI (SEC-008). The detail is logged under `error_id`.
const INTERNAL_MESSAGE: &str = "Something went wrong. Please try again";

/// Run one command. `req` is the JSON the UI sent (`None` for a command with no
/// argument), `command` is the contract name (used for the session effect).
///
/// Session effects (see [`crate::state`]): a successful login stores its token and
/// ends the session it replaces; an `AUTH_REQUIRED` answer to a session command
/// (expired, idle or inactive account) forgets the stored token.
///
/// # Errors
/// [`ApiError`] for every failure, exactly the shape the HTTP adapter returns:
/// `AUTH_REQUIRED` without a session for `Access::Session` commands, `INVALID_JSON`
/// for a body that does not decode, the service's own error, or `INTERNAL`.
pub async fn run<Req, Res, F>(
    state: &ApiState,
    command: &'static str,
    access: Access,
    req: Option<Value>,
    call: F,
) -> Result<Value, ApiError>
where
    Req: DeserializeOwned + Send + 'static,
    Res: Serialize + Send + 'static,
    F: FnOnce(&sl_app::App, &Ctx, Req) -> AppResult<Res> + Send + 'static,
{
    let token = state.token();
    if access == Access::Session && token.is_none() {
        return Err(api_error(AppError::auth_required("Please log in")));
    }

    let body = req.unwrap_or_else(|| Value::Object(Map::new()));
    let req: Req = serde_json::from_value(body).map_err(|e| {
        api_error(AppError::invalid(
            "body",
            "INVALID_JSON",
            format!("The request body is not valid: {e}"),
        ))
    })?;

    let previous = token.clone();
    let ctx = Ctx {
        token,
        client: state.client().map(str::to_string),
    };
    let app: Arc<sl_app::App> = Arc::clone(state.app());
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        catch_unwind(AssertUnwindSafe(|| call(&app, &ctx, req)))
    })
    .await;

    match outcome {
        Ok(Ok(Ok(res))) => {
            let mut value = serde_json::to_value(&res).map_err(|e| {
                tracing::error!(command, error = %e, "response did not serialise");
                internal_error()
            })?;
            let change = take_session(command, &mut value);
            let replaced = match (&change, previous) {
                (SessionChange::Set(new), Some(old)) if *new != old => Some(old),
                _ => None,
            };
            state.apply(change);
            if let Some(old) = replaced {
                end_replaced_session(state, command, old).await;
            }
            Ok(value)
        }
        Ok(Ok(Err(err))) => {
            // The server says the session is gone: forget the token here too, so the
            // next call is refused at the Rust gate instead of hitting the service.
            if err.code == ErrorCode::AuthRequired && access == Access::Session {
                state.apply(SessionChange::Clear);
            }
            // A logout that did not succeed keeps the token: the session may still be live.
            Err(api_error(err))
        }
        // A panic (caught above) or a failed task both become INTERNAL. The panic
        // message is logged under the error id, never sent to the UI.
        Ok(Err(payload)) => {
            let error_id = new_error_id();
            let detail = panic_detail(payload.as_ref());
            tracing::error!(error_id = %error_id, command, detail = %detail, "command panicked");
            Err(internal_with_id(error_id))
        }
        Err(join) => {
            let error_id = new_error_id();
            tracing::error!(error_id = %error_id, command, error = %join, "command task failed");
            Err(internal_with_id(error_id))
        }
    }
}

/// Ends the session that a new login replaced (`auth_login` / `auth_switch_user`),
/// so its token stops working on the server. Best effort: the new session is
/// already stored, and a session the service ended itself (switch user) is not an
/// error worth showing.
async fn end_replaced_session(state: &ApiState, command: &'static str, old_token: String) {
    let app: Arc<sl_app::App> = Arc::clone(state.app());
    let ctx = Ctx {
        token: Some(old_token),
        client: state.client().map(str::to_string),
    };
    let outcome =
        tauri::async_runtime::spawn_blocking(move || app.auth_logout(&ctx, Empty {})).await;
    match outcome {
        Ok(Ok(_)) => tracing::info!(command, "previous session ended"),
        Ok(Err(err)) => {
            tracing::debug!(
                command,
                code = err.code.as_str(),
                "previous session not ended"
            );
        }
        Err(join) => tracing::warn!(command, error = %join, "ending the previous session failed"),
    }
}

/// The text of a caught panic payload (`panic!("…")` gives `&str` or `String`).
#[must_use]
pub fn panic_detail(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "non-text panic payload".to_string()
    }
}

/// Map a service error to the UI error. `INTERNAL` keeps only a fresh `error_id`
/// (the detail goes to the log), every other code passes through unchanged.
#[must_use]
pub fn api_error(err: AppError) -> ApiError {
    if err.code == ErrorCode::Internal {
        let error_id = new_error_id();
        tracing::error!(error_id = %error_id, detail = %err.message, "internal error");
        return internal_with_id(error_id);
    }
    err.into()
}

/// An `INTERNAL` error with a fresh `error_id` and no detail.
#[must_use]
pub fn internal_error() -> ApiError {
    internal_with_id(new_error_id())
}

fn internal_with_id(error_id: String) -> ApiError {
    ApiError {
        code: ErrorCode::Internal,
        message: INTERNAL_MESSAGE.to_string(),
        details: None,
        error_id: Some(error_id),
    }
}

fn new_error_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use sl_contract::dto::Empty;
    use sl_testkit::TestApp;

    fn state() -> ApiState {
        ApiState::new(Arc::new(TestApp::new().app), Some("test-pc".to_string()))
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tauri::async_runtime::block_on(f)
    }

    #[test]
    fn sec_008_internal_error_hides_database_text() {
        let mapped = api_error(AppError::internal(
            "database: no such table: users_secret_column",
        ));
        assert_eq!(mapped.code, ErrorCode::Internal);
        assert_eq!(mapped.message, INTERNAL_MESSAGE);
        assert!(!format!("{mapped:?}").contains("users_secret_column"));
        assert!(mapped.error_id.as_deref().is_some_and(|s| !s.is_empty()));
    }

    #[test]
    fn service_errors_pass_through_with_their_code_and_details() {
        let mapped = api_error(AppError::forbidden("You do not have the permission `x`"));
        assert_eq!(mapped.code, ErrorCode::Forbidden);
        assert_eq!(mapped.message, "You do not have the permission `x`");
        assert!(mapped.error_id.is_none());
        let invalid = api_error(AppError::invalid("code", "REQUIRED", "Enter a code"));
        assert_eq!(invalid.code, ErrorCode::Validation);
        assert!(invalid.details.is_some());
    }

    #[test]
    fn session_command_without_token_is_auth_required() {
        let st = state();
        let err = block_on(run::<Empty, Empty, _>(
            &st,
            "auth_session",
            Access::Session,
            None,
            |_, _, _| Ok(Empty {}),
        ))
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::AuthRequired);
    }

    #[test]
    fn undecodable_body_is_invalid_json() {
        let st = state();
        let err = block_on(run::<Empty, Empty, _>(
            &st,
            "app_status",
            Access::Public,
            Some(serde_json::json!({ "unexpected": true })),
            |_, _, _| Ok(Empty {}),
        ));
        // `Empty` rejects unknown fields, so the body does not decode.
        let err = err.unwrap_err();
        assert_eq!(err.code, ErrorCode::Validation);
        assert!(err.details.is_some(), "the body error names the field");
    }

    /// A panicking service method is caught and reported as `INTERNAL` with an
    /// `error_id` (architecture §9), never surfacing the panic to the client.
    #[test]
    fn panic_becomes_internal_with_error_id() {
        let st = state();
        let err = block_on(run::<Empty, Empty, _>(
            &st,
            "app_status",
            Access::Public,
            None,
            |_, _, _| -> AppResult<Empty> { panic!("boom") },
        ))
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Internal);
        assert!(err.error_id.is_some());
        assert!(!err.message.contains("boom"));
    }

    #[test]
    fn panic_payload_text_is_extracted_for_the_log() {
        let text: Box<dyn Any + Send> = Box::new("static boom");
        assert_eq!(panic_detail(text.as_ref()), "static boom");
        let owned: Box<dyn Any + Send> = Box::new(String::from("formatted boom 7"));
        assert_eq!(panic_detail(owned.as_ref()), "formatted boom 7");
        let other: Box<dyn Any + Send> = Box::new(42_u32);
        assert_eq!(panic_detail(other.as_ref()), "non-text panic payload");
    }

    /// The panic detail is logged under the error id, so the UI sees only the id.
    #[test]
    fn panic_message_stays_out_of_the_ui_error() {
        let st = state();
        let err = block_on(run::<Empty, Empty, _>(
            &st,
            "app_status",
            Access::Public,
            None,
            |_, _, _| -> AppResult<Empty> { panic!("secret-table-name") },
        ))
        .unwrap_err();
        assert!(!format!("{err:?}").contains("secret-table-name"));
    }

    /// A session command answered AUTH_REQUIRED (expired, idle, inactive) forgets
    /// the stored token, so the next call is refused at the Rust gate.
    #[test]
    fn session_expired_answer_clears_the_stored_token() {
        let st = state();
        st.apply(SessionChange::Set("stale-token".to_string()));
        let err = block_on(run::<Empty, Empty, _>(
            &st,
            "items_search",
            Access::Session,
            None,
            |_, _, _| Err(AppError::auth_required("Your session has ended")),
        ))
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::AuthRequired);
        assert!(st.token().is_none(), "the stale token must be forgotten");
    }

    /// Other errors keep the session: only AUTH_REQUIRED means it is gone.
    #[test]
    fn other_errors_keep_the_stored_token() {
        let st = state();
        st.apply(SessionChange::Set("live-token".to_string()));
        let _ = block_on(run::<Empty, Empty, _>(
            &st,
            "items_search",
            Access::Session,
            None,
            |_, _, _| Err(AppError::forbidden("no permission")),
        ));
        assert_eq!(st.token().as_deref(), Some("live-token"));
    }

    #[test]
    fn public_command_runs_without_a_session() {
        let st = state();
        let ok = block_on(run::<Empty, Empty, _>(
            &st,
            "app_status",
            Access::Public,
            None,
            |_, ctx, _| {
                assert!(ctx.token.is_none());
                assert_eq!(ctx.client.as_deref(), Some("test-pc"));
                Ok(Empty {})
            },
        ));
        assert_eq!(ok.unwrap(), serde_json::json!({}));
    }
}
