//! Passwords, JWT access tokens, the login cookie, and who is logged in.

use std::sync::LazyLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts},
    http::request::Parts,
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{Duration, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::{config::Settings, db::user::User, state::AppState};

pub const AUTH_COOKIE: &str = "access_token";

// ---- Passwords ----

/// Hash a password with Argon2id, with a random salt. The result includes
/// the salt and settings, for example `$argon2id$v=19$m=19456,t=2,p=1$...`
pub fn hash_password(password: &str) -> String {
    Argon2::default()
        .hash_password(password.as_bytes())
        .expect("could not hash password")
        .to_string()
}

pub fn verify_password(password: &str, hashed_password: &str) -> bool {
    PasswordHash::new(hashed_password)
        .is_ok_and(|hash| Argon2::default().verify_password(password.as_bytes(), &hash).is_ok())
}

/// A hash to check passwords against when there's no such user (see below).
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| hash_password("dummypassword"));

/// The user with this username and password, if there is one.
/// (Check `is_active` too: accounts are inactive until the email address is verified.)
pub async fn authenticate_user(db: &SqlitePool, username: &str, password: &str) -> sqlx::Result<Option<User>> {
    let user = User::find_by_username(db, username).await?;
    let password = password.to_string();

    // Hashing is deliberately slow, CPU-heavy work: run it on a thread set aside for blocking work
    let user = tokio::task::spawn_blocking(move || match user {
        Some(user) if verify_password(&password, &user.hashed_password) => Some(user),
        Some(_) => None,
        None => {
            // Check against a dummy hash anyway, so the response takes the same time
            // whether or not the user exists (otherwise timing reveals valid usernames)
            verify_password(&password, &DUMMY_HASH);
            None
        }
    })
    .await
    .expect("password check panicked");

    Ok(user)
}

// ---- Single-use tokens for links sent by email ----

/// What a link token is for.
#[derive(Debug, Clone, Copy)]
pub enum TokenPurpose {
    VerifyEmail,
    ResetPassword,
}

impl TokenPurpose {
    fn as_str(self) -> &'static str {
        match self {
            TokenPurpose::VerifyEmail => "verify_email",
            TokenPurpose::ResetPassword => "reset_password",
        }
    }
}

fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Create a token for a link, replacing any earlier one. Returns the token itself;
/// only its hash is stored, so the database alone can't be used to follow the link.
pub async fn create_auth_token(
    db: &SqlitePool,
    user_id: Uuid,
    purpose: TokenPurpose,
    lifetime: Duration,
) -> sqlx::Result<String> {
    let now = Utc::now();
    sqlx::query("DELETE FROM auth_token WHERE expires < $1 OR (user_id = $2 AND purpose = $3)")
        .bind(now)
        .bind(user_id)
        .bind(purpose.as_str())
        .execute(db)
        .await?;

    let token = hex::encode(rand::random::<[u8; 32]>());
    sqlx::query("INSERT INTO auth_token (id, token_hash, purpose, user_id, expires) VALUES ($1, $2, $3, $4, $5)")
        .bind(Uuid::new_v4())
        .bind(hash_token(&token))
        .bind(purpose.as_str())
        .bind(user_id)
        .bind(now + lifetime)
        .execute(db)
        .await?;
    Ok(token)
}

/// The user a valid, unexpired token belongs to. With `use_it`, the token is deleted.
pub async fn check_auth_token(
    db: &SqlitePool,
    token: &str,
    purpose: TokenPurpose,
    use_it: bool,
) -> sqlx::Result<Option<User>> {
    let found: Option<(Uuid, Uuid)> =
        sqlx::query_as("SELECT id, user_id FROM auth_token WHERE token_hash = $1 AND purpose = $2 AND expires > $3")
            .bind(hash_token(token))
            .bind(purpose.as_str())
            .bind(Utc::now())
            .fetch_optional(db)
            .await?;
    let Some((token_id, user_id)) = found else {
        return Ok(None);
    };
    if use_it {
        sqlx::query("DELETE FROM auth_token WHERE id = $1")
            .bind(token_id)
            .execute(db)
            .await?;
    }
    User::find(db, user_id).await
}

// ---- JWT access tokens ----

/// The claims in our JWTs: who the token is for, when it was issued and when it expires.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub iat: i64,
    pub exp: i64,
}

pub fn create_access_token(user_id: Uuid, settings: &Settings) -> String {
    let now = Utc::now();
    let claims = Claims {
        sub: user_id.to_string(),
        iat: now.timestamp(),
        exp: (now + Duration::minutes(settings.auth_expire_minutes)).timestamp(),
    };
    let key = EncodingKey::from_secret(settings.auth_secret_key.as_bytes()).unwrap();
    jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &key).expect("could not create JWT")
}

/// The user id from a token, if the signature is right and it hasn't expired.
pub fn decode_access_token(token: &str, settings: &Settings) -> Option<Uuid> {
    let key = DecodingKey::from_secret(settings.auth_secret_key.as_bytes()).ok()?;
    let token = jsonwebtoken::decode::<Claims>(token, &key, &Validation::new(Algorithm::HS256)).ok()?;
    Uuid::parse_str(&token.claims.sub).ok()
}

// ---- The cookie ----

/// The login cookie: HttpOnly so JavaScript can't read it, Secure so it's only
/// sent over HTTPS, and SameSite=Lax so other websites' forms don't send it.
pub fn auth_cookie(token: String, settings: &Settings) -> Cookie<'static> {
    Cookie::build((AUTH_COOKIE, token))
        .path("/")
        .max_age(cookie::time::Duration::minutes(settings.auth_expire_minutes))
        .http_only(true)
        .secure(settings.auth_cookie_secure)
        .same_site(SameSite::Lax)
        .build()
}

pub fn remove_auth_cookie(jar: CookieJar) -> CookieJar {
    jar.remove(Cookie::build(AUTH_COOKIE).path("/"))
}

// ---- Who is logged in? ----

/// The logged-in, active user. Use it as a handler argument: `CurrentUser(user): CurrentUser`
/// for pages that need a login, or `user: Option<CurrentUser>` for pages anyone can see.
pub struct CurrentUser(pub User);

/// Pages that need a login send visitors who aren't logged in to the login page.
pub struct LoginRequired;

impl IntoResponse for LoginRequired {
    fn into_response(self) -> Response {
        Redirect::to("/auth/login").into_response()
    }
}

impl OptionalFromRequestParts<AppState> for CurrentUser {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Option<Self>, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        // Expired, tampered with or malformed tokens: treat the visitor as logged out
        let Some(user_id) = jar
            .get(AUTH_COOKIE)
            .and_then(|cookie| decode_access_token(cookie.value(), &state.settings))
        else {
            return Ok(None);
        };
        let user = User::find(&state.db, user_id).await.ok().flatten();
        Ok(user.filter(|user| user.is_active).map(CurrentUser))
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = LoginRequired;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        <Self as OptionalFromRequestParts<AppState>>::from_request_parts(parts, state)
            .await
            .unwrap()
            .ok_or(LoginRequired)
    }
}

/// A logged-in author. Anyone else is sent away: to the login page if they
/// aren't logged in, or to the home page if they are.
pub struct Author(pub User);

impl FromRequestParts<AppState> for Author {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let CurrentUser(user) = <CurrentUser as FromRequestParts<AppState>>::from_request_parts(parts, state)
            .await
            .map_err(IntoResponse::into_response)?;
        if !user.is_author {
            return Err(Redirect::to("/").into_response());
        }
        Ok(Author(user))
    }
}

/// A logged-in site administrator (a superuser). Anyone else is sent to the home page.
pub struct Superuser(pub User);

impl FromRequestParts<AppState> for Superuser {
    type Rejection = Redirect;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        match <CurrentUser as OptionalFromRequestParts<AppState>>::from_request_parts(parts, state).await {
            Ok(Some(CurrentUser(user))) if user.is_superuser => Ok(Superuser(user)),
            _ => Err(Redirect::to("/")),
        }
    }
}
