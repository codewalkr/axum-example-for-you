use axum::{
    Form, Router,
    extract::{Multipart, Path, State},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use minijinja::{context, value::Serde};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::{Author, CurrentUser},
    db::{
        blog::{BlogPost, BlogPostIn, Comment, CommentIn},
        user::User,
    },
    error::{AppError, AppResult},
    state::AppState,
    web::{images::save_cover_image, read_time_minutes, render_markdown},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/blog/create",
            get(blogpost_create_get_view).post(blogpost_create_post_view),
        )
        .route(
            "/blog/update/{id}",
            get(blogpost_update_get_view).post(blogpost_update_post_view),
        )
        .route("/blog/delete/{id}", post(blogpost_delete_post_view))
        .route("/blog/{id}", get(blogpost_get_view))
        .route("/blog/{id}/comment", post(comment_create_post_view))
        .route("/blog/{id}/comment/{comment_id}/delete", post(comment_delete_post_view))
}

/// The post, if this author wrote it. If they didn't, the error sends them back to it.
async fn own_post(state: &AppState, id: Uuid, author: &User) -> Result<BlogPost, Response> {
    let post = BlogPost::find(&state.db, id)
        .await
        .map_err(|e| AppError::from(e).into_response())?
        .ok_or_else(|| not_found(id).into_response())?;
    if post.blogpost_author_id != Some(author.id) {
        return Err(Redirect::to(&format!("/blog/{id}")).into_response());
    }
    Ok(post)
}

fn not_found(id: Uuid) -> AppError {
    AppError::NotFound(format!("No blog post found with id {id}."))
}

/// The fields of the create and update forms.
#[derive(Default)]
struct BlogForm {
    title: String,
    teaser: String,
    content: String,
    published: bool,
    cover_image: Option<Vec<u8>>,
}

/// Read the form, which is sent as `multipart/form-data` because it can include an image.
async fn read_blog_form(mut multipart: Multipart) -> AppResult<BlogForm> {
    let bad = |e: axum::extract::multipart::MultipartError| AppError::BadRequest(e.body_text());
    let mut form = BlogForm::default();
    while let Some(field) = multipart.next_field().await.map_err(bad)? {
        match field.name().unwrap_or_default() {
            "title" => form.title = field.text().await.map_err(bad)?,
            "teaser" => form.teaser = field.text().await.map_err(bad)?,
            "content" => form.content = field.text().await.map_err(bad)?,
            // A checkbox is only sent when it's ticked
            "published" => form.published = true,
            "cover_image" => {
                // An empty file input is still sent, with no file name
                let chosen = field.file_name().is_some_and(|name| !name.is_empty());
                let data = field.bytes().await.map_err(bad)?;
                if chosen && !data.is_empty() {
                    form.cover_image = Some(data.to_vec());
                }
            }
            _ => {}
        }
    }
    Ok(form)
}

async fn blogpost_create_get_view(State(state): State<AppState>, Author(user): Author) -> AppResult<Html<String>> {
    state.render("blog_create.html", context! { page => "create", user => Serde(user) })
}

async fn blogpost_create_post_view(
    State(state): State<AppState>,
    Author(user): Author,
    multipart: Multipart,
) -> AppResult<Redirect> {
    let form = read_blog_form(multipart).await?;
    let image = form
        .cover_image
        .ok_or_else(|| AppError::BadRequest("A cover image is required.".into()))?;
    let new_blogpost = BlogPostIn {
        title: form.title,
        teaser: form.teaser,
        content: form.content,
        cover_image: save_cover_image(image, &state.settings).await?,
        published: form.published,
    };
    new_blogpost
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let post = BlogPost::create(&state.db, &new_blogpost, Some(user.id)).await?;
    // 303 See Other: the browser follows it with a GET
    Ok(Redirect::to(&format!("/blog/{}", post.id)))
}

async fn blogpost_update_get_view(
    State(state): State<AppState>,
    Author(user): Author,
    Path(id): Path<Uuid>,
) -> Result<Response, Response> {
    let post = own_post(&state, id, &user).await?;
    let page = state.render(
        "blog_update.html",
        context! { page => "blog_update", post => Serde(post), user => Serde(user) },
    );
    Ok(page.into_response())
}

async fn blogpost_update_post_view(
    State(state): State<AppState>,
    Author(user): Author,
    Path(id): Path<Uuid>,
    multipart: Multipart,
) -> Result<Redirect, Response> {
    let post = own_post(&state, id, &user).await?;
    update_post(&state, post, multipart)
        .await
        .map_err(IntoResponse::into_response)
}

async fn update_post(state: &AppState, post: BlogPost, multipart: Multipart) -> AppResult<Redirect> {
    let id = post.id;
    let form = read_blog_form(multipart).await?;
    let cover_image = match form.cover_image {
        Some(image) => save_cover_image(image, &state.settings).await?,
        None => post.cover_image,
    };
    let updates = BlogPostIn {
        title: form.title,
        teaser: form.teaser,
        content: form.content,
        cover_image,
        published: form.published,
    };
    updates.validate().map_err(|e| AppError::Validation(e.to_string()))?;
    BlogPost::update(&state.db, id, &updates).await?;
    Ok(Redirect::to(&format!("/blog/{id}")))
}

async fn blogpost_delete_post_view(
    State(state): State<AppState>,
    Author(user): Author,
    Path(id): Path<Uuid>,
) -> Result<Redirect, Response> {
    own_post(&state, id, &user).await?;
    BlogPost::delete(&state.db, id)
        .await
        .map_err(|e| AppError::from(e).into_response())?;
    Ok(Redirect::to("/"))
}

async fn blogpost_get_view(
    State(state): State<AppState>,
    user: Option<CurrentUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Html<String>> {
    let post = BlogPost::find(&state.db, id).await?.ok_or_else(|| not_found(id))?;
    let markdown = render_markdown(&post.content);
    let blogpost_readtime = read_time_minutes(&post.content);
    let author = match post.blogpost_author_id {
        Some(author_id) => User::find(&state.db, author_id).await?,
        None => None,
    };
    let comments = Comment::list_for_post(&state.db, id, true).await?;
    let user = user.map(|CurrentUser(user)| user);
    let blogpost_owner = user
        .as_ref()
        .is_some_and(|user| post.blogpost_author_id == Some(user.id));
    state.render(
        "blogpost.html",
        context! {
            page => "blog",
            post => Serde(post),
            markdown,
            blogpost_readtime,
            author => Serde(author),
            comments => Serde(comments),
            blogpost_owner,
            user => Serde(user),
        },
    )
}

#[derive(Deserialize)]
struct CommentForm {
    comment: String,
}

async fn comment_create_post_view(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
    Form(form): Form<CommentForm>,
) -> AppResult<Redirect> {
    BlogPost::find(&state.db, id).await?.ok_or_else(|| not_found(id))?;
    let comment = CommentIn { comment: form.comment };
    comment.validate().map_err(|e| AppError::Validation(e.to_string()))?;
    Comment::add(&state.db, id, user.id, &comment).await?;
    Ok(Redirect::to(&format!("/blog/{id}")))
}

async fn comment_delete_post_view(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path((id, comment_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Redirect> {
    if !Comment::delete_own(&state.db, comment_id, user.id).await? {
        return Err(AppError::NotFound(format!(
            "No comment found with id {comment_id}, or it isn't yours to delete."
        )));
    }
    Ok(Redirect::to(&format!("/blog/{id}")))
}
