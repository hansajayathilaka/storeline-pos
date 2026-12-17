//! `sl-infra-print` — ESC/P and ESC/POS renderers, labels, barcode output and
//! print sinks (backend plan §4.5).
//!
//! The [`PrintRenderer`] implements the `sl-app` [`Renderer`] port: it turns a
//! [`RenderJob`] into readable preview text (control bytes shown as `<ESC>`
//! tokens). Geometry floats are allowed here (they are denied in `sl-domain`
//! and `sl-app`).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod barcode;
pub mod escp;
pub mod escpos;
pub mod export;
pub mod labels;
pub mod pdf;
pub mod render;
pub mod sink;
#[cfg(windows)]
pub mod spool;
pub mod templates;
pub mod text_layout;

pub use render::PrintRenderer;
pub use sink::{FileSink, OutputSink};
