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
    pub main_domain: String,
    pub mail_username: String,
    pub mail_password: String,
    pub mail_server: String,
    pub mail_port: u16,
    pub mail_starttls: bool,
    pub mail_from: String,
    pub mail_from_name: String,
    pub mail_contact_to: String,
    pub mail_dev_mode: bool,
    /// Set CONF_AUTH_SECRET_KEY in .env: the random default changes every restart
    pub auth_secret_key: String,
    pub auth_expire_minutes: i64,
    pub auth_cookie_secure: bool,
    pub stripe_secret_key: String,
    pub stripe_price: String,
    pub stripe_webhook_secret: String,
    pub stripe_api_base: String,
    /// Where to write log files, as well as the console. Empty: the console only.
    pub log_dir: String,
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
            main_domain: "https://localhost".into(),
            mail_username: String::new(),
            mail_password: String::new(),
            mail_server: "smtp.example.com".into(),
            mail_port: 587,
            mail_starttls: true,
            mail_from: "noreply@exampleforyou.net".into(),
            mail_from_name: "ExampleForYou Website".into(),
            mail_contact_to: "hello@exampleforyou.net".into(),
            mail_dev_mode: true,
            auth_secret_key: random_secret(),
            auth_expire_minutes: 60,
            auth_cookie_secure: true,
            stripe_secret_key: String::new(),
            stripe_price: String::new(),
            stripe_webhook_secret: String::new(),
            stripe_api_base: "https://api.stripe.com".into(),
            log_dir: "mnt/logs".into(),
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

/// 32 random bytes, as hex.
fn random_secret() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}
