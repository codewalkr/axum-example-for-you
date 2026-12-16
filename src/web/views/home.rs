use axum::{Router, extract::State, response::Html, routing::get};
use minijinja::{context, value::Serde};

use crate::{db::blog::BlogPost, error::AppResult, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(home_view))
}

async fn home_view(State(state): State<AppState>) -> AppResult<Html<String>> {
    let blogposts = BlogPost::list_published(&state.db, Some(3)).await?;
    state.render("home.html", context! { page => "home", blogposts => Serde(blogposts) })
}
