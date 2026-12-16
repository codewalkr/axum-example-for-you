use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use example_for_you::{app, config::Settings};
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn health_check() {
    let app = app(&Settings::default());

    let response = app
        .oneshot(Request::get("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-health-check"], "ok");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], br#"{"health":"ok"}"#);
}
