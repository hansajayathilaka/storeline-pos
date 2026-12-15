//! `sl-server` — one binary that serves the Storeline HTTP API and (with the
//! `embed-ui` feature) the built UI at `/` (backend plan §4.6).
//!
//! Start-up wiring is allowed to `expect`/`unwrap` (CLAUDE.md), and the crate
//! depends on no `tauri` (enforced by `cargo xtask check-deps`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod config;
mod embed;
mod wiring;

use clap::Parser;
use std::error::Error;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use tracing_appender::non_blocking::WorkerGuard;

#[derive(Parser)]
#[command(
    name = "sl-server",
    version = env!("CARGO_PKG_VERSION"),
    about = "Storeline POS server (HTTP API + UI)"
)]
struct Cli {
    /// Data directory (debug: target/dev-data; release: %ProgramData%/Storeline).
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,

    /// Address to bind. LAN bind and TLS come later (SEC-012).
    #[arg(long, default_value = "127.0.0.1:8787")]
    bind: SocketAddr,

    /// Prototype-only CORS allow-list for the Vite dev server.
    #[arg(long)]
    dev: bool,

    /// Serve the UI from this directory when `embed-ui` is off.
    #[arg(long, value_name = "DIR")]
    ui_dir: Option<PathBuf>,
}

/// Daily rolling logs under `data-dir/logs` (30-day retention is a slice-7
/// concern; `tracing-appender` rolls daily here).
fn init_tracing(data_dir: &Path) -> WorkerGuard {
    let log_dir = data_dir.join("logs");
    std::fs::create_dir_all(&log_dir).expect("create log directory");
    let file_appender = tracing_appender::rolling::daily(&log_dir, "server.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();
    guard
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.expect("ctrl-c handler");
    };
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("sigterm handler")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let config = config::Config {
        data_dir: cli.data_dir.unwrap_or_else(config::default_data_dir),
        bind: cli.bind,
        dev: cli.dev,
        ui_dir: cli.ui_dir,
    };
    std::fs::create_dir_all(&config.data_dir).expect("create data directory");
    let _log_guard = init_tracing(&config.data_dir);

    if let Err(err) = run(config).await {
        tracing::error!(error = %err, "server failed");
        std::process::exit(1);
    }
}

async fn run(config: config::Config) -> Result<(), Box<dyn Error>> {
    let wiring = wiring::build(&config.data_dir, config::LONG_VERSION)?;
    tracing::info!(
        version = config::LONG_VERSION,
        schema_version = wiring.schema_version,
        bind = %config.bind,
        dev = config.dev,
        "starting storeline server"
    );

    let http = sl_adapter_http::router(
        wiring.app,
        sl_adapter_http::HttpConfig {
            dev: config.dev,
            app_version: config::LONG_VERSION.to_string(),
            schema_version: wiring.schema_version,
            contract_hash: Some(config::contract_hash()),
        },
    );
    // `/api/*` routes take precedence over the UI fallback.
    let app = http.fallback_service(embed::ui_router(config.ui_dir));

    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %listener.local_addr()?, "listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}
