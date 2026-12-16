pub mod admin;
pub mod blog;
pub mod user;

use std::{path::Path, str::FromStr};

use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};

/// Open the database, creating the file (and its directory) if needed,
/// then bring its tables up to date by running any new migrations.
pub async fn connect(database_url: &str) -> SqlitePool {
    let options = SqliteConnectOptions::from_str(database_url)
        .expect("invalid CONF_DATABASE_URL")
        .create_if_missing(true)
        .foreign_keys(true);

    if let Some(dir) = Path::new(options.get_filename()).parent() {
        std::fs::create_dir_all(dir).expect("could not create the database directory");
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .expect("could not open the database");

    sqlx::migrate!().run(&pool).await.expect("database migration failed");
    pool
}
