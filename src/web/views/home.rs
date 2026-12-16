use axum::{Router, extract::State, response::Html, routing::get};
use minijinja::{context, value::Serde};

use crate::{auth::CurrentUser, db::blog::BlogPost, error::AppResult, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(home_view))
}

async fn home_view(State(state): State<AppState>, user: Option<CurrentUser>) -> AppResult<Html<String>> {
    metrics::counter!("home_page_hits_total").increment(1);
    let blogposts = BlogPost::list_published(&state.db, Some(3)).await?;
    state.render(
        "home.html",
        context! {
            page => "home",
            blogposts => Serde(blogposts),
            user => Serde(user.map(|CurrentUser(user)| user)),
        },
    )
}
