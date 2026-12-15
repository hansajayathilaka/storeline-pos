//! F01 authentication DTOs: first run, login, sessions, approvals, recovery.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// `app_status` (Public): whether first-run set-up is still needed (F01-AC-001).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct AppStatus {
    pub setup_required: bool,
    pub app_version: String,
    pub schema_version: i64,
}

/// `auth_setup_owner` (Public, F01-FR-001). Allowed only while no Owner exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SetupOwnerRequest {
    pub code: String,
    pub full_name: String,
    pub password: String,
    pub pin: String,
}

/// The one-time recovery code is shown once and never stored in readable form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SetupOwnerResponse {
    pub recovery_code: String,
    pub session: Session,
}

/// `auth_login` and `auth_switch_user`: user code + password, or + PIN when
/// one of the user's roles allows PIN login (F01-FR-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LoginRequest {
    pub user_code: String,
    pub secret: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SessionUser {
    pub id: i64,
    pub code: String,
    pub full_name: String,
    pub roles: Vec<String>,
}

/// A logged-in session (PA-10): permissions, business date and the settings the
/// user may read (owner-only keys are left out unless permitted, F02-AC-003).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct Session {
    pub token: String,
    pub user: SessionUser,
    pub permissions: Vec<String>,
    pub business_date: String,
    pub idle_minutes: i64,
    #[ts(type = "Record<string, unknown>")]
    pub settings: BTreeMap<String, serde_json::Value>,
}

/// `auth_approve` (F01-FR-007): approver code + PIN/password + reason → a
/// single-use token for `action`, valid for 2 minutes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApproveRequest {
    pub action: String,
    pub approver_code: String,
    pub secret: String,
    pub reason: String,
    /// The entity the approval is for (`item` + id for a last-cost change). A
    /// bound token is refused for any other entity. Required for
    /// `items.last_cost.approve`.
    #[serde(default)]
    #[ts(optional)]
    pub entity_type: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub entity_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct ApproveResponse {
    pub approval_token: String,
    pub approver_name: String,
    pub expires_at: String,
}

/// `auth_change_secret` (F01-FR-005): the current password proves identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChangeSecretRequest {
    pub current_password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub new_password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub new_pin: Option<String>,
}

/// `auth_recover_owner` (Public, F01-FR-010).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RecoverOwnerRequest {
    pub user_code: String,
    pub recovery_code: String,
    pub new_password: String,
}

/// A new recovery code replaces the used one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RecoverOwnerResponse {
    pub recovery_code: String,
}
