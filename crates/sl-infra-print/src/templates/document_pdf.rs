//! A4 and A5 documents as PDF (F19-FR-006). The same layout as the text templates
//! (`document::layout_pages`) is drawn with Courier, one PDF page per physical
//! page, with `Page x of y` from the layout.

use super::document::{Item, layout_pages};
use crate::pdf::{PageBuilder, write};
use sl_app::render::{DocumentRender, Medium};

/// Page margin in millimetres.
const MARGIN_MM: f64 = 12.0;
/// Monospace advance width in em.
const ADVANCE_EM: f64 = 0.6;
/// Line pitch as a multiple of the font size.
const LINE_PITCH: f64 = 1.35;

/// Page size in millimetres (width, height) for a medium.
pub fn page_mm(medium: Medium) -> (f64, f64) {
    match medium {
        Medium::A5 => (148.0, 210.0),
        _ => (210.0, 297.0),
    }
}

/// Font size (mm) that fits `columns` characters across the printable width.
pub fn font_size_mm(medium: Medium, columns: u16) -> f64 {
    let (w, _) = page_mm(medium);
    let usable = w - 2.0 * MARGIN_MM;
    (usable / f64::from(columns.max(20))) / ADVANCE_EM
}

/// Render an A4 or A5 document to one PDF file holding every page. Returns the
/// bytes and the page count.
pub fn render(req: &DocumentRender) -> (Vec<u8>, u32) {
    let medium = req.medium;
    let (w, h) = page_mm(medium);
    let size = font_size_mm(medium, req.width);
    let pitch = size * LINE_PITCH;
    let pages = layout_pages(req);
    let mut builders = Vec::with_capacity(pages.len().max(1));
    for items in &pages {
        let mut page = PageBuilder::new(w, h);
        let mut y = MARGIN_MM + size;
        for item in items {
            if let Item::Text { text, bold } = item {
                if y > h - MARGIN_MM + size * 0.5 {
                    break;
                }
                page.text(MARGIN_MM, y, size, *bold, text);
            }
            y += pitch;
        }
        builders.push(page);
    }
    if builders.is_empty() {
        builders.push(PageBuilder::new(w, h));
    }
    let count = u32::try_from(builders.len()).unwrap_or(u32::MAX);
    (write(&builders), count)
}
