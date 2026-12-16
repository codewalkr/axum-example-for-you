use std::{io::IsTerminal, net::SocketAddr};

use axum_server::tls_rustls::RustlsConfig;
use example_for_you::{app, config::Settings, db, state::AppState};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    let settings = Settings::load();
    let _log_guard = init_logging(&settings);

    let db = db::connect(&settings.database_url).await;
    let state = AppState::new(settings, db);
    let settings = state.settings.clone();
    let app = app(state);
    let addr: SocketAddr = format!("{}:{}", settings.main_app_host, settings.main_app_port)
        .parse()
        .expect("invalid host or port");

    if settings.use_tls {
        let tls = RustlsConfig::from_pem_file(&settings.ssl_certfile, &settings.ssl_keyfile)
            .await
            .expect("could not read the TLS certificate or key");
        tracing::info!("listening on https://{addr}");
        let handle = axum_server::Handle::new();
        let shutdown = handle.clone();
        tokio::spawn(async move {
            shutdown_signal().await;
            shutdown.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
        });
        axum_server::bind_rustls(addr, tls)
            .handle(handle)
            .serve(app.into_make_service())
            .await
            .unwrap();
    } else {
        let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
        tracing::info!("listening on http://{addr}");
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown_signal())
            .await
            .unwrap();
    }
    tracing::info!("stopped");
}

/// Wait for Ctrl+C, or SIGTERM: what Podman and OpenShift send to stop a container.
/// Then the server stops taking new requests, and finishes the ones in progress.
async fn shutdown_signal() {
    let ctrl_c = async { tokio::signal::ctrl_c().await.unwrap() };
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .unwrap()
            .recv()
            .await;
    };
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutting down");
}

/// Log to the console and, if `log_dir` is set, to a file there (as JSON) that starts
/// afresh each day, keeping the last 5. Set the level with RUST_LOG, for example
/// `RUST_LOG=debug` or `RUST_LOG=info,sqlx=warn`. The default is `info`.
///
/// The returned guard must be kept until the program ends: it writes out any
/// log lines still waiting when it's dropped.
fn init_logging(settings: &Settings) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let filter = || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    // Colours only in a terminal: not in a container's log, for example
    let colour = std::io::stdout().is_terminal();
    let console = tracing_subscriber::fmt::layer().with_ansi(colour).with_filter(filter());

    let (file, guard) = if settings.log_dir.is_empty() {
        (None, None)
    } else {
        let appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix("exampleforyou")
            .filename_suffix("log")
            .max_log_files(5)
            .build(&settings.log_dir)
            .expect("could not open the log directory");
        // Writing happens on another thread, so logging never slows down a request
        let (writer, guard) = tracing_appender::non_blocking(appender);
        // One JSON object per line: easy for a log collector to read
        let layer = tracing_subscriber::fmt::layer()
            .json()
            .with_writer(writer)
            .with_filter(filter());
        (Some(layer), Some(guard))
    };

    tracing_subscriber::registry().with(console).with(file).init();
    guard
}
