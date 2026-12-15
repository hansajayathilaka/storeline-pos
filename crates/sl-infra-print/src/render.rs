//! The [`Renderer`] implementation: dispatches a [`RenderJob`] to the right
//! template and turns the raw control bytes into readable preview text.

use sl_app::error::AppResult;
use sl_app::render::{RenderFormat, RenderJob, RenderedDoc, Renderer};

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
                Ok(RenderedDoc {
                    content: tokenize(&bytes),
                    format: RenderFormat::Text,
                })
            }
            RenderJob::ThermalReceipt(req) => {
                let bytes = crate::templates::thermal_receipt::render(
                    &req.header,
                    &req.receipt,
                    usize::from(req.width_chars),
                );
                Ok(RenderedDoc {
                    content: tokenize(&bytes),
                    format: RenderFormat::Text,
                })
            }
            RenderJob::TagSheet(req) => {
                let bytes = crate::labels::dm_tag_sheet::render(
                    &req.header,
                    &req.tags,
                    &req.layout,
                    &req.price_code_key,
                    req.start_position,
                )?;
                Ok(RenderedDoc {
                    content: tokenize(&bytes),
                    format: RenderFormat::Text,
                })
            }
            RenderJob::A4Sheet(req) => {
                let svg = crate::labels::sheet::render(&req.labels, &req.layout)?;
                Ok(RenderedDoc {
                    content: svg,
                    format: RenderFormat::Svg,
                })
            }
            RenderJob::ThermalLabels(req) => {
                let bytes = crate::labels::thermal::render(&req.labels, &req.layout)?;
                Ok(RenderedDoc {
                    content: tokenize(&bytes),
                    format: RenderFormat::Text,
                })
            }
        }
    }
}
