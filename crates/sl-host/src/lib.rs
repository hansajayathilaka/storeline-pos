//! `sl-host` — start-up composition shared by every host binary: `sl-server`
//! (HTTP) and the Tauri desktop shell (backend plan §4.6, tech-stack §4).
//!
//! It owns where the shop data lives ([`data_dir`]), the daily-rolling log file
//! ([`logging`]) and building the [`sl_app::App`] from the real infrastructure
//! ([`wiring`]). It is a composition layer, so it may depend on the infra
//! crates; no business rule lives here.

pub mod data_dir;
pub mod logging;
pub mod restore;
pub mod scheduler;
pub mod wiring;

pub use data_dir::{Platform, default_data_dir, default_data_dir_for};
pub use logging::init_file_logging;
pub use wiring::{Wiring, build};
