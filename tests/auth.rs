use axum::http::StatusCode;
use example_for_you::{auth::Claims, db::user::User};
use jsonwebtoken::{EncodingKey, Header};
use serde_json::json;

mod common;
use common::{PASSWORD, TestClient, make_user};

fn new_user() -> serde_json::Value {
    json!({
        "first_name": "John", "last_name": "Smith", "email": "jsmith@email.com",
        "profile_image": "/static/img/default_profile.png", "password": "changeme123"
    })
}

#[tokio::test]
async fn create_user_api_hashes_the_password() {
    let client = TestClient::new().await;
    let response = client
        .send_json("POST", "/api/v1/auth/create/user", Some(new_user()))
        .await;
    assert_eq!(response.status, StatusCode::CREATED);
    let body = response.json();
    assert!(body.get("password").is_none() && body.get("hashed_password").is_none());

    let id = uuid::Uuid::parse_str(body["id"].as_str().unwrap()).unwrap();
    let user = User::find(client.db(), id).await.unwrap().unwrap();
    assert!(user.hashed_password.starts_with("$argon2id$"));
}

#[tokio::test]
async fn duplicate_email_is_rejected() {
    let client = TestClient::new().await;
    client
        .send_json("POST", "/api/v1/auth/create/user", Some(new_user()))
        .await;
    let response = client
        .send_json("POST", "/api/v1/auth/create/user", Some(new_user()))
        .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn token_api() {
    let client = TestClient::new().await;
    make_user(client.db(), "author@example.com", true).await;
    let ok = client
        .post_form(
            "/api/v1/auth/token",
            &[("username", "author@example.com"), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.json()["token_type"], "bearer");
    let bad = client
        .post_form(
            "/api/v1/auth/token",
            &[("username", "author@example.com"), ("password", "wrong")],
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_sets_a_secure_cookie() {
    let client = TestClient::new().await;
    make_user(client.db(), "author@example.com", true).await;
    let response = client
        .post_form(
            "/auth/login",
            &[("username", "author@example.com"), ("password", PASSWORD)],
        )
        .await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    let cookie = response.headers["set-cookie"].to_str().unwrap();
    assert!(cookie.starts_with("access_token="));
    for flag in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/"] {
        assert!(cookie.contains(flag), "cookie has no {flag}");
    }
}

#[tokio::test]
async fn wrong_password_shows_an_error() {
    let client = TestClient::new().await;
    make_user(client.db(), "author@example.com", true).await;
    let response = client
        .post_form(
            "/auth/login",
            &[("username", "author@example.com"), ("password", "nope")],
        )
        .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert!(response.text.contains("Incorrect username or password"));
}

#[tokio::test]
async fn create_page_needs_a_login_then_an_author() {
    let client = TestClient::new().await;
    let response = client.get("/blog/create").await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    assert_eq!(response.location(), "/auth/login");

    client.login_as_new_user("reader@example.com", false).await;
    assert_eq!(client.get("/blog/create").await.location(), "/");
}

#[tokio::test]
async fn author_sees_the_create_link() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let page = client.get("/").await;
    assert!(page.text.contains(r#"href="/blog/create""#) && page.text.contains("Logout"));
}

#[tokio::test]
async fn expired_or_bad_token_is_just_logged_out() {
    let client = TestClient::new().await;
    let user = make_user(client.db(), "author@example.com", true).await;
    let claims = Claims {
        sub: user.id.to_string(),
        iat: 946684800,
        exp: 946688400,
    }; // in the year 2000
    let key = EncodingKey::from_secret(client.state.settings.auth_secret_key.as_bytes()).unwrap();
    let expired = jsonwebtoken::encode(&Header::default(), &claims, &key).unwrap();

    for token in [expired.as_str(), "garbage"] {
        client.set_cookie("access_token", token);
        let page = client.get("/").await;
        assert_eq!(page.status, StatusCode::OK);
        assert!(page.text.contains("Login"));
    }
}

#[tokio::test]
async fn inactive_user_is_logged_out() {
    let client = TestClient::new().await;
    let user = client.login_as_new_user("author@example.com", true).await;
    sqlx::query("UPDATE user SET is_active = FALSE WHERE id = $1")
        .bind(user.id)
        .execute(client.db())
        .await
        .unwrap();
    assert!(client.get("/").await.text.contains("Login"));
}

#[tokio::test]
async fn logout() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    assert!(client.get("/").await.text.contains("Logout"));
    client.get("/auth/logout").await;
    assert!(client.get("/").await.text.contains("Login"));
}
