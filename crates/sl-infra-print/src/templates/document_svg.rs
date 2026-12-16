//! A4 and A5 documents as SVG pages (F19-FR-006). This is the placeholder for the
//! PDF engine (spike S3): each page is a standalone, well-formed SVG with the same
//! monospace layout as the text templates. Geometry floats live here, which the
//! rules allow in `sl-infra-print`.

use super::document::{Item, layout_pages};
use sl_app::render::{DocumentRender, Medium};

/// Page margin in millimetres.
const MARGIN_MM: f64 = 12.0;
/// Monospace advance width in em.
const ADVANCE_EM: f64 = 0.6;
/// Line pitch as a multiple of the font size.
const LINE_PITCH: f64 = 1.35;

/// Page size in millimetres (width, height) for a medium.
fn page_mm(medium: Medium) -> (f64, f64) {
    match medium {
        Medium::A5 => (148.0, 210.0),
        _ => (210.0, 297.0),
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn num(x: f64) -> String {
    format!("{x:.2}")
}

/// Font size (mm) that fits `columns` characters across the printable width.
fn font_size(medium: Medium, columns: u16) -> f64 {
    let (w, _) = page_mm(medium);
    let usable = w - 2.0 * MARGIN_MM;
    (usable / f64::from(columns.max(20))) / ADVANCE_EM
}

/// The body of one page: one `<text>` per line.
fn page_body(items: &[Item], medium: Medium, columns: u16) -> String {
    let (_, h) = page_mm(medium);
    let size = font_size(medium, columns);
    let pitch = size * LINE_PITCH;
    let mut out = String::new();
    let mut y = MARGIN_MM + size;
    for item in items {
        if let Item::Text { text, bold } = item {
            if y > h - MARGIN_MM + size * 0.5 {
                break;
            }
            let weight = if *bold { " font-weight=\"bold\"" } else { "" };
            out.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-family=\"Courier New, Courier, monospace\" font-size=\"{}\"{weight} style=\"white-space:pre\">{}</text>",
                num(MARGIN_MM),
                num(y),
                num(size),
                escape(text)
            ));
        }
        y += pitch;
    }
    out
}

fn sheet(medium: Medium, body: &str) -> String {
    let (w, h) = page_mm(medium);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\
<rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>{body}</svg>"
    )
}

/// Render an A4 or A5 document. Returns one standalone SVG per page and a
/// preview document that stacks every page.
pub fn render(req: &DocumentRender) -> (Vec<String>, String) {
    let medium = req.medium;
    let (w, h) = page_mm(medium);
    let pages = layout_pages(req);
    let columns = req.width;
    let mut pages_svg = Vec::with_capacity(pages.len());
    let mut stacked = String::new();
    for (i, items) in pages.iter().enumerate() {
        let body = page_body(items, medium, columns);
        pages_svg.push(sheet(medium, &body));
        let top = (i as f64) * (h + 10.0);
        stacked.push_str(&format!(
            "<g transform=\"translate(0 {})\"><rect width=\"{w}\" height=\"{h}\" fill=\"#fff\" stroke=\"#999\" stroke-width=\"0.2\"/>{body}</g>",
            num(top)
        ));
    }
    let total_h = (pages.len().max(1) as f64) * (h + 10.0);
    let preview = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{}mm\" viewBox=\"0 0 {w} {}\">{stacked}</svg>",
        num(total_h),
        num(total_h)
    );
    (pages_svg, preview)
}
