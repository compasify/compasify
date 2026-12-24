use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::mail;
use laravel::prelude::*;

use crate::http::handlers::auth::login;
use crate::mail::ResetPasswordMail;
use crate::models::{SystemSetting, User};
use crate::services::dev_mailbox;

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPasswordInput {
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPasswordInput {
    #[validate(required)]
    pub token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
    #[validate(required, password, confirmed)]
    pub password: Password,
}

#[laravel::query]
pub struct ResetLinkQuery {
    #[default]
    pub email: String,
}

pub async fn show_forgot() -> Page {
    inertia::render("Auth/ForgotPassword", props! {})
}

pub async fn send_reset_link(
    passwords: Passwords<User>,
    Valid(form): Valid<ForgotPasswordInput>,
) -> laravel::Result<Redirect> {
    passwords
        .send_reset_link_with(&form.email, async |user, token| {
            let url = route!(show_reset, token = &token, email = &form.email)?;

            let app_name = SystemSetting::find(1)
                .await
                .ok()
                .flatten()
                .map(|s| s.effective_app_name())
                .unwrap_or_else(|| "Compasify".to_owned());

            let email = ResetPasswordMail {
                url: url.clone(),
                token: token.clone(),
                is_vietnamese: user.locale.starts_with("vi"),
            };

            dev_mailbox::record(
                &user.email,
                email.subject(),
                "password_reset",
                Some(url.clone()),
                Some(token),
                format!("Reset your {app_name} password: {url}"),
            );

            mail::to(&user).queue(email).await
        })
        .await?;

    Ok(Redirect::back().with("status", "If that email has an account, we've sent it a reset link."))
}

#[laravel::auth::page(reset_password)]
pub async fn show_reset(
    passwords: Passwords<User>,
    Params(token): Params<String>,
    Query(ResetLinkQuery { email }): Query<ResetLinkQuery>,
) -> laravel::Result<Page> {
    let valid = passwords.validate(&email, &token).await?.is_some();

    Ok(inertia::render(
        "Auth/ResetPassword",
        props! { "token" => token, "email" => email, "valid" => valid },
    ))
}

pub async fn reset(passwords: Passwords<User>, Valid(form): Valid<ResetPasswordInput>) -> laravel::Result<Redirect> {
    passwords.reset(&form.email, &form.token, &form.password).await?;

    Ok(redirect!(login::show).with("status", "Your password has been reset."))
}
