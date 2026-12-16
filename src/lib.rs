pub mod api;
pub mod auth;
pub mod captcha;
pub mod config;
pub mod db;
pub mod error;
pub mod mail;
pub mod metrics;
pub mod payments;
pub mod state;
pub mod web;

use std::time::Instant;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use tower_http::{
    cors::CorsLayer,
    services::ServeDir,
    trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer},
};
use tracing::Level;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use utoipa_swagger_ui::SwaggerUi;

use state::AppState;

#[derive(OpenApi)]
#[openapi(info(title = "ExampleForYou"))]
struct ApiDoc;

/// Build the application: every route, plus the middleware around them.
pub fn app(state: AppState) -> Router {
    metrics::handle(); // start recording metrics, before the first request
    let settings = state.settings.clone();
    let prefix = settings.api_v1_str.as_str();

    // The health check is always available; the other APIs only when enabled
    let mut apis = OpenApiRouter::with_openapi(ApiDoc::openapi()).nest(prefix, api::health::router());
    if settings.enable_apis {
        apis = apis
            .nest(prefix, api::blog::router())
            .nest(prefix, api::auth::router())
            .nest(prefix, api::admin::router());
    }
    let (api_router, openapi) = apis.split_for_parts();

    let mut router = api_router
        .merge(web::views::router())
        .merge(captcha::router())
        .merge(payments::router())
        .merge(metrics::router())
        .nest_service("/static", ServeDir::new("static"))
        .nest_service(
            settings.image_uploads_context_path.trim_end_matches('/'),
            ServeDir::new(&settings.image_uploads_file_path),
        );
    // Swagger UI and the OpenAPI schema are only published when the APIs are enabled
    if settings.enable_apis {
        router = router.merge(SwaggerUi::new("/docs").url("/openapi.json", openapi));
    }

    router
        // Allow uploads a little over the image size limit, for the other form fields
        .layer(DefaultBodyLimit::max(web::images::MAX_UPLOAD_BYTES + 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), web::not_found_page))
        // route_layer: only for requests that match a route, so MatchedPath is known
        .route_layer(middleware::from_fn(metrics::track_metrics))
        .layer(middleware::from_fn(check_request_origin))
        .layer(middleware::from_fn(add_process_time_header))
        .layer(cors())
        // Log every request, and its response, at INFO: an access log
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .with_state(state)
}

/// Add an `X-Process-Time` header: how long the request took, in seconds.
async fn add_process_time_header(request: Request, next: Next) -> Response {
    let start = Instant::now();
    let mut response = next.run(request).await;
    let elapsed = start.elapsed().as_secs_f64().to_string();
    response.headers_mut().insert(
        HeaderName::from_static("x-process-time"),
        HeaderValue::from_str(&elapsed).unwrap(),
    );
    response
}

/// CSRF defence in depth: refuse state-changing requests sent from another website.
/// Browsers say where a request comes from, in `Origin` and `Sec-Fetch-Site`.
/// Requests without them (curl, or other programs) are let through.
async fn check_request_origin(request: Request, next: Next) -> Response {
    let unsafe_method = matches!(
        *request.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    if unsafe_method {
        let headers = request.headers();
        let cross_site = headers.get("sec-fetch-site").is_some_and(|v| v == "cross-site");
        let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
        let origin_host = headers
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .map(|origin| origin.split_once("://").map_or(origin, |(_, rest)| rest));
        let wrong_origin = origin_host.is_some() && origin_host != host;
        if cross_site || wrong_origin {
            return (StatusCode::FORBIDDEN, "Cross-site request refused").into_response();
        }
    }
    next.run(request).await
}

/// Which other websites may call the APIs from a browser.
fn cors() -> CorsLayer {
    let origins = [
        "http://localhost:8000",
        "https://localhost:8000",
        "https://www.exampleforyou.net:8000",
        "https://www.exampleforyou.net",
    ]
    .map(|origin| origin.parse::<HeaderValue>().unwrap());

    CorsLayer::new()
        .allow_origin(origins)
        .allow_credentials(true)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
        .expose_headers([
            HeaderName::from_static("x-process-time"),
            HeaderName::from_static("x-health-check"),
        ])
}
