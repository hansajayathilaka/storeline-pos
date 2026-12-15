//! `sl-adapter-http` — axum routes exposing one `POST /api/<command>` per
//! contract command (backend plan §4.6).
//!
//! [`router`] builds a `Router` from [`sl_contract::for_each_command!`]: every
//! command is `POST /api/<name>` with a JSON body, plus `GET /api/health` and
//! `GET /api/version`. Session commands read `Authorization: Bearer <token>`;
//! services run on blocking threads; panics become `INTERNAL` with an
//! `error_id`. CORS is off unless `HttpConfig::dev` is set.
//!
//! `sl-server` composes this router with the embedded UI (or a `--ui-dir`).

mod auth;
mod error;
mod routes;

use axum::Json;
use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::header;
use axum::http::{HeaderValue, Method};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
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
        .with_state(state);

    let api = api.layer(DefaultBodyLimit::max(MAX_BODY_BYTES));

    if dev { api.layer(cors_layer()) } else { api }
}

/// The prototype-only CORS allow-list (`--dev`).
fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::list([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
        ]))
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
