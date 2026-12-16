use axum::{
    Router,
    extract::{Query, State},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use minijinja::{context, value::Serde};
use serde::Deserialize;

use crate::{
    auth::CurrentUser,
    db::user::User,
    error::{AppError, AppResult},
    payments::{create_membership_checkout, fulfil_membership, get_checkout},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/member", get(member_view))
        .route("/member/purchase", post(member_purchase_view))
        .route("/member/success", get(member_success_view))
        .route("/member/cancel", get(member_cancel_view))
}

fn member_page(state: &AppState, user: User, title: &str, message: Option<&str>) -> AppResult<Html<String>> {
    state.render(
        "member.html",
        context! { page => "member", user => Serde(user), title, message },
    )
}

async fn member_view(State(state): State<AppState>, CurrentUser(user): CurrentUser) -> AppResult<Html<String>> {
    member_page(&state, user, "Membership", None)
}

async fn member_purchase_view(State(state): State<AppState>, CurrentUser(user): CurrentUser) -> AppResult<Response> {
    if user.is_member {
        return Ok(Redirect::to("/member").into_response());
    }
    let url = create_membership_checkout(&state, &user).await.map_err(|error| {
        tracing::error!(%error, "could not start a Stripe checkout");
        AppError::Internal(error)
    })?;
    Ok(Redirect::to(&url).into_response())
}

#[derive(Deserialize)]
struct SuccessParams {
    #[serde(default)]
    session_id: String,
}

async fn member_success_view(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Query(params): Query<SuccessParams>,
) -> AppResult<Html<String>> {
    // Ask Stripe, rather than trusting the URL: was it paid, and by this user?
    let checkout = match params.session_id.as_str() {
        "" => None,
        id => get_checkout(&state, id).await,
    };
    if let Some(checkout) = checkout.filter(|c| c.client_reference_id.as_deref() == Some(&user.id.to_string()))
        && let Some(member) = fulfil_membership(&state.db, &checkout).await?
    {
        return member_page(
            &state,
            member,
            "Purchase Successful",
            Some("Thank you for purchasing. Your membership is active."),
        );
    }
    member_page(
        &state,
        user,
        "Purchase Unsuccessful",
        Some(
            "We couldn't confirm this payment. If you were charged, your membership will be activated shortly, or please contact us.",
        ),
    )
}

async fn member_cancel_view(State(state): State<AppState>, CurrentUser(user): CurrentUser) -> AppResult<Html<String>> {
    member_page(&state, user, "Purchase Cancelled", Some("Your purchase was cancelled."))
}
