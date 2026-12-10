use laravel::auth::{EmailVerification, InvalidVerificationLink, MustVerifyEmail};
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::http::handlers::your_work;
use crate::models::User;
use crate::services::dev_mailbox;

#[laravel::auth::page(verification_notice)]
pub async fn notice(user: Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(your_work::index, ()).into_response();
    }

    inertia::render("Auth/VerifyEmail", props! { "email" => &user.email }).into_response()
}

pub async fn resend(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(your_work::index, ()));
    }

    verification.send_link(&user).await?;
    if let Ok(verify_url) = verification.url(&user) {
        dev_mailbox::record(
            &user.email,
            "Verify your email address",
            "verification",
            Some(verify_url.clone()),
            None,
            format!("Verify your email for Compasify: {verify_url}"),
        );
    }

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
