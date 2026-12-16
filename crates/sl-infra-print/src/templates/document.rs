//! Generic document layout (F19-FR-003..006): any posted document built as a
//! [`DocumentView`] is laid out here once, as pages of [`Item`]s, and then
//! emitted as ESC/P text (dot-matrix), ESC/POS text (thermal) or one SVG page per
//! sheet (A4/A5).

use crate::escp::Escp;
use crate::escpos::EscPos;
use crate::text_layout::{center, format_money, pad_left, pad_right, truncate};
use sl_app::render::{CompanyHeader, DocColumn, DocumentRender, DocumentView, Medium};

/// The rule under column headers and the totals block width (chars).
const TOTALS_LABEL_W: usize = 20;
const TOTALS_AMOUNT_W: usize = 10;
/// Smallest width a flexible column is ever given.
const MIN_FLEX: usize = 6;
/// Lines kept free at the bottom of a page for the continued marker.
const CONTINUED: &str = "*** CONTINUED ON NEXT PAGE ***";

/// One printed line, already fitted to the text width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Text {
        text: String,
        bold: bool,
    },
    Blank,
    /// Start of the next physical page (ESC/P form feed; SVG pages are split by the caller).
    FormFeed,
}

fn plain(text: impl Into<String>) -> Item {
    Item::Text {
        text: text.into(),
        bold: false,
    }
}

fn bold(text: impl Into<String>) -> Item {
    Item::Text {
        text: text.into(),
        bold: true,
    }
}

fn centered(text: &str, width: usize) -> Item {
    plain(center(text, width))
}

/// The company block at the top of every page.
fn header_items(header: &CompanyHeader, width: usize) -> Vec<Item> {
    let mut out = vec![Item::Text {
        text: center(&header.name, width),
        bold: true,
    }];
    for addr in [&header.address1, &header.address2, &header.address3] {
        if !addr.is_empty() {
            out.push(centered(addr, width));
        }
    }
    let mut phone = header.phone1.clone();
    if !header.phone2.is_empty() {
        phone.push_str("  ");
        phone.push_str(&header.phone2);
    }
    if !phone.is_empty() {
        out.push(centered(&format!("Ph: {phone}"), width));
    }
    if !header.tagline.is_empty() {
        out.push(centered(&header.tagline, width));
    }
    out.push(Item::Blank);
    out
}

/// Column widths that fit `width`: fixed columns keep their width (scaled down
/// when they would leave no room for a flexible column), the flexible column
/// takes the rest.
pub fn fit_columns(columns: &[DocColumn], width: usize) -> Vec<usize> {
    let has_flex = columns.iter().any(|c| c.flex);
    let fixed_sum: usize = columns.iter().filter(|c| !c.flex).map(|c| c.width).sum();
    let budget = if has_flex {
        width.saturating_sub(MIN_FLEX)
    } else {
        width
    };
    let scale = |w: usize| -> usize {
        if fixed_sum <= budget || fixed_sum == 0 {
            w
        } else {
            (w * budget / fixed_sum).max(3)
        }
    };
    let fixed: Vec<usize> = columns
        .iter()
        .map(|c| if c.flex { 0 } else { scale(c.width) })
        .collect();
    let used: usize = fixed.iter().sum();
    let flex_n = columns.iter().filter(|c| c.flex).count().max(1);
    let flex_w = width.saturating_sub(used) / flex_n;
    columns
        .iter()
        .zip(fixed)
        .map(|(c, w)| if c.flex { flex_w.max(MIN_FLEX) } else { w })
        .collect()
}

/// One table line: each cell fitted to its column, right-aligned where asked.
fn table_line(cells: &[String], columns: &[DocColumn], widths: &[usize]) -> String {
    let mut out = String::new();
    for ((cell, col), w) in cells.iter().zip(columns).zip(widths) {
        let fitted = truncate(cell, *w);
        if col.right {
            out.push_str(&pad_left(&fitted, *w));
        } else {
            out.push_str(&pad_right(&fitted, *w));
        }
    }
    out
}

fn header_row_items(columns: &[DocColumn], widths: &[usize], width: usize) -> Vec<Item> {
    let headers: Vec<String> = columns.iter().map(|c| c.header.clone()).collect();
    vec![
        plain(table_line(&headers, columns, widths)),
        plain("-".repeat(width)),
    ]
}

/// Totals block, right-aligned as on the dot-matrix invoice.
fn totals_items(totals: &[(String, i64)], width: usize) -> Vec<Item> {
    let block = TOTALS_LABEL_W + TOTALS_AMOUNT_W;
    let indent = width.saturating_sub(block);
    totals
        .iter()
        .map(|(label, cents)| {
            plain(format!(
                "{}{}{}",
                " ".repeat(indent),
                pad_right(label, TOTALS_LABEL_W),
                pad_left(&format_money(*cents), TOTALS_AMOUNT_W)
            ))
        })
        .collect()
}

/// Signature captions: one slot per caption, each with a line to sign on.
fn signature_items(labels: &[String], width: usize) -> Vec<Item> {
    if labels.is_empty() {
        return Vec::new();
    }
    let slot = width / labels.len();
    let names: String = labels.iter().map(|l| pad_right(l, slot)).collect();
    let rules: String = labels
        .iter()
        .map(|_| {
            let rule = "_".repeat(slot.saturating_sub(4).max(1));
            pad_right(&format!("  {rule}"), slot)
        })
        .collect();
    vec![Item::Blank, Item::Blank, plain(names), plain(rules)]
}

/// The page layout: every physical page as its items.
pub fn layout_pages(req: &DocumentRender) -> Vec<Vec<Item>> {
    let doc: &DocumentView = &req.document;
    let width = usize::from(req.width).max(20);
    let per_page = usize::from(req.lines_per_page).max(1);
    let widths = fit_columns(&doc.columns, width);
    let chunks: Vec<&[Vec<String>]> = if doc.rows.is_empty() {
        vec![&[]]
    } else {
        doc.rows.chunks(per_page).collect()
    };
    let n = chunks.len();

    let mut pages = Vec::with_capacity(n);
    for (i, rows) in chunks.iter().enumerate() {
        let last = i + 1 == n;
        let mut items = header_items(&req.header, width);
        items.push(bold(center(&doc.title, width)));
        if let Some(marker) = &doc.status_marker {
            items.push(centered(marker, width));
        }
        if doc.copy_no > 1 {
            items.push(centered(&format!("COPY {}", doc.copy_no), width));
        }
        items.push(Item::Blank);
        for (label, value) in &doc.meta {
            // An empty value prints the bare caption, e.g. `Applied to:` above a table.
            if value.is_empty() {
                items.push(plain(format!("{label}:")));
            } else {
                items.push(plain(format!("{label}: {value}")));
            }
        }
        if !doc.meta.is_empty() {
            items.push(Item::Blank);
        }
        items.extend(header_row_items(&doc.columns, &widths, width));
        for row in *rows {
            items.push(plain(table_line(row, &doc.columns, &widths)));
        }
        if last {
            items.push(Item::Blank);
            items.extend(totals_items(&doc.totals, width));
            for note in &doc.notes {
                items.push(plain(truncate(note, width)));
            }
            if req.signature_lines {
                items.extend(signature_items(&doc.signature_labels, width));
            }
            if !req.header.footer.is_empty() {
                items.push(Item::Blank);
                items.push(centered(&req.header.footer, width));
            }
        } else {
            items.push(Item::Blank);
            items.push(centered(CONTINUED, width));
        }
        if req.page_numbers {
            items.push(plain(pad_left(&format!("Page {} of {n}", i + 1), width)));
        }
        pages.push(items);
    }
    pages
}

/// ESC/P (dot-matrix) or ESC/POS (thermal) bytes for every page, pages separated
/// by form feeds (ESC/P) or a cut (ESC/POS). Returns the bytes and the page count.
pub fn render_text(req: &DocumentRender) -> (Vec<u8>, u32) {
    let pages = layout_pages(req);
    let n = pages.len();
    match req.medium {
        Medium::Thermal => {
            let mut p = EscPos::new();
            p.init();
            for (i, items) in pages.iter().enumerate() {
                for item in items {
                    match item {
                        Item::Text { text, bold } => {
                            p.bold(*bold);
                            p.line(text);
                            p.bold(false);
                        }
                        Item::Blank | Item::FormFeed => p.blank_line(),
                    }
                }
                if i + 1 < n {
                    p.cut();
                }
            }
            p.blank_line();
            p.cut();
            (p.into_bytes(), u32::try_from(n).unwrap_or(u32::MAX))
        }
        _ => {
            let mut e = Escp::new();
            e.init();
            e.line_spacing_default();
            for (i, items) in pages.iter().enumerate() {
                if i > 0 {
                    e.form_feed();
                }
                for item in items {
                    match item {
                        Item::Text { text, bold } => {
                            e.bold(*bold);
                            e.line(text);
                            e.bold(false);
                        }
                        Item::Blank | Item::FormFeed => e.blank_line(),
                    }
                }
            }
            (e.into_bytes(), u32::try_from(n).unwrap_or(u32::MAX))
        }
    }
}
