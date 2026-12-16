pub mod admin;
pub mod auth;
pub mod blog;
pub mod contact;
pub mod home;
pub mod member;
pub mod profile;
pub mod seo;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(home::router())
        .merge(blog::router())
        .merge(contact::router())
        .merge(auth::router())
        .merge(admin::router())
        .merge(profile::router())
        .merge(member::router())
        .merge(seo::router())
}
