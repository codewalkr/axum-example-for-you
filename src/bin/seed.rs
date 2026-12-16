//! Add three sample blog posts. Run with: cargo run --bin seed

use example_for_you::{
    config::Settings,
    db::{
        self,
        blog::{BlogPost, BlogPostIn},
    },
};

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor \
incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation \
ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in \
voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non \
proident, sunt in culpa qui officia deserunt mollit anim id est laborum.";

const SAMPLES: [(&str, &str); 3] = [
    (
        "Lorem ipsum",
        "Lorem ipsum dolor sit amet, consectetur adipiscing elit.",
    ),
    (
        "Ut enim ad minim",
        "Ut enim ad minim veniam, quis nostrud exercitation.",
    ),
    (
        "Duis aute irure",
        "Duis aute irure dolor in reprehenderit in voluptate.",
    ),
];

#[tokio::main]
async fn main() {
    let settings = Settings::load();
    let pool = db::connect(&settings.database_url).await;

    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM blogpost")
        .fetch_one(&pool)
        .await
        .unwrap();
    if count > 0 {
        println!("Database already has blog posts, nothing to do.");
        return;
    }

    for (title, teaser) in SAMPLES {
        let post = BlogPostIn {
            title: title.into(),
            teaser: teaser.into(),
            content: LOREM.into(),
            cover_image: "/static/img/post-bg.jpg".into(),
            published: true,
        };
        BlogPost::create(&pool, &post, None).await.unwrap();
    }
    println!("Added {} blog posts.", SAMPLES.len());
}
