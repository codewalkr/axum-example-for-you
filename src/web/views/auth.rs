use axum::{
    Form, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use axum_extra::extract::CookieJar;
use minijinja::context;
use serde::Deserialize;

use crate::{
    auth::{CurrentUser, auth_cookie, authenticate_user, create_access_token, remove_auth_cookie},
    error::AppResult,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", get(login_get_view).post(login_post_view))
        .route("/auth/logout", get(logout_view))
}

#[derive(Deserialize)]
struct LoginForm {
    username: String,
    password: String,
}

async fn login_get_view(State(state): State<AppState>, user: Option<CurrentUser>) -> AppResult<Response> {
    if user.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    Ok(state
        .render("login.html", context! { page => "login" })?
        .into_response())
}

async fn login_post_view(
    State(state): State<AppState>,
    jar: CookieJar,
    Form(form): Form<LoginForm>,
) -> AppResult<Response> {
    let Some(user) = authenticate_user(&state.db, &form.username, &form.password).await? else {
        let page = state.render(
            "login.html",
            context! {
                page => "login",
                username => form.username,
                msg => "Incorrect username or password",
            },
        )?;
        return Ok((StatusCode::UNAUTHORIZED, page).into_response());
    };

    let token = create_access_token(user.id, &state.settings);
    let jar = jar.add(auth_cookie(token, &state.settings));
    Ok((jar, Redirect::to("/")).into_response())
}

async fn logout_view(jar: CookieJar) -> impl IntoResponse {
    (remove_auth_cookie(jar), Redirect::to("/"))
}
