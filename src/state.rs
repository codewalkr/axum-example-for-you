use std::sync::Arc;

use sqlx::SqlitePool;

use crate::config::Settings;

/// Shared by every request: the settings and the database connection pool.
/// Cloning it is cheap: `Arc` and `SqlitePool` are both reference counted.
#[derive(Clone)]
pub struct AppState {
    pub settings: Arc<Settings>,
    pub db: SqlitePool,
}
