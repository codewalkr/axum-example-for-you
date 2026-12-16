use axum::{
    Form, Router,
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::get,
};
use minijinja::{context, value::Serde};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::CurrentUser,
    captcha::{create_captcha, verify_captcha},
    error::{AppError, AppResult},
    mail::Email,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/contact", get(contact_get_view).post(contact_post_view))
}

#[derive(Deserialize, Validate)]
struct ContactForm {
    #[validate(length(min = 1, max = 100))]
    name: String,
    #[validate(email)]
    email: String,
    #[validate(length(min = 1, max = 5000))]
    message: String,
    captcha_id: Uuid,
    captcha_text: String,
}

async fn contact_get_view(State(state): State<AppState>, user: Option<CurrentUser>) -> AppResult<Html<String>> {
    let user = user.map(|CurrentUser(user)| user);
    let captcha = create_captcha(&state.db).await?;
    state.render(
        "contact_form.html",
        context! {
            page => "contact",
            captcha_id => captcha.id.to_string(),
            user => Serde(user),
        },
    )
}

async fn contact_post_view(
    State(state): State<AppState>,
    user: Option<CurrentUser>,
    Form(form): Form<ContactForm>,
) -> AppResult<Response> {
    let user = user.map(|CurrentUser(user)| user);
    form.validate().map_err(|e| AppError::Validation(e.to_string()))?;

    if !verify_captcha(&state.db, form.captcha_id, &form.captcha_text).await? {
        // Back to the form, keeping what was typed, with a fresh CAPTCHA
        let captcha = create_captcha(&state.db).await?;
        let page = state.render(
            "contact_form.html",
            context! {
                page => "contact",
                name => form.name,
                email => form.email,
                message => form.message,
                captcha_id => captcha.id.to_string(),
                error_message => "The CAPTCHA text didn't match, please try again.",
                user => Serde(&user),
            },
        )?;
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }

    // No line breaks: the name goes in the email's subject line
    let name = form.name.split_whitespace().collect::<Vec<_>>().join(" ");
    let body = format!(
        "You have a message from {name} <{}>.\n\n{}\n\nSent from the contact form at {}",
        form.email, form.message, state.settings.main_domain
    );
    state
        .mailer
        .send(Email {
            to: vec![state.settings.mail_contact_to.clone()],
            reply_to: Some(form.email),
            subject: format!("Contact form message from {name}"),
            body,
        })
        .await?;

    Ok(state
        .render("message_sent.html", context! { page => "contact", user => Serde(user) })?
        .into_response())
}
