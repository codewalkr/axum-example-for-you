use axum::{Json, http::HeaderName, response::IntoResponse};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::state::AppState;

#[derive(Serialize, ToSchema)]
pub struct Health {
    health: String,
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(health_check_api))
}

/// Check the application is up.
#[utoipa::path(get, path = "/health", tag = "health",
    responses((status = 200, description = "The application is healthy", body = Health)))]
async fn health_check_api() -> impl IntoResponse {
    (
        [(HeaderName::from_static("x-health-check"), "ok")],
        Json(Health { health: "ok".into() }),
    )
}
