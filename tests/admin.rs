use example_for_you::db::{
    blog::{BlogPost, Comment},
    user::User,
};

mod common;
use common::{TestClient, create_post, make_user};

const PAGES: [&str; 4] = ["/admin", "/admin/users", "/admin/comments", "/admin/blogposts"];

/// A logged-in superuser, as another client on the same application.
async fn admin_client(client: &TestClient) -> (TestClient, User) {
    let admin = client.another();
    let user = make_user(client.db(), "admin@example.com", true).await;
    sqlx::query("UPDATE user SET is_superuser = TRUE WHERE id = $1")
        .bind(user.id)
        .execute(client.db())
        .await
        .unwrap();
    admin.login("admin@example.com").await;
    (admin, user)
}

#[tokio::test]
async fn admin_pages_need_a_superuser() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    for page in PAGES {
        assert_eq!(client.get(page).await.location(), "/");
    }
}

#[tokio::test]
async fn admin_pages_render() {
    let client = TestClient::new().await;
    let (admin, _) = admin_client(&client).await;
    for page in PAGES {
        assert_eq!(admin.get(page).await.status, 200, "{page}");
    }
    assert!(admin.get("/").await.text.contains(r#"href="/admin""#));
}

#[tokio::test]
async fn admin_updates_user_flags() {
    let client = TestClient::new().await;
    let (admin, _) = admin_client(&client).await;
    let user = make_user(client.db(), "jane@example.com", false).await;
    admin
        .post_form(
            &format!("/admin/users/{}/update", user.id),
            &[("is_active", "on"), ("is_author", "on")],
        )
        .await;
    let user = User::find(client.db(), user.id).await.unwrap().unwrap();
    assert!(user.is_author && user.is_active && !user.is_superuser);
}

#[tokio::test]
async fn admin_cannot_lock_themselves_out() {
    let client = TestClient::new().await;
    let (admin, me) = admin_client(&client).await;
    admin.post_form(&format!("/admin/users/{}/update", me.id), &[]).await;
    admin.post_form(&format!("/admin/users/{}/delete", me.id), &[]).await;
    let me = User::find(client.db(), me.id).await.unwrap().unwrap();
    assert!(me.is_superuser && me.is_active);
}

#[tokio::test]
async fn admin_approves_comments_and_unpublishes_posts() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let (admin, _) = admin_client(&client).await;
    let post_id = create_post(&client).await;
    client
        .post_form(&format!("/blog/{post_id}/comment"), &[("comment", "Nice")])
        .await;
    let comment = Comment::list_for_post(client.db(), post_id, false)
        .await
        .unwrap()
        .remove(0);

    admin
        .post_form(&format!("/admin/comments/{}/update", comment.id), &[("approved", "on")])
        .await;
    admin
        .post_form(&format!("/admin/blogposts/{post_id}/update"), &[])
        .await;
    assert!(Comment::find(client.db(), comment.id).await.unwrap().unwrap().approved);
    assert!(!BlogPost::find(client.db(), post_id).await.unwrap().unwrap().published);
    assert!(admin.get("/admin/comments").await.text.contains("author@example.com"));
}

#[tokio::test]
async fn deleting_a_user_keeps_their_posts() {
    let client = TestClient::new().await;
    let author = client.login_as_new_user("author@example.com", true).await;
    let (admin, _) = admin_client(&client).await;
    let post_id = create_post(&client).await;
    client
        .post_form(&format!("/blog/{post_id}/comment"), &[("comment", "Mine")])
        .await;

    admin
        .post_form(&format!("/admin/users/{}/delete", author.id), &[])
        .await;
    assert!(User::find(client.db(), author.id).await.unwrap().is_none());
    let post = BlogPost::find(client.db(), post_id).await.unwrap().unwrap();
    assert_eq!(post.blogpost_author_id, None);
    assert_eq!(
        Comment::list_for_post(client.db(), post_id, false).await.unwrap().len(),
        1
    );
}
