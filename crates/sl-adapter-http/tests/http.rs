//! HTTP adapter integration tests (backend plan §4.6, slice 6): route
//! generation, session enforcement, CORS and error bodies over a real `Router`.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use sl_adapter_http::{HttpConfig, router};
use sl_contract::COMMANDS;
use std::sync::Arc;
use tower::ServiceExt;

fn test_router(dev: bool) -> Router {
    let app = Arc::new(sl_testkit::TestApp::new().app);
    router(
        app,
        HttpConfig {
            dev,
            app_version: "test".to_string(),
            schema_version: 0,
            contract_hash: None,
        },
    )
}

async fn call(
    router: &Router,
    method: &str,
    uri: &str,
    body: &str,
    token: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, serde_json::Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(t) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let req = builder.body(Body::from(body.to_string())).unwrap();

    let resp = router.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
    };
    (status, headers, value)
}

/// Every contract command has a generated route: `POST /api/<name>` never 404s.
#[tokio::test]
async fn http_every_command_has_a_route() {
    let router = test_router(false);
    for c in COMMANDS {
        let path = format!("/api/{}", c.name);
        let (status, _, _) = call(&router, "POST", &path, "{}", None).await;
        assert_ne!(
            status,
            StatusCode::NOT_FOUND,
            "no route for command {} (got 404)",
            c.name
        );
    }
}

/// Session commands reject a missing bearer token with 401 `AUTH_REQUIRED`;
/// public commands still answer without one.
#[tokio::test]
async fn http_session_required_for_session_commands() {
    let router = test_router(false);

    let (status, _, body) = call(&router, "POST", "/api/items_search", "{}", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "AUTH_REQUIRED");

    let (status, _, body) = call(&router, "POST", "/api/app_status", "{}", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["setup_required"], true);
}

/// CORS is off by default and enabled (limited allow-list) with `--dev`.
#[tokio::test]
async fn http_cors_only_in_dev() {
    let off = test_router(false);
    let mut req = Request::builder()
        .method("OPTIONS")
        .uri("/api/items_search")
        .header(header::ORIGIN, "http://localhost:5173")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .body(Body::empty())
        .unwrap();
    let resp = off.oneshot(req).await.unwrap();
    assert!(
        !resp
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
        "CORS must be off by default"
    );

    let dev = test_router(true);
    req = Request::builder()
        .method("OPTIONS")
        .uri("/api/items_search")
        .header(header::ORIGIN, "http://localhost:5173")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .body(Body::empty())
        .unwrap();
    let resp = dev.oneshot(req).await.unwrap();
    assert_eq!(
        resp.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(&header::HeaderValue::from_static("http://localhost:5173"))
    );
}
