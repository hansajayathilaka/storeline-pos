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
    version = config::LONG_VERSION,
    about = "Storeline POS server (HTTP API + UI)"
)]
struct Cli {
    /// Data directory (debug: target/dev-data; Windows release:
    /// %ProgramData%\Storeline; Linux release: $XDG_DATA_HOME/storeline or
    /// ~/.local/share/storeline).
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,

    /// Address to bind. Only loopback addresses are accepted unless
    /// --allow-lan is given (LAN mode with TLS comes later, SEC-012).
    #[arg(long, default_value = "127.0.0.1:8787")]
    bind: SocketAddr,

    /// Accept a non-loopback --bind. The API is then plain HTTP on your
    /// network: anyone who can reach it can try to log in.
    #[arg(long)]
    allow_lan: bool,

    /// An extra Host name the API answers to (a LAN host name); repeatable.
    /// Without it only localhost, 127.0.0.1, [::1] and the bind address work,
    /// which blocks DNS-rebinding pages.
    #[arg(long = "allowed-host", value_name = "NAME")]
    allowed_hosts: Vec<String>,

    /// Where print jobs are written as .prn / .svg files
    /// (default: <data dir>/print-out).
    #[arg(long, value_name = "DIR")]
    print_out_dir: Option<PathBuf>,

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
    if let Err(message) = config::check_bind(cli.bind, cli.allow_lan) {
        // The log file is not set up yet; this is the one place stderr is right.
        #[allow(clippy::print_stderr)]
        {
            eprintln!("sl-server: {message}");
        }
        std::process::exit(2);
    }
    let data_dir = cli.data_dir.unwrap_or_else(config::default_data_dir);
    let config = config::Config {
        print_out_dir: cli
            .print_out_dir
            .unwrap_or_else(|| data_dir.join("print-out")),
        data_dir,
        bind: cli.bind,
        dev: cli.dev,
        ui_dir: cli.ui_dir,
        allowed_hosts: cli.allowed_hosts,
    };
    std::fs::create_dir_all(&config.data_dir).expect("create data directory");
    let _log_guard = init_tracing(&config.data_dir);

    if let Err(err) = run(config).await {
        tracing::error!(error = %err, "server failed");
        std::process::exit(1);
    }
}

async fn run(config: config::Config) -> Result<(), Box<dyn Error>> {
    if !config.bind.ip().is_loopback() {
        tracing::warn!(
            bind = %config.bind,
            "LAN bind without TLS (SEC-012): traffic is plain HTTP and visible on the network"
        );
    }
    let wiring = wiring::build(
        &config.data_dir,
        &config.print_out_dir,
        config::LONG_VERSION,
    )?;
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
            bind: Some(config.bind),
            allowed_hosts: config.allowed_hosts.clone(),
            app_version: config::LONG_VERSION.to_string(),
            schema_version: wiring.schema_version,
            contract_hash: Some(config::contract_hash()),
        },
    );
    // `/api/*` routes take precedence over the UI fallback.
    let app = http.fallback_service(embed::ui_router(config.ui_dir));

    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %listener.local_addr()?, "listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}
