use axum::http::StatusCode;
use example_for_you::db::user::User;

mod common;
use common::{TestClient, TestResponse, captcha_fields, emailed_link, make_user};

async fn register(client: &TestClient, email: &str, password: &str, wrong_captcha: bool) -> TestResponse {
    let (captcha_id, mut captcha_text) = captcha_fields(client, "/auth/register").await;
    if wrong_captcha {
        captcha_text = "wrong".into();
    }
    client
        .post_form(
            "/auth/register",
            &[
                ("first_name", "Jane"),
                ("last_name", "Doe"),
                ("email", email),
                ("password", password),
                ("captcha_id", &captcha_id),
                ("captcha_text", &captcha_text),
            ],
        )
        .await
}

#[tokio::test]
async fn register_verify_and_log_in() {
    let client = TestClient::new().await;
    let response = register(&client, "Jane@Example.com", "password123", false).await;
    assert_eq!(response.location(), "/auth/register/verify");
    let user = User::find_by_username(client.db(), "jane@example.com")
        .await
        .unwrap()
        .unwrap();
    assert!(!user.is_active && !user.is_member);

    // Can't log in before activating
    let response = client
        .post_form(
            "/auth/login",
            &[("username", "jane@example.com"), ("password", "password123")],
        )
        .await;
    assert!(response.text.contains("activate your account"));

    let link = emailed_link(&client);
    assert!(client.get(&link).await.text.contains("Account activated"));
    assert!(client.get(&link).await.text.contains("invalid or has expired")); // single use
    client.login_with("jane@example.com", "password123").await;
}

#[tokio::test]
async fn register_rejects_duplicates_and_short_passwords() {
    let client = TestClient::new().await;
    make_user(client.db(), "jane@example.com", false).await;
    assert!(
        register(&client, "jane@example.com", "password123", false)
            .await
            .text
            .contains("already registered")
    );
    assert!(
        register(&client, "new@example.com", "short", false)
            .await
            .text
            .contains("at least 8")
    );
}

#[tokio::test]
async fn register_needs_the_captcha() {
    let client = TestClient::new().await;
    let response = register(&client, "jane@example.com", "password123", true).await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert!(response.text.contains("CAPTCHA"));
}

#[tokio::test]
async fn password_reset() {
    let client = TestClient::new().await;
    make_user(client.db(), "jane@example.com", false).await;
    let response = client
        .post_form("/auth/password/reset", &[("email", "jane@example.com")])
        .await;
    assert!(response.text.contains("If that email address has an account"));
    let link = emailed_link(&client);

    // Only the hash of the token is stored
    let (hash,): (String,) = sqlx::query_as("SELECT token_hash FROM auth_token")
        .fetch_one(client.db())
        .await
        .unwrap();
    assert!(!link.contains(&hash));

    assert!(client.get(&link).await.text.contains(r#"name="password""#));
    assert!(
        client
            .post_form(&link, &[("password", "newpassword1")])
            .await
            .text
            .contains("Password changed")
    );
    assert!(
        client
            .post_form(&link, &[("password", "again12345")])
            .await
            .text
            .contains("invalid or has expired")
    );
    client.login_with("jane@example.com", "newpassword1").await;
}

#[tokio::test]
async fn reset_does_not_reveal_unknown_emails() {
    let client = TestClient::new().await;
    let response = client
        .post_form("/auth/password/reset", &[("email", "nobody@example.com")])
        .await;
    assert!(response.text.contains("If that email address has an account"));
    assert!(client.state.mailer.outbox().is_empty());
}

#[tokio::test]
async fn reset_needs_a_valid_token() {
    let client = TestClient::new().await;
    let response = client
        .post_form("/auth/password/reset/made-up-token", &[("password", "hacked123")])
        .await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
}
