use axum::http::StatusCode;
use serde_json::{Value, json};

mod common;
use common::{send, test_app};

fn example() -> Value {
    json!({
        "title": "Lorem ipsum",
        "teaser": "Lorem ipsum dolor sit amet.",
        "content": "Lorem ipsum dolor sit amet, consectetur adipiscing elit.",
        "cover_image": "/static/img/post-bg.jpg",
        "published": true
    })
}

/// The example, with some fields changed.
fn example_with(changes: Value) -> Value {
    let mut post = example();
    for (key, value) in changes.as_object().unwrap() {
        post[key] = value.clone();
    }
    post
}

#[tokio::test]
async fn create_and_read_blogpost() {
    let app = test_app().await;
    let (status, post) = send(&app, "POST", "/api/v1/blog/create", Some(example())).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(post["title"], "Lorem ipsum");

    let (status, fetched) = send(
        &app,
        "GET",
        &format!("/api/v1/blog/{}", post["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched, post);
}

#[tokio::test]
async fn list_only_returns_published() {
    let app = test_app().await;
    send(&app, "POST", "/api/v1/blog/create", Some(example())).await;
    send(
        &app,
        "POST",
        "/api/v1/blog/create",
        Some(example_with(json!({"title": "Draft", "published": false}))),
    )
    .await;

    let (_, posts) = send(&app, "GET", "/api/v1/blog", None).await;
    let titles: Vec<&str> = posts
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Lorem ipsum"]);
}

#[tokio::test]
async fn limit_the_list() {
    let app = test_app().await;
    for _ in 0..3 {
        send(&app, "POST", "/api/v1/blog/create", Some(example())).await;
    }
    let (_, posts) = send(&app, "GET", "/api/v1/blog?limit=2", None).await;
    assert_eq!(posts.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn update_blogpost() {
    let app = test_app().await;
    let (_, post) = send(&app, "POST", "/api/v1/blog/create", Some(example())).await;
    let uri = format!("/api/v1/blog/{}", post["id"].as_str().unwrap());

    let (status, updated) = send(
        &app,
        "PUT",
        &uri,
        Some(example_with(json!({"title": "Updated", "published": false}))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["title"], "Updated");
    assert_eq!(updated["published"], false);
}

#[tokio::test]
async fn delete_blogpost() {
    let app = test_app().await;
    let (_, post) = send(&app, "POST", "/api/v1/blog/create", Some(example())).await;
    let uri = format!("/api/v1/blog/{}", post["id"].as_str().unwrap());

    assert_eq!(send(&app, "DELETE", &uri, None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(send(&app, "GET", &uri, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(send(&app, "DELETE", &uri, None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn invalid_input_is_rejected() {
    let app = test_app().await;
    let (status, error) = send(
        &app,
        "POST",
        "/api/v1/blog/create",
        Some(json!({"title": "Missing fields"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(error["detail"].as_str().unwrap().contains("missing field"));

    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/blog/create",
        Some(example_with(json!({"title": ""}))),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}
