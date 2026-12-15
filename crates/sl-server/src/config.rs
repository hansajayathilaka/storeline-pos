//! Server configuration, the bind-address guard and the contract fingerprint
//! (backend plan §4.6, §7). Data-folder policy lives in `sl-host`.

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
    /// Where print jobs are written (default `<data dir>/print-out`).
    pub print_out_dir: PathBuf,
    /// Extra `Host` names the API answers to (`--allowed-host`).
    pub allowed_hosts: Vec<String>,
}

/// SEC-012: until LAN mode has TLS and a pinned certificate, the server binds
/// to the loopback interface only. A LAN bind needs an explicit opt-in.
///
/// # Errors
/// When `bind` is not a loopback address and `allow_lan` is false.
pub fn check_bind(bind: SocketAddr, allow_lan: bool) -> Result<(), String> {
    if bind.ip().is_loopback() || allow_lan {
        return Ok(());
    }
    Err(format!(
        "refusing to listen on {bind}: it is reachable from other computers and LAN mode \
         (TLS, SEC-012) is not available yet. Use 127.0.0.1, or pass --allow-lan to accept \
         unencrypted HTTP on your network"
    ))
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn sec_012_lan_bind_needs_opt_in() {
        let local: SocketAddr = "127.0.0.1:8787".parse().unwrap();
        let v6: SocketAddr = "[::1]:8787".parse().unwrap();
        let lan: SocketAddr = "192.168.1.20:8787".parse().unwrap();
        let any: SocketAddr = "0.0.0.0:8787".parse().unwrap();
        assert!(check_bind(local, false).is_ok());
        assert!(check_bind(v6, false).is_ok());
        assert!(check_bind(lan, false).is_err());
        assert!(check_bind(any, false).is_err());
        assert!(check_bind(lan, true).is_ok());
        assert!(check_bind(any, true).is_ok());
    }
}
