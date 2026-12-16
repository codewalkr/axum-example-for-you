//! Queries for the site admin pages.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use utoipa::ToSchema;
use uuid::Uuid;

use super::user::User;

/// The numbers on the dashboard.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SiteCounts {
    pub users: i64,
    pub blogposts: i64,
    pub comments: i64,
    pub comments_pending: i64,
}

pub async fn site_counts(db: &SqlitePool) -> sqlx::Result<SiteCounts> {
    sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM user) AS users,
                (SELECT COUNT(*) FROM blogpost) AS blogposts,
                (SELECT COUNT(*) FROM comment) AS comments,
                (SELECT COUNT(*) FROM comment WHERE NOT approved) AS comments_pending",
    )
    .fetch_one(db)
    .await
}

/// What a site administrator can change about a user.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UserUpdate {
    pub is_superuser: bool,
    pub is_active: bool,
    pub is_author: bool,
    pub is_member: bool,
}

impl User {
    pub async fn list_all(db: &SqlitePool) -> sqlx::Result<Vec<User>> {
        sqlx::query_as("SELECT * FROM user ORDER BY created_date DESC")
            .fetch_all(db)
            .await
    }

    pub async fn update_flags(db: &SqlitePool, id: Uuid, flags: &UserUpdate) -> sqlx::Result<Option<User>> {
        sqlx::query_as(
            "UPDATE user SET is_superuser = $1, is_active = $2, is_author = $3, is_member = $4
             WHERE id = $5 RETURNING *",
        )
        .bind(flags.is_superuser)
        .bind(flags.is_active)
        .bind(flags.is_author)
        .bind(flags.is_member)
        .bind(id)
        .fetch_optional(db)
        .await
    }

    /// Delete a user. Their posts and comments stay, without an author; their email
    /// and password reset links go (the database deletes those: ON DELETE CASCADE).
    /// Returns false if there was no such user.
    pub async fn delete(db: &SqlitePool, id: Uuid) -> sqlx::Result<bool> {
        // A transaction: either all three changes happen, or none do
        let mut tx = db.begin().await?;
        sqlx::query("UPDATE blogpost SET blogpost_author_id = NULL WHERE blogpost_author_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE comment SET comment_author_id = NULL WHERE comment_author_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let result = sqlx::query("DELETE FROM user WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(result.rows_affected() > 0)
    }
}

/// A comment, with its author's email and its post's title.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AdminComment {
    pub id: Uuid,
    pub comment: String,
    pub approved: bool,
    pub created_date: DateTime<Utc>,
    pub blogpost_id: Uuid,
    pub blogpost_title: String,
    pub author_email: Option<String>,
}

pub async fn all_comments(db: &SqlitePool) -> sqlx::Result<Vec<AdminComment>> {
    sqlx::query_as(
        "SELECT comment.id, comment.comment, comment.approved, comment.created_date, comment.blogpost_id,
                blogpost.title AS blogpost_title, user.email AS author_email
         FROM comment
         JOIN blogpost ON blogpost.id = comment.blogpost_id
         LEFT JOIN user ON user.id = comment.comment_author_id
         ORDER BY comment.created_date DESC",
    )
    .fetch_all(db)
    .await
}

/// One user's comments, newest first, for their profile page.
pub async fn comments_by_author(db: &SqlitePool, author_id: Uuid) -> sqlx::Result<Vec<AdminComment>> {
    sqlx::query_as(
        "SELECT comment.id, comment.comment, comment.approved, comment.created_date, comment.blogpost_id,
                blogpost.title AS blogpost_title, NULL AS author_email
         FROM comment
         JOIN blogpost ON blogpost.id = comment.blogpost_id
         WHERE comment.comment_author_id = $1
         ORDER BY comment.created_date DESC",
    )
    .bind(author_id)
    .fetch_all(db)
    .await
}

/// Approve or unapprove a comment. Returns false if there was no such comment.
pub async fn set_comment_approved(db: &SqlitePool, id: Uuid, approved: bool) -> sqlx::Result<bool> {
    let result = sqlx::query("UPDATE comment SET approved = $1 WHERE id = $2")
        .bind(approved)
        .bind(id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Delete anyone's comment. Returns false if there was no such comment.
pub async fn delete_any_comment(db: &SqlitePool, id: Uuid) -> sqlx::Result<bool> {
    let result = sqlx::query("DELETE FROM comment WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// A blog post (published or not), with its author's email and how many comments it has.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AdminBlogPost {
    pub id: Uuid,
    pub title: String,
    pub published: bool,
    pub created_date: DateTime<Utc>,
    pub author_email: Option<String>,
    pub comment_count: i64,
}

pub async fn all_blogposts(db: &SqlitePool) -> sqlx::Result<Vec<AdminBlogPost>> {
    sqlx::query_as(
        "SELECT blogpost.id, blogpost.title, blogpost.published, blogpost.created_date,
                user.email AS author_email,
                (SELECT COUNT(*) FROM comment WHERE comment.blogpost_id = blogpost.id) AS comment_count
         FROM blogpost
         LEFT JOIN user ON user.id = blogpost.blogpost_author_id
         ORDER BY blogpost.created_date DESC",
    )
    .fetch_all(db)
    .await
}

/// Publish or unpublish a post. Returns false if there was no such post.
pub async fn set_blogpost_published(db: &SqlitePool, id: Uuid, published: bool) -> sqlx::Result<bool> {
    let result = sqlx::query("UPDATE blogpost SET published = $1 WHERE id = $2")
        .bind(published)
        .bind(id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() > 0)
}
