//! F01/F02 administration DTOs: users, roles, company, settings, number series,
//! printer profiles.

use crate::permissions::PermissionDef;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ── Users (F01-FR-003) ────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct User {
    pub id: i64,
    pub code: String,
    pub full_name: String,
    pub role_codes: Vec<String>,
    pub is_active: bool,
    pub has_pin: bool,
    pub locked_until: Option<String>,
    pub last_login_at: Option<String>,
    pub default_printer_profile_id: Option<i64>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct UsersListRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct UsersListResponse {
    pub users: Vec<User>,
}

/// `users_get`, `users_deactivate`, `users_unlock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct UserIdRequest {
    pub id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct UsersCreateRequest {
    pub client_request_id: String,
    pub code: String,
    pub full_name: String,
    pub role_codes: Vec<String>,
    pub password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_printer_profile_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct UsersUpdateRequest {
    pub id: i64,
    pub full_name: String,
    pub role_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_active: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_printer_profile_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

/// Owner resets a user's password and/or PIN; at least one is required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct UsersResetSecretRequest {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pin: Option<String>,
}

// ── Roles (F01-FR-004) ────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct Role {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub is_system: bool,
    pub permissions: Vec<String>,
    pub allows_pin: bool,
    pub idle_minutes: i64,
    pub backdate_days: i64,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RolesListResponse {
    pub roles: Vec<Role>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RoleCodeRequest {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RolesCreateRequest {
    pub client_request_id: String,
    pub code: String,
    pub name: String,
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub allows_pin: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub idle_minutes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub backdate_days: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RolesUpdateRequest {
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub allows_pin: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub idle_minutes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub backdate_days: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PermissionsCatalogueResponse {
    pub permissions: Vec<PermissionDef>,
}

// ── Company profile (F02-FR-001) ──────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct CompanyProfile {
    pub business_name: String,
    pub proprietor: String,
    pub address1: String,
    pub address2: String,
    pub address3: String,
    pub phone1: String,
    pub phone2: String,
    pub email: String,
    pub registration_no: String,
    pub tax_registration_no: String,
    pub tagline: String,
    pub document_footer: String,
    /// `0` until the profile is first saved.
    pub row_version: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CompanyUpdateRequest {
    pub business_name: String,
    #[serde(default)]
    pub proprietor: String,
    #[serde(default)]
    pub address1: String,
    #[serde(default)]
    pub address2: String,
    #[serde(default)]
    pub address3: String,
    #[serde(default)]
    pub phone1: String,
    #[serde(default)]
    pub phone2: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub registration_no: String,
    #[serde(default)]
    pub tax_registration_no: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub document_footer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

// ── Settings (F02-FR-003, catalogue F02 §4) ───────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SettingType {
    Bool,
    Int,
    Pct,
    Enum,
    Text,
    IntList,
    PriceCodeKey,
    Time,
    Folder,
}

/// One setting with its current value (override or default).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SettingDef {
    pub key: String,
    pub module: String,
    #[serde(rename = "type")]
    pub setting_type: SettingType,
    #[ts(type = "string | number | boolean | number[]")]
    pub value: serde_json::Value,
    #[ts(type = "string | number | boolean | number[]")]
    pub default: serde_json::Value,
    /// Enum options; empty for other types.
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max: Option<i64>,
    pub description_key: String,
    pub owner_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct SettingsResponse {
    pub settings: Vec<SettingDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SettingValue {
    pub key: String,
    #[ts(type = "string | number | boolean | number[]")]
    pub value: serde_json::Value,
}

/// All values are validated first; nothing is saved unless every one is valid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SettingsUpdateRequest {
    pub values: Vec<SettingValue>,
}

// ── Number series (F02-FR-002) ────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct NumberSeries {
    pub doc_type: String,
    pub prefix: String,
    pub next_number: i64,
    pub padding: i64,
    pub yearly_reset: bool,
    pub last_used: i64,
    /// What the next document number will look like.
    pub preview: String,
    pub row_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct NumberSeriesListResponse {
    pub series: Vec<NumberSeries>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct NumberSeriesUpdateRequest {
    pub doc_type: String,
    pub prefix: String,
    pub next_number: i64,
    pub padding: i64,
    pub yearly_reset: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

// ── Printer profiles (F02-FR-004, F19) ────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PrinterKind {
    DotMatrix,
    Thermal,
    A4,
    A5,
    Pdf,
}

impl PrinterKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DotMatrix => "DOT_MATRIX",
            Self::Thermal => "THERMAL",
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::Pdf => "PDF",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::DotMatrix,
            Self::Thermal,
            Self::A4,
            Self::A5,
            Self::Pdf,
        ]
        .into_iter()
        .find(|k| k.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrinterProfile {
    pub id: i64,
    pub name: String,
    pub kind: PrinterKind,
    pub os_printer_name: Option<String>,
    pub columns: Option<i64>,
    pub lines_per_page: Option<i64>,
    pub condensed: bool,
    pub cut_paper: bool,
    pub drawer_kick: bool,
    /// Mapped as the shop-wide printer for at least one document type.
    pub is_default: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrinterProfilesListResponse {
    pub profiles: Vec<PrinterProfile>,
}

/// One document → printer mapping; `user_id = null` is the shop-wide default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DocumentPrinterMapEntry {
    pub doc_type: String,
    pub user_id: Option<i64>,
    pub printer_profile_id: i64,
    pub copies: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct DocumentPrinterMapResponse {
    pub entries: Vec<DocumentPrinterMapEntry>,
}
