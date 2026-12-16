use axum::http::StatusCode;

mod common;
use common::TestClient;

#[tokio::test]
async fn health_check() {
    let client = TestClient::new().await;
    let response = client.get("/api/v1/health").await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.headers["x-health-check"], "ok");
    assert_eq!(response.text, r#"{"health":"ok"}"#);
}
