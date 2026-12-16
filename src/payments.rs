//! Payments with Stripe Checkout: Stripe hosts the payment page, so card details
//! never touch this application. We talk to Stripe's REST API directly.

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::{
    db::user::User,
    error::{AppError, AppResult},
    state::AppState,
};

/// The parts of a Stripe Checkout Session we need.
#[derive(Debug, Clone, Deserialize)]
pub struct Checkout {
    pub id: String,
    pub url: Option<String>,
    pub payment_status: Option<String>,
    pub client_reference_id: Option<String>,
}

/// Start a Stripe Checkout for membership. Returns the URL of Stripe's payment page.
pub async fn create_membership_checkout(state: &AppState, user: &User) -> anyhow::Result<String> {
    let s = &state.settings;
    let domain = &s.main_domain;
    let success_url = format!("{domain}/member/success?session_id={{CHECKOUT_SESSION_ID}}");
    let cancel_url = format!("{domain}/member/cancel");
    let user_id = user.id.to_string();
    // Stripe's API takes form fields, with [brackets] for nested values
    let form = [
        ("mode", "payment"),
        ("line_items[0][price]", s.stripe_price.as_str()),
        ("line_items[0][quantity]", "1"),
        ("customer_email", user.email.as_str()),
        // Who is paying, so the payment can be matched to the user afterwards
        ("client_reference_id", user_id.as_str()),
        // Lets customers enter promotion codes on Stripe's page
        ("allow_promotion_codes", "true"),
        ("success_url", success_url.as_str()),
        ("cancel_url", cancel_url.as_str()),
    ];
    let checkout: Checkout = state
        .http
        .post(format!("{}/v1/checkout/sessions", s.stripe_api_base))
        .basic_auth(&s.stripe_secret_key, None::<&str>)
        .form(&form)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    checkout
        .url
        .ok_or_else(|| anyhow::anyhow!("Stripe returned a checkout with no URL"))
}

/// Ask Stripe about a checkout. None if Stripe doesn't know it, or can't be reached.
pub async fn get_checkout(state: &AppState, checkout_id: &str) -> Option<Checkout> {
    let s = &state.settings;
    let response = state
        .http
        .get(format!("{}/v1/checkout/sessions/{checkout_id}", s.stripe_api_base))
        .basic_auth(&s.stripe_secret_key, None::<&str>)
        .send()
        .await
        .ok()?;
    response.error_for_status().ok()?.json().await.ok()
}

/// Make the buyer a member, if the checkout was paid. Safe to call more than once.
pub async fn fulfil_membership(db: &SqlitePool, checkout: &Checkout) -> sqlx::Result<Option<User>> {
    if checkout.payment_status.as_deref() != Some("paid") {
        return Ok(None);
    }
    let Some(user_id) = checkout
        .client_reference_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
    else {
        return Ok(None);
    };
    sqlx::query_as("UPDATE user SET is_member = TRUE WHERE id = $1 RETURNING *")
        .bind(user_id)
        .fetch_optional(db)
        .await
}

// ---- The webhook ----

/// How old a webhook's timestamp may be, so an old request can't be replayed.
const WEBHOOK_TOLERANCE_SECONDS: i64 = 300;

/// Check the `Stripe-Signature` header: `t=<timestamp>,v1=<signature>`, where the
/// signature is an HMAC-SHA256 of `<timestamp>.<body>` using the webhook secret.
pub fn verify_webhook_signature(payload: &[u8], header: &str, secret: &str, now: i64) -> bool {
    let mut timestamp = None;
    let mut signatures = Vec::new();
    for part in header.split(',') {
        match part.split_once('=') {
            Some(("t", t)) => timestamp = t.parse::<i64>().ok(),
            Some(("v1", v1)) => signatures.extend(hex::decode(v1).ok()),
            _ => {}
        }
    }
    let Some(timestamp) = timestamp else { return false };
    if (now - timestamp).abs() > WEBHOOK_TOLERANCE_SECONDS || secret.is_empty() {
        return false;
    }

    signatures.iter().any(|signature| {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{timestamp}.").as_bytes());
        mac.update(payload);
        // verify_slice compares in constant time, so timing can't reveal the right signature
        mac.verify_slice(signature).is_ok()
    })
}

#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    data: EventData,
}

#[derive(Deserialize)]
struct EventData {
    object: Value,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/stripe/webhook", post(stripe_webhook_api))
}

/// Stripe calls this when a checkout completes, even if the buyer never returns to the site.
/// The body is read as raw bytes: the signature is over the exact bytes Stripe sent.
async fn stripe_webhook_api(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<(StatusCode, Json<Value>)> {
    let signature = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    if !verify_webhook_signature(&body, signature, &state.settings.stripe_webhook_secret, now) {
        return Err(AppError::BadRequest("Invalid webhook.".into()));
    }
    let event: Event = serde_json::from_slice(&body).map_err(|_| AppError::BadRequest("Invalid webhook.".into()))?;

    if matches!(
        event.kind.as_str(),
        "checkout.session.completed" | "checkout.session.async_payment_succeeded"
    ) && let Ok(checkout) = serde_json::from_value::<Checkout>(event.data.object)
    {
        fulfil_membership(&state.db, &checkout).await?;
    }
    Ok((StatusCode::OK, Json(json!({ "received": true }))))
}
