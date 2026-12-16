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
    db::blog::{BlogPost, BlogPostIn},
    error::{AppError, AppResult, ValidJson},
    state::AppState,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_blogpost_api))
        .routes(routes!(get_blogposts_api))
        .routes(routes!(
            get_blogpost_by_id_api,
            update_blogpost_api,
            delete_blogpost_by_id_api
        ))
}

#[derive(Deserialize, IntoParams)]
pub struct ListParams {
    /// The most posts to return
    limit: Option<i64>,
}

fn not_found(id: Uuid) -> AppError {
    AppError::NotFound(format!("No blog post found with id {id}."))
}

/// Create a blog post.
#[utoipa::path(post, path = "/blog/create", tag = "blog_apis", request_body = BlogPostIn,
    responses((status = 201, body = BlogPost), (status = 422, description = "Invalid input")))]
async fn create_blogpost_api(
    State(state): State<AppState>,
    ValidJson(blogpost_in): ValidJson<BlogPostIn>,
) -> AppResult<(StatusCode, Json<BlogPost>)> {
    let post = BlogPost::create(&state.db, &blogpost_in).await?;
    Ok((StatusCode::CREATED, Json(post)))
}

/// List published blog posts, newest first.
#[utoipa::path(get, path = "/blog", tag = "blog_apis", params(ListParams),
    responses((status = 200, body = Vec<BlogPost>)))]
async fn get_blogposts_api(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> AppResult<Json<Vec<BlogPost>>> {
    let posts = BlogPost::list_published(&state.db, params.limit).await?;
    Ok(Json(posts))
}

/// Get one blog post.
#[utoipa::path(get, path = "/blog/{id}", tag = "blog_apis",
    responses((status = 200, body = BlogPost), (status = 404, description = "Not found")))]
async fn get_blogpost_by_id_api(State(state): State<AppState>, Path(id): Path<Uuid>) -> AppResult<Json<BlogPost>> {
    let post = BlogPost::find(&state.db, id).await?.ok_or_else(|| not_found(id))?;
    Ok(Json(post))
}

/// Update a blog post.
#[utoipa::path(put, path = "/blog/{id}", tag = "blog_apis", request_body = BlogPostIn,
    responses((status = 200, body = BlogPost), (status = 404, description = "Not found")))]
async fn update_blogpost_api(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    ValidJson(data): ValidJson<BlogPostIn>,
) -> AppResult<Json<BlogPost>> {
    let post = BlogPost::update(&state.db, id, &data)
        .await?
        .ok_or_else(|| not_found(id))?;
    Ok(Json(post))
}

/// Delete a blog post.
#[utoipa::path(delete, path = "/blog/{id}", tag = "blog_apis",
    responses((status = 204, description = "Deleted"), (status = 404, description = "Not found")))]
async fn delete_blogpost_by_id_api(State(state): State<AppState>, Path(id): Path<Uuid>) -> AppResult<StatusCode> {
    if !BlogPost::delete(&state.db, id).await? {
        return Err(not_found(id));
    }
    Ok(StatusCode::NO_CONTENT)
}
