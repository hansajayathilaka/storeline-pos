//! F19 printing DTOs: preview a document against the built-in dot-matrix and
//! thermal templates (backend plan §4.6). Sample views only until posted
//! documents exist (M3/M4).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A document that can be previewed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DocType {
    Invoice,
    Receipt,
}

impl DocType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Invoice => "INVOICE",
            Self::Receipt => "RECEIPT",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Invoice, Self::Receipt]
            .into_iter()
            .find(|k| k.as_str() == s)
    }
}

/// Where the preview data comes from. Only [`PrintSource::Sample`] is available
/// until documents are posted (F19 §4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PrintSource {
    #[default]
    Sample,
    Document,
}

/// The format of a rendered document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RenderFormat {
    /// Fixed-width text with ESC/P or ESC/POS control sequences shown as tokens.
    Text,
    /// An SVG page (A4 label sheet).
    Svg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PrintPreviewRequest {
    pub doc_type: DocType,
    #[serde(default)]
    pub source: PrintSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub template_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub struct PrintPreviewResponse {
    pub doc_type: DocType,
    pub template_id: Option<i64>,
    pub format: RenderFormat,
    pub content: String,
    pub pages: i64,
    pub is_reprint: bool,
    pub copy_no: i64,
}
