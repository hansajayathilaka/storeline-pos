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
        ErrorCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// Build a full error response for an [`AppError`] (no `error_id`).
pub(crate) fn api_error_response(err: &AppError) -> Response {
    let api: ApiError = err.clone().into();
    (status_for(api.code), Json(api)).into_response()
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
    use super::*;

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
