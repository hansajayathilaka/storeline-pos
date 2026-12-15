//! Output sinks (backend plan §4.5). [`FileSink`] writes `.prn`/`.svg` files
//! into `target/dev-data/print-out/` for manual checks; [`WindowsRawSink`] is a
//! placeholder for the Windows spooler `RAW` data type (spike S2).

use sl_app::error::{AppError, AppResult};
use sl_app::render::{PrintSink, RenderFormat, SinkJob};
use sl_contract::ErrorCode;
use std::path::PathBuf;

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

/// Placeholder for the Windows raw spooler (backend plan §4.5, spike S2). On
/// non-Windows builds this type does not exist.
#[cfg(windows)]
pub struct WindowsRawSink;

#[cfg(windows)]
impl WindowsRawSink {
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl Default for WindowsRawSink {
    fn default() -> Self {
        Self::new()
    }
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
                printer_profile_id: None,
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
