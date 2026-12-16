pub mod images;
pub mod views;

use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::{Html, IntoResponse, Response},
};
use minijinja::{Environment, Value, path_loader};

use crate::{error::AppResult, state::AppState};

/// Load templates from the `templates` directory. MiniJinja notices when a
/// template file changes and reloads it, so there's no need to restart.
pub fn templates() -> Environment<'static> {
    let mut env = Environment::new();
    env.set_loader(path_loader("templates"));
    env.add_filter("date", date_filter);
    env
}

/// `{{ post.created_date|date }}`: show an RFC 3339 timestamp as "16 December 2026",
/// or in another format: `{{ post.created_date|date("%d %b %Y") }}` for "16 Dec 2026".
fn date_filter(value: String, format: Option<String>) -> String {
    let format = format.as_deref().unwrap_or("%d %B %Y");
    chrono::DateTime::parse_from_rfc3339(&value)
        .map(|date| date.format(format).to_string())
        .unwrap_or(value)
}

impl AppState {
    /// Render a template with the given context into an HTML response.
    pub fn render(&self, name: &str, context: Value) -> AppResult<Html<String>> {
        let html = self.templates.get_template(name)?.render(context)?;
        Ok(Html(html))
    }
}

/// Show the 404 page for missing web pages. The APIs keep their JSON errors.
pub async fn not_found_page(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let is_api = request.uri().path().starts_with(&state.settings.api_v1_str);
    let response = next.run(request).await;
    if response.status() != StatusCode::NOT_FOUND || is_api {
        return response;
    }
    match state.render("404.html", minijinja::context! { page => "404" }) {
        Ok(html) => (StatusCode::NOT_FOUND, html).into_response(),
        Err(error) => error.into_response(),
    }
}

/// Markdown to HTML, with anything dangerous (such as `<script>`) removed.
pub fn render_markdown(text: &str) -> String {
    let parser = pulldown_cmark::Parser::new_ext(text, pulldown_cmark::Options::all());
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    ammonia::clean(&html)
}

const WORDS_PER_MINUTE: usize = 265;

/// Roughly how long a text takes to read, in minutes (at least one).
pub fn read_time_minutes(text: &str) -> usize {
    let words = text.split_whitespace().count();
    ((words as f64 / WORDS_PER_MINUTE as f64).round() as usize).max(1)
}
