//! These tests never talk to Stripe: they start a small fake Stripe API on a
//! local port, and point the application at it with `stripe_api_base`.

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use example_for_you::{db::user::User, payments::verify_webhook_signature};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

mod common;
use common::{TestClient, make_user, test_settings};

/// The checkout the fake Stripe will return.
type FakeCheckout = Arc<Mutex<Value>>;

async fn fake_stripe() -> (String, FakeCheckout) {
    let checkout: FakeCheckout = Arc::new(Mutex::new(Value::Null));
    let app = Router::new()
        .route(
            "/v1/checkout/sessions",
            post(|| async { Json(json!({ "id": "cs_test_1", "url": "https://checkout.stripe.com/pay/cs_test_1" })) }),
        )
        .route(
            "/v1/checkout/sessions/{id}",
            get(
                |State(checkout): State<FakeCheckout>, Path(_id): Path<String>| async move {
                    let checkout = checkout.lock().unwrap().clone();
                    if checkout.is_null() {
                        Err(StatusCode::NOT_FOUND)
                    } else {
                        Ok(Json(checkout))
                    }
                },
            ),
        )
        .with_state(checkout.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, checkout)
}

async fn client_with_fake_stripe() -> (TestClient, FakeCheckout) {
    let (base, checkout) = fake_stripe().await;
    let mut settings = test_settings();
    settings.stripe_api_base = base;
    settings.stripe_webhook_secret = "whsec_test".into();
    (TestClient::with_settings(settings).await, checkout)
}

fn checkout_for(user: &User, payment_status: &str) -> Value {
    json!({ "id": "cs_test_1", "object": "checkout.session",
            "payment_status": payment_status, "client_reference_id": user.id.to_string() })
}

async fn is_member(client: &TestClient, user: &User) -> bool {
    User::find(client.db(), user.id).await.unwrap().unwrap().is_member
}

#[tokio::test]
async fn purchase_redirects_to_stripe() {
    let (client, _) = client_with_fake_stripe().await;
    client.login_as_new_user("author@example.com", true).await;
    let response = client.post_form("/member/purchase", &[]).await;
    assert!(response.location().starts_with("https://checkout.stripe.com/"));
}

#[tokio::test]
async fn a_paid_checkout_makes_a_member() {
    let (client, checkout) = client_with_fake_stripe().await;
    let user = client.login_as_new_user("author@example.com", true).await;
    *checkout.lock().unwrap() = checkout_for(&user, "paid");
    assert!(
        client
            .get("/member/success?session_id=cs_test_1")
            .await
            .text
            .contains("Purchase Successful")
    );
    assert!(is_member(&client, &user).await);
}

#[tokio::test]
async fn an_unpaid_checkout_does_not() {
    let (client, checkout) = client_with_fake_stripe().await;
    let user = client.login_as_new_user("author@example.com", true).await;
    *checkout.lock().unwrap() = checkout_for(&user, "unpaid");
    assert!(
        client
            .get("/member/success?session_id=cs_test_1")
            .await
            .text
            .contains("Unsuccessful")
    );
    assert!(!is_member(&client, &user).await);
}

#[tokio::test]
async fn someone_elses_checkout_does_not() {
    let (client, checkout) = client_with_fake_stripe().await;
    let user = client.login_as_new_user("author@example.com", true).await;
    let other = make_user(client.db(), "other@example.com", false).await;
    *checkout.lock().unwrap() = checkout_for(&other, "paid");
    client.get("/member/success?session_id=cs_test_1").await;
    assert!(!is_member(&client, &user).await);
    assert!(!is_member(&client, &other).await);
}

fn signed(payload: &[u8], secret: &str, timestamp: i64) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(payload);
    format!("t={timestamp},v1={}", hex::encode(mac.finalize().into_bytes()))
}

#[tokio::test]
async fn the_webhook_activates_membership() {
    let (client, _) = client_with_fake_stripe().await;
    let user = make_user(client.db(), "author@example.com", false).await;
    let event = json!({ "id": "evt_1", "object": "event", "type": "checkout.session.completed",
                        "data": { "object": checkout_for(&user, "paid") } });
    let payload = event.to_string();
    let now = chrono::Utc::now().timestamp();

    let send = |signature: String| {
        let request = axum::http::Request::post("/stripe/webhook")
            .header("stripe-signature", signature)
            .body(axum::body::Body::from(payload.clone()))
            .unwrap();
        client.request(request)
    };
    assert_eq!(
        send(signed(payload.as_bytes(), "wrong", now)).await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(signed(payload.as_bytes(), "whsec_test", now - 3600)).await.status,
        StatusCode::BAD_REQUEST
    );
    assert!(!is_member(&client, &user).await);

    assert_eq!(
        send(signed(payload.as_bytes(), "whsec_test", now)).await.status,
        StatusCode::OK
    );
    assert!(is_member(&client, &user).await);
}

#[test]
fn signature_check() {
    let payload = b"{}";
    let header = signed(payload, "secret", 1000);
    assert!(verify_webhook_signature(payload, &header, "secret", 1000));
    assert!(!verify_webhook_signature(b"{ }", &header, "secret", 1000)); // body changed
    assert!(!verify_webhook_signature(payload, &header, "secret", 2000)); // too old
    assert!(!verify_webhook_signature(payload, "nonsense", "secret", 1000));
}
