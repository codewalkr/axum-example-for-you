//! Sending email over SMTP, or in development, printing it instead.

use std::sync::{Arc, Mutex};

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
    transport::smtp::authentication::Credentials,
};

use crate::{
    config::Settings,
    error::{AppError, AppResult},
};

/// An email to send.
#[derive(Debug, Clone)]
pub struct Email {
    pub to: Vec<String>,
    pub reply_to: Option<String>,
    pub subject: String,
    pub body: String,
}

#[derive(Clone)]
pub struct Mailer {
    settings: Arc<Settings>,
    /// In development mode, every email "sent", so tests can check them
    outbox: Arc<Mutex<Vec<Email>>>,
}

impl Mailer {
    pub fn new(settings: Arc<Settings>) -> Self {
        Self {
            settings,
            outbox: Arc::default(),
        }
    }

    /// The emails sent so far in development mode.
    pub fn outbox(&self) -> Vec<Email> {
        self.outbox.lock().unwrap().clone()
    }

    /// Send an email without waiting for it, so the page can be shown straight away.
    /// (In development mode it's "sent" at once, so it's in the outbox for tests.)
    pub fn send_in_background(&self, email: Email) {
        if self.settings.mail_dev_mode {
            self.record(email);
            return;
        }
        let mailer = self.clone();
        tokio::spawn(async move {
            // send() logs any error: there's no one waiting for an answer
            let _ = mailer.send(email).await;
        });
    }

    fn record(&self, email: Email) {
        println!(
            "--- Email (dev mode, not sent) ---\nTo: {}\nSubject: {}\n\n{}\n----------------------------------",
            email.to.join(", "),
            email.subject,
            email.body
        );
        self.outbox.lock().unwrap().push(email);
    }

    pub async fn send(&self, email: Email) -> AppResult<()> {
        // In development, print the email instead of sending it
        if self.settings.mail_dev_mode {
            self.record(email);
            return Ok(());
        }

        self.send_smtp(&email).await.map_err(|error| {
            tracing::error!(%error, "could not send email");
            AppError::Internal(anyhow::anyhow!("Sorry, the email could not be sent."))
        })
    }

    async fn send_smtp(&self, email: &Email) -> anyhow::Result<()> {
        let s = &self.settings;
        let from = Mailbox::new(Some(s.mail_from_name.clone()), s.mail_from.parse()?);
        let mut message = Message::builder().from(from).subject(&email.subject);
        for to in &email.to {
            message = message.to(to.parse()?);
        }
        if let Some(reply_to) = &email.reply_to {
            message = message.reply_to(reply_to.parse()?);
        }
        let message = message.header(ContentType::TEXT_PLAIN).body(email.body.clone())?;

        let transport = if s.mail_port == 465 {
            // Port 465: the connection is encrypted from the start
            AsyncSmtpTransport::<Tokio1Executor>::relay(&s.mail_server)?
        } else if s.mail_starttls {
            // Port 587: connect, then upgrade to TLS with STARTTLS
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&s.mail_server)?
        } else {
            // No encryption at all: only for a local test mail server
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&s.mail_server)
        };
        let mut transport = transport
            .port(s.mail_port)
            .timeout(Some(std::time::Duration::from_secs(10)));
        if !s.mail_username.is_empty() {
            transport = transport.credentials(Credentials::new(s.mail_username.clone(), s.mail_password.clone()));
        }

        transport.build().send(message).await?;
        Ok(())
    }
}
