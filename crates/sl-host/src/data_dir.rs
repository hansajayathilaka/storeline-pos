//! The default data folder per platform (backend plan §4.6, dev-environment §3).

use std::path::PathBuf;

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

/// The debug data folder: `target/dev-data` under the workspace root. It is found from
/// this crate's manifest directory, not the working directory, so `tauri dev` (run from
/// `src-tauri`) and `sl-server` (run from the root) use the same folder.
#[must_use]
pub fn debug_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("dev-data")
}

/// The default data directory:
///
/// - debug builds: [`debug_data_dir`], so a developer never touches a shop database;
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
        return debug_data_dir();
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
            debug_data_dir()
        );
        assert!(debug_data_dir().is_absolute());
        assert!(debug_data_dir().ends_with("target/dev-data"));
        let e = env(&[("ProgramData", "D:\\PD")]);
        assert_eq!(
            default_data_dir_for(false, Platform::Windows, &e),
            PathBuf::from("D:\\PD").join("Storeline")
        );
    }
}
