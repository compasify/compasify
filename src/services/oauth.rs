use laravel::auth::social::{self, Provider};
use laravel::model::{create, update};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::config::services::OAuthConfig;
use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthMode {
    Live,
    Stub,
}

#[derive(Clone, Debug)]
pub struct OAuthProfile {
    pub provider: Provider,
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
}

impl From<social::User> for OAuthProfile {
    fn from(user: social::User) -> Self {
        let (email, email_verified) = match user.email {
            Some(email) => (Some(email.address), email.verified),
            None => (None, false),
        };

        Self {
            provider: user.provider,
            id: user.id,
            name: user.name,
            email,
            email_verified,
        }
    }
}

pub fn is_supported_provider(provider: &Provider) -> bool {
    *provider == Provider::GOOGLE || *provider == Provider::GITHUB || *provider == Provider::MICROSOFT
}

pub fn provider_name(provider: &Provider) -> &'static str {
    if *provider == Provider::GOOGLE {
        "google"
    } else if *provider == Provider::GITHUB {
        "github"
    } else if *provider == Provider::MICROSOFT {
        "microsoft"
    } else {
        "unknown"
    }
}

pub fn provider_credentials_configured(provider: &Provider, config: &OAuthConfig) -> bool {
    let (id, secret) = if *provider == Provider::GOOGLE {
        (&config.google_client_id, &config.google_client_secret)
    } else if *provider == Provider::GITHUB {
        (&config.github_client_id, &config.github_client_secret)
    } else if *provider == Provider::MICROSOFT {
        (&config.microsoft_client_id, &config.microsoft_client_secret)
    } else {
        return false;
    };

    id.as_deref().is_some_and(|v| !v.trim().is_empty()) && secret.as_deref().is_some_and(|v| !v.trim().is_empty())
}

pub fn resolve_mode(provider: &Provider, config: &OAuthConfig) -> OAuthMode {
    match config.mode.trim().to_ascii_lowercase().as_str() {
        "live" => OAuthMode::Live,
        "stub" => OAuthMode::Stub,
        _ => {
            if provider_credentials_configured(provider, config) {
                OAuthMode::Live
            } else {
                OAuthMode::Stub
            }
        }
    }
}

pub async fn find_or_create_user(profile: &OAuthProfile) -> laravel::Result<Option<User>> {
    if let Some(mut linked) =
        User::first_where(User::provider.eq(&profile.provider) & User::provider_id.eq(&profile.id)).await?
    {
        if linked.suspended_at.is_some() {
            return Ok(None);
        }
        ensure_user_has_organization(&mut linked).await?;
        return Ok(Some(linked));
    }

    if !profile.email_verified {
        return Ok(None);
    }

    let Some(raw_email) = profile.email.as_deref() else {
        return Ok(None);
    };
    let email = raw_email.trim().to_lowercase();
    if email.is_empty() {
        return Ok(None);
    }

    if let Some(mut user) = User::first_where(User::email.eq(&email)).await? {
        if user.suspended_at.is_some() {
            return Ok(None);
        }

        if user.email_verified_at.is_none() {
            update!(user {
                password: None,
                email_verified_at: laravel::now(),
            })
            .await?;
        }

        if user.provider.is_none() {
            update!(user {
                provider: &profile.provider,
                provider_id: &profile.id,
            })
            .await?;
        }

        ensure_user_has_organization(&mut user).await?;
        return Ok(Some(user));
    }

    let display_name = profile
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&email)
        .to_owned();

    let mut user = create!(User {
        name: display_name,
        email,
        email_verified_at: laravel::now(),
        provider: &profile.provider,
        provider_id: &profile.id,
        timezone: "UTC",
        locale: "en",
        theme: "system",
    })
    .await?;

    ensure_user_has_organization(&mut user).await?;
    Ok(Some(user))
}
