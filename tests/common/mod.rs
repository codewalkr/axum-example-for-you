#![allow(dead_code)] // each test file uses only some of these helpers

use std::{collections::HashMap, sync::Mutex};

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use example_for_you::{
    app,
    auth::hash_password,
    config::Settings,
    db::user::{User, UserIn},
    state::AppState,
};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::{SqlitePool, sqlite::SqlitePoolOptions};
use tower::ServiceExt;

pub const PASSWORD: &str = "password123";

/// Settings for tests: the APIs on, and uploads in a new temporary directory.
pub fn test_settings() -> Settings {
    let uploads = std::env::temp_dir().join(format!("efy-test-{}", uuid::Uuid::new_v4()));
    Settings {
        enable_apis: true,
        image_uploads_file_path: format!("{}/", uploads.display()),
        ..Settings::default()
    }
}

/// A fresh, empty, in-memory database.
pub async fn test_db() -> SqlitePool {
    // One connection: every connection to ":memory:" would be a different database
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    db
}

/// Add a user to the database, with the password `PASSWORD`.
pub async fn make_user(db: &SqlitePool, email: &str, author: bool) -> User {
    let user = UserIn {
        first_name: "Test".into(),
        last_name: "User".into(),
        email: email.into(),
        profile_image: "/static/img/default_profile.png".into(),
        is_superuser: false,
        is_active: true,
        is_author: author,
        is_member: false,
        password: PASSWORD.into(),
    };
    User::create(db, &user, &hash_password(PASSWORD)).await.unwrap()
}

/// The response's status, headers and body as text.
pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub text: String,
}

impl TestResponse {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }

    pub fn location(&self) -> &str {
        self.headers[header::LOCATION].to_str().unwrap()
    }
}

/// One part of a multipart form: a text field, or a file.
pub enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a str, Vec<u8>),
}

/// Sends requests straight to the application (no network), and keeps
/// cookies between requests, like a browser.
pub struct TestClient {
    pub app: Router,
    pub state: AppState,
    cookies: Mutex<HashMap<String, String>>,
}

impl TestClient {
    /// The application with test settings and an empty database.
    pub async fn new() -> Self {
        Self::with_settings(test_settings()).await
    }

    pub async fn with_settings(settings: Settings) -> Self {
        let state = AppState::new(settings, test_db().await);
        Self {
            app: app(state.clone()),
            state,
            cookies: Mutex::default(),
        }
    }

    /// Another client for the same application and database: another browser.
    pub fn another(&self) -> Self {
        Self {
            app: self.app.clone(),
            state: self.state.clone(),
            cookies: Mutex::default(),
        }
    }

    pub fn db(&self) -> &SqlitePool {
        &self.state.db
    }

    pub fn set_cookie(&self, name: &str, value: &str) {
        self.cookies.lock().unwrap().insert(name.into(), value.into());
    }

    /// Log in through the login page, with the usual test password.
    pub async fn login(&self, email: &str) {
        self.login_with(email, PASSWORD).await;
    }

    pub async fn login_with(&self, email: &str, password: &str) {
        let response = self
            .post_form("/auth/login", &[("username", email), ("password", password)])
            .await;
        assert_eq!(response.status, StatusCode::SEE_OTHER, "login failed");
    }

    /// Create a user, and log in as them.
    pub async fn login_as_new_user(&self, email: &str, author: bool) -> User {
        let user = make_user(self.db(), email, author).await;
        self.login(email).await;
        user
    }

    /// Send any request, with the cookies, and remember any cookies set.
    pub async fn request(&self, mut request: Request<Body>) -> TestResponse {
        let cookie = self
            .cookies
            .lock()
            .unwrap()
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        if !cookie.is_empty() {
            request.headers_mut().insert(header::COOKIE, cookie.parse().unwrap());
        }

        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        for set_cookie in headers.get_all(header::SET_COOKIE) {
            let parsed = cookie::Cookie::parse(set_cookie.to_str().unwrap().to_string()).unwrap();
            let mut cookies = self.cookies.lock().unwrap();
            if parsed.max_age().is_some_and(|age| age.is_zero()) {
                cookies.remove(parsed.name());
            } else {
                cookies.insert(parsed.name().into(), parsed.value().into());
            }
        }
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        TestResponse {
            status,
            headers,
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    pub async fn get(&self, uri: &str) -> TestResponse {
        self.request(Request::get(uri).body(Body::empty()).unwrap()).await
    }

    /// Send a request with an optional JSON body.
    pub async fn send_json(&self, method: &str, uri: &str, body: Option<Value>) -> TestResponse {
        let builder = Request::builder().method(method).uri(uri);
        let request = match body {
            Some(json) => builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string())),
            None => builder.body(Body::empty()),
        };
        self.request(request.unwrap()).await
    }

    /// POST a form, as a browser does.
    pub async fn post_form(&self, uri: &str, fields: &[(&str, &str)]) -> TestResponse {
        let request = Request::post(uri)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(serde_urlencoded::to_string(fields).unwrap()))
            .unwrap();
        self.request(request).await
    }

    /// POST a `multipart/form-data` form, as a browser does for forms with file inputs.
    pub async fn post_multipart(&self, uri: &str, parts: Vec<Part<'_>>) -> TestResponse {
        const BOUNDARY: &str = "XyZBoundary";
        let mut body = Vec::new();
        for part in parts {
            body.extend(format!("--{BOUNDARY}\r\n").as_bytes());
            match part {
                Part::Text(name, value) => {
                    body.extend(
                        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
                    );
                }
                Part::File(name, filename, data) => {
                    body.extend(
                        format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n")
                            .as_bytes(),
                    );
                    body.extend(b"Content-Type: application/octet-stream\r\n\r\n");
                    body.extend(data);
                    body.extend(b"\r\n");
                }
            }
        }
        body.extend(format!("--{BOUNDARY}--\r\n").as_bytes());

        let request = Request::post(uri)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(body))
            .unwrap();
        self.request(request).await
    }
}

/// A small PNG image, to upload.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb([200, 100, 50]));
    let mut data = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut data), image::ImageFormat::Png)
        .unwrap();
    data
}

/// A blog post form, with a cover image if given.
pub fn blog_form<'a>(title: &'a str, content: &'a str, image: Option<Vec<u8>>) -> Vec<Part<'a>> {
    vec![
        Part::Text("title", title),
        Part::Text("teaser", "A teaser"),
        Part::Text("content", content),
        Part::Text("published", "on"),
        match image {
            Some(data) => Part::File("cover_image", "photo.png", data),
            None => Part::File("cover_image", "", vec![]),
        },
    ]
}

/// Create a post through the create page, and return its id.
pub async fn create_post(client: &TestClient) -> uuid::Uuid {
    let response = client
        .post_multipart("/blog/create", blog_form("A post", "Some text", Some(png(40, 30))))
        .await;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    uuid::Uuid::parse_str(response.location().rsplit('/').next().unwrap()).unwrap()
}

/// The CAPTCHA fields for the form on a page, with the right answer.
pub async fn captcha_fields(client: &TestClient, url: &str) -> (String, String) {
    let page = client.get(url).await.text;
    let marker = r#"name="captcha_id" value=""#;
    let start = page.find(marker).unwrap() + marker.len();
    let id = page[start..start + 36].to_string();
    let (text,): (String,) = sqlx::query_as("SELECT text FROM captcha WHERE id = $1")
        .bind(uuid::Uuid::parse_str(&id).unwrap())
        .fetch_one(client.db())
        .await
        .unwrap();
    (id, text)
}

/// The link in the last email sent, as a path: `/auth/...`
pub fn emailed_link(client: &TestClient) -> String {
    let email = client.state.mailer.outbox().pop().expect("no email was sent");
    let start = email.body.find("https://localhost/").expect("no link in the email") + "https://localhost".len();
    email.body[start..].split_whitespace().next().unwrap().to_string()
}
