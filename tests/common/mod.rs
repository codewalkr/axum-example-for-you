#![allow(dead_code)] // each test file uses only some of these helpers

use std::sync::Arc;

use axum::Router;
use example_for_you::{app, config::Settings, state::AppState};
use sqlx::sqlite::SqlitePoolOptions;

/// The application with a fresh, empty, in-memory database.
pub async fn test_app() -> Router {
    // One connection: every connection to ":memory:" would be a different database
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();

    app(AppState {
        settings: Arc::new(Settings::default()),
        db,
    })
}

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

/// Send a request with an optional JSON body, and return the status and JSON reply.
pub async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(uri);
    let request = match body {
        Some(json) => request
            .header("content-type", "application/json")
            .body(Body::from(json.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();

    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}
