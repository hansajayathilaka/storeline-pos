//! The application error: an [`ErrorCode`] plus a message and optional details.
//! Adapters turn it into the contract's [`ApiError`].

use serde_json::json;
use sl_contract::dto::FieldError;
use sl_contract::{ApiError, ErrorCode};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Error)]
#[error("{}: {message}", code.as_str())]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub details: Option<serde_json::Value>,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    #[must_use]
    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }

    /// One invalid field.
    pub fn invalid(field: &str, code: &str, message: impl Into<String>) -> Self {
        Self::fields(vec![FieldError {
            field: field.to_string(),
            line_no: None,
            code: code.to_string(),
            message: message.into(),
        }])
    }

    /// Several invalid fields; the message is the first one.
    pub fn fields(errors: Vec<FieldError>) -> Self {
        let message = errors
            .first()
            .map_or_else(|| "Invalid input".to_string(), |e| e.message.clone());
        Self::new(ErrorCode::Validation, message).with_details(json!({ "errors": errors }))
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Forbidden, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message)
    }

    pub fn auth_required(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::AuthRequired, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// A stale `row_version` (architecture §4 concurrency).
    pub fn stale(entity: &str) -> Self {
        Self::conflict(format!(
            "This {entity} was changed by someone else. Reload and try again."
        ))
        .with_details(json!({ "reason": "STALE_ROW_VERSION" }))
    }
}

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        Self {
            code: e.code,
            message: e.message,
            details: e.details,
            error_id: None,
        }
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::internal(format!("json: {e}"))
    }
}
