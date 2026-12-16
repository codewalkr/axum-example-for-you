use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

/// A blog post as it is sent to the APIs: what the client provides.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
#[schema(example = json!({
    "title": "Lorem ipsum",
    "teaser": "Lorem ipsum dolor sit amet, consectetur adipiscing elit.",
    "content": "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.",
    "cover_image": "/static/img/post-bg.jpg",
    "published": true
}))]
pub struct BlogPostIn {
    #[validate(length(min = 1, max = 200))]
    pub title: String,
    #[validate(length(max = 500))]
    pub teaser: String,
    pub content: String,
    pub cover_image: String,
    pub published: bool,
}

/// A blog post as it is stored in the database, and returned by the APIs.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema)]
pub struct BlogPost {
    pub id: Uuid,
    pub title: String,
    pub teaser: String,
    pub content: String,
    pub cover_image: String,
    pub published: bool,
    pub created_date: DateTime<Utc>,
}

// The queries. The APIs use these, and so do the web pages from the next chapter.
// `$1`, `$2`... are placeholders: sqlx sends the values separately, so they can
// never be mistaken for SQL (no SQL injection).
impl BlogPost {
    pub async fn create(db: &SqlitePool, post: &BlogPostIn) -> sqlx::Result<BlogPost> {
        sqlx::query_as(
            "INSERT INTO blogpost (id, title, teaser, content, cover_image, published, created_date)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             RETURNING *",
        )
        .bind(Uuid::new_v4())
        .bind(&post.title)
        .bind(&post.teaser)
        .bind(&post.content)
        .bind(&post.cover_image)
        .bind(post.published)
        .bind(Utc::now())
        .fetch_one(db)
        .await
    }

    /// Published posts, newest first. In SQLite, `LIMIT -1` means no limit.
    pub async fn list_published(db: &SqlitePool, limit: Option<i64>) -> sqlx::Result<Vec<BlogPost>> {
        sqlx::query_as("SELECT * FROM blogpost WHERE published = TRUE ORDER BY created_date DESC LIMIT $1")
            .bind(limit.unwrap_or(-1))
            .fetch_all(db)
            .await
    }

    pub async fn find(db: &SqlitePool, id: Uuid) -> sqlx::Result<Option<BlogPost>> {
        sqlx::query_as("SELECT * FROM blogpost WHERE id = $1")
            .bind(id)
            .fetch_optional(db)
            .await
    }

    pub async fn update(db: &SqlitePool, id: Uuid, post: &BlogPostIn) -> sqlx::Result<Option<BlogPost>> {
        sqlx::query_as(
            "UPDATE blogpost
             SET title = $1, teaser = $2, content = $3, cover_image = $4, published = $5
             WHERE id = $6
             RETURNING *",
        )
        .bind(&post.title)
        .bind(&post.teaser)
        .bind(&post.content)
        .bind(&post.cover_image)
        .bind(post.published)
        .bind(id)
        .fetch_optional(db)
        .await
    }

    /// Returns false if there was no such post.
    pub async fn delete(db: &SqlitePool, id: Uuid) -> sqlx::Result<bool> {
        let result = sqlx::query("DELETE FROM blogpost WHERE id = $1")
            .bind(id)
            .execute(db)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}
