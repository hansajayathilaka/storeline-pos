//! A small, dependency-free PDF 1.4 writer (F19-FR-006, A4/A5 documents).
//!
//! It supports what the document templates need: pages of a chosen size, text in
//! the standard Courier and Courier-Bold fonts (WinAnsi encoding) and straight
//! lines. Output is a complete file with a cross-reference table, so any PDF
//! reader opens it. Coordinates are millimetres from the top-left corner of the
//! page; the writer converts them to PDF points.
//!
//! Limits (documented in F19): only the Latin-1 range is printed. Characters
//! outside WinAnsi, such as Sinhala or Tamil script, print as `?` until an
//! embedded font is added.

use std::fmt::Write as _;

/// Points per millimetre.
const PT_PER_MM: f64 = 72.0 / 25.4;

/// One page: a size and its content stream.
#[derive(Debug, Clone)]
pub struct PageBuilder {
    width_mm: f64,
    height_mm: f64,
    content: String,
}

impl PageBuilder {
    #[must_use]
    pub fn new(width_mm: f64, height_mm: f64) -> Self {
        Self {
            width_mm,
            height_mm,
            content: String::new(),
        }
    }

    /// Text whose baseline sits `y_mm` below the top edge, starting `x_mm` from the
    /// left. `size_mm` is the font size in millimetres (the em height).
    pub fn text(&mut self, x_mm: f64, y_mm: f64, size_mm: f64, bold: bool, text: &str) {
        let font = if bold { "F2" } else { "F1" };
        let x = x_mm * PT_PER_MM;
        let y = (self.height_mm - y_mm) * PT_PER_MM;
        let size = size_mm * PT_PER_MM;
        let _ = writeln!(
            self.content,
            "BT /{font} {} Tf {} {} Td ({}) Tj ET",
            num(size),
            num(x),
            num(y),
            escape_text(text)
        );
    }

    /// A stroked line between two points given from the top-left corner.
    pub fn line(&mut self, x1_mm: f64, y1_mm: f64, x2_mm: f64, y2_mm: f64, width_mm: f64) {
        let h = self.height_mm;
        let _ = writeln!(
            self.content,
            "{} w {} {} m {} {} l S",
            num(width_mm * PT_PER_MM),
            num(x1_mm * PT_PER_MM),
            num((h - y1_mm) * PT_PER_MM),
            num(x2_mm * PT_PER_MM),
            num((h - y2_mm) * PT_PER_MM)
        );
    }
}

/// Format a PDF number: fixed point, no exponent, trailing zeros trimmed.
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Map text to WinAnsi bytes and escape the PDF string delimiters.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let code = u32::from(c);
        let byte = match code {
            0x20..=0x7E => code as u8,
            0xA0..=0xFF => code as u8,
            _ => b'?',
        };
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            // Other control characters would break the content stream.
            b if b < 0x20 => out.push(' '),
            b => {
                // Bytes above 0x7F are written as octal escapes so the stream stays ASCII.
                if b >= 0x80 {
                    let _ = write!(out, "\\{b:03o}");
                } else {
                    out.push(char::from(b));
                }
            }
        }
    }
    out
}

/// Build a complete PDF file from the pages, in order.
#[must_use]
pub fn write(pages: &[PageBuilder]) -> Vec<u8> {
    // Object numbers: 1 catalog, 2 page tree, 3 Courier, 4 Courier-Bold, then for
    // each page a page object and its content stream.
    let page_count = pages.len().max(1);
    let mut objects: Vec<Vec<u8>> = Vec::with_capacity(4 + 2 * page_count);
    let kids: String = (0..page_count)
        .map(|i| format!("{} 0 R", 5 + 2 * i))
        .collect::<Vec<_>>()
        .join(" ");
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(format!("<< /Type /Pages /Kids [{kids}] /Count {page_count} >>").into_bytes());
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec(),
    );
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    let blank = PageBuilder::new(210.0, 297.0);
    let pages: Vec<&PageBuilder> = if pages.is_empty() {
        vec![&blank]
    } else {
        pages.iter().collect()
    };
    for (i, page) in pages.iter().enumerate() {
        let contents = 6 + 2 * i;
        let w = num(page.width_mm * PT_PER_MM);
        let h = num(page.height_mm * PT_PER_MM);
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] \
                 /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {contents} 0 R >>"
            )
            .into_bytes(),
        );
        let mut stream = Vec::with_capacity(page.content.len() + 64);
        stream.extend_from_slice(
            format!("<< /Length {} >>\nstream\n", page.content.len()).as_bytes(),
        );
        stream.extend_from_slice(page.content.as_bytes());
        stream.extend_from_slice(b"endstream");
        objects.push(stream);
    }

    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f19_fr_006_pdf_has_header_pages_and_matching_xref() {
        let mut page = PageBuilder::new(210.0, 297.0);
        page.text(12.0, 20.0, 3.0, false, "Invoice (INV-000001) \\ \u{00e9}");
        page.line(12.0, 25.0, 198.0, 25.0, 0.2);
        let pdf = write(&[page.clone(), page]);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/Count 2"));
        assert!(text.contains("/MediaBox [0 0 595.276 841.89]"));
        assert!(text.trim_end().ends_with("%%EOF"));
        // The startxref offset points at the xref table, and each entry points at
        // the "N 0 obj" line it names. Work on bytes: the header has binary bytes.
        let marker = b"startxref\n";
        let at = pdf
            .windows(marker.len())
            .rposition(|w| w == marker)
            .expect("startxref");
        let digits: String = pdf[at + marker.len()..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .map(|&b| char::from(b))
            .collect();
        let xref_at: usize = digits.parse().expect("startxref offset");
        assert!(pdf[xref_at..].starts_with(b"xref\n"));
        let table = String::from_utf8_lossy(&pdf[xref_at..]).to_string();
        // The free entry, then catalog, pages, two fonts and two pages with contents.
        let entries: Vec<&str> = table.lines().skip(2).take(9).collect();
        assert_eq!(entries.len(), 9);
        for (n, entry) in entries.iter().enumerate().skip(1) {
            let offset: usize = entry[..10].parse().expect("offset");
            let expected = format!("{n} 0 obj");
            assert!(
                pdf[offset..].starts_with(expected.as_bytes()),
                "object {n} at {offset}"
            );
        }
    }

    #[test]
    fn f19_fr_006_text_escapes_delimiters_and_keeps_stream_ascii() {
        let escaped = escape_text("a(b)\\c\u{20ac}\u{00e9}");
        assert_eq!(escaped, "a\\(b\\)\\\\c?\\351");
        assert!(escaped.is_ascii());
    }

    #[test]
    fn f19_fr_006_numbers_are_trimmed() {
        assert_eq!(num(12.5), "12.5");
        assert_eq!(num(0.0), "0");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(595.2756), "595.276");
    }
}
