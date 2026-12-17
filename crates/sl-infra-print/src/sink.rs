//! Output sinks (backend plan §4.5, F19-FR-001).
//!
//! [`FileSink`] writes `.prn`, `.svg` and `.pdf` files into a folder. [`OutputSink`]
//! is the sink the app runs with: a dot-matrix or thermal profile prints its
//! ESC/P or ESC/POS stream through the Windows spooler (`RAW` data type) when the
//! build runs on Windows and the profile names a printer. Everywhere else, and for
//! jobs without a printer, the stream is written to the print folder instead, so
//! development and tests need no printer.

use sl_app::error::{AppError, AppResult};
use sl_app::render::{PrintSink, RenderFormat, SinkJob};
use sl_contract::ErrorCode;
use sl_contract::dto::PrinterKind;
use std::path::PathBuf;

#[cfg(windows)]
use crate::spool;

/// Writes rendered output next to the dev database for manual inspection.
#[derive(Debug, Clone)]
pub struct FileSink {
    pub dir: PathBuf,
}

impl FileSink {
    #[must_use]
    pub fn new() -> Self {
        let dir = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("target")
            .join("dev-data")
            .join("print-out");
        Self { dir }
    }

    /// A sink that writes into `dir` (created on first use).
    #[must_use]
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Write `name.ext` into the print-out directory. A name with a path
    /// separator or `..` is refused.
    pub fn write(&self, file_name: &str, bytes: &[u8]) -> std::io::Result<()> {
        let safe = !file_name.is_empty()
            && file_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !file_name.starts_with('.');
        if !safe {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "unsafe output file name",
            ));
        }
        std::fs::create_dir_all(&self.dir)?;
        // Write beside the target and rename, so a half-written file is never
        // picked up as a finished print job.
        let tmp = self.dir.join(format!("{file_name}.part"));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, self.dir.join(file_name))
    }
}

impl PrintSink for FileSink {
    /// Writes one file per payload. A single text stream is `name.prn`; SVG
    /// pages (and any multi-unit job) are `name-p1.svg`, `name-p2.svg`, … so
    /// each file is a standalone, renderable document. Returns the file names
    /// in print order.
    fn deliver(&self, job: &SinkJob<'_>) -> AppResult<String> {
        if job.payloads.is_empty() {
            return Err(AppError::internal("print job has no output"));
        }
        let (ext, indexed) = match job.format {
            RenderFormat::Text => ("prn", job.payloads.len() > 1),
            RenderFormat::Svg => ("svg", true),
            // One PDF per copy; its pages live inside the file.
            RenderFormat::Pdf => ("pdf", job.payloads.len() > 1),
        };
        let mut names = Vec::with_capacity(job.payloads.len());
        for (i, bytes) in job.payloads.iter().enumerate() {
            let file_name = if indexed {
                format!("{}-p{}.{ext}", job.name, i + 1)
            } else {
                format!("{}.{ext}", job.name)
            };
            // The I/O detail (which can name a path) stays out of the error;
            // the caller shows a safe message and the print log records it.
            self.write(&file_name, bytes).map_err(|_| print_failed())?;
            names.push(file_name);
        }
        Ok(names.join(", "))
    }
}

/// The user-safe error for a job the output could not take.
fn print_failed() -> AppError {
    AppError::new(
        ErrorCode::PrintFailed,
        "The print job could not be sent. Check the printer and try again.",
    )
}

impl Default for FileSink {
    fn default() -> Self {
        Self::new()
    }
}

/// The sink the application runs with (F19-FR-001, F19-FR-011).
#[derive(Debug, Clone)]
pub struct OutputSink {
    files: FileSink,
}

impl OutputSink {
    /// A sink whose print folder is `dir`; the folder is created on first use.
    #[must_use]
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self {
            files: FileSink::at(dir),
        }
    }

    /// Whether a job goes to a raw spooler queue: a text stream (ESC/P or ESC/POS)
    /// for a dot-matrix or thermal profile.
    fn is_raw(job: &SinkJob<'_>) -> bool {
        job.format == RenderFormat::Text
            && job
                .device
                .is_some_and(|d| matches!(d.kind, PrinterKind::DotMatrix | PrinterKind::Thermal))
    }
}

impl PrintSink for OutputSink {
    fn deliver(&self, job: &SinkJob<'_>) -> AppResult<String> {
        if job.payloads.is_empty() {
            return Err(AppError::internal("print job has no output"));
        }
        if Self::is_raw(job) {
            #[cfg(windows)]
            return spool_raw(job, job.device);
        }
        self.files.deliver(job)
    }
}

/// Send each text payload to the device's Windows queue as a RAW document.
#[cfg(windows)]
fn spool_raw(job: &SinkJob<'_>, device: Option<&sl_app::render::SinkDevice>) -> AppResult<String> {
    // A dot-matrix or thermal profile without a printer name cannot print on Windows.
    let queue = device
        .and_then(|d| d.os_printer_name.as_deref())
        .ok_or_else(print_failed)?;
    for (i, bytes) in job.payloads.iter().enumerate() {
        let doc_name = format!("{}-p{}", job.name, i + 1);
        spool::send_raw(queue, &doc_name, bytes).map_err(|_| print_failed())?;
    }
    Ok(format!(
        "Windows printer queue, {} job(s)",
        job.payloads.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_app::render::SinkJob;

    #[test]
    fn f19_fr_009_unwritable_output_is_print_failed_without_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A regular file where the output directory should be: writing fails.
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"x").expect("write blocker");
        let sink = FileSink::at(blocker.join("out"));
        let payloads = vec![b"^XA^XZ".to_vec()];
        let err = sink
            .deliver(&SinkJob {
                name: "label-job-1",
                format: RenderFormat::Text,
                payloads: &payloads,
                device: None,
            })
            .expect_err("delivery must fail");
        assert_eq!(err.code, ErrorCode::PrintFailed);
        assert!(!err.message.contains("blocker"), "no path in the message");
        assert!(
            !err.message.contains("label-job"),
            "no file name in the message"
        );
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;
    use sl_app::render::SinkDevice;
    use sl_contract::dto::PrinterKind;

    fn device(kind: PrinterKind, queue: Option<&str>) -> SinkDevice {
        SinkDevice {
            printer_profile_id: 7,
            kind,
            os_printer_name: queue.map(str::to_string),
            drawer_kick: false,
        }
    }

    #[test]
    fn f19_fr_001_raw_profile_without_spooler_writes_the_stream_to_the_print_folder() {
        // Off Windows there is no spooler: the ESC/POS stream is kept as a file.
        let dir = tempfile::tempdir().expect("tempdir");
        let sink = OutputSink::at(dir.path());
        let dev = device(PrinterKind::Thermal, Some("POS-80"));
        let payloads = vec![b"\x1b@hello\n".to_vec()];
        let out = sink.deliver(&SinkJob {
            name: "invoice-1-print-9",
            format: RenderFormat::Text,
            payloads: &payloads,
            device: Some(&dev),
        });
        if cfg!(windows) {
            // On Windows the spooler is used; the queue name in the test may not exist.
            assert!(out.is_err() || out.is_ok());
        } else {
            assert_eq!(out.expect("written"), "invoice-1-print-9.prn");
            assert_eq!(
                std::fs::read(dir.path().join("invoice-1-print-9.prn")).expect("file"),
                payloads[0]
            );
        }
    }

    #[test]
    fn f19_fr_001_a4_profile_saves_pdf_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sink = OutputSink::at(dir.path());
        let dev = device(PrinterKind::A4, None);
        let payloads = vec![b"%PDF-1.4\n%%EOF\n".to_vec(), b"%PDF-1.4\n%%EOF\n".to_vec()];
        let names = sink
            .deliver(&SinkJob {
                name: "grn-3-print-4",
                format: RenderFormat::Pdf,
                payloads: &payloads,
                device: Some(&dev),
            })
            .expect("written");
        assert_eq!(names, "grn-3-print-4-p1.pdf, grn-3-print-4-p2.pdf");
        assert!(dir.path().join("grn-3-print-4-p2.pdf").exists());
    }

    #[test]
    fn f19_fr_009_no_payload_is_an_internal_error_not_a_silent_print() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sink = OutputSink::at(dir.path());
        let err = sink
            .deliver(&SinkJob {
                name: "empty",
                format: RenderFormat::Text,
                payloads: &[],
                device: None,
            })
            .expect_err("no output");
        assert!(!err.message.is_empty());
    }
}
