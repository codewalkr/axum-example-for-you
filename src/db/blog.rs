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
    pub blogpost_author_id: Option<Uuid>,
}

/// A comment, as sent to the APIs.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct CommentIn {
    #[validate(length(min = 1, max = 2000))]
    pub comment: String,
}

/// A comment, with its author's name (if they still have an account).
#[derive(Debug, Clone, Serialize, FromRow, ToSchema)]
pub struct Comment {
    pub id: Uuid,
    pub comment: String,
    pub approved: bool,
    pub created_date: DateTime<Utc>,
    pub blogpost_id: Uuid,
    pub comment_author_id: Option<Uuid>,
    pub author_first_name: Option<String>,
    pub author_last_name: Option<String>,
    pub author_profile_image: Option<String>,
}

// The queries. The APIs use these, and so do the web pages from the next chapter.
// `$1`, `$2`... are placeholders: sqlx sends the values separately, so they can
// never be mistaken for SQL (no SQL injection).
impl BlogPost {
    pub async fn create(db: &SqlitePool, post: &BlogPostIn, author_id: Option<Uuid>) -> sqlx::Result<BlogPost> {
        sqlx::query_as(
            "INSERT INTO blogpost (id, title, teaser, content, cover_image, published, created_date, blogpost_author_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             RETURNING *",
        )
        .bind(Uuid::new_v4())
        .bind(&post.title)
        .bind(&post.teaser)
        .bind(&post.content)
        .bind(&post.cover_image)
        .bind(post.published)
        .bind(Utc::now())
        .bind(author_id)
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

    /// Every post by this author, published or not, newest first.
    pub async fn list_by_author(db: &SqlitePool, author_id: Uuid) -> sqlx::Result<Vec<BlogPost>> {
        sqlx::query_as("SELECT * FROM blogpost WHERE blogpost_author_id = $1 ORDER BY created_date DESC")
            .bind(author_id)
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

/// Every comment query returns the author's name too, from the user table. sqlx only
/// accepts SQL that is fixed when the program is compiled (so values can't be pasted
/// into it by mistake), so this is a macro, joined to the rest of each query by `concat!`.
macro_rules! comment_select {
    () => {
        "SELECT comment.*, user.first_name AS author_first_name, user.last_name AS author_last_name,
                user.profile_image AS author_profile_image
         FROM comment LEFT JOIN user ON user.id = comment.comment_author_id "
    };
}

impl Comment {
    pub async fn add(
        db: &SqlitePool,
        blogpost_id: Uuid,
        author_id: Uuid,
        comment: &CommentIn,
    ) -> sqlx::Result<Comment> {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO comment (id, comment, approved, created_date, blogpost_id, comment_author_id)
             VALUES ($1, $2, FALSE, $3, $4, $5)",
        )
        .bind(id)
        .bind(&comment.comment)
        .bind(Utc::now())
        .bind(blogpost_id)
        .bind(author_id)
        .execute(db)
        .await?;
        Self::find(db, id).await?.ok_or(sqlx::Error::RowNotFound)
    }

    pub async fn find(db: &SqlitePool, id: Uuid) -> sqlx::Result<Option<Comment>> {
        sqlx::query_as(concat!(comment_select!(), "WHERE comment.id = $1"))
            .bind(id)
            .fetch_optional(db)
            .await
    }

    /// A post's comments, newest first: only the approved ones, unless `approved_only` is false.
    pub async fn list_for_post(db: &SqlitePool, blogpost_id: Uuid, approved_only: bool) -> sqlx::Result<Vec<Comment>> {
        sqlx::query_as(concat!(
            comment_select!(),
            "WHERE comment.blogpost_id = $1 AND (comment.approved OR NOT $2)
             ORDER BY comment.created_date DESC"
        ))
        .bind(blogpost_id)
        .bind(approved_only)
        .fetch_all(db)
        .await
    }

    /// Delete a comment, but only if it belongs to this author. Returns false if it didn't.
    pub async fn delete_own(db: &SqlitePool, id: Uuid, author_id: Uuid) -> sqlx::Result<bool> {
        let result = sqlx::query("DELETE FROM comment WHERE id = $1 AND comment_author_id = $2")
            .bind(id)
            .bind(author_id)
            .execute(db)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}
