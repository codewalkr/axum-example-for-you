use axum::http::StatusCode;
use example_for_you::db::user::User;

mod common;
use common::{Part, TestClient, create_post, make_user, png};

#[tokio::test]
async fn profile_needs_a_login() {
    let client = TestClient::new().await;
    assert_eq!(client.get("/profile").await.location(), "/auth/login");
}

#[tokio::test]
async fn profile_lists_own_posts_and_comments() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;
    client
        .post_form(&format!("/blog/{id}/comment"), &[("comment", "My own comment")])
        .await;
    let page = client.get("/profile").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("A post") && page.text.contains("My own comment"));
}

#[tokio::test]
async fn update_details_and_image() {
    let client = TestClient::new().await;
    let user = client.login_as_new_user("author@example.com", true).await;
    let parts = vec![
        Part::Text("first_name", "Ada"),
        Part::Text("last_name", "Lovelace"),
        Part::File("profile_image", "me.png", png(500, 300)),
    ];
    let response = client.post_multipart("/profile", parts).await;
    assert!(response.text.contains("have been updated"));

    let user = User::find(client.db(), user.id).await.unwrap().unwrap();
    assert_eq!(user.first_name, "Ada");
    assert!(user.profile_image.starts_with("/uploads/"));
    let saved = std::path::Path::new(&client.state.settings.image_uploads_file_path)
        .join(user.profile_image.rsplit('/').next().unwrap());
    assert_eq!(image::image_dimensions(saved).unwrap(), (128, 128));
}

#[tokio::test]
async fn cannot_update_another_user() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let other = make_user(client.db(), "other@example.com", false).await;
    // Sending someone else's id makes no difference: the logged-in user is updated
    let other_id = other.id.to_string();
    let parts = vec![
        Part::Text("id", &other_id),
        Part::Text("first_name", "Hacked"),
        Part::Text("last_name", "X"),
    ];
    client.post_multipart("/profile", parts).await;
    assert_eq!(
        User::find(client.db(), other.id).await.unwrap().unwrap().first_name,
        "Test"
    );
}

#[tokio::test]
async fn changing_the_password_needs_the_current_one() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let wrong = client
        .post_form(
            "/profile/password",
            &[("current_password", "nope"), ("new_password", "newpassword1")],
        )
        .await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    let ok = client
        .post_form(
            "/profile/password",
            &[("current_password", "password123"), ("new_password", "newpassword1")],
        )
        .await;
    assert!(ok.text.contains("has been changed"));
    client.another().login_with("author@example.com", "newpassword1").await;
}
