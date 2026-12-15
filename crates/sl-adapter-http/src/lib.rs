//! `sl-adapter-http` — axum routes exposing one `POST /api/<command>` per
//! contract command (backend plan §4.6).
//!
//! [`router`] builds a `Router` from [`sl_contract::for_each_command!`]: every
//! command is `POST /api/<name>` with a JSON body, plus `GET /api/health` and
//! `GET /api/version`. Session commands read `Authorization: Bearer <token>`;
//! services run on blocking threads; panics become `INTERNAL` with an
//! `error_id`. CORS is off unless `HttpConfig::dev` is set. Every `/api/*`
//! request passes the [`guard`] first: `Host` allow-list (DNS rebinding),
//! same-origin `Origin`, and `application/json` for `POST`.
//!
//! `sl-server` composes this router with the embedded UI (or a `--ui-dir`).

mod auth;
mod error;
mod guard;
mod routes;

use axum::Json;
use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::header;
use axum::http::{HeaderValue, Method};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use serde_json::json;
use sl_app::App;
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};

/// The 1 MB request body limit (backend plan §4.6).
const MAX_BODY_BYTES: usize = 1_048_576;

/// The HTTP-specific pieces [`router`] needs beyond the [`App`].
#[derive(Debug, Clone)]
pub struct HttpConfig {
    /// Enables the prototype-only CORS allow-list (`http://localhost:5173`,
    /// `http://127.0.0.1:5173`). Off in production (the Vite dev proxy or the
    /// embedded UI handle same-origin).
    pub dev: bool,
    /// The address the server listens on; its IP is an allowed `Host`.
    pub bind: Option<std::net::SocketAddr>,
    /// Extra `Host` names to serve (LAN host names), besides `localhost`,
    /// `127.0.0.1`, `[::1]` and the bind address.
    pub allowed_hosts: Vec<String>,
    pub app_version: String,
    pub schema_version: i64,
    /// A fingerprint of the `sl-contract` command list, if the host computes one.
    pub contract_hash: Option<String>,
}

/// Shared state behind every route.
#[derive(Clone)]
pub struct AppState {
    pub app: Arc<App>,
    pub config: Arc<HttpConfig>,
}

/// Build the `/api/*` router (one route per command, plus health and version).
pub fn router(app: Arc<App>, config: HttpConfig) -> Router {
    let dev = config.dev;
    let state = AppState {
        app,
        config: Arc::new(config),
    };

    let api = routes::build()
        .route("/api/health", get(health))
        .route("/api/version", get(version))
        .route("/api/{*rest}", any(error::not_found))
        .method_not_allowed_fallback(error::method_not_allowed)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            guard::guard,
        ))
        .with_state(state);

    let api = api.layer(DefaultBodyLimit::max(MAX_BODY_BYTES));

    if dev { api.layer(cors_layer()) } else { api }
}

/// The prototype-only CORS allow-list (`--dev`).
fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(
            guard::DEV_ORIGINS.map(HeaderValue::from_static),
        ))
        .allow_methods([Method::POST])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
}

async fn health() -> Response {
    (axum::http::StatusCode::OK, Json(json!({ "status": "ok" }))).into_response()
}

async fn version(State(state): State<AppState>) -> Response {
    let mut body = json!({
        "app_version": state.config.app_version,
        "schema_version": state.config.schema_version,
    });
    if let Some(hash) = &state.config.contract_hash {
        body["contract_hash"] = json!(hash);
    }
    (axum::http::StatusCode::OK, Json(body)).into_response()
}
