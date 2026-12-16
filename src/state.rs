use std::sync::Arc;

use minijinja::Environment;
use sqlx::SqlitePool;

use crate::{config::Settings, web};

/// Shared by every request: the settings, the database connection pool and
/// the templates. Cloning it is cheap: everything in it is reference counted.
#[derive(Clone)]
pub struct AppState {
    pub settings: Arc<Settings>,
    pub db: SqlitePool,
    pub templates: Arc<Environment<'static>>,
}

impl AppState {
    pub fn new(settings: Settings, db: SqlitePool) -> Self {
        Self {
            settings: Arc::new(settings),
            db,
            templates: Arc::new(web::templates()),
        }
    }
}
