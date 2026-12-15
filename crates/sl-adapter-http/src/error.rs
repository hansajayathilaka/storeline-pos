//! Error → HTTP status mapping (backend plan §4.6) and the response builders.
//!
//! Every failure body is the contract's [`ApiError`], so the UI has one error
//! shape over HTTP and Tauri. `INTERNAL` errors (a panic caught by the adapter,
//! or a `JoinError` from `spawn_blocking`) carry an `error_id` that matches the
//! log line.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use sl_app::error::AppError;
use sl_contract::{ApiError, ErrorCode};

/// Map a contract [`ErrorCode`] to its HTTP status (backend plan §4.6).
#[must_use]
pub fn status_for(code: ErrorCode) -> StatusCode {
    match code {
        ErrorCode::Validation => StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Forbidden | ErrorCode::ApprovalRequired => StatusCode::FORBIDDEN,
        ErrorCode::NotFound => StatusCode::NOT_FOUND,
        ErrorCode::Conflict | ErrorCode::LastOwner | ErrorCode::PeriodClosed => {
            StatusCode::CONFLICT
        }
        ErrorCode::AuthInvalid | ErrorCode::AuthRequired => StatusCode::UNAUTHORIZED,
        ErrorCode::AuthLocked => StatusCode::LOCKED,
        ErrorCode::SetupRequired => StatusCode::PRECONDITION_REQUIRED,
        ErrorCode::PrintFailed => StatusCode::SERVICE_UNAVAILABLE,
        ErrorCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// Build a full error response for an [`AppError`]. An `INTERNAL` error never
/// shows its message (it can carry database text): the client gets a generic
/// message and an `error_id`, and the detail goes to the log under that id.
pub(crate) fn api_error_response(err: &AppError) -> Response {
    if err.code == ErrorCode::Internal {
        let error_id = uuid::Uuid::new_v4().to_string();
        tracing::error!(error_id = %error_id, detail = %err.message, "internal error");
        return internal_response(&error_id);
    }
    let api: ApiError = err.clone().into();
    (status_for(api.code), Json(api)).into_response()
}

/// A `403` with the contract error body.
pub(crate) fn forbidden_response(err: &AppError) -> Response {
    let api: ApiError = err.clone().into();
    (StatusCode::FORBIDDEN, Json(api)).into_response()
}

/// `404` for an unknown `/api/*` path, as a contract error body.
pub(crate) async fn not_found() -> Response {
    let api = ApiError {
        code: ErrorCode::NotFound,
        message: "Unknown API route".to_string(),
        details: None,
        error_id: None,
    };
    (StatusCode::NOT_FOUND, Json(api)).into_response()
}

/// `405` for a known `/api/*` path used with the wrong method.
pub(crate) async fn method_not_allowed() -> Response {
    let api = ApiError {
        code: ErrorCode::Validation,
        message: "This route accepts POST (commands) or GET (health, version) only".to_string(),
        details: None,
        error_id: None,
    };
    (StatusCode::METHOD_NOT_ALLOWED, Json(api)).into_response()
}

/// A fresh `INTERNAL` response with a logged `error_id`.
pub(crate) fn internal_response(error_id: &str) -> Response {
    let api = ApiError {
        code: ErrorCode::Internal,
        message: "Something went wrong. Please try again".to_string(),
        details: None,
        error_id: Some(error_id.to_string()),
    };
    (StatusCode::INTERNAL_SERVER_ERROR, Json(api)).into_response()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[tokio::test]
    async fn sec_008_internal_error_hides_database_text() {
        let leaked = AppError::internal("database: no such table: users_secret_column");
        let resp = api_error_response(&leaked);
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(!text.contains("users_secret_column"), "{text}");
        let body: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(body["code"], "INTERNAL");
        assert!(body["error_id"].as_str().is_some_and(|s| !s.is_empty()));
    }

    #[test]
    fn http_error_codes_map_to_status() {
        let cases = [
            (ErrorCode::Validation, StatusCode::UNPROCESSABLE_ENTITY),
            (ErrorCode::Forbidden, StatusCode::FORBIDDEN),
            (ErrorCode::ApprovalRequired, StatusCode::FORBIDDEN),
            (ErrorCode::NotFound, StatusCode::NOT_FOUND),
            (ErrorCode::Conflict, StatusCode::CONFLICT),
            (ErrorCode::LastOwner, StatusCode::CONFLICT),
            (ErrorCode::PeriodClosed, StatusCode::CONFLICT),
            (ErrorCode::AuthInvalid, StatusCode::UNAUTHORIZED),
            (ErrorCode::AuthRequired, StatusCode::UNAUTHORIZED),
            (ErrorCode::AuthLocked, StatusCode::LOCKED),
            (ErrorCode::SetupRequired, StatusCode::PRECONDITION_REQUIRED),
            (ErrorCode::Internal, StatusCode::INTERNAL_SERVER_ERROR),
        ];
        for (code, expected) in cases {
            assert_eq!(status_for(code), expected, "{code:?}");
        }
    }
}
