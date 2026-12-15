//! The error body every command returns on failure (architecture §4).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Machine-readable error code. Adapters map it to a transport status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// Input failed validation; `details.errors` lists `FieldError`s.
    Validation,
    /// The session lacks the permission.
    Forbidden,
    NotFound,
    /// Duplicate key, stale `row_version`, or an entity in use.
    Conflict,
    /// Wrong user code, password or PIN.
    AuthInvalid,
    /// Too many failed attempts (SEC-003); `details.locked_until`.
    AuthLocked,
    /// No session, or it ended (logout, idle timeout, restart).
    AuthRequired,
    /// The database has no Owner yet (F01-AC-001).
    SetupRequired,
    /// The change would leave no active Owner (F01-BR-003).
    LastOwner,
    PeriodClosed,
    /// A supervisor approval token is missing, expired, used or for another action.
    ApprovalRequired,
    /// The printer or print output rejected or could not take the job. The
    /// message is safe to show; the adapter does not log it as an internal error.
    PrintFailed,
    /// Unexpected failure; `error_id` matches the log line.
    Internal,
}

impl ErrorCode {
    /// The wire name (`"VALIDATION"`, …).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Validation => "VALIDATION",
            Self::Forbidden => "FORBIDDEN",
            Self::NotFound => "NOT_FOUND",
            Self::Conflict => "CONFLICT",
            Self::AuthInvalid => "AUTH_INVALID",
            Self::AuthLocked => "AUTH_LOCKED",
            Self::AuthRequired => "AUTH_REQUIRED",
            Self::SetupRequired => "SETUP_REQUIRED",
            Self::LastOwner => "LAST_OWNER",
            Self::PeriodClosed => "PERIOD_CLOSED",
            Self::ApprovalRequired => "APPROVAL_REQUIRED",
            Self::PrintFailed => "PRINT_FAILED",
            Self::Internal => "INTERNAL",
        }
    }
}

/// The error body. `details` carries structured context (field errors, the
/// existing entry of a duplicate, `locked_until`); `error_id` is set for
/// `INTERNAL` errors by the adapter that logged them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "Record<string, unknown>")]
    pub details: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_serialises_screaming_snake() {
        for code in [
            ErrorCode::Validation,
            ErrorCode::AuthRequired,
            ErrorCode::SetupRequired,
            ErrorCode::LastOwner,
            ErrorCode::ApprovalRequired,
            ErrorCode::PrintFailed,
            ErrorCode::Internal,
        ] {
            let json = serde_json::to_string(&code).unwrap();
            assert_eq!(json, format!("\"{}\"", code.as_str()));
        }
    }

    #[test]
    fn api_error_omits_absent_optionals() {
        let e = ApiError {
            code: ErrorCode::NotFound,
            message: "x".into(),
            details: None,
            error_id: None,
        };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"code":"NOT_FOUND","message":"x"}"#
        );
    }
}
