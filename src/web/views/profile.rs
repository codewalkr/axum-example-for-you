use axum::{
    Form, Router,
    extract::{Multipart, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use minijinja::{context, value::Serde};
use serde::Deserialize;
use validator::Validate;

use crate::{
    auth::{CurrentUser, hash_password, verify_password},
    db::{
        admin,
        blog::BlogPost,
        user::{User, UserProfileIn},
    },
    error::{AppError, AppResult},
    state::AppState,
    web::images::save_profile_image,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/profile", get(profile_view).post(profile_update_view))
        .route("/profile/password", post(profile_password_view))
}

const MIN_PASSWORD_LENGTH: usize = 8;

/// The profile page, with an optional message or error.
async fn profile_page(
    state: &AppState,
    user: User,
    message: Option<&str>,
    error: Option<&str>,
    status: StatusCode,
) -> AppResult<Response> {
    let posts = BlogPost::list_by_author(&state.db, user.id).await?;
    let comments = admin::comments_by_author(&state.db, user.id).await?;
    let page = state.render(
        "profile/profile.html",
        context! {
            page => "profile",
            user => Serde(user),
            posts => Serde(posts),
            comments => Serde(comments),
            message,
            error,
        },
    )?;
    Ok((status, page).into_response())
}

async fn profile_view(State(state): State<AppState>, CurrentUser(user): CurrentUser) -> AppResult<Response> {
    profile_page(&state, user, None, None, StatusCode::OK).await
}

async fn profile_update_view(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    mut multipart: Multipart,
) -> AppResult<Response> {
    let bad = |e: axum::extract::multipart::MultipartError| AppError::BadRequest(e.body_text());
    let mut updates = UserProfileIn {
        first_name: String::new(),
        last_name: String::new(),
        profile_image: user.profile_image.clone(),
    };
    while let Some(field) = multipart.next_field().await.map_err(bad)? {
        match field.name().unwrap_or_default() {
            "first_name" => updates.first_name = field.text().await.map_err(bad)?.trim().into(),
            "last_name" => updates.last_name = field.text().await.map_err(bad)?.trim().into(),
            "profile_image" => {
                let chosen = field.file_name().is_some_and(|name| !name.is_empty());
                let data = field.bytes().await.map_err(bad)?;
                if chosen && !data.is_empty() {
                    updates.profile_image = save_profile_image(data.to_vec(), &state.settings).await?;
                }
            }
            // Anything else, such as an "id" field, is ignored
            _ => {}
        }
    }
    updates.validate().map_err(|e| AppError::Validation(e.to_string()))?;

    // Always the logged-in user: never an id sent by the browser
    let user = User::update_profile(&state.db, user.id, &updates)
        .await?
        .unwrap_or(user);
    profile_page(
        &state,
        user,
        Some("Your details have been updated."),
        None,
        StatusCode::OK,
    )
    .await
}

#[derive(Deserialize)]
struct PasswordForm {
    current_password: String,
    new_password: String,
}

async fn profile_password_view(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Form(form): Form<PasswordForm>,
) -> AppResult<Response> {
    // Ask for the current password, so someone using an unattended, logged-in
    // browser can't lock the owner out of their account
    let hashed_password = user.hashed_password.clone();
    let current = form.current_password;
    let correct = tokio::task::spawn_blocking(move || verify_password(&current, &hashed_password))
        .await
        .map_err(anyhow::Error::from)?;
    if !correct {
        return profile_page(
            &state,
            user,
            None,
            Some("Your current password wasn't right."),
            StatusCode::BAD_REQUEST,
        )
        .await;
    }
    if form.new_password.len() < MIN_PASSWORD_LENGTH {
        let error = format!("Please choose a password of at least {MIN_PASSWORD_LENGTH} characters.");
        return profile_page(&state, user, None, Some(&error), StatusCode::BAD_REQUEST).await;
    }

    let new_password = form.new_password;
    let hashed = tokio::task::spawn_blocking(move || hash_password(&new_password))
        .await
        .map_err(anyhow::Error::from)?;
    User::set_password(&state.db, user.id, &hashed).await?;
    profile_page(
        &state,
        user,
        Some("Your password has been changed."),
        None,
        StatusCode::OK,
    )
    .await
}
