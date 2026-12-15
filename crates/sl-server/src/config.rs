//! Server configuration and the contract fingerprint (backend plan §4.6, §7).

use std::net::SocketAddr;
use std::path::PathBuf;

/// `<version>+<git short sha>`. The version is `[workspace.package] version`; the
/// SHA comes from `build.rs` (`git rev-parse`, or `GITHUB_SHA` in CI).
pub const LONG_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "+", env!("GIT_SHA"));

/// Resolved command-line configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub bind: SocketAddr,
    pub dev: bool,
    pub ui_dir: Option<PathBuf>,
}

/// The default data directory: `target/dev-data` in debug builds,
/// `%ProgramData%\Storeline` in release (backend plan §4.6, dev-environment §3).
#[must_use]
pub fn default_data_dir() -> PathBuf {
    if cfg!(debug_assertions) {
        PathBuf::from("target/dev-data")
    } else {
        let base = std::env::var("ProgramData").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(base).join("Storeline")
    }
}

/// A stable SHA-256 over the command list (name, request, response, access), so
/// a client can verify it speaks the same contract (`GET /api/version`).
#[must_use]
pub fn contract_hash() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for c in sl_contract::COMMANDS {
        h.update(c.name.as_bytes());
        h.update([0]);
        h.update(c.request.as_bytes());
        h.update([0]);
        h.update(c.response.as_bytes());
        h.update([0]);
        h.update(c.access.as_str().as_bytes());
        h.update([1]);
    }
    hex::encode(h.finalize())
}
