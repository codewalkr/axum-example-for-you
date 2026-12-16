use axum::http::StatusCode;

mod common;
use common::{Part, TestClient, png, test_settings};

fn blog_form<'a>(title: &'a str, content: &'a str, image: Option<Vec<u8>>) -> Vec<Part<'a>> {
    let mut parts = vec![
        Part::Text("title", title),
        Part::Text("teaser", "A teaser"),
        Part::Text("content", content),
        Part::Text("published", "on"),
    ];
    parts.push(match image {
        Some(data) => Part::File("cover_image", "photo.png", data),
        None => Part::File("cover_image", "", vec![]),
    });
    parts
}

#[tokio::test]
async fn create_read_update_and_delete_through_the_pages() {
    let client = TestClient::new().await;
    let uploads = client.state.settings.image_uploads_file_path.clone();
    client.login_as_new_user("author@example.com", true).await;

    // Create, with an image that is the wrong shape
    let content = "Some **bold** text.\n\n<script>alert('hi')</script>";
    let response = client
        .post_multipart("/blog/create", blog_form("First post", content, Some(png(400, 400))))
        .await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    let post_url = response.location().to_string();

    // The image was renamed, and cropped and resized to fill 1900x600
    let page = client.get(&post_url).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("First post"));
    let saved: Vec<_> = std::fs::read_dir(&uploads).unwrap().collect();
    assert_eq!(saved.len(), 1);
    let path = saved[0].as_ref().unwrap().path();
    assert_eq!(path.extension().unwrap(), "jpg");
    assert_eq!(image::image_dimensions(&path).unwrap(), (1900, 600));
    let filename = path.file_name().unwrap().to_str().unwrap().to_string();
    let image_url = format!("/uploads/{filename}");
    assert!(page.text.contains(&filename));
    assert_eq!(client.get(&image_url).await.status, StatusCode::OK);

    // Markdown is rendered, and the script removed
    assert!(page.text.contains("<strong>bold</strong>"));
    assert!(!page.text.contains("<script>alert"));
    assert!(page.text.contains("1 min read"));

    // It's on the home page
    assert!(client.get("/").await.text.contains("First post"));

    // Update without a new image keeps the old one
    let update_url = post_url.replace("/blog/", "/blog/update/");
    assert!(client.get(&update_url).await.text.contains("value=\"First post\""));
    let response = client
        .post_multipart(&update_url, blog_form("Renamed", "New text", None))
        .await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    let page = client.get(&post_url).await;
    assert!(page.text.contains("Renamed"));
    assert!(page.text.contains(&filename));

    // Delete
    let delete_url = post_url.replace("/blog/", "/blog/delete/");
    let response = client.post_multipart(&delete_url, vec![]).await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    assert_eq!(response.location(), "/");
    assert_eq!(client.get(&post_url).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_post_needs_a_valid_image() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let response = client
        .post_multipart("/blog/create", blog_form("No image", "Text", None))
        .await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);

    let not_an_image = b"just some text".to_vec();
    let response = client
        .post_multipart("/blog/create", blog_form("Bad image", "Text", Some(not_an_image)))
        .await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn missing_pages_get_the_404_page_and_apis_get_json() {
    let client = TestClient::new().await;
    let page = client.get("/no/such/page").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(page.text.contains("404 Page not found"));

    let page = client.get("/blog/00000000-0000-0000-0000-000000000000").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(page.text.contains("404 Page not found"));

    let api = client.get("/api/v1/blog/00000000-0000-0000-0000-000000000000").await;
    assert_eq!(api.status, StatusCode::NOT_FOUND);
    assert!(api.json()["detail"].as_str().unwrap().starts_with("No blog post found"));
}

#[tokio::test]
async fn apis_can_be_switched_off() {
    let mut settings = test_settings();
    settings.enable_apis = false;
    let client = TestClient::with_settings(settings).await;

    assert_eq!(client.get("/api/v1/health").await.status, StatusCode::OK);
    assert_eq!(client.get("/api/v1/blog").await.status, StatusCode::NOT_FOUND);
    assert_eq!(client.get("/docs/").await.status, StatusCode::NOT_FOUND);
}

#[test]
fn read_time() {
    use example_for_you::web::read_time_minutes;
    assert_eq!(read_time_minutes("just a few words"), 1);
    assert_eq!(read_time_minutes(&"word ".repeat(265 * 4)), 4);
}
