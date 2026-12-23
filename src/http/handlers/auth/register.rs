use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::{invitation_accepts, your_work};
use crate::models::{SystemSetting, User};
use crate::services::dev_mailbox;

#[laravel::input]
#[validate(anyone)]
pub struct RegisterInput {
    #[validate(required, max_length(255))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    pub email: String,
    #[validate(required, password, confirmed)]
    pub password: Password,
    #[validate(max_length(10))]
    pub locale: Option<String>,
}

pub async fn show(session: Session) -> laravel::Result<Response> {
    if !User::query().exists().await? {
        return Ok(Redirect::to("/setup").into_response());
    }
    let settings = SystemSetting::find(1).await?;
    let invitation = invitation_accepts::pending_for_guest(&session).await?;
    let registration_open = invitation.is_some() || settings.as_ref().is_some_and(|s| s.allow_public_registration);
    let allowed_domains: Vec<String> = settings
        .as_ref()
        .map(|s| s.allowed_signup_domains.0.clone())
        .unwrap_or_default();

    Ok(inertia::render(
        "Auth/Register",
        props! {
            "registrationOpen" => registration_open,
            "allowedSignupDomains" => allowed_domains,
            "invitedEmail" => invitation.and_then(|invitation| invitation.email),
        },
    )
    .into_response())
}

pub async fn store(
    auth: Auth<User>,
    session: Session,
    verification: EmailVerification<User>,
    Valid(input): Valid<RegisterInput>,
) -> laravel::Result<Redirect> {
    if !User::query().exists().await? {
        return Ok(Redirect::to("/setup"));
    }

    let settings = SystemSetting::find(1).await?;
    let invitation = invitation_accepts::pending_for_guest(&session).await?;
    if invitation.is_none() && !settings.as_ref().is_some_and(|s| s.allow_public_registration) {
        laravel::abort!(
            403,
            "Public registration is disabled by your administrator. Please use an invitation link."
        );
    }
    let invited_email = invitation.and_then(|invitation| invitation.email);
    if let Some(invited) = &invited_email {
        if !invited.eq_ignore_ascii_case(&input.email) {
            invalid!(email => "Use the email address this invitation was sent to.");
        }
    } else if settings
        .as_ref()
        .is_some_and(|s| !s.is_signup_email_allowed(&input.email))
    {
        invalid!(email => "Registration is restricted to approved email domains.");
    }

    let default_locale = settings
        .as_ref()
        .map(SystemSetting::normalized_default_locale)
        .unwrap_or("en");
    let default_theme = settings
        .as_ref()
        .map(SystemSetting::normalized_default_theme)
        .unwrap_or("system");
    let default_density = settings
        .as_ref()
        .map(SystemSetting::normalized_default_ui_density)
        .unwrap_or("comfortable");
    let default_timezone = settings
        .as_ref()
        .map(SystemSetting::normalized_default_timezone)
        .unwrap_or("UTC");
    let app_name = settings
        .as_ref()
        .map(SystemSetting::effective_app_name)
        .unwrap_or_else(|| "Compasify".to_owned());

    let locale = match input.locale.as_deref() {
        Some("vi") => "vi",
        Some("en") => "en",
        _ => default_locale,
    };

    let user = create!(User {
        name: input.name.trim(),
        email: &input.email,
        password: &input.password,
        locale,
        timezone: default_timezone,
        theme: default_theme,
        ui_density: default_density,
    })
    .await?;

    auth.login(&user).await?;

    verification.send_link(&user).await?;
    if let Ok(verify_url) = verification.url(&user) {
        dev_mailbox::record(
            &user.email,
            "Verify your email address",
            "verification",
            Some(verify_url.clone()),
            None,
            format!("Verify your email for {app_name}: {verify_url}"),
        );
    }

    Ok(Redirect::intended(your_work::index, ()))
}
