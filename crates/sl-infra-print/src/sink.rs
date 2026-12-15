//! Output sinks (backend plan §4.5). [`FileSink`] writes `.prn`/`.svg` files
//! into `target/dev-data/print-out/` for manual checks; [`WindowsRawSink`] is a
//! placeholder for the Windows spooler `RAW` data type (spike S2).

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

    /// Write `name.ext` into the print-out directory.
    pub fn write(&self, file_name: &str, bytes: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        std::fs::write(self.dir.join(file_name), bytes)
    }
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
