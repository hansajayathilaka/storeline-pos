//! Serving the built UI (backend plan §4.6).
//!
//! With the `embed-ui` feature the `ui/dist` folder is compiled into the binary
//! with `rust-embed` and served at `/` with an SPA fallback to `index.html`. The
//! `/api/*` router is merged *before* this fallback, so API routes always win.
//! Without the feature, `--ui-dir` is served from disk (dev convenience); with
//! neither, the fallback returns 404.

use std::path::PathBuf;

use axum::Router;

/// A content type for one static asset, by extension.
pub fn mime_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "json" | "map" => "application/json",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Unknown `/api/*` paths must 404, never fall back to `index.html`.
fn is_api_path(path: &str) -> bool {
    path == "api" || path.starts_with("api/")
}

/// A `Router` serving the UI at `/` (used as the API router's fallback).
pub fn ui_router(ui_dir: Option<PathBuf>) -> Router {
    #[cfg(feature = "embed-ui")]
    {
        let _ = ui_dir; // the embedded build serves the compiled-in `ui/dist`
        embedded::router()
    }
    #[cfg(not(feature = "embed-ui"))]
    {
        from_dir::router(ui_dir)
    }
}

#[cfg(feature = "embed-ui")]
mod embedded {
    use super::{is_api_path, mime_for};
    use axum::Router;
    use axum::http::{HeaderValue, StatusCode, Uri, header};
    use axum::response::{IntoResponse, Response};

    #[derive(rust_embed::RustEmbed)]
    #[folder = "../../ui/dist"]
    struct Assets;

    async fn asset(uri: Uri) -> Response {
        let requested = uri.path().trim_start_matches('/');
        let path = if requested.is_empty() {
            "index.html"
        } else {
            requested
        };
        if path.split('/').any(|seg| seg == "..") || is_api_path(path) {
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
        let (served, file) = match Assets::get(path) {
            Some(f) => (path, Some(f)),
            None => ("index.html", Assets::get("index.html")),
        };
        match file {
            Some(file) => (
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(mime_for(served)),
                )],
                file.data.into_owned(),
            )
                .into_response(),
            None => (StatusCode::NOT_FOUND, "not found").into_response(),
        }
    }

    pub fn router() -> Router {
        Router::new().fallback(asset)
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used, clippy::expect_used)]
    mod tests {
        use super::router;
        use axum::body::Body;
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;

        async fn body_text(resp: axum::response::Response) -> String {
            let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
                .await
                .unwrap();
            String::from_utf8_lossy(&bytes).into_owned()
        }

        #[tokio::test]
        async fn embed_ui_serves_index_and_spa_fallback() {
            let index = body_text(
                router()
                    .oneshot(Request::get("/").body(Body::empty()).unwrap())
                    .await
                    .unwrap(),
            )
            .await;
            assert!(index.contains("<html") || index.contains("<!doctype html>"));

            let spa = body_text(
                router()
                    .oneshot(Request::get("/invoices/123").body(Body::empty()).unwrap())
                    .await
                    .unwrap(),
            )
            .await;
            assert_eq!(spa, index, "unknown SPA routes fall back to index.html");

            let not_found = router()
                .oneshot(
                    Request::get("/../../etc/passwd")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(not_found.status(), StatusCode::NOT_FOUND);

            let api_miss = router()
                .oneshot(Request::get("/api/nope").body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(api_miss.status(), StatusCode::NOT_FOUND);

            let spa_resp = router()
                .oneshot(Request::get("/invoices/123").body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(spa_resp.headers()["content-type"], "text/html");
        }
    }
}

#[cfg(not(feature = "embed-ui"))]
mod from_dir {
    use super::{is_api_path, mime_for};
    use axum::Router;
    use axum::extract::State;
    use axum::http::{HeaderValue, StatusCode, header};
    use axum::response::{IntoResponse, Response};
    use std::path::PathBuf;

    #[derive(Clone)]
    struct UiDir(PathBuf);

    async fn asset(State(dir): State<UiDir>, uri: axum::http::Uri) -> Response {
        let requested = uri.path().trim_start_matches('/');
        let path = if requested.is_empty() {
            "index.html"
        } else {
            requested
        };
        if path.split('/').any(|seg| seg == "..") || is_api_path(path) {
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
        match std::fs::read(dir.0.join(path)) {
            Ok(bytes) => (
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(mime_for(path)),
                )],
                bytes,
            )
                .into_response(),
            Err(_) => match std::fs::read(dir.0.join("index.html")) {
                Ok(bytes) => (
                    [(header::CONTENT_TYPE, HeaderValue::from_static("text/html"))],
                    bytes,
                )
                    .into_response(),
                Err(_) => (StatusCode::NOT_FOUND, "not found").into_response(),
            },
        }
    }

    async fn not_available() -> Response {
        (
            StatusCode::NOT_FOUND,
            "UI is not embedded and no --ui-dir was provided",
        )
            .into_response()
    }

    pub fn router(ui_dir: Option<PathBuf>) -> Router {
        match ui_dir {
            Some(dir) => Router::new().fallback(asset).with_state(UiDir(dir)),
            None => Router::new().fallback(not_available),
        }
    }
}
