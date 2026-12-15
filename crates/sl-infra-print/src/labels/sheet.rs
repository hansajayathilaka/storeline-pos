//! A4 label sheet (F14-FR-003): rows × columns of labels with a configurable
//! field list and an optional barcode, output as an SVG page until spike S3
//! picks the PDF engine (backend plan D-8).

use crate::barcode::{code128_modules, ean13_modules};
use crate::text_layout::format_money;
use serde::Deserialize;
use sl_app::error::{AppError, AppResult};
use sl_app::render::LabelView;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct A4SheetLayout {
    #[serde(default = "default_8")]
    pub rows: u16,
    #[serde(default = "default_3")]
    pub columns: u16,
    #[serde(default = "default_margins")]
    pub margins_mm: [f64; 4],
    #[serde(default = "default_60")]
    pub label_width_mm: f64,
    #[serde(default = "default_35")]
    pub label_height_mm: f64,
    #[serde(default = "default_fields")]
    pub fields: Vec<String>,
    #[serde(default)]
    pub barcode: bool,
}

fn default_8() -> u16 {
    8
}
fn default_3() -> u16 {
    3
}
fn default_margins() -> [f64; 4] {
    [15.0, 15.0, 15.0, 15.0]
}
fn default_60() -> f64 {
    60.0
}
fn default_35() -> f64 {
    35.0
}
fn default_fields() -> Vec<String> {
    vec![
        "code".to_string(),
        "description".to_string(),
        "selling_price".to_string(),
        "barcode".to_string(),
    ]
}

const PAGE_WIDTH: f64 = 210.0;
const PAGE_HEIGHT: f64 = 297.0;

fn parse_layout(layout: &serde_json::Value) -> AppResult<A4SheetLayout> {
    serde_json::from_value(layout.clone())
        .map_err(|e| AppError::internal(format!("a4 sheet layout: {e}")))
}

/// A fixed-decimal SVG coordinate (no scientific notation, no `-0`).
fn num(x: f64) -> String {
    let x = if x.abs() < 0.005 { 0.0 } else { x };
    if x.fract().abs() < 0.0001 {
        format!("{}", x.round() as i64)
    } else {
        format!("{x:.2}")
    }
}

fn text_line(x: f64, y: f64, size: f64, content: &str, bold: bool) -> String {
    let weight = if bold { " font-weight=\"bold\"" } else { "" };
    format!(
        "<text x=\"{}\" y=\"{}\" font-size=\"{}\"{weight}>{}</text>",
        num(x),
        num(y),
        num(size),
        escape(content)
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn barcode_svg(label: &LabelView, x: f64, y: f64, height: f64, xdim: f64) -> Option<String> {
    let barcode = label.barcode.as_ref()?;
    let modules = if barcode.len() == 13 && barcode.chars().all(|c| c.is_ascii_digit()) {
        ean13_modules(barcode).ok()?
    } else {
        code128_modules(barcode).ok()?
    };
    let mut rects = String::new();
    for (i, &m) in modules.iter().enumerate() {
        if m == 1 {
            rects.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#000\"/>",
                num(x + i as f64 * xdim),
                num(y),
                num(xdim),
                num(height)
            ));
        }
    }
    Some(format!(
        "<g>{rects}<text x=\"{}\" y=\"{}\" font-size=\"2.6\">{}</text></g>",
        num(x),
        num(y + height + 2.6),
        escape(barcode)
    ))
}

fn render_label(label: &LabelView, x: f64, y: f64, layout: &A4SheetLayout) -> AppResult<String> {
    let w = layout.label_width_mm;
    let h = layout.label_height_mm;
    let mut out = format!(
        "<g><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#999\"/>",
        num(x),
        num(y),
        num(w),
        num(h)
    );
    let mut ty = y + 4.0;
    for field in &layout.fields {
        match field.as_str() {
            "code" => {
                out.push_str(&text_line(x + 2.0, ty, 3.2, &label.code, true));
                ty += 4.0;
            }
            "description" => {
                out.push_str(&text_line(x + 2.0, ty, 2.8, &label.description, false));
                ty += 3.6;
            }
            "selling_price" => {
                out.push_str(&text_line(
                    x + 2.0,
                    ty,
                    3.2,
                    &format!("Rs {}", format_money(label.selling_price)),
                    false,
                ));
                ty += 4.0;
            }
            _ => {}
        }
    }
    if layout.fields.iter().any(|f| f == "barcode")
        && layout.barcode
        && let Some(bar) = barcode_svg(label, x + 2.0, y + h - 8.0, 5.0, 0.33)
    {
        out.push_str(&bar);
    }
    out.push_str("</g>");
    Ok(out)
}

/// Render an A4 sheet of labels to an SVG page.
pub fn render(labels: &[LabelView], layout: &serde_json::Value) -> AppResult<String> {
    let layout = parse_layout(layout)?;
    let rows = usize::from(layout.rows);
    let cols = usize::from(layout.columns).max(1);
    let [top, _right, _bottom, left] = layout.margins_mm;

    let mut groups = String::new();
    for row in 0..rows {
        for col in 0..cols {
            let idx = row * cols + col;
            let x = left + col as f64 * layout.label_width_mm;
            let y = top + row as f64 * layout.label_height_mm;
            if let Some(label) = labels.get(idx) {
                groups.push_str(&render_label(label, x, y, &layout)?);
            }
        }
    }

    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{PAGE_WIDTH}mm\" height=\"{PAGE_HEIGHT}mm\" \
         viewBox=\"0 0 {PAGE_WIDTH} {PAGE_HEIGHT}\">\
         <rect x=\"0\" y=\"0\" width=\"{PAGE_WIDTH}\" height=\"{PAGE_HEIGHT}\" fill=\"#fff\"/>{groups}</svg>"
    ))
}
