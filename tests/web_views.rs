use axum::http::StatusCode;
use example_for_you::{app, state::AppState};

mod common;
use common::{Part, get, png, post_multipart, test_app, test_db, test_settings};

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
    let settings = test_settings();
    let uploads = settings.image_uploads_file_path.clone();
    let app = app(AppState::new(settings, test_db().await));

    // Create, with an image that is the wrong shape
    let content = "Some **bold** text.\n\n<script>alert('hi')</script>";
    let response = post_multipart(
        &app,
        "/blog/create",
        blog_form("First post", content, Some(png(400, 400))),
    )
    .await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    let post_url = response.location().to_string();

    // The image was renamed, and cropped and resized to fill 1900x600
    let page = get(&app, &post_url).await;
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
    assert_eq!(get(&app, &image_url).await.status, StatusCode::OK);

    // Markdown is rendered, and the script removed
    assert!(page.text.contains("<strong>bold</strong>"));
    assert!(!page.text.contains("<script>alert"));
    assert!(page.text.contains("1 min read"));

    // It's on the home page
    assert!(get(&app, "/").await.text.contains("First post"));

    // Update without a new image keeps the old one
    let update_url = post_url.replace("/blog/", "/blog/update/");
    assert!(get(&app, &update_url).await.text.contains("value=\"First post\""));
    let response = post_multipart(&app, &update_url, blog_form("Renamed", "New text", None)).await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    let page = get(&app, &post_url).await;
    assert!(page.text.contains("Renamed"));
    assert!(page.text.contains(&filename));

    // Delete
    let delete_url = post_url.replace("/blog/", "/blog/delete/");
    let response = post_multipart(&app, &delete_url, vec![]).await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    assert_eq!(response.location(), "/");
    assert_eq!(get(&app, &post_url).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_post_needs_a_valid_image() {
    let app = test_app().await;
    let response = post_multipart(&app, "/blog/create", blog_form("No image", "Text", None)).await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);

    let not_an_image = b"just some text".to_vec();
    let response = post_multipart(&app, "/blog/create", blog_form("Bad image", "Text", Some(not_an_image))).await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn missing_pages_get_the_404_page_and_apis_get_json() {
    let app = test_app().await;
    let page = get(&app, "/no/such/page").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(page.text.contains("404 Page not found"));

    let page = get(&app, "/blog/00000000-0000-0000-0000-000000000000").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(page.text.contains("404 Page not found"));

    let api = get(&app, "/api/v1/blog/00000000-0000-0000-0000-000000000000").await;
    assert_eq!(api.status, StatusCode::NOT_FOUND);
    assert!(api.json()["detail"].as_str().unwrap().starts_with("No blog post found"));
}

#[tokio::test]
async fn apis_can_be_switched_off() {
    let mut settings = test_settings();
    settings.enable_apis = false;
    let app = app(AppState::new(settings, test_db().await));

    assert_eq!(get(&app, "/api/v1/health").await.status, StatusCode::OK);
    assert_eq!(get(&app, "/api/v1/blog").await.status, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/docs/").await.status, StatusCode::NOT_FOUND);
}

#[test]
fn read_time() {
    use example_for_you::web::read_time_minutes;
    assert_eq!(read_time_minutes("just a few words"), 1);
    assert_eq!(read_time_minutes(&"word ".repeat(265 * 4)), 4);
}
