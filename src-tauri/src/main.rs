//! Storeline desktop shell (backend plan slice 8, tech-stack §4).
//!
//! Start-up order is fixed on purpose:
//!
//! 1. Plugins are built with the builder. `single-instance` is first: its check runs
//!    while the builder is built, so a second launch exits here, before the setup
//!    hook runs. It never opens the database, creates a log file or runs a backup,
//!    and it focuses the running window instead.
//! 2. The setup hook (on the event loop, before any webview can call a command)
//!    resolves the data folder, opens logging, opens the database (`sl_host::build`,
//!    which may migrate and back up), manages the application state and creates the
//!    main window. A failure shows a native message box and exits with status 1.
//!
//! The webview gets only the app commands (`sl-adapter-tauri`) and the core
//! permissions in `capabilities/`. The `main` window's entry in `tauri.conf.json`
//! (size, limits, title) is used, but with `create: false`: the setup hook creates the
//! window only after a successful start, so a failed start never shows an empty window.

// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use sl_adapter_tauri::ApiState;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;
use tauri::webview::{PageLoadEvent, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

/// Overrides the data folder (testing, portable runs). Empty or unset uses the default.
const DATA_DIR_ENV: &str = "STORELINE_DATA_DIR";

/// The label of the window in `tauri.conf.json`, created by the setup hook.
const MAIN_WINDOW: &str = "main";

/// `[workspace.package] version` plus the git SHA, the same string `sl-server` reports.
const APP_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "+", env!("GIT_SHA"));

fn main() {
    let result = tauri::Builder::default()
        // First: a second launch must be caught before the setup hook opens anything.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            start(app);
            Ok(())
        })
        .invoke_handler(sl_adapter_tauri::invoke_handler())
        .build(tauri::generate_context!());

    let app = match result {
        Ok(app) => app,
        Err(err) => {
            eprintln!("the desktop shell stopped with an error: {err}");
            std::process::exit(1);
        }
    };
    app.run(|handle, event| {
        // Backup on close (F20-FR-001): when the app exits, a backup is taken if data changed.
        if let tauri::RunEvent::Exit = event
            && let Some(state) = handle.try_state::<ApiState>()
        {
            sl_host::scheduler::backup_on_close(state.app());
        }
    });
}

/// The setup hook: everything that touches the data folder. On success the app state
/// is managed and the main window exists; on failure the process exits (see
/// [`fail_start`]). Nothing here runs for a second instance.
fn start(app: &mut tauri::App) {
    let data_dir = data_dir();
    if let Err(err) = std::fs::create_dir_all(&data_dir) {
        // Logging is not open yet, so the message box is the only report.
        fail_start(
            app,
            &format!(
                "Storeline cannot create its data folder {}: {err}",
                data_dir.display()
            ),
        );
        return;
    }
    // The guard must live until the process exits, so the log file is flushed.
    let log_guard = sl_host::init_file_logging(&data_dir, "desktop.log").ok();

    let wiring = match sl_host::build(&data_dir, &data_dir.join("print-out"), APP_VERSION) {
        Ok(wiring) => wiring,
        Err(err) => {
            tracing::error!(error = %err, "the shop database could not be opened");
            fail_start(app, &err.to_string());
            return;
        }
    };
    tracing::info!(
        version = APP_VERSION,
        schema_version = wiring.schema_version,
        data_dir = %data_dir.display(),
        "starting storeline desktop"
    );

    // Scheduled backups (F20-FR-001): the daily backup, checked once a minute.
    if let Err(err) = sl_host::scheduler::spawn(wiring.app.clone()) {
        tracing::error!(error = %err, "the backup schedule could not start");
    }
    app.manage(ApiState::new(wiring.app, Some(client_label())));
    app.manage(Mutex::new(log_guard));
    create_main_window(app);
}

/// Creates the `main` window from its entry in `tauri.conf.json` (size, title, limits).
fn create_main_window(app: &mut tauri::App) {
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW)
        .cloned()
    else {
        fail_start(app, "the main window is missing from tauri.conf.json");
        return;
    };
    let smoke = smoke_enabled();
    let built = WebviewWindowBuilder::from_config(app.handle(), &config)
        .map(|builder| {
            if smoke {
                builder.on_page_load(|window, payload| {
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        let _ = window.eval(SMOKE_JS);
                    }
                })
            } else {
                builder
            }
        })
        .and_then(|builder| builder.build());
    match built {
        Ok(window) if smoke => watch_smoke(window),
        Ok(_) => {}
        Err(err) => {
            tracing::error!(error = %err, "the main window could not be created");
            fail_start(app, &format!("the main window could not be created: {err}"));
        }
    }
}

/// Headless smoke test (CI, Linux under xvfb). With `STORELINE_SMOKE_APP_STATUS` set,
/// the loaded page calls `app_status` through the same invoke path the UI uses, and
/// reports the outcome by setting the URL fragment. The shell logs the result as
/// `smoke app_status ok` or `smoke app_status failed`. Nothing runs unless the variable
/// is set, so release users never see it.
const SMOKE_ENV: &str = "STORELINE_SMOKE_APP_STATUS";

const SMOKE_JS: &str = "(function () {\
  var failed = function () { location.hash = 'smoke-failed'; };\
  try {\
    window.__TAURI_INTERNALS__.invoke('app_status', { req: {} }).then(function (r) {\
      location.hash = r && r.schema_version > 0 ? 'smoke-ok' : 'smoke-failed';\
    }, failed);\
  } catch (e) { failed(); }\
})();";

fn smoke_enabled() -> bool {
    std::env::var_os(SMOKE_ENV).is_some_and(|v| !v.is_empty())
}

/// Polls the window URL for the smoke result (up to 60 seconds) and logs it.
fn watch_smoke(window: WebviewWindow) {
    std::thread::spawn(move || {
        for _ in 0..120 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if let Ok(url) = window.url() {
                match url.fragment() {
                    Some("smoke-ok") => {
                        tracing::info!("smoke app_status ok");
                        return;
                    }
                    Some("smoke-failed") => {
                        tracing::error!("smoke app_status failed");
                        return;
                    }
                    _ => {}
                }
            }
        }
        tracing::error!("smoke app_status timed out");
    });
}

/// `STORELINE_DATA_DIR` if set and not empty, otherwise the platform default
/// (`sl_host::default_data_dir`, `%ProgramData%\Storeline` on Windows).
fn data_dir() -> PathBuf {
    std::env::var(DATA_DIR_ENV)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map_or_else(sl_host::default_data_dir, PathBuf::from)
}

/// The audit-trail client label: the PC name, so a sale is traceable to a till.
fn client_label() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| "unknown-pc".to_string());
    format!("desktop {host}")
}

/// A start-up failure: the app is not usable. The detail goes to stderr (the log file
/// is not open in every case), and a native message box is shown without blocking the
/// setup hook. The process exits with status 1 when the box is closed. The setup hook
/// returns normally afterwards: the event loop keeps running for the dialog, and no
/// window is created. A blocking box inside the setup hook can stall the event loop.
fn fail_start(app: &tauri::App, detail: &str) {
    let message = format!(
        "Storeline could not start.\n\n{detail}\n\nThe log files are in the logs folder of the Storeline data folder."
    );
    eprintln!("storeline could not start: {detail}");
    tracing::error!(detail, "start-up failed");
    app.dialog()
        .message(message)
        .title("Storeline")
        .show(|_| std::process::exit(1));
}
