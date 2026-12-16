pub mod api;
pub mod config;
pub mod db;
pub mod error;
pub mod state;

use std::time::Instant;

use axum::{
    Router,
    extract::Request,
    http::{HeaderName, HeaderValue, Method, header},
    middleware::{self, Next},
    response::Response,
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use utoipa_swagger_ui::SwaggerUi;

use state::AppState;

#[derive(OpenApi)]
#[openapi(info(title = "ExampleForYou"))]
struct ApiDoc;

/// Build the application: every route, plus the middleware around them.
pub fn app(state: AppState) -> Router {
    let (api_router, openapi) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest(&state.settings.api_v1_str, api::health::router())
        .nest(&state.settings.api_v1_str, api::blog::router())
        .split_for_parts();

    api_router
        .merge(SwaggerUi::new("/docs").url("/openapi.json", openapi))
        .layer(middleware::from_fn(add_process_time_header))
        .layer(cors())
        .layer(TraceLayer::new_for_http())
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
