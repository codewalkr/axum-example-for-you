use axum::{
    body::Body,
    http::{Request, StatusCode},
};

mod common;
use common::{Part, TestClient, create_post, png};

fn post_with(uri: &str, header: (&str, &str)) -> Request<Body> {
    Request::post(uri)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("host", "localhost")
        .header(header.0, header.1)
        .body(Body::from("comment=hi"))
        .unwrap()
}

#[tokio::test]
async fn cross_site_posts_are_refused() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let other_site = client
        .request(post_with("/contact", ("origin", "https://evil.example")))
        .await;
    assert_eq!(other_site.status, StatusCode::FORBIDDEN);
    let fetch_metadata = client
        .request(post_with("/contact", ("sec-fetch-site", "cross-site")))
        .await;
    assert_eq!(fetch_metadata.status, StatusCode::FORBIDDEN);

    // Same origin, or no Origin header at all (non-browser clients), carry on as normal
    let same_origin = client
        .request(post_with("/auth/login", ("origin", "https://localhost")))
        .await;
    assert_ne!(same_origin.status, StatusCode::FORBIDDEN);
    let get = Request::get("/")
        .header("origin", "https://evil.example")
        .body(Body::empty())
        .unwrap();
    assert_eq!(client.request(get).await.status, StatusCode::OK);
}

#[tokio::test]
async fn robots_and_sitemap() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let id = create_post(&client).await;
    let robots = client.get("/robots.txt").await.text;
    assert!(robots.contains("Disallow: /admin") && robots.contains("Sitemap: https://localhost/sitemap.xml"));
    let sitemap = client.get("/sitemap.xml").await;
    assert_eq!(sitemap.headers["content-type"], "application/xml");
    assert!(
        sitemap
            .text
            .contains(&format!("<loc>https://localhost/blog/{id}</loc>"))
    );
}

#[tokio::test]
async fn page_titles_and_descriptions() {
    let client = TestClient::new().await;
    client.login_as_new_user("author@example.com", true).await;
    let parts = vec![
        Part::Text("title", "My titled post"),
        Part::Text("teaser", "A great teaser"),
        Part::Text("content", "Text"),
        Part::Text("published", "on"),
        Part::File("cover_image", "c.png", png(40, 30)),
    ];
    let url = client
        .post_multipart("/blog/create", parts)
        .await
        .location()
        .to_string();
    let page = client.get(&url).await.text;
    assert!(page.contains("<title>My titled post · ExampleForYou</title>"));
    assert!(page.contains(r#"<meta name="description" content="A great teaser">"#));
    assert!(
        client
            .get("/profile")
            .await
            .text
            .contains(r#"name="robots" content="noindex""#)
    );
}
