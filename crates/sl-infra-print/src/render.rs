//! The [`Renderer`] implementation: dispatches a [`RenderJob`] to the right
//! template and turns the raw control bytes into readable preview text.

use sl_app::error::AppResult;
use sl_app::render::{Medium, RenderFormat, RenderJob, RenderedDoc, Renderer, ReportFileFormat};

/// Turn raw ESC/P or ESC/POS bytes into readable text: control sequences become
/// `<ESC>`, `<GS>`, `<FF>`, `<SI>`, `<DC2>` tokens, `LF` stays a newline, `CR`
/// is dropped, and other non-printable bytes become `<0xNN>`.
pub fn tokenize(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            0x1B => out.push_str("<ESC>"),
            0x1D => out.push_str("<GS>"),
            0x0C => out.push_str("<FF>"),
            0x0F => out.push_str("<SI>"),
            0x12 => out.push_str("<DC2>"),
            0x0A => out.push('\n'),
            0x0D => {}
            b if b.is_ascii_graphic() || b == b' ' => out.push(char::from(b)),
            b => out.push_str(&format!("<0x{b:02X}>")),
        }
    }
    out
}

/// The concrete renderer used by `sl-server`, `sl-cli` and the tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct PrintRenderer;

/// A text document: readable preview plus the raw bytes.
fn text_doc(bytes: Vec<u8>, pages: u32) -> RenderedDoc {
    RenderedDoc {
        content: tokenize(&bytes),
        format: RenderFormat::Text,
        payloads: vec![bytes],
        pages,
    }
}

/// Pages of a form-feed separated byte stream (a trailing form feed does not
/// start another page).
fn ff_pages(bytes: &[u8]) -> u32 {
    let n = bytes
        .split(|&b| b == 0x0C)
        .filter(|seg| seg.iter().any(|b| !b.is_ascii_whitespace()))
        .count();
    u32::try_from(n).unwrap_or(u32::MAX).max(1)
}

impl Renderer for PrintRenderer {
    fn render(&self, job: &RenderJob) -> AppResult<RenderedDoc> {
        match job {
            RenderJob::Invoice(req) => {
                let bytes = crate::templates::dm_invoice::render(
                    &req.header,
                    &req.invoice,
                    req.columns,
                    req.body_lines_per_page,
                );
                let pages = ff_pages(&bytes);
                Ok(text_doc(bytes, pages))
            }
            RenderJob::ThermalReceipt(req) => {
                let bytes = crate::templates::thermal_receipt::render(
                    &req.header,
                    &req.receipt,
                    usize::from(req.width_chars),
                    req.drawer_kick,
                );
                Ok(text_doc(bytes, 1))
            }
            RenderJob::TagSheet(req) => {
                let (bytes, sheets) = crate::labels::dm_tag_sheet::render(
                    &req.header,
                    &req.tags,
                    &req.layout,
                    &req.price_code_key,
                    req.start_position,
                )?;
                Ok(text_doc(bytes, sheets))
            }
            RenderJob::A4Sheet(req) => {
                let sheets =
                    crate::labels::sheet::render(&req.labels, &req.layout, req.start_position)?;
                let pages = u32::try_from(sheets.pages.len()).unwrap_or(u32::MAX);
                Ok(RenderedDoc {
                    // One valid SVG document with every page stacked; the
                    // payloads stay one standalone document per page.
                    content: sheets.preview,
                    format: RenderFormat::Svg,
                    payloads: sheets.pages.into_iter().map(String::into_bytes).collect(),
                    pages,
                })
            }
            RenderJob::ThermalLabels(req) => {
                let bytes = crate::labels::thermal::render(&req.labels, &req.layout)?;
                Ok(text_doc(bytes, 1))
            }
            RenderJob::ReportFile(req) => match req.format {
                ReportFileFormat::Csv => {
                    let text = crate::export::csv(&req.table);
                    Ok(RenderedDoc {
                        content: text.clone(),
                        format: RenderFormat::Text,
                        payloads: vec![text.into_bytes()],
                        pages: 1,
                    })
                }
                // The workbook is binary: its content is the file in base64.
                ReportFileFormat::Xlsx => {
                    let bytes = crate::export::xlsx(&req.table);
                    Ok(RenderedDoc {
                        content: crate::export::base64(&bytes),
                        format: RenderFormat::Text,
                        payloads: vec![bytes],
                        pages: 1,
                    })
                }
            },
            RenderJob::Document(req) => match req.medium {
                Medium::A4 | Medium::A5 => {
                    // One PDF file holds every page of the copy (F19-FR-006). The
                    // preview shows the same PDF, base64 encoded.
                    let (pdf, pages) = crate::templates::document_pdf::render(req);
                    Ok(RenderedDoc {
                        content: crate::export::base64(&pdf),
                        format: RenderFormat::Pdf,
                        payloads: vec![pdf],
                        pages,
                    })
                }
                Medium::DotMatrix | Medium::Thermal => {
                    let (bytes, pages) = crate::templates::document::render_text(req);
                    Ok(text_doc(bytes, pages.max(1)))
                }
            },
        }
    }
}
