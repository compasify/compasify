use laravel::auth::{EmailVerification, InvalidVerificationLink, MustVerifyEmail};
use laravel::inertia::{self, props};
use laravel::mail;
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::http::handlers::your_work;
use crate::mail::VerifyEmailMail;
use crate::models::User;
use crate::services::dev_mailbox;

#[laravel::auth::page(verification_notice)]
pub async fn notice(user: Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(your_work::index, ()).into_response();
    }

    inertia::render("Auth/VerifyEmail", props! { "email" => &user.email }).into_response()
}

/// Emails the user a verification link in their language, unless their address is already verified.
pub async fn send_link(verification: &EmailVerification<User>, user: &User) -> laravel::Result<()> {
    if user.has_verified_email() {
        return Ok(());
    }

    let url = verification.url(user)?;
    let email = VerifyEmailMail {
        url: url.clone(),
        is_vietnamese: user.locale.starts_with("vi"),
    };
    dev_mailbox::record(
        &user.email,
        email.subject(),
        "verification",
        Some(url.clone()),
        None,
        format!("Verify your email: {url}"),
    );

    mail::to(user).queue(email).await
}

pub async fn resend(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(your_work::index, ()));
    }

    send_link(&verification, &user).await?;

    Ok(Redirect::back().with("status", "Verification link sent."))
}

#[laravel::auth::page(verify_email)]
pub async fn verify(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if let Err(error) = verification.verify().await {
        if error.is::<InvalidSignature>() || error.is::<InvalidVerificationLink>() {
            return Ok(redirect!(notice).with(
                "status",
                "That verification link has expired or is invalid. Please request a new one.",
            ));
        }
        return Err(error);
    }

    Ok(Redirect::intended(your_work::index, ()).with("status", "Your email has been verified."))
}
