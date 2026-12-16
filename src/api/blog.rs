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
    db::blog::{BlogPost, BlogPostIn, Comment, CommentIn},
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
        .routes(routes!(add_comment_api))
        .routes(routes!(get_comments_by_blogpost_id_api))
        .routes(routes!(delete_comment_by_id_api))
}

#[derive(Deserialize, IntoParams)]
pub struct AuthorParams {
    /// The author of the new post
    author_id: Option<Uuid>,
}

#[derive(Deserialize, IntoParams)]
pub struct CommentAuthorParams {
    /// The comment's author
    user_id: Uuid,
}

#[derive(Deserialize, IntoParams)]
pub struct CommentListParams {
    /// Only approved comments (the default), or all of them
    approved_only: Option<bool>,
}

#[derive(Deserialize, IntoParams)]
pub struct DeleteCommentParams {
    /// The comment's author: only they can delete it
    comment_author_id: Uuid,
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
#[utoipa::path(post, path = "/blog/create", tag = "blog_apis", request_body = BlogPostIn, params(AuthorParams),
    responses((status = 201, body = BlogPost), (status = 422, description = "Invalid input")))]
async fn create_blogpost_api(
    State(state): State<AppState>,
    Query(params): Query<AuthorParams>,
    ValidJson(blogpost_in): ValidJson<BlogPostIn>,
) -> AppResult<(StatusCode, Json<BlogPost>)> {
    let post = BlogPost::create(&state.db, &blogpost_in, params.author_id).await?;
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

/// Add a comment to a blog post. New comments wait for approval.
#[utoipa::path(post, path = "/blog/{blogpost_id}/comment", tag = "blog_apis", request_body = CommentIn,
    params(CommentAuthorParams),
    responses((status = 201, body = Comment), (status = 404, description = "No such blog post")))]
async fn add_comment_api(
    State(state): State<AppState>,
    Path(blogpost_id): Path<Uuid>,
    Query(params): Query<CommentAuthorParams>,
    ValidJson(comment): ValidJson<CommentIn>,
) -> AppResult<(StatusCode, Json<Comment>)> {
    BlogPost::find(&state.db, blogpost_id)
        .await?
        .ok_or_else(|| not_found(blogpost_id))?;
    let comment = Comment::add(&state.db, blogpost_id, params.user_id, &comment).await?;
    Ok((StatusCode::CREATED, Json(comment)))
}

/// A blog post's comments, newest first.
#[utoipa::path(get, path = "/blog/{blogpost_id}/comments", tag = "blog_apis", params(CommentListParams),
    responses((status = 200, body = Vec<Comment>)))]
async fn get_comments_by_blogpost_id_api(
    State(state): State<AppState>,
    Path(blogpost_id): Path<Uuid>,
    Query(params): Query<CommentListParams>,
) -> AppResult<Json<Vec<Comment>>> {
    let approved_only = params.approved_only.unwrap_or(true);
    Ok(Json(
        Comment::list_for_post(&state.db, blogpost_id, approved_only).await?,
    ))
}

/// Delete a comment: only its author can.
#[utoipa::path(delete, path = "/blog/comment/{comment_id}", tag = "blog_apis", params(DeleteCommentParams),
    responses((status = 204, description = "Deleted"), (status = 404, description = "Not found, or not yours")))]
async fn delete_comment_by_id_api(
    State(state): State<AppState>,
    Path(comment_id): Path<Uuid>,
    Query(params): Query<DeleteCommentParams>,
) -> AppResult<StatusCode> {
    if !Comment::delete_own(&state.db, comment_id, params.comment_author_id).await? {
        return Err(AppError::NotFound(format!(
            "No comment found with id {comment_id}, or it isn't yours to delete."
        )));
    }
    Ok(StatusCode::NO_CONTENT)
}
