use axum::{
    Form, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    auth::{authenticate_user, create_access_token, hash_password},
    db::user::{User, UserIn, UserProfileIn},
    error::{AppError, AppResult, ValidJson},
    state::AppState,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_user_api))
        .routes(routes!(get_user_by_id_api))
        .routes(routes!(update_user_profile_api))
        .routes(routes!(login_for_token_api))
}

#[derive(Serialize, ToSchema)]
pub struct Token {
    access_token: String,
    token_type: String,
}

/// The OAuth2 "password flow" login form.
#[derive(Deserialize, ToSchema)]
pub struct LoginForm {
    username: String,
    password: String,
}

/// Create a user.
#[utoipa::path(post, path = "/auth/create/user", tag = "auth_apis", request_body = UserIn,
    responses((status = 201, body = User), (status = 409, description = "Email already in use")))]
async fn create_user_api(
    State(state): State<AppState>,
    ValidJson(user_in): ValidJson<UserIn>,
) -> AppResult<(StatusCode, Json<User>)> {
    if User::email_exists(&state.db, &user_in.email).await? {
        return Err(AppError::Conflict("A user with that email already exists.".into()));
    }
    let password = user_in.password.clone();
    let hashed = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(anyhow::Error::from)?;
    let user = User::create(&state.db, &user_in, &hashed).await?;
    Ok((StatusCode::CREATED, Json(user)))
}

/// Get a user.
#[utoipa::path(get, path = "/auth/user/{id}", tag = "auth_apis",
    responses((status = 200, body = User), (status = 404, description = "Not found")))]
async fn get_user_by_id_api(State(state): State<AppState>, Path(id): Path<Uuid>) -> AppResult<Json<User>> {
    let user = User::find(&state.db, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("No user found with id {id}.")))?;
    Ok(Json(user))
}

/// Log in, and get a JWT access token.
#[utoipa::path(post, path = "/auth/token", tag = "auth_apis",
    request_body(content = LoginForm, content_type = "application/x-www-form-urlencoded"),
    responses((status = 200, body = Token), (status = 401, description = "Incorrect username or password")))]
async fn login_for_token_api(State(state): State<AppState>, Form(form): Form<LoginForm>) -> AppResult<Json<Token>> {
    let user = authenticate_user(&state.db, &form.username, &form.password)
        .await?
        .filter(|user| user.is_active)
        .ok_or_else(|| AppError::Unauthorized("Incorrect username or password".into()))?;
    Ok(Json(Token {
        access_token: create_access_token(user.id, &state.settings),
        token_type: "bearer".into(),
    }))
}

/// Update a user's name and profile image.
#[utoipa::path(put, path = "/auth/user/{id}/profile", tag = "auth_apis", request_body = UserProfileIn,
    responses((status = 200, body = User), (status = 404, description = "Not found")))]
async fn update_user_profile_api(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ValidJson(data): ValidJson<UserProfileIn>,
) -> AppResult<Json<User>> {
    let user = User::update_profile(&state.db, id, &data)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("No user found with id {id}.")))?;
    Ok(Json(user))
}
