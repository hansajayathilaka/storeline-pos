//! Thermal 80 mm label (F14-FR-003): one label per row, ESC/POS text plus a
//! native barcode (EAN-13 or Code 128 depending on the value).

use crate::escpos::EscPos;
use crate::text_layout::format_money;
use serde::Deserialize;
use sl_app::error::{AppError, AppResult};
use sl_app::render::LabelView;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ThermalLayout {
    #[serde(default = "default_42")]
    pub width_chars: u16,
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub barcode: bool,
}

fn default_42() -> u16 {
    42
}

fn parse_layout(layout: &serde_json::Value) -> AppResult<ThermalLayout> {
    serde_json::from_value(layout.clone())
        .map_err(|e| AppError::internal(format!("thermal label layout: {e}")))
}

fn barcode_kind(barcode: &str) -> u8 {
    if barcode.len() == 13 && barcode.chars().all(|c| c.is_ascii_digit()) {
        67 // EAN-13
    } else {
        73 // Code 128
    }
}

/// Render thermal labels to ESC/POS bytes.
pub fn render(labels: &[LabelView], layout: &serde_json::Value) -> AppResult<Vec<u8>> {
    let layout = parse_layout(layout)?;
    let mut p = EscPos::new();
    p.init();

    for label in labels {
        p.bold(true);
        p.line(&label.code);
        p.bold(false);
        if !label.description.is_empty() {
            p.line(&label.description);
        }
        if layout.fields.iter().any(|f| f == "selling_price") {
            p.line(&format!("Rs {}", format_money(label.selling_price)));
        }
        if layout.barcode
            && layout.fields.iter().any(|f| f == "barcode")
            && let Some(barcode) = &label.barcode
        {
            if barcode_kind(barcode) == 67 {
                p.barcode_ean13(barcode);
            } else {
                p.barcode_code128(barcode);
            }
        }
        p.blank_line();
    }
    p.cut();
    Ok(p.into_bytes())
}
