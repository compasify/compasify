use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::config::Section;
use laravel::inertia;
use laravel::prelude::*;

use crate::config::services::{OAuthConfig, SocialPolicyConfig};
use crate::http::handlers::auth::{login, sessions, two_factor as two_factor_handler};
use crate::http::handlers::your_work;
use crate::models::User;
use crate::services::oauth::{
    self, DisconnectSocialOutcome, DynamicOAuthError, LinkSocialOutcome, OAuthProfile, ProviderRuntimeMode,
    SocialAuthOutcome,
};
use crate::services::two_factor;

#[laravel::query]
pub struct CallbackQuery {
    pub state: Option<String>,
    pub code: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub async fn redirect(
    Params(provider): Params<Provider>,
    oauth_cfg: Section<OAuthConfig>,
    policy_cfg: Section<SocialPolicyConfig>,
    auth: Auth<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;
    if auth.user().await?.is_some() {
        return Ok(Redirect::to("/your-work"));
    }

    let effective = oauth::load_effective_provider(&provider, &oauth_cfg, &policy_cfg).await?;
    session.forget(&format!("social_link_user.{}", effective.slug));

    start_provider_redirect(&effective, &provider, &session, request.header("x-inertia").is_some())
}

pub async fn connect(
    Params(provider): Params<Provider>,
    oauth_cfg: Section<OAuthConfig>,
    policy_cfg: Section<SocialPolicyConfig>,
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;

    let effective = oauth::load_effective_provider(&provider, &oauth_cfg, &policy_cfg).await?;
    laravel::abort_if(effective.runtime_mode == ProviderRuntimeMode::Disabled, 404)?;

    session.put(&format!("social_link_user.{}", effective.slug), user.id);
    start_provider_redirect(&effective, &provider, &session, request.header("x-inertia").is_some())
}

pub async fn disconnect(
    Params(provider): Params<Provider>,
    Authenticated(mut user): Authenticated<User>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;

    match oauth::disconnect_social_account(&mut user, &provider).await? {
        DisconnectSocialOutcome::Disconnected => {
            let label = provider_display_name(&provider);
            inertia::flash("toast", format!("Disconnected {label} account."))?;
        }
        DisconnectSocialOutcome::NotConnected => {
            inertia::flash("toast", "That social account is not connected.")?;
        }
        DisconnectSocialOutcome::CannotRemoveLastAuthMethod => {
            inertia::flash(
                "toast",
                "Set a password or connect another login provider before disconnecting your only sign-in method.",
            )?;
        }
    }

    Ok(Redirect::to("/profile"))
}

fn start_provider_redirect(
    effective: &oauth::EffectiveSocialProviderConfig,
    provider: &Provider,
    session: &Session,
    is_inertia: bool,
) -> laravel::Result<Redirect> {
    match effective.runtime_mode {
        ProviderRuntimeMode::Disabled => Err(laravel::abort(404)),
        ProviderRuntimeMode::LiveDynamic => oauth::start_dynamic_redirect(effective, session, is_inertia),
        ProviderRuntimeMode::LiveFramework => social::redirect(provider.clone()),
    }
}

pub async fn callback(
    Params(provider): Params<Provider>,
    Query(query): Query<CallbackQuery>,
    oauth_cfg: Section<OAuthConfig>,
    policy_cfg: Section<SocialPolicyConfig>,
    auth: Auth<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;
    let effective = oauth::load_effective_provider(&provider, &oauth_cfg, &policy_cfg).await?;
    let current_user = auth.user().await?;
    let is_linking = current_user.is_some();

    let failure_redirect = |message: &str| {
        if is_linking {
            let _ = inertia::flash("toast", message.to_owned());
            Redirect::to("/profile").with("status", message.to_owned())
        } else {
            redirect!(login::show).with("status", message.to_owned())
        }
    };

    let profile: OAuthProfile = match effective.runtime_mode {
        ProviderRuntimeMode::Disabled => return Err(laravel::abort(404)),
        ProviderRuntimeMode::LiveDynamic => {
            match oauth::complete_dynamic_callback(
                &effective,
                &session,
                query.code.as_deref(),
                query.state.as_deref(),
                query.error.as_deref(),
                query.error_description.as_deref(),
            )
            .await
            {
                Ok(p) => p,
                Err(DynamicOAuthError::Denied) => return Ok(failure_redirect("OAuth sign-in was cancelled.")),
                Err(DynamicOAuthError::InvalidState) => return Err(laravel::abort(403)),
                Err(DynamicOAuthError::Provider(msg)) => {
                    tracing::warn!(provider = effective.slug, error = %msg, "OAuth callback failed");
                    return Ok(failure_redirect(&format!(
                        "{} sign-in failed: {msg}",
                        provider_display_name(&provider)
                    )));
                }
            }
        }
        ProviderRuntimeMode::LiveFramework => match social::user(provider.clone()).await {
            Ok(user) => user.into(),
            Err(social::Error::Denied) => return Ok(failure_redirect("OAuth sign-in was cancelled.")),
            Err(error) => return Err(error.into()),
        },
    };

    if let Some(mut signed_in_user) = current_user {
        let link_user_id: Option<u64> = session.pull(&format!("social_link_user.{}", effective.slug));
        laravel::abort_unless(link_user_id == Some(signed_in_user.id), 403)?;

        match oauth::link_social_profile_to_user(&mut signed_in_user, &profile, &effective).await? {
            LinkSocialOutcome::Linked => {
                let label = provider_display_name(&provider);
                inertia::flash("toast", format!("Connected {label} account."))?;
                return Ok(Redirect::to("/profile"));
            }
            LinkSocialOutcome::AlreadyLinkedToAnotherUser => {
                return Ok(failure_redirect(
                    "That external account is already linked to another user.",
                ));
            }
            LinkSocialOutcome::DomainNotAllowed { .. } => {
                return Ok(failure_redirect(
                    "Your Google Workspace domain is not permitted by system policy.",
                ));
            }
            LinkSocialOutcome::TenantNotAllowed { .. } => {
                return Ok(failure_redirect(
                    "Your Microsoft organization tenant is not permitted by system policy.",
                ));
            }
        }
    }

    if !User::query().exists().await? {
        return Ok(Redirect::to("/setup"));
    }

    let user = match oauth::authenticate_social_profile(&profile, &effective).await? {
        SocialAuthOutcome::Authenticated(u) => *u,
        SocialAuthOutcome::Suspended => {
            return Ok(redirect!(login::show).with("status", "This account has been suspended."));
        }
        SocialAuthOutcome::BreakGlassProtected => {
            return Ok(redirect!(login::show).with(
                "status",
                "Local super-admin accounts must sign in with password and link social providers from Profile Settings.",
            ));
        }
        SocialAuthOutcome::RegistrationClosed => {
            return Ok(redirect!(login::show).with(
                "status",
                "Public registration is disabled by your administrator. Please ask an administrator for an invitation.",
            ));
        }
        SocialAuthOutcome::UnverifiedEmail { is_microsoft_org } => {
            let msg = if is_microsoft_org {
                "Your Microsoft organization account email could not be verified. Ensure the `xms_edov` optional claim is enabled on the Entra ID app or trust the tenant in System Settings."
            } else {
                "We couldn't confirm your email address or account."
            };
            return Ok(redirect!(login::show).with("status", msg));
        }
        SocialAuthOutcome::MissingEmail => {
            return Ok(redirect!(login::show).with("status", "We couldn't confirm your email address or account."));
        }
        SocialAuthOutcome::DomainNotAllowed { .. } => {
            return Ok(redirect!(login::show).with(
                "status",
                "Your Google Workspace domain is not permitted to sign in to this instance.",
            ));
        }
        SocialAuthOutcome::TenantNotAllowed { .. } => {
            return Ok(redirect!(login::show).with(
                "status",
                "Your Microsoft organization tenant is not permitted to sign in to this instance.",
            ));
        }
    };

    if user.has_two_factor_enabled() {
        two_factor_handler::start_login_challenge(&session, user.id, true);
        return Ok(Redirect::to("/two-factor-challenge"));
    }

    auth.login(&user).remember(true).await?;

    let ip = Some(request.ip().to_string());
    let ua = request.header("user-agent").map(str::to_owned);
    let _ = sessions::record_session(user.id, &session.id(), ip.as_deref(), ua.as_deref()).await;

    if two_factor::user_requires_two_factor_setup(&user).await? {
        return Ok(Redirect::to("/profile").with(
            "status",
            "Your organization requires two-factor authentication. Please enable 2FA to continue.",
        ));
    }

    Ok(Redirect::intended(your_work::index, ()))
}

fn provider_display_name(provider: &Provider) -> &'static str {
    if *provider == Provider::GOOGLE {
        "Google"
    } else if *provider == Provider::MICROSOFT {
        "Microsoft"
    } else if *provider == Provider::GITHUB {
        "GitHub"
    } else {
        "Social"
    }
}
