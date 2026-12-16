use std::sync::Arc;

use minijinja::Environment;
use sqlx::SqlitePool;

use crate::{config::Settings, mail::Mailer, web};

/// Shared by every request: the settings, the database connection pool,
/// the templates, the mailer and an HTTP client. Cloning it is cheap: everything in it is reference counted.
#[derive(Clone)]
pub struct AppState {
    pub settings: Arc<Settings>,
    pub db: SqlitePool,
    pub templates: Arc<Environment<'static>>,
    pub mailer: Mailer,
    /// For calling other services, such as Stripe. One client, reused, keeps connections open.
    pub http: reqwest::Client,
}

impl AppState {
    pub fn new(settings: Settings, db: SqlitePool) -> Self {
        let settings = Arc::new(settings);
        Self {
            mailer: Mailer::new(settings.clone()),
            settings,
            db,
            templates: Arc::new(web::templates()),
            http: reqwest::Client::new(),
        }
    }
}
