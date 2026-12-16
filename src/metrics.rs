//! Prometheus metrics: request counts and durations for every route, plus our own,
//! published at `/metrics` for Prometheus to scrape.

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use axum::{
    Router,
    extract::{MatchedPath, Request},
    http::header,
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
};
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};

use crate::state::AppState;

/// Request durations are counted in these buckets (seconds), so Prometheus can
/// work out percentiles, such as how long the slowest 5% of requests take.
const DURATION_BUCKETS: [f64; 9] = [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5];

/// The metrics recorder. There can only be one in a program, so it's created the first
/// time it's needed (the tests create many applications, but they all share this).
pub fn handle() -> PrometheusHandle {
    static HANDLE: OnceLock<PrometheusHandle> = OnceLock::new();
    HANDLE
        .get_or_init(|| {
            let handle = PrometheusBuilder::new()
                .set_buckets_for_metric(Matcher::Full("http_request_duration_seconds".into()), &DURATION_BUCKETS)
                .unwrap()
                .install_recorder()
                .expect("could not install the metrics recorder");
            metrics::describe_counter!(
                "http_requests_total",
                "Total number of requests by method, status and handler."
            );
            metrics::describe_histogram!(
                "http_request_duration_seconds",
                metrics::Unit::Seconds,
                "How long requests took, by method, status and handler."
            );
            metrics::describe_counter!("home_page_hits_total", "Number of times the home page has been viewed.");
            // Histograms need tidying up now and then
            let upkeep = handle.clone();
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        upkeep.run_upkeep();
                    }
                });
            }
            handle
        })
        .clone()
}

pub fn router() -> Router<AppState> {
    Router::new().route("/metrics", get(metrics_view))
}

async fn metrics_view() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], handle().render())
}

/// Middleware: count every request, and time it. Requests are grouped by route
/// (`/blog/{id}` rather than every individual post) and by status class (2xx, 4xx...)
/// to keep the number of different metrics manageable.
pub async fn track_metrics(request: Request, next: Next) -> Response {
    let handler = match request.extensions().get::<MatchedPath>() {
        Some(path) => path.as_str().to_owned(),
        None => "none".to_owned(), // no route matched: a 404
    };
    if handler == "/metrics" {
        return next.run(request).await; // Prometheus asks every 15 seconds: don't count it
    }
    let method = request.method().to_string();
    let start = Instant::now();

    let response = next.run(request).await;

    let status = format!("{}xx", response.status().as_u16() / 100);
    let labels = [("handler", handler), ("method", method), ("status", status)];
    metrics::counter!("http_requests_total", &labels).increment(1);
    metrics::histogram!("http_request_duration_seconds", &labels).record(start.elapsed().as_secs_f64());
    response
}
