use axum::{
    Form, Router,
    extract::{Path, State},
    response::{Html, Redirect},
    routing::{get, post},
};
use minijinja::{context, value::Serde};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    auth::Superuser,
    db::{
        admin::{self, UserUpdate},
        blog::BlogPost,
        user::User,
    },
    error::AppResult,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin", get(admin_view))
        .route("/admin/users", get(admin_users_view))
        .route("/admin/users/{id}/update", post(admin_user_update_view))
        .route("/admin/users/{id}/delete", post(admin_user_delete_view))
        .route("/admin/comments", get(admin_comments_view))
        .route("/admin/comments/{id}/update", post(admin_comment_update_view))
        .route("/admin/comments/{id}/delete", post(admin_comment_delete_view))
        .route("/admin/blogposts", get(admin_blogposts_view))
        .route("/admin/blogposts/{id}/update", post(admin_blogpost_update_view))
        .route("/admin/blogposts/{id}/delete", post(admin_blogpost_delete_view))
}

// Checkboxes are only sent when they're ticked, so each flag is "on" or missing.

#[derive(Deserialize)]
struct UserFlagsForm {
    is_superuser: Option<String>,
    is_active: Option<String>,
    is_author: Option<String>,
    is_member: Option<String>,
}

#[derive(Deserialize)]
struct ApprovedForm {
    approved: Option<String>,
}

#[derive(Deserialize)]
struct PublishedForm {
    published: Option<String>,
}

// ---- Dashboard ----

async fn admin_view(State(state): State<AppState>, Superuser(user): Superuser) -> AppResult<Html<String>> {
    let counts = admin::site_counts(&state.db).await?;
    state.render(
        "admin/admin.html",
        context! { page => "admin", user => Serde(user), counts => Serde(counts) },
    )
}

// ---- Users ----

async fn admin_users_view(State(state): State<AppState>, Superuser(user): Superuser) -> AppResult<Html<String>> {
    let accounts = User::list_all(&state.db).await?;
    state.render(
        "admin/users.html",
        context! { page => "users", user => Serde(user), accounts => Serde(accounts) },
    )
}

async fn admin_user_update_view(
    State(state): State<AppState>,
    Superuser(user): Superuser,
    Path(id): Path<Uuid>,
    Form(form): Form<UserFlagsForm>,
) -> AppResult<Redirect> {
    // Stop administrators locking themselves out
    let me = id == user.id;
    let flags = UserUpdate {
        is_superuser: me || form.is_superuser.is_some(),
        is_active: me || form.is_active.is_some(),
        is_author: form.is_author.is_some(),
        is_member: form.is_member.is_some(),
    };
    User::update_flags(&state.db, id, &flags).await?;
    Ok(Redirect::to("/admin/users"))
}

async fn admin_user_delete_view(
    State(state): State<AppState>,
    Superuser(user): Superuser,
    Path(id): Path<Uuid>,
) -> AppResult<Redirect> {
    if id != user.id {
        User::delete(&state.db, id).await?;
    }
    Ok(Redirect::to("/admin/users"))
}

// ---- Comments ----

async fn admin_comments_view(State(state): State<AppState>, Superuser(user): Superuser) -> AppResult<Html<String>> {
    let comments = admin::all_comments(&state.db).await?;
    state.render(
        "admin/comments.html",
        context! { page => "comments", user => Serde(user), comments => Serde(comments) },
    )
}

async fn admin_comment_update_view(
    State(state): State<AppState>,
    _admin: Superuser,
    Path(id): Path<Uuid>,
    Form(form): Form<ApprovedForm>,
) -> AppResult<Redirect> {
    admin::set_comment_approved(&state.db, id, form.approved.is_some()).await?;
    Ok(Redirect::to("/admin/comments"))
}

async fn admin_comment_delete_view(
    State(state): State<AppState>,
    _admin: Superuser,
    Path(id): Path<Uuid>,
) -> AppResult<Redirect> {
    admin::delete_any_comment(&state.db, id).await?;
    Ok(Redirect::to("/admin/comments"))
}

// ---- Blog posts ----

async fn admin_blogposts_view(State(state): State<AppState>, Superuser(user): Superuser) -> AppResult<Html<String>> {
    let blogposts = admin::all_blogposts(&state.db).await?;
    state.render(
        "admin/blogposts.html",
        context! { page => "blogposts", user => Serde(user), blogposts => Serde(blogposts) },
    )
}

async fn admin_blogpost_update_view(
    State(state): State<AppState>,
    _admin: Superuser,
    Path(id): Path<Uuid>,
    Form(form): Form<PublishedForm>,
) -> AppResult<Redirect> {
    admin::set_blogpost_published(&state.db, id, form.published.is_some()).await?;
    Ok(Redirect::to("/admin/blogposts"))
}

async fn admin_blogpost_delete_view(
    State(state): State<AppState>,
    _admin: Superuser,
    Path(id): Path<Uuid>,
) -> AppResult<Redirect> {
    BlogPost::delete(&state.db, id).await?;
    Ok(Redirect::to("/admin/blogposts"))
}
