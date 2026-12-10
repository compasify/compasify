use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;

use crate::actions::organizations::bootstrap::{create_organization_with_defaults, ensure_user_has_organization};
use crate::http::handlers::your_work;
use crate::models::User;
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
    #[validate(max_length(120))]
    pub organization_name: Option<String>,
}

pub async fn show() -> Page {
    inertia::render("Auth/Register", props! {})
}

pub async fn store(
    auth: Auth<User>,
    verification: EmailVerification<User>,
    Valid(input): Valid<RegisterInput>,
) -> laravel::Result<Redirect> {
    let locale = match input.locale.as_deref() {
        Some("vi") => "vi",
        _ => "en",
    };

    let mut user = create!(User {
        name: input.name.trim(),
        email: &input.email,
        password: &input.password,
        locale,
        timezone: "UTC",
        theme: "system",
    })
    .await?;

    if let Some(org_name) = input
        .organization_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let org = create_organization_with_defaults(&user, org_name, None).await?;
        laravel::model::update!(user {
            active_organization_id: Some(org.id),
        })
        .await?;
    } else {
        ensure_user_has_organization(&mut user).await?;
    }

    auth.login(&user).await?;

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

    Ok(redirect!(your_work::index))
}
