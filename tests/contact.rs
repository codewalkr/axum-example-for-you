use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use example_for_you::{app, state::AppState};

mod common;
use common::{TestResponse, get, request, test_db, test_settings};

fn captcha_id(page: &str) -> String {
    let start = page.find(r#"name="captcha_id" value=""#).unwrap() + r#"name="captcha_id" value=""#.len();
    page[start..start + 36].to_string()
}

async fn post_form(app: &axum::Router, uri: &str, fields: &[(&str, &str)]) -> TestResponse {
    let body = serde_urlencoded::to_string(fields).unwrap();
    let req = Request::post(uri)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(body))
        .unwrap();
    request(app, req).await
}

async fn answer(db: &sqlx::SqlitePool, id: &str) -> String {
    let (text,): (String,) = sqlx::query_as("SELECT text FROM captcha WHERE id = $1")
        .bind(uuid::Uuid::parse_str(id).unwrap())
        .fetch_one(db)
        .await
        .unwrap();
    text
}

#[tokio::test]
async fn contact_page_shows_a_captcha_without_the_answer() {
    let db = test_db().await;
    let app = app(AppState::new(test_settings(), db.clone()));
    let page = get(&app, "/contact").await;
    assert_eq!(page.status, StatusCode::OK);
    let id = captcha_id(&page.text);
    assert!(!page.text.contains(&answer(&db, &id).await));

    let image = get(&app, &format!("/captcha/{id}.png")).await;
    assert_eq!(image.status, StatusCode::OK);
    assert_eq!(image.headers["content-type"], "image/png");
}

#[tokio::test]
async fn wrong_captcha_keeps_the_form_values() {
    let app = app(AppState::new(test_settings(), test_db().await));
    let id = captcha_id(&get(&app, "/contact").await.text);
    let response = post_form(
        &app,
        "/contact",
        &[
            ("name", "Jane Doe"),
            ("email", "jane@example.com"),
            ("message", "Hello there"),
            ("captcha_id", &id),
            ("captcha_text", "wrong"),
        ],
    )
    .await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert!(response.text.contains("match, please try again"));
    assert!(response.text.contains(r#"value="Jane Doe""#));
    assert_ne!(captcha_id(&response.text), id); // a fresh CAPTCHA
}

#[tokio::test]
async fn message_is_sent_once_with_the_right_captcha() {
    let db = test_db().await;
    let state = AppState::new(test_settings(), db.clone());
    let app = app(state.clone());
    let id = captcha_id(&get(&app, "/contact").await.text);
    let text = answer(&db, &id).await.to_uppercase(); // not case sensitive
    let fields = [
        ("name", "Jane\nDoe"),
        ("email", "jane@example.com"),
        ("message", "Hello there"),
        ("captcha_id", id.as_str()),
        ("captcha_text", text.as_str()),
    ];

    let response = post_form(&app, "/contact", &fields).await;
    assert_eq!(response.status, StatusCode::OK);
    assert!(response.text.contains("Message Sent"));
    let sent = state.mailer.outbox();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, ["hello@exampleforyou.net"]);
    assert_eq!(sent[0].subject, "Contact form message from Jane Doe");
    assert!(sent[0].body.contains("Hello there"));

    // The same CAPTCHA can't be used again
    assert_eq!(
        post_form(&app, "/contact", &fields).await.status,
        StatusCode::BAD_REQUEST
    );
}

#[test]
fn captcha_image_is_a_png() {
    let png = example_for_you::captcha::captcha_png("ab3de");
    let image = image::load_from_memory(&png).unwrap();
    assert_eq!((image.width(), image.height()), (280, 90));
}
