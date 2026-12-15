//! Daily-rolling file logging under `<data dir>/logs` (backend plan §8).

use std::error::Error;
use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;

/// Install the global `tracing` subscriber, writing to `<data_dir>/logs/<file_prefix>.<date>`.
/// Keep the returned guard alive for the whole run: dropping it flushes and stops the writer.
/// `RUST_LOG` overrides the default `info` filter.
///
/// # Errors
/// When the log folder cannot be created or a global subscriber is already set.
pub fn init_file_logging(
    data_dir: &Path,
    file_prefix: &str,
) -> Result<WorkerGuard, Box<dyn Error>> {
    let log_dir = data_dir.join("logs");
    std::fs::create_dir_all(&log_dir)?;
    let file_appender = tracing_appender::rolling::daily(&log_dir, file_prefix);
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(non_blocking)
        .with_ansi(false)
        .try_init()
        .map_err(|e| -> Box<dyn Error> { e.to_string().into() })?;
    Ok(guard)
}
