use axum::{
    Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use axum_extra::extract::CookieJar;
use chrono::Duration;
use minijinja::context;
use serde::Deserialize;
use uuid::Uuid;
use validator::ValidateEmail;

use crate::{
    auth::{
        CurrentUser, TokenPurpose, auth_cookie, authenticate_user, check_auth_token, create_access_token,
        create_auth_token, hash_password, remove_auth_cookie,
    },
    captcha::{create_captcha, verify_captcha},
    db::user::{User, UserIn},
    error::AppResult,
    mail::Email,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", get(login_get_view).post(login_post_view))
        .route("/auth/logout", get(logout_view))
        .route("/auth/register", get(register_get_view).post(register_post_view))
        .route("/auth/register/verify", get(register_verify_view))
        .route("/auth/verify/{token}", get(verify_view))
        .route(
            "/auth/password/reset",
            get(password_reset_get_view).post(password_reset_post_view),
        )
        .route(
            "/auth/password/reset/{token}",
            get(password_reset_form_view).post(password_reset_update_view),
        )
}

const MIN_PASSWORD_LENGTH: usize = 8;
const VERIFY_LINK_HOURS: i64 = 24;
const RESET_LINK_MINUTES: i64 = 30;

/// A page with just a title and a message.
fn message_page(state: &AppState, status: StatusCode, title: &str, message: &str) -> AppResult<Response> {
    let page = state.render("auth_message.html", context! { page => "message", title, message })?;
    Ok((status, page).into_response())
}

#[derive(Deserialize)]
struct LoginForm {
    username: String,
    password: String,
}

async fn login_get_view(State(state): State<AppState>, user: Option<CurrentUser>) -> AppResult<Response> {
    if user.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    Ok(state
        .render("login.html", context! { page => "login" })?
        .into_response())
}

async fn login_post_view(
    State(state): State<AppState>,
    jar: CookieJar,
    Form(form): Form<LoginForm>,
) -> AppResult<Response> {
    let user = match authenticate_user(&state.db, &form.username, &form.password).await? {
        Some(user) if user.is_active => user,
        // Only say the account isn't activated once the password has proved who they are
        Some(_) => {
            return login_failed(
                &state,
                form.username,
                "Please activate your account using the link we emailed you.",
            );
        }
        None => return login_failed(&state, form.username, "Incorrect username or password"),
    };

    let token = create_access_token(user.id, &state.settings);
    let jar = jar.add(auth_cookie(token, &state.settings));
    Ok((jar, Redirect::to("/")).into_response())
}

fn login_failed(state: &AppState, username: String, msg: &str) -> AppResult<Response> {
    let page = state.render("login.html", context! { page => "login", username, msg })?;
    Ok((StatusCode::UNAUTHORIZED, page).into_response())
}

async fn logout_view(jar: CookieJar) -> impl IntoResponse {
    (remove_auth_cookie(jar), Redirect::to("/"))
}

// ---- Registration ----

#[derive(Deserialize)]
struct RegisterForm {
    first_name: String,
    last_name: String,
    email: String,
    password: String,
    captcha_id: Uuid,
    captcha_text: String,
}

async fn register_get_view(State(state): State<AppState>, user: Option<CurrentUser>) -> AppResult<Response> {
    if user.is_some() {
        return Ok(Redirect::to("/").into_response());
    }
    let captcha = create_captcha(&state.db).await?;
    Ok(state
        .render(
            "register.html",
            context! { page => "register", captcha_id => captcha.id.to_string() },
        )?
        .into_response())
}

async fn register_post_view(State(state): State<AppState>, Form(form): Form<RegisterForm>) -> AppResult<Response> {
    let first_name = form.first_name.trim();
    let last_name = form.last_name.trim();
    let email = form.email.trim().to_lowercase();

    let error_message = if !verify_captcha(&state.db, form.captcha_id, &form.captcha_text).await? {
        Some("The CAPTCHA text didn't match, please try again.".to_string())
    } else if first_name.is_empty() || last_name.is_empty() || !email.validate_email() {
        Some("Please fill in your name and a valid email address.".to_string())
    } else if form.password.len() < MIN_PASSWORD_LENGTH {
        Some(format!(
            "Please choose a password of at least {MIN_PASSWORD_LENGTH} characters."
        ))
    } else if User::email_exists(&state.db, &email).await? {
        Some("That email address is already registered. Have you forgotten your password?".to_string())
    } else {
        None
    };

    if let Some(error_message) = error_message {
        let captcha = create_captcha(&state.db).await?;
        let page = state.render(
            "register.html",
            context! {
                page => "register",
                first_name, last_name, email,
                captcha_id => captcha.id.to_string(),
                error_message,
            },
        )?;
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }

    // New accounts stay inactive until the email address is verified
    let new_user = UserIn {
        first_name: first_name.into(),
        last_name: last_name.into(),
        email: email.clone(),
        profile_image: "/static/img/default_profile.png".into(),
        is_superuser: false,
        is_active: false,
        is_author: false,
        is_member: false,
        password: String::new(),
    };
    let password = form.password;
    let hashed = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(anyhow::Error::from)?;
    let user = User::create(&state.db, &new_user, &hashed).await?;

    let token = create_auth_token(
        &state.db,
        user.id,
        TokenPurpose::VerifyEmail,
        Duration::hours(VERIFY_LINK_HOURS),
    )
    .await?;
    let domain = &state.settings.main_domain;
    state.mailer.send_in_background(Email {
        to: vec![email],
        reply_to: None,
        subject: "Activate your account".into(),
        body: format!(
            "Hi {first_name},\n\nPlease activate your account here: {domain}/auth/verify/{token}\n\n\
             The link expires in 24 hours. Thank you for registering at {domain}."
        ),
    });

    Ok(Redirect::to("/auth/register/verify").into_response())
}

async fn register_verify_view(State(state): State<AppState>) -> AppResult<Response> {
    message_page(
        &state,
        StatusCode::OK,
        "Registration",
        "Please check your email for an activation link.",
    )
}

async fn verify_view(State(state): State<AppState>, Path(token): Path<String>) -> AppResult<Response> {
    let Some(user) = check_auth_token(&state.db, &token, TokenPurpose::VerifyEmail, true).await? else {
        return message_page(
            &state,
            StatusCode::BAD_REQUEST,
            "Oops",
            "That activation link is invalid or has expired.",
        );
    };
    User::set_active(&state.db, user.id, true).await?;
    message_page(
        &state,
        StatusCode::OK,
        "Account activated",
        "Thank you, your account is active. You can now log in.",
    )
}

// ---- Forgotten password ----

#[derive(Deserialize)]
struct ResetForm {
    email: String,
}

#[derive(Deserialize)]
struct NewPasswordForm {
    password: String,
}

async fn password_reset_get_view(State(state): State<AppState>) -> AppResult<Html<String>> {
    state.render("reset.html", context! { page => "reset" })
}

async fn password_reset_post_view(State(state): State<AppState>, Form(form): Form<ResetForm>) -> AppResult<Response> {
    let user = User::find_by_username(&state.db, &form.email).await?;
    if let Some(user) = user.filter(|user| user.is_active) {
        let token = create_auth_token(
            &state.db,
            user.id,
            TokenPurpose::ResetPassword,
            Duration::minutes(RESET_LINK_MINUTES),
        )
        .await?;
        state.mailer.send_in_background(Email {
            to: vec![user.email],
            reply_to: None,
            subject: "Reset your password".into(),
            body: format!(
                "Hi {},\n\nYou can choose a new password here: {}/auth/password/reset/{token}\n\n\
                 The link expires in 30 minutes. If you didn't ask to reset your password, you can ignore this email.",
                user.first_name, state.settings.main_domain
            ),
        });
    }

    // The same answer whether or not the address has an account, so this can't be used to find out
    message_page(
        &state,
        StatusCode::OK,
        "Reset Password",
        "If that email address has an account, we've sent it a link to reset the password.",
    )
}

async fn password_reset_form_view(State(state): State<AppState>, Path(token): Path<String>) -> AppResult<Response> {
    if check_auth_token(&state.db, &token, TokenPurpose::ResetPassword, false)
        .await?
        .is_none()
    {
        return message_page(
            &state,
            StatusCode::BAD_REQUEST,
            "Oops",
            "That password reset link is invalid or has expired.",
        );
    }
    Ok(state
        .render("reset_form.html", context! { page => "reset", token })?
        .into_response())
}

async fn password_reset_update_view(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Form(form): Form<NewPasswordForm>,
) -> AppResult<Response> {
    if form.password.len() < MIN_PASSWORD_LENGTH {
        let error_message = format!("Please choose a password of at least {MIN_PASSWORD_LENGTH} characters.");
        let page = state.render("reset_form.html", context! { page => "reset", token, error_message })?;
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }
    let Some(user) = check_auth_token(&state.db, &token, TokenPurpose::ResetPassword, true).await? else {
        return message_page(
            &state,
            StatusCode::BAD_REQUEST,
            "Oops",
            "That password reset link is invalid or has expired.",
        );
    };
    let password = form.password;
    let hashed = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(anyhow::Error::from)?;
    User::set_password(&state.db, user.id, &hashed).await?;
    message_page(
        &state,
        StatusCode::OK,
        "Password changed",
        "Your password has been changed. You can now log in.",
    )
}
