//! Dot-matrix tag sheet (F14-FR-003): 5 tags across, 4 text lines per tag, no
//! barcode (F14-BR-003). Geometry comes from `layout_json`; `start_position`
//! leaves earlier tags blank (F14-FR-004).

use crate::escp::Escp;
use crate::text_layout::pad_right;
use serde::Deserialize;
use sl_app::error::{AppError, AppResult};
use sl_app::render::{CompanyHeader, TagView};
use sl_domain::money::Money;
use sl_domain::price_code::PriceCodeKey;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct TagSheetLayout {
    #[serde(default = "default_136")]
    pub printer_columns: u16,
    #[serde(default = "default_true")]
    pub condensed: bool,
    #[serde(default = "default_5")]
    pub tags_across: u16,
    #[serde(default = "default_27")]
    pub tag_width: u16,
    #[serde(default)]
    pub gutter: u16,
    #[serde(default = "default_4")]
    pub lines_per_tag: u16,
    #[serde(default = "default_6")]
    pub row_pitch_lines: u16,
    #[serde(default)]
    pub top_margin_lines: u16,
    #[serde(default = "default_55")]
    pub positions_per_sheet: u16,
}

fn default_136() -> u16 {
    136
}
fn default_true() -> bool {
    true
}
fn default_5() -> u16 {
    5
}
fn default_27() -> u16 {
    27
}
fn default_4() -> u16 {
    4
}
fn default_6() -> u16 {
    6
}
fn default_55() -> u16 {
    55
}

fn parse_layout(layout: &serde_json::Value) -> AppResult<TagSheetLayout> {
    serde_json::from_value(layout.clone())
        .map_err(|e| AppError::internal(format!("tag sheet layout: {e}")))
}

fn tag_lines(
    tag: &TagView,
    shop_name: &str,
    key: &PriceCodeKey,
    width: usize,
) -> AppResult<[String; 4]> {
    let coded_selling = key
        .coded_selling_price(Money::from_cents(tag.selling_price))
        .map_err(|e| AppError::internal(format!("price code: {e}")))?;
    let coded_cost = key
        .coded_cost(Money::from_cents(tag.cost))
        .map_err(|e| AppError::internal(format!("price code: {e}")))?;
    let line3 = format!("{} {}", tag.model, tag.supplier_short_name)
        .trim()
        .to_string();
    let line4 = format!("{shop_name} {}", tag.bin).trim().to_string();
    Ok([
        pad_right(&tag.code, width),
        pad_right(&format!("{coded_selling}/{coded_cost}"), width),
        pad_right(&line3, width),
        pad_right(&line4, width),
    ])
}

/// How many sheets `count` tags need when the first tag goes to
/// `start_position` on a sheet of `positions` places.
#[must_use]
pub fn sheet_count(start_position: i64, count: usize, positions: i64) -> usize {
    let skipped = usize::try_from(start_position.max(1) - 1).unwrap_or(0);
    let per = usize::try_from(positions.max(1)).unwrap_or(1);
    (skipped + count).div_ceil(per).max(1)
}

/// Render a tag sheet to ESC/P bytes and the number of sheets. `tags` fill
/// positions from `start_position` and continue on further sheets (a form feed
/// between sheets); positions before the start are left blank.
pub fn render(
    header: &CompanyHeader,
    tags: &[TagView],
    layout: &serde_json::Value,
    price_code_key: &str,
    start_position: i64,
) -> AppResult<(Vec<u8>, u32)> {
    let layout = parse_layout(layout)?;
    let key = PriceCodeKey::parse(price_code_key)
        .map_err(|e| AppError::internal(format!("price code key: {e}")))?;

    let tags_across = usize::from(layout.tags_across).max(1);
    let tag_width = usize::from(layout.tag_width).max(1);
    let lines_per_tag = usize::from(layout.lines_per_tag);
    let positions = i64::from(layout.positions_per_sheet).max(1);
    if start_position < 1 || start_position > positions {
        return Err(AppError::invalid(
            "start_position",
            "OUT_OF_RANGE",
            format!("The start position must be between 1 and {positions}"),
        ));
    }

    let prepared: Vec<[String; 4]> = tags
        .iter()
        .map(|t| tag_lines(t, &header.name, &key, tag_width))
        .collect::<AppResult<Vec<_>>>()?;
    let sheets = sheet_count(start_position, prepared.len(), positions);

    let mut escp = Escp::new();
    escp.init();
    escp.line_spacing_default();
    if layout.condensed {
        escp.condensed_on();
    }
    let total_rows = (positions as usize).div_ceil(tags_across);
    for sheet in 0..sheets {
        for _ in 0..layout.top_margin_lines {
            escp.blank_line();
        }
        for row in 0..total_rows {
            for line_i in 0..lines_per_tag {
                let mut line = String::new();
                for col in 0..tags_across {
                    let pos = (row * tags_across + col) as i64 + 1;
                    // Global 0-based slot over all sheets; the first
                    // `start_position - 1` slots stay blank.
                    let slot = sheet as i64 * positions + pos - 1;
                    let cell = if pos > positions || slot < start_position - 1 {
                        " ".repeat(tag_width)
                    } else {
                        let idx = (slot - (start_position - 1)) as usize;
                        prepared
                            .get(idx)
                            .map(|l| l[line_i].clone())
                            .unwrap_or_else(|| " ".repeat(tag_width))
                    };
                    line.push_str(&cell);
                    if layout.gutter > 0 {
                        line.push_str(&" ".repeat(usize::from(layout.gutter)));
                    }
                }
                escp.line(&line);
            }
            let extra = usize::from(layout.row_pitch_lines).saturating_sub(lines_per_tag);
            for _ in 0..extra {
                escp.blank_line();
            }
        }
        if sheet + 1 < sheets {
            escp.form_feed();
        }
    }

    if layout.condensed {
        escp.condensed_off();
    }
    Ok((escp.into_bytes(), sheets as u32))
}
