use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

/// A new user, as sent to the create user API.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
#[schema(example = json!({
    "first_name": "John",
    "last_name": "Smith",
    "email": "jsmith@email.com",
    "profile_image": "/static/img/default_profile.png",
    "is_superuser": true,
    "is_active": true,
    "is_author": true,
    "is_member": false,
    "password": "changeme"
}))]
pub struct UserIn {
    #[validate(length(min = 1, max = 100))]
    pub first_name: String,
    #[validate(length(min = 1, max = 100))]
    pub last_name: String,
    #[validate(email)]
    pub email: String,
    pub profile_image: String,
    #[serde(default)]
    pub is_superuser: bool,
    #[serde(default = "yes")]
    pub is_active: bool,
    #[serde(default)]
    pub is_author: bool,
    #[serde(default)]
    pub is_member: bool,
    #[validate(length(min = 8))]
    pub password: String,
}

fn yes() -> bool {
    true
}

/// What users can change about themselves.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct UserProfileIn {
    #[validate(length(min = 1, max = 100))]
    pub first_name: String,
    #[validate(length(min = 1, max = 100))]
    pub last_name: String,
    pub profile_image: String,
}

/// A user as stored in the database. The password hash is never sent out.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub username: String,
    pub profile_image: String,
    pub is_superuser: bool,
    pub is_active: bool,
    pub is_author: bool,
    pub is_member: bool,
    #[serde(skip_serializing)]
    #[schema(ignore)]
    pub hashed_password: String,
    pub created_date: DateTime<Utc>,
}

impl User {
    /// Store a new user. The username is the email address.
    pub async fn create(db: &SqlitePool, user: &UserIn, hashed_password: &str) -> sqlx::Result<User> {
        sqlx::query_as(
            "INSERT INTO user (id, first_name, last_name, email, username, profile_image,
                               is_superuser, is_active, is_author, is_member, hashed_password, created_date)
             VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $8, $9, $10, $11)
             RETURNING *",
        )
        .bind(Uuid::new_v4())
        .bind(&user.first_name)
        .bind(&user.last_name)
        .bind(user.email.to_lowercase())
        .bind(&user.profile_image)
        .bind(user.is_superuser)
        .bind(user.is_active)
        .bind(user.is_author)
        .bind(user.is_member)
        .bind(hashed_password)
        .bind(Utc::now())
        .fetch_one(db)
        .await
    }

    pub async fn find(db: &SqlitePool, id: Uuid) -> sqlx::Result<Option<User>> {
        sqlx::query_as("SELECT * FROM user WHERE id = $1")
            .bind(id)
            .fetch_optional(db)
            .await
    }

    pub async fn find_by_username(db: &SqlitePool, username: &str) -> sqlx::Result<Option<User>> {
        sqlx::query_as("SELECT * FROM user WHERE username = $1")
            .bind(username.trim().to_lowercase())
            .fetch_optional(db)
            .await
    }

    pub async fn update_profile(db: &SqlitePool, id: Uuid, profile: &UserProfileIn) -> sqlx::Result<Option<User>> {
        sqlx::query_as("UPDATE user SET first_name = $1, last_name = $2, profile_image = $3 WHERE id = $4 RETURNING *")
            .bind(&profile.first_name)
            .bind(&profile.last_name)
            .bind(&profile.profile_image)
            .bind(id)
            .fetch_optional(db)
            .await
    }

    pub async fn set_password(db: &SqlitePool, id: Uuid, hashed_password: &str) -> sqlx::Result<()> {
        sqlx::query("UPDATE user SET hashed_password = $1 WHERE id = $2")
            .bind(hashed_password)
            .bind(id)
            .execute(db)
            .await?;
        Ok(())
    }

    pub async fn set_active(db: &SqlitePool, id: Uuid, active: bool) -> sqlx::Result<()> {
        sqlx::query("UPDATE user SET is_active = $1 WHERE id = $2")
            .bind(active)
            .bind(id)
            .execute(db)
            .await?;
        Ok(())
    }

    pub async fn email_exists(db: &SqlitePool, email: &str) -> sqlx::Result<bool> {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM user WHERE email = $1")
            .bind(email.trim().to_lowercase())
            .fetch_one(db)
            .await?;
        Ok(count > 0)
    }
}
