use axum::{Router, extract::State, http::header, response::IntoResponse, routing::get};

use crate::{db::blog::BlogPost, error::AppResult, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/robots.txt", get(robots_txt))
        .route("/sitemap.xml", get(sitemap_xml))
}

/// Ask search engines not to index pages that are private, or just forms.
async fn robots_txt(State(state): State<AppState>) -> String {
    format!(
        "User-agent: *\nDisallow: /admin\nDisallow: /profile\nDisallow: /auth/\nDisallow: /member\n\
         Sitemap: {}/sitemap.xml\n",
        state.settings.main_domain
    )
}

/// Every public page, so search engines can find them all.
async fn sitemap_xml(State(state): State<AppState>) -> AppResult<impl IntoResponse> {
    let domain = &state.settings.main_domain;
    let mut urls = vec![
        format!("  <url><loc>{domain}/</loc></url>"),
        format!("  <url><loc>{domain}/contact</loc></url>"),
    ];
    for post in BlogPost::list_published(&state.db, None).await? {
        urls.push(format!(
            "  <url><loc>{domain}/blog/{}</loc><lastmod>{}</lastmod></url>",
            post.id,
            post.created_date.format("%Y-%m-%d")
        ));
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{}\n</urlset>\n",
        urls.join("\n")
    );
    Ok(([(header::CONTENT_TYPE, "application/xml")], xml))
}
