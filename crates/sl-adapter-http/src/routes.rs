//! One `POST /api/<command>` route per contract command, generated from
//! [`sl_contract::for_each_command!`] (backend plan §4.6).
//!
//! Services are synchronous, so each handler runs the app method on a blocking
//! thread via [`tokio::task::spawn_blocking`]. A panic inside the service is
//! caught (`catch_unwind`) and reported as `INTERNAL` with a fresh `error_id`
//! (architecture §9: `release` keeps `panic = "unwind"`).

use crate::AppState;
use crate::auth::{Bearer, ClientInfo};
use crate::error::{api_error_response, internal_response};
use axum::body::Bytes;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use sl_app::ctx::Ctx;
use sl_app::error::{AppError, AppResult};
use sl_contract::Access;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

/// Run one command on a blocking thread, mapping the outcome to a response.
///
/// `Req` deserialises from the JSON body, `Res` serialises to the 200 body. The
/// session token check is done here (and again inside the app's `authorize`),
/// so a session command without a token fails fast with `AUTH_REQUIRED`.
async fn dispatch<Req, Res, F>(
    app: Arc<sl_app::App>,
    ctx: Ctx,
    access: Access,
    body: Bytes,
    call: F,
) -> Response
where
    Req: serde::de::DeserializeOwned + Send + 'static,
    Res: serde::Serialize + Send + 'static,
    F: FnOnce(&sl_app::App, &Ctx, Req) -> AppResult<Res> + Send + 'static,
{
    if access == Access::Session && ctx.token.is_none() {
        return api_error_response(&AppError::auth_required("Please log in"));
    }

    let req: Req = match serde_json::from_slice(&body) {
        Ok(req) => req,
        Err(e) => {
            return api_error_response(&AppError::invalid(
                "body",
                "INVALID_JSON",
                format!("The request body is not valid: {e}"),
            ));
        }
    };

    let outcome = tokio::task::spawn_blocking(move || {
        std::panic::catch_unwind(AssertUnwindSafe(|| call(&app, &ctx, req)))
    })
    .await;

    match outcome {
        Ok(Ok(Ok(res))) => (axum::http::StatusCode::OK, axum::Json(res)).into_response(),
        Ok(Ok(Err(err))) => api_error_response(&err),
        // A panic (caught here) is logged with its message under the error id; a
        // JoinError (task cancelled) becomes INTERNAL without a payload.
        Ok(Err(payload)) => {
            let error_id = uuid::Uuid::new_v4().to_string();
            let detail = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "non-text panic payload".to_string());
            tracing::error!(error_id = %error_id, detail = %detail, "command panicked");
            internal_response(&error_id)
        }
        Err(join) => {
            let error_id = uuid::Uuid::new_v4().to_string();
            tracing::error!(error_id = %error_id, error = %join, "command task failed");
            internal_response(&error_id)
        }
    }
}

/// The request body limit of one command. Every command takes the default limit
/// (1 MiB) except the master-data package import, whose file can be several MB.
pub(crate) fn body_limit(command: &str) -> usize {
    match command {
        "masters_import_preview" | "masters_import_apply" => MASTERS_BODY_BYTES,
        _ => DEFAULT_BODY_BYTES,
    }
}

/// The default body limit of the API (see `lib.rs`).
pub(crate) const DEFAULT_BODY_BYTES: usize = 1_048_576;
/// A master-data package plus the envelope of its request.
pub(crate) const MASTERS_BODY_BYTES: usize = sl_contract::masters::MAX_PACKAGE_BYTES + 1024 * 1024;

/// Generates `async fn <name>(…)` per command plus [`build`].
macro_rules! command_routes {
    ($( ($name:ident, $req:ident, $res:ident, $access:ident) ),* $(,)?) => {
        $(
            async fn $name(
                State(state): State<AppState>,
                bearer: Bearer,
                client: ClientInfo,
                body: Bytes,
            ) -> Response {
                let ctx = Ctx {
                    token: bearer.0,
                    client: client.0,
                };
                dispatch::<$req, $res, _>(
                    state.app,
                    ctx,
                    Access::$access,
                    body,
                    |app, ctx, req| app.$name(ctx, req),
                )
                .await
            }
        )*

        /// A `Router<AppState>` with one route per command.
        pub(crate) fn build() -> axum::Router<AppState> {
            let mut router = axum::Router::new();
            $(
                router = router.route(
                    concat!("/api/", stringify!($name)),
                    axum::routing::post($name).layer(
                        axum::extract::DefaultBodyLimit::max(body_limit(stringify!($name))),
                    ),
                );
            )*
            router
        }
    };
}

#[allow(unused_imports)]
use sl_contract::dto::*;

sl_contract::for_each_command!(command_routes);

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use sl_contract::dto::Empty;

    fn make_app() -> Arc<sl_app::App> {
        Arc::new(sl_testkit::TestApp::new().app)
    }

    /// A panicking service method is caught and reported as `INTERNAL` with an
    /// `error_id` (architecture §9), never surfacing the panic to the client.
    #[tokio::test]
    async fn http_panic_returns_internal_with_error_id() {
        let app = make_app();
        let ctx = Ctx::anonymous();
        let body = Bytes::from_static(b"{}");
        let res = dispatch::<Empty, Empty, _>(app, ctx, Access::Public, body, |_, _, _| {
            panic!("boom");
        })
        .await;
        assert_eq!(res.status(), axum::http::StatusCode::INTERNAL_SERVER_ERROR);

        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["code"], "INTERNAL");
        assert!(body.get("error_id").and_then(|v| v.as_str()).is_some());
    }
}
