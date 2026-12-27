//! F03 reference-list DTOs. One generic entry shape covers every list; fields
//! that a list does not have are `null`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RefKind {
    Category,
    Make,
    VehicleBrand,
    VehicleModel,
    Country,
    Unit,
    Bank,
}

impl RefKind {
    pub const ALL: [Self; 7] = [
        Self::Category,
        Self::Make,
        Self::VehicleBrand,
        Self::VehicleModel,
        Self::Country,
        Self::Unit,
        Self::Bank,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Category => "CATEGORY",
            Self::Make => "MAKE",
            Self::VehicleBrand => "VEHICLE_BRAND",
            Self::VehicleModel => "VEHICLE_MODEL",
            Self::Country => "COUNTRY",
            Self::Unit => "UNIT",
            Self::Bank => "BANK",
        }
    }

    /// Units are keyed by `code` (items reference `units.code`); every other
    /// list is keyed by `id`.
    #[must_use]
    pub const fn keyed_by_code(self) -> bool {
        matches!(self, Self::Unit)
    }
}

/// `M` motorcycle, `T` three-wheeler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum VehicleType {
    M,
    T,
}

impl VehicleType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::M => "M",
            Self::T => "T",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RefEntry {
    pub kind: RefKind,
    /// `null` for units (keyed by code).
    pub id: Option<i64>,
    /// Units and banks.
    pub code: Option<String>,
    pub name: String,
    pub is_active: bool,
    /// Categories.
    pub parent_id: Option<i64>,
    pub default_margin_bp: Option<i32>,
    /// Categories and vehicle models (used in item code suggestions).
    pub short_code: Option<String>,
    /// Vehicle models.
    pub brand_id: Option<i64>,
    pub brand_name: Option<String>,
    pub vehicle_type: Option<VehicleType>,
    /// Units.
    pub allows_decimal: Option<bool>,
    /// `null` for units (no concurrency column).
    pub row_version: Option<i64>,
}

/// Identifies one entry: `id`, or `code` for units.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RefKey {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RefdataListRequest {
    pub kind: RefKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RefdataListResponse {
    pub entries: Vec<RefEntry>,
}

/// The editable fields of an entry. Fields a list does not have must be absent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RefFields {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub default_margin_bp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub short_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub brand_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub vehicle_type: Option<VehicleType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub allows_decimal: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RefdataCreateRequest {
    pub client_request_id: String,
    pub kind: RefKind,
    pub fields: RefFields,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RefdataUpdateRequest {
    pub kind: RefKind,
    pub key: RefKey,
    pub fields: RefFields,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub row_version: Option<i64>,
}

/// `refdata_deactivate`, `refdata_reactivate`, `refdata_delete`, `refdata_usage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RefdataKeyRequest {
    pub kind: RefKind,
    pub key: RefKey,
}

/// F03-FR-004: every reference to `source` moves to `target`; `source` is
/// deactivated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RefdataMergeRequest {
    pub kind: RefKind,
    pub source: RefKey,
    pub target: RefKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RefUsageCount {
    /// What refers to the entry (`items`, `item_fitments`, `vehicle_models`, …).
    pub entity: String,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RefUsage {
    pub total: i64,
    pub by_entity: Vec<RefUsageCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct RefdataMergeResponse {
    pub moved: RefUsage,
    /// Source fitments dropped because the item already fits the target (F03-FR-004).
    pub duplicate_fitments_removed: i64,
    pub target: RefEntry,
}
