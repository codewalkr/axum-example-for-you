use std::net::SocketAddr;

use axum_server::tls_rustls::RustlsConfig;
use std::sync::Arc;

use example_for_you::{app, config::Settings, db, state::AppState};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "example_for_you=debug,tower_http=debug".into()),
        )
        .init();

    let settings = Settings::load();
    let state = AppState {
        db: db::connect(&settings.database_url).await,
        settings: Arc::new(settings),
    };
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
        axum_server::bind_rustls(addr, tls)
            .serve(app.into_make_service())
            .await
            .unwrap();
    } else {
        let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
        tracing::info!("listening on http://{addr}");
        axum::serve(listener, app).await.unwrap();
    }
}
