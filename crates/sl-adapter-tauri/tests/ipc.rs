//! Drives every command through Tauri's real invoke path (the mock runtime from
//! `tauri::test`): the handler registration, argument decoding, the session gate,
//! the service call and the response shape. No display is needed.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};
use sl_adapter_tauri::{ApiState, invoke_handler};
use sl_app::ctx::Ctx;
use sl_contract::dto::{AppStatus, Empty};
use sl_contract::{Access, COMMANDS, ErrorCode};
use sl_testkit::TestApp;
use std::sync::Arc;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::{InvokeRequest, WebviewWindow};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// The webview's own origin. On Linux the app protocol is `tauri://localhost`; on
/// Windows it is `http://tauri.localhost`. Only a local origin may invoke app commands.
#[cfg(not(windows))]
const TEST_ORIGIN: &str = "tauri://localhost";
#[cfg(windows)]
const TEST_ORIGIN: &str = "http://tauri.localhost";

/// A mock app with the state managed and one main window (the webview that invokes).
/// The returned app must outlive the window.
fn window(state: ApiState) -> (tauri::App<MockRuntime>, WebviewWindow<MockRuntime>) {
    let app = mock_builder()
        .manage(state)
        .invoke_handler(invoke_handler())
        .build(mock_context(noop_assets()))
        .expect("mock app");
    let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("mock window");
    (app, window)
}

/// Invoke `cmd` with a JSON body, the way the UI's `invoke(cmd, { req })` does.
/// `Ok` is the decoded success value, `Err` the rejection value (an `ApiError`, or a
/// string when Tauri itself refused the call, e.g. an unknown command).
fn call(window: &WebviewWindow<MockRuntime>, cmd: &str, req: Value) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: cmd.to_string(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: TEST_ORIGIN.parse().unwrap(),
        body: InvokeBody::Json(json!({ "req": req })),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(window, request).map(|body| body.deserialize::<Value>().unwrap())
}

fn fresh_state() -> ApiState {
    ApiState::new(Arc::new(TestApp::new().app), Some("test-pc".to_string()))
}

fn error_code(v: &Value) -> Option<&str> {
    v.get("code").and_then(Value::as_str)
}

#[test]
fn every_contract_command_is_registered_with_tauri() {
    let (_app, w) = window(fresh_state());
    for c in COMMANDS {
        let outcome = call(&w, c.name, json!({}));
        // Tauri answers an unknown command with a plain string; a registered command
        // always answers with its own result or an ApiError object.
        if let Err(v) = &outcome {
            assert!(
                !v.is_string(),
                "{} is not registered with Tauri: {v}",
                c.name
            );
        }
    }
}

#[test]
fn every_session_command_refuses_a_caller_without_a_login() {
    let (_app, w) = window(fresh_state());
    for c in COMMANDS.iter().filter(|c| c.access == Access::Session) {
        let err = call(&w, c.name, json!({})).expect_err(c.name);
        assert_eq!(error_code(&err), Some("AUTH_REQUIRED"), "{}: {err}", c.name);
    }
}

#[test]
fn app_status_is_the_sample_command_over_tauri() {
    let (_app, w) = window(fresh_state());
    let value = call(&w, "app_status", json!({})).expect("app_status is public");
    let status: AppStatus = serde_json::from_value(value).expect("AppStatus shape");
    assert!(
        status.setup_required,
        "a new database needs the owner setup"
    );
    assert!(!status.app_version.is_empty());
    assert!(status.schema_version > 0);
}

#[test]
fn an_undecodable_argument_is_reported_as_invalid_json_not_a_crash() {
    let (_app, w) = window(fresh_state());
    let err = call(&w, "auth_login", json!({ "user_code": 5 })).expect_err("bad body");
    assert_eq!(error_code(&err), Some("VALIDATION"), "{err}");
}

#[test]
fn owner_setup_login_logout_keeps_the_token_in_rust() {
    let state = fresh_state();
    let (_app, w) = window(state);

    // First run: the owner is created. The session token is blanked in the response.
    let setup = call(
        &w,
        "auth_setup_owner",
        json!({ "code": "OWNER", "full_name": "Shop Owner", "password": "Correct-horse-1", "pin": "4321" }),
    )
    .expect("setup owner");
    assert!(
        setup["recovery_code"]
            .as_str()
            .is_some_and(|c| !c.is_empty())
    );
    assert_eq!(
        setup["session"]["token"], "",
        "the UI must not receive the token"
    );
    assert_eq!(setup["session"]["user"]["code"], "OWNER");

    // The Rust side holds the token, so session commands now succeed without a header.
    let me = call(&w, "auth_session", json!({})).expect("session after setup");
    assert_eq!(me["user"]["code"], "OWNER");
    assert_eq!(me["token"], "", "auth_session also blanks the token");
    let company = call(&w, "company_get", json!({}));
    assert!(
        company.is_ok(),
        "owner has company permissions: {company:?}"
    );

    // Logout clears the token: the same session command is refused again.
    call(&w, "auth_logout", json!({})).expect("logout");
    let err = call(&w, "auth_session", json!({})).expect_err("after logout");
    assert_eq!(error_code(&err), Some("AUTH_REQUIRED"));
}

#[test]
fn wrong_password_is_an_auth_error_and_stores_no_session() {
    let (_app, w) = window(fresh_state());
    call(
        &w,
        "auth_setup_owner",
        json!({ "code": "OWNER", "full_name": "Shop Owner", "password": "Correct-horse-1", "pin": "4321" }),
    )
    .expect("setup owner");
    call(&w, "auth_logout", json!({})).expect("logout");

    let err = call(
        &w,
        "auth_login",
        json!({ "user_code": "OWNER", "secret": "wrong-password" }),
    )
    .expect_err("wrong password");
    assert_eq!(
        error_code(&err),
        Some(ErrorCode::AuthInvalid.as_str()),
        "{err}"
    );
    let still_out = call(&w, "auth_session", json!({})).expect_err("no session stored");
    assert_eq!(error_code(&still_out), Some("AUTH_REQUIRED"));
}

/// F01-FR-002: a new login replaces the token kept in Rust, and the old token is
/// ended on the server (the shell calls logout for it), so it is refused afterwards.
#[test]
fn f01_fr_002_login_replaces_the_stored_session_and_ends_the_old_one() {
    let state = fresh_state();
    let app = Arc::clone(state.app());
    let (_app, w) = window(state);
    let managed = w.state::<ApiState>();

    call(
        &w,
        "auth_setup_owner",
        json!({ "code": "OWNER", "full_name": "Shop Owner", "password": "Correct-horse-1", "pin": "4321" }),
    )
    .expect("setup owner");
    let old = managed.token().expect("setup keeps a session");

    call(
        &w,
        "auth_login",
        json!({ "user_code": "OWNER", "secret": "Correct-horse-1" }),
    )
    .expect("second login");
    let new = managed.token().expect("login keeps a session");
    assert_ne!(new, old, "the login stored a new token");

    let stale = Ctx {
        token: Some(old),
        client: None,
    };
    let refused = app.auth_session(&stale, Empty {});
    assert!(
        refused.is_err_and(|e| e.code == ErrorCode::AuthRequired),
        "the replaced session must be ended on the server"
    );
}
