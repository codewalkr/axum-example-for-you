use serde::Deserialize;

/// Application settings. Every field can be overridden by an environment
/// variable with the `CONF_` prefix, for example `CONF_MAIN_APP_PORT=8080`,
/// or by the same line in a `.env` file in the project directory.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub api_v1_str: String,
    pub main_app_host: String,
    pub main_app_port: u16,
    pub ssl_keyfile: String,
    pub ssl_certfile: String,
    pub use_tls: bool,
    pub database_url: String,
    pub enable_apis: bool,
    pub image_uploads_context_path: String,
    pub image_uploads_file_path: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_v1_str: "/api/v1".into(),
            main_app_host: "0.0.0.0".into(),
            main_app_port: 8000,
            ssl_keyfile: "mnt/certs/www.exampleforyou.net.key".into(),
            ssl_certfile: "mnt/certs/www.exampleforyou.net.crt".into(),
            use_tls: false,
            database_url: "sqlite://mnt/db/exampleforyou.sqlite3".into(),
            enable_apis: false,
            image_uploads_context_path: "/uploads/".into(),
            image_uploads_file_path: "mnt/uploads/".into(),
        }
    }
}

impl Settings {
    /// Read `.env` (if there is one), then the environment.
    pub fn load() -> Self {
        dotenvy::dotenv().ok();
        envy::prefixed("CONF_").from_env().expect("invalid CONF_ setting")
    }
}
