//! F14 price tags and barcode labels: templates, jobs, preview, print and the
//! decode helper (backend plan §6.2).

use crate::print::RenderFormat;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The three built-in template kinds (F14-FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LabelTemplateKind {
    DotMatrix,
    A4Sheet,
    Thermal,
}

impl LabelTemplateKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DotMatrix => "DOT_MATRIX",
            Self::A4Sheet => "A4_SHEET",
            Self::Thermal => "THERMAL",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::DotMatrix, Self::A4Sheet, Self::Thermal]
            .into_iter()
            .find(|k| k.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct LabelTemplate {
    pub id: i64,
    pub name: String,
    pub kind: LabelTemplateKind,
    /// The `layout_json` column (geometry and fields).
    #[ts(type = "Record<string, unknown>")]
    pub layout: serde_json::Value,
    pub version: i64,
    pub is_builtin: bool,
    pub is_default: bool,
    pub is_active: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct LabelTemplatesResponse {
    pub templates: Vec<LabelTemplate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelItemQty {
    pub item_id: i64,
    pub qty: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsJobFromItemsRequest {
    pub client_request_id: String,
    pub template_id: i64,
    pub items: Vec<LabelItemQty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_id: Option<i64>,
}

/// One line of a label job (F14 §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct LabelJobLine {
    pub line_no: i64,
    pub item_id: i64,
    pub item_code: String,
    pub qty: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct LabelJob {
    pub id: i64,
    pub created_at: String,
    pub user_id: i64,
    pub template_id: i64,
    pub template_name: String,
    pub source_type: String,
    pub source_id: Option<i64>,
    pub start_position: i64,
    pub total_labels: i64,
    pub printed_at: Option<String>,
    pub printer_profile_id: Option<i64>,
    pub status: String,
    pub lines: Vec<LabelJobLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsPreviewRequest {
    pub job_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub start_position: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct LabelPreviewResponse {
    pub job_id: i64,
    pub template_id: i64,
    pub format: RenderFormat,
    pub content: String,
    /// Sheets (or A4 pages) the job needs.
    pub pages: i64,
    pub start_position: i64,
    /// Sheet positions (1-based) that receive a label in this render.
    pub used_positions: Vec<i64>,
    pub next_position: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsPrintRequest {
    pub client_request_id: String,
    pub job_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub printer_profile_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub start_position: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct LabelPrintResponse {
    pub job: LabelJob,
    pub printed_labels: i64,
    pub pages: i64,
    pub next_position: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsReprintRequest {
    pub job_id: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelTemplateUpdateRequest {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    #[ts(type = "Record<string, unknown>")]
    pub layout: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsDecodeRequest {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct LabelsDecodeResponse {
    /// The decoded amount in cents.
    pub amount: i64,
    /// A human-readable form, e.g. `Rs 605.00`.
    pub text: String,
}

/// F14-FR-001: a label job from a posted GRN. Lines default to each GRN line's
/// `label_qty`; `lines` overrides quantities by `line_no` (0 leaves a line out).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsJobFromGrnRequest {
    pub client_request_id: String,
    pub grn_id: i64,
    pub template_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lines: Option<Vec<LabelsJobFromGrnLine>>,
    /// Where printing starts on a sheet (F14-FR-004). Default: the sheet's next free position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub start_position: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsJobFromGrnLine {
    pub line_no: i64,
    pub qty: i64,
}

/// F14-FR-001: a label job from a posted stock count. Each line defaults to the counted whole
/// units of its item (fractions are dropped; a line under one unit is left out). `lines`
/// overrides quantities by `line_no` (0 leaves a line out).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsJobFromCountRequest {
    pub client_request_id: String,
    pub count_id: i64,
    pub template_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lines: Option<Vec<LabelsJobFromCountLine>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub start_position: Option<i64>,
}

/// One quantity override of a count-sourced job, by the count line number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsJobFromCountLine {
    pub line_no: i64,
    pub qty: i64,
}

/// F14-FR-001: a label job from the price change report (F18) for a period. Every item with a
/// selling price or cost change in the period gets `qty_per_item` labels (default one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelsJobFromPriceChangeRequest {
    pub client_request_id: String,
    pub template_id: i64,
    /// Business dates, `YYYY-MM-DD`, both inclusive.
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub qty_per_item: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub start_position: Option<i64>,
}

/// F19-FR-007 / F14-FR-012: a new label template. The layout is checked and missing keys take
/// the kind's defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LabelTemplateCreateRequest {
    pub client_request_id: String,
    pub name: String,
    pub kind: LabelTemplateKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    #[ts(type = "Record<string, unknown>")]
    pub layout: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub is_default: Option<bool>,
}
