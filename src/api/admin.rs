use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    db::{
        admin::{self, AdminBlogPost, AdminComment, SiteCounts, UserUpdate},
        user::User,
    },
    error::{AppError, AppResult},
    state::AppState,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_site_counts_api))
        .routes(routes!(get_all_users_api))
        .routes(routes!(update_user_api, delete_user_by_id_api))
        .routes(routes!(get_all_comments_api))
        .routes(routes!(update_comment_approval_api, delete_any_comment_api))
        .routes(routes!(get_all_blogposts_api))
        .routes(routes!(update_blogpost_published_api))
}

#[derive(Deserialize, IntoParams)]
pub struct ApprovedParams {
    approved: bool,
}

#[derive(Deserialize, IntoParams)]
pub struct PublishedParams {
    published: bool,
}

fn not_found(what: &str, id: Uuid) -> AppError {
    AppError::NotFound(format!("No {what} found with id {id}."))
}

/// How many users, posts and comments there are.
#[utoipa::path(get, path = "/admin/counts", tag = "admin_apis", responses((status = 200, body = SiteCounts)))]
async fn get_site_counts_api(State(state): State<AppState>) -> AppResult<Json<SiteCounts>> {
    Ok(Json(admin::site_counts(&state.db).await?))
}

/// Every user, newest first.
#[utoipa::path(get, path = "/admin/users", tag = "admin_apis", responses((status = 200, body = Vec<User>)))]
async fn get_all_users_api(State(state): State<AppState>) -> AppResult<Json<Vec<User>>> {
    Ok(Json(User::list_all(&state.db).await?))
}

/// Change what a user can do.
#[utoipa::path(put, path = "/admin/users/{id}", tag = "admin_apis", request_body = UserUpdate,
    responses((status = 200, body = User), (status = 404, description = "Not found")))]
async fn update_user_api(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(data): Json<UserUpdate>,
) -> AppResult<Json<User>> {
    let user = User::update_flags(&state.db, id, &data)
        .await?
        .ok_or_else(|| not_found("user", id))?;
    Ok(Json(user))
}

/// Delete a user. Their posts and comments stay, without an author.
#[utoipa::path(delete, path = "/admin/users/{id}", tag = "admin_apis",
    responses((status = 204, description = "Deleted"), (status = 404, description = "Not found")))]
async fn delete_user_by_id_api(State(state): State<AppState>, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    if !User::delete(&state.db, id).await? {
        return Err(not_found("user", id));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Every comment, newest first, approved or not.
#[utoipa::path(get, path = "/admin/comments", tag = "admin_apis", responses((status = 200, body = Vec<AdminComment>)))]
async fn get_all_comments_api(State(state): State<AppState>) -> AppResult<Json<Vec<AdminComment>>> {
    Ok(Json(admin::all_comments(&state.db).await?))
}

/// Approve or unapprove a comment.
#[utoipa::path(put, path = "/admin/comments/{id}", tag = "admin_apis", params(ApprovedParams),
    responses((status = 204, description = "Updated"), (status = 404, description = "Not found")))]
async fn update_comment_approval_api(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(params): Query<ApprovedParams>,
) -> AppResult<StatusCode> {
    if !admin::set_comment_approved(&state.db, id, params.approved).await? {
        return Err(not_found("comment", id));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Delete any comment.
#[utoipa::path(delete, path = "/admin/comments/{id}", tag = "admin_apis",
    responses((status = 204, description = "Deleted"), (status = 404, description = "Not found")))]
async fn delete_any_comment_api(State(state): State<AppState>, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    if !admin::delete_any_comment(&state.db, id).await? {
        return Err(not_found("comment", id));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Every blog post, newest first, published or not.
#[utoipa::path(get, path = "/admin/blogposts", tag = "admin_apis", responses((status = 200, body = Vec<AdminBlogPost>)))]
async fn get_all_blogposts_api(State(state): State<AppState>) -> AppResult<Json<Vec<AdminBlogPost>>> {
    Ok(Json(admin::all_blogposts(&state.db).await?))
}

/// Publish or unpublish a blog post.
#[utoipa::path(put, path = "/admin/blogposts/{id}", tag = "admin_apis", params(PublishedParams),
    responses((status = 204, description = "Updated"), (status = 404, description = "Not found")))]
async fn update_blogpost_published_api(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(params): Query<PublishedParams>,
) -> AppResult<StatusCode> {
    if !admin::set_blogpost_published(&state.db, id, params.published).await? {
        return Err(not_found("blog post", id));
    }
    Ok(StatusCode::NO_CONTENT)
}
