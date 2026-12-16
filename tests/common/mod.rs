use std::sync::Arc;

use axum::Router;
use example_for_you::{app, config::Settings, state::AppState};
use sqlx::sqlite::SqlitePoolOptions;

/// The application with a fresh, empty, in-memory database.
pub async fn test_app() -> Router {
    // One connection: every connection to ":memory:" would be a different database
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();

    app(AppState {
        settings: Arc::new(Settings::default()),
        db,
    })
}
