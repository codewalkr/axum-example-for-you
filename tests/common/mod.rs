#![allow(dead_code)] // each test file uses only some of these helpers

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use example_for_you::{app, config::Settings, state::AppState};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::{SqlitePool, sqlite::SqlitePoolOptions};
use tower::ServiceExt;

/// Settings for tests: the APIs on, and uploads in a new temporary directory.
pub fn test_settings() -> Settings {
    let uploads = std::env::temp_dir().join(format!("efy-test-{}", uuid::Uuid::new_v4()));
    Settings {
        enable_apis: true,
        image_uploads_file_path: format!("{}/", uploads.display()),
        ..Settings::default()
    }
}

/// A fresh, empty, in-memory database.
pub async fn test_db() -> SqlitePool {
    // One connection: every connection to ":memory:" would be a different database
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    db
}

/// The application with test settings and an empty database.
pub async fn test_app() -> Router {
    app(AppState::new(test_settings(), test_db().await))
}

/// The response's status, headers and body as text.
pub struct TestResponse {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub text: String,
}

impl TestResponse {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }

    pub fn location(&self) -> &str {
        self.headers["location"].to_str().unwrap()
    }
}

/// Send any request.
pub async fn request(app: &Router, request: Request<Body>) -> TestResponse {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    TestResponse {
        status,
        headers,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

/// Send a request with an optional JSON body, and return the status and JSON reply.
pub async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let builder = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(json) => builder
            .header("content-type", "application/json")
            .body(Body::from(json.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    let response = request(app, req).await;
    (response.status, response.json())
}

/// GET a page.
pub async fn get(app: &Router, uri: &str) -> TestResponse {
    request(app, Request::get(uri).body(Body::empty()).unwrap()).await
}

/// One part of a multipart form: a text field, or a file.
pub enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a str, Vec<u8>),
}

/// POST a `multipart/form-data` form, as a browser does for forms with file inputs.
pub async fn post_multipart(app: &Router, uri: &str, parts: Vec<Part<'_>>) -> TestResponse {
    const BOUNDARY: &str = "XyZBoundary";
    let mut body = Vec::new();
    for part in parts {
        body.extend(format!("--{BOUNDARY}\r\n").as_bytes());
        match part {
            Part::Text(name, value) => {
                body.extend(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
            }
            Part::File(name, filename, data) => {
                body.extend(
                    format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n").as_bytes(),
                );
                body.extend(b"Content-Type: application/octet-stream\r\n\r\n");
                body.extend(data);
                body.extend(b"\r\n");
            }
        }
    }
    body.extend(format!("--{BOUNDARY}--\r\n").as_bytes());

    let req = Request::post(uri)
        .header("content-type", format!("multipart/form-data; boundary={BOUNDARY}"))
        .body(Body::from(body))
        .unwrap();
    request(app, req).await
}

/// A small PNG image, to upload.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb([200, 100, 50]));
    let mut data = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut data), image::ImageFormat::Png)
        .unwrap();
    data
}
