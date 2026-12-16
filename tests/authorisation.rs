use axum::http::StatusCode;
use example_for_you::db::blog::{BlogPost, Comment};

mod common;
use common::{Part, TestClient, create_post};

async fn all_comments(client: &TestClient, post_id: uuid::Uuid) -> Vec<Comment> {
    Comment::list_for_post(client.db(), post_id, false).await.unwrap()
}

#[tokio::test]
async fn a_new_post_records_its_author() {
    let client = TestClient::new().await;
    let author = client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;
    let post = BlogPost::find(client.db(), id).await.unwrap().unwrap();
    assert_eq!(post.blogpost_author_id, Some(author.id));
    assert!(client.get(&format!("/blog/{id}")).await.text.contains("by Test User"));
}

#[tokio::test]
async fn other_authors_cannot_edit_or_delete() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;

    let other = client.another();
    other.login_as_new_user("other@example.com", true).await;
    assert!(!other.get(&format!("/blog/{id}")).await.text.contains("Edit</a>"));
    assert_eq!(
        other.get(&format!("/blog/update/{id}")).await.location(),
        format!("/blog/{id}")
    );
    let parts = vec![
        Part::Text("title", "Hacked"),
        Part::Text("teaser", "t"),
        Part::Text("content", "c"),
    ];
    other.post_multipart(&format!("/blog/update/{id}"), parts).await;
    other.post_multipart(&format!("/blog/delete/{id}"), vec![]).await;

    let post = BlogPost::find(client.db(), id).await.unwrap().unwrap();
    assert_eq!(post.title, "A post");
}

#[tokio::test]
async fn comments_need_a_login() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;
    let anonymous = client.another();
    let response = anonymous
        .post_form(&format!("/blog/{id}/comment"), &[("comment", "Hi")])
        .await;
    assert_eq!(response.location(), "/auth/login");
}

#[tokio::test]
async fn a_comment_is_shown_once_approved() {
    let client = TestClient::new().await;
    let author = client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;
    client
        .post_form(&format!("/blog/{id}/comment"), &[("comment", "Great post!")])
        .await;

    let comments = all_comments(&client, id).await;
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].comment_author_id, Some(author.id));
    assert!(!comments[0].approved);
    assert!(!client.get(&format!("/blog/{id}")).await.text.contains("Great post!"));

    sqlx::query("UPDATE comment SET approved = TRUE")
        .execute(client.db())
        .await
        .unwrap();
    let page = client.get(&format!("/blog/{id}")).await.text;
    assert!(page.contains("Great post!") && page.contains("Commented on"));
}

#[tokio::test]
async fn only_the_comment_owner_can_delete_it() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;
    client
        .post_form(&format!("/blog/{id}/comment"), &[("comment", "Mine")])
        .await;
    let comment_id = all_comments(&client, id).await[0].id;
    let delete_url = format!("/blog/{id}/comment/{comment_id}/delete");

    let reader = client.another();
    reader.login_as_new_user("reader@example.com", false).await;
    assert_eq!(reader.post_form(&delete_url, &[]).await.status, StatusCode::NOT_FOUND);
    assert_eq!(all_comments(&client, id).await.len(), 1);

    assert_eq!(client.post_form(&delete_url, &[]).await.status, StatusCode::SEE_OTHER);
    assert!(all_comments(&client, id).await.is_empty());
}

#[tokio::test]
async fn deleting_a_post_deletes_its_comments() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;
    client
        .post_form(&format!("/blog/{id}/comment"), &[("comment", "Bye")])
        .await;
    client.post_multipart(&format!("/blog/delete/{id}"), vec![]).await;
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM comment")
        .fetch_one(client.db())
        .await
        .unwrap();
    assert_eq!(count, 0);
}
