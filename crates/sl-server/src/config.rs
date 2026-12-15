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

/// The operating system family that picks the default data folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Unix,
}

impl Platform {
    #[must_use]
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Unix
        }
    }
}

/// The default data directory (backend plan §4.6, dev-environment §3):
///
/// - debug builds: `target/dev-data`, so a developer never touches a shop database;
/// - Windows: `%ProgramData%\Storeline`. The installer must grant the app's
///   user group Modify on this folder (SEC-010): files created by one Windows
///   user are otherwise not writable by another;
/// - macOS: `~/Library/Application Support/Storeline`;
/// - Linux and other Unix: `$XDG_DATA_HOME/storeline`, else
///   `~/.local/share/storeline`, else `/var/lib/storeline`. Never the current
///   directory.
#[must_use]
pub fn default_data_dir() -> PathBuf {
    default_data_dir_for(cfg!(debug_assertions), Platform::current(), &|k| {
        std::env::var(k).ok()
    })
}

/// [`default_data_dir`] with the environment passed in (for tests).
#[must_use]
pub fn default_data_dir_for(
    debug: bool,
    platform: Platform,
    env: &dyn Fn(&str) -> Option<String>,
) -> PathBuf {
    let non_empty = |k: &str| env(k).filter(|v| !v.trim().is_empty());
    if debug {
        return PathBuf::from("target/dev-data");
    }
    match platform {
        Platform::Windows => {
            let base = non_empty("ProgramData").unwrap_or_else(|| "C:\\ProgramData".to_string());
            PathBuf::from(base).join("Storeline")
        }
        Platform::MacOs => match non_empty("HOME") {
            Some(home) => PathBuf::from(home).join("Library/Application Support/Storeline"),
            None => PathBuf::from("/Library/Application Support/Storeline"),
        },
        Platform::Unix => {
            if let Some(xdg) = non_empty("XDG_DATA_HOME").filter(|p| p.starts_with('/')) {
                PathBuf::from(xdg).join("storeline")
            } else if let Some(home) = non_empty("HOME") {
                PathBuf::from(home).join(".local/share/storeline")
            } else {
                PathBuf::from("/var/lib/storeline")
            }
        }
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |k| map.get(k).cloned()
    }

    #[test]
    fn linux_release_default_uses_xdg_then_home() {
        let e = env(&[("XDG_DATA_HOME", "/data/xdg"), ("HOME", "/home/u")]);
        assert_eq!(
            default_data_dir_for(false, Platform::Unix, &e),
            PathBuf::from("/data/xdg/storeline")
        );
        let e = env(&[("HOME", "/home/u")]);
        assert_eq!(
            default_data_dir_for(false, Platform::Unix, &e),
            PathBuf::from("/home/u/.local/share/storeline")
        );
        // A relative XDG_DATA_HOME is ignored (XDG basedir spec).
        let e = env(&[("XDG_DATA_HOME", "rel"), ("HOME", "/home/u")]);
        assert_eq!(
            default_data_dir_for(false, Platform::Unix, &e),
            PathBuf::from("/home/u/.local/share/storeline")
        );
        let none = env(&[]);
        assert_eq!(
            default_data_dir_for(false, Platform::Unix, &none),
            PathBuf::from("/var/lib/storeline")
        );
    }

    #[test]
    fn default_data_dir_is_never_relative_in_release() {
        // Compare the path text rather than host `Path::is_absolute`: on a Windows
        // host a Unix-style "/var/lib/..." path is not "absolute" to std.
        for platform in [Platform::Unix, Platform::MacOs] {
            let none = env(&[]);
            let dir = default_data_dir_for(false, platform, &none);
            assert!(
                dir.to_string_lossy().starts_with('/'),
                "{platform:?} default must be rooted, got {dir:?}"
            );
        }
    }

    #[test]
    fn debug_and_windows_defaults() {
        let none = env(&[]);
        assert_eq!(
            default_data_dir_for(true, Platform::Unix, &none),
            PathBuf::from("target/dev-data")
        );
        let e = env(&[("ProgramData", "D:\\PD")]);
        assert_eq!(
            default_data_dir_for(false, Platform::Windows, &e),
            PathBuf::from("D:\\PD").join("Storeline")
        );
    }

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
