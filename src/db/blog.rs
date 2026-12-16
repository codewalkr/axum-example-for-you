use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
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
