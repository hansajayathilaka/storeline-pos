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
            bind: Some("127.0.0.1:8787".parse().unwrap()),
            allowed_hosts: Vec::new(),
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
        .header(header::HOST, "127.0.0.1:8787")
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
        .header(header::HOST, "127.0.0.1:8787")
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
        .header(header::HOST, "127.0.0.1:8787")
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

/// A raw request with the given headers (no defaults), for the guard tests.
async fn raw(
    router: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let resp = router
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn sec_006_post_must_be_application_json() {
    let router = test_router(false);
    for ct in [
        "text/plain",
        "application/x-www-form-urlencoded",
        "multipart/form-data",
    ] {
        let (status, body) = raw(
            &router,
            "POST",
            "/api/app_status",
            &[("host", "127.0.0.1:8787"), ("content-type", ct)],
            "{}",
        )
        .await;
        assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{ct}");
        assert_eq!(body["code"], "VALIDATION");
    }
    // No content type at all.
    let (status, _) = raw(
        &router,
        "POST",
        "/api/app_status",
        &[("host", "127.0.0.1:8787")],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // JSON with a charset is fine.
    let (status, _) = raw(
        &router,
        "POST",
        "/api/app_status",
        &[
            ("host", "127.0.0.1:8787"),
            ("content-type", "application/json; charset=utf-8"),
        ],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn sec_012_foreign_host_is_refused_dns_rebinding() {
    let router = test_router(false);
    for host in [
        "evil.example",
        "evil.example:8787",
        "192.168.1.5:8787",
        "localhost.evil.example",
    ] {
        let (status, body) = raw(
            &router,
            "POST",
            "/api/app_status",
            &[("host", host), ("content-type", "application/json")],
            "{}",
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{host}");
        assert_eq!(body["code"], "FORBIDDEN");
    }
    // No Host header at all.
    let (status, _) = raw(
        &router,
        "POST",
        "/api/app_status",
        &[("content-type", "application/json")],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for host in [
        "localhost:8787",
        "127.0.0.1:8787",
        "[::1]:8787",
        "LOCALHOST",
    ] {
        let (status, _) = raw(
            &router,
            "POST",
            "/api/app_status",
            &[("host", host), ("content-type", "application/json")],
            "{}",
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{host}");
    }
}

#[tokio::test]
async fn sec_012_foreign_origin_is_refused_unless_dev_origin() {
    let json = |origin: &'static str| {
        [
            ("host", "127.0.0.1:8787"),
            ("content-type", "application/json"),
            ("origin", origin),
        ]
    };
    let prod = test_router(false);
    for origin in [
        "http://evil.example",
        "null",
        "http://localhost:5173",
        "http://127.0.0.1:9999",
    ] {
        let (status, body) = raw(&prod, "POST", "/api/app_status", &json(origin), "{}").await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{origin}");
        assert_eq!(body["code"], "FORBIDDEN");
    }
    // The server's own origin is fine.
    let (status, _) = raw(
        &prod,
        "POST",
        "/api/app_status",
        &json("http://127.0.0.1:8787"),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // --dev allows the Vite origins only.
    let dev = test_router(true);
    let (status, _) = raw(
        &dev,
        "POST",
        "/api/app_status",
        &json("http://localhost:5173"),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = raw(
        &dev,
        "POST",
        "/api/app_status",
        &json("http://evil.example"),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn http_unknown_api_path_is_a_json_error() {
    let router = test_router(false);
    for (method, uri) in [("POST", "/api/nope"), ("GET", "/api/also/nope")] {
        let (status, _, body) = call(&router, method, uri, "{}", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(body["code"], "NOT_FOUND");
    }
    // A known path, wrong method.
    let (status, _, body) = call(&router, "GET", "/api/app_status", "", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(body["code"], "VALIDATION");
}

#[tokio::test]
async fn sec_006_client_info_reaches_the_audit_trail() {
    let router = test_router(false);
    let (status, setup) = raw(
        &router,
        "POST",
        "/api/auth_setup_owner",
        &[
            ("host", "127.0.0.1:8787"),
            ("content-type", "application/json"),
            ("user-agent", "Till\tBrowser/1.0"),
        ],
        r#"{"code":"OWNER1","full_name":"Shop Owner","password":"owner-pass","pin":"9876"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let token = setup["session"]["token"].as_str().unwrap().to_string();
    let (status, _, page) = call(
        &router,
        "POST",
        "/api/audit_search",
        r#"{"filter":{"action":"auth.setup_owner"},"limit":5}"#,
        Some(&token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    // No peer address in a oneshot test; the User-Agent is kept, control
    // characters removed.
    assert_eq!(page["rows"][0]["client"], "TillBrowser/1.0");
}

/// The master-data package routes take a body well above the default 1 MiB limit; every
/// other command still refuses one (`413`). A 2 MiB body without a session is refused by
/// the session check on the package route, not by the size limit.
#[tokio::test]
async fn masters_routes_accept_a_package_sized_body_and_other_routes_refuse_it() {
    let router = test_router(false);
    let big = format!("{}{{}}", " ".repeat(2 * 1024 * 1024));

    let (status, _, _) = call(&router, "POST", "/api/masters_import_preview", &big, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, _) = call(&router, "POST", "/api/items_search", &big, None).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}
