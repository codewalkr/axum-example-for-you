mod common;
use common::TestClient;

#[tokio::test]
async fn the_metrics_page() {
    let client = TestClient::new().await;
    client.get("/").await;
    client.get("/contact").await;
    let metrics = client.get("/metrics").await.text;
    assert!(metrics.contains("home_page_hits_total"));
    assert!(
        metrics.contains(r#"http_requests_total{handler="/contact",method="GET",status="2xx"}"#),
        "{metrics}"
    );
    assert!(metrics.contains("http_request_duration_seconds_bucket{"));
    assert!(!metrics.contains(r#"handler="/metrics""#));
}
