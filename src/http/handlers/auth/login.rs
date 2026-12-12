use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::http::handlers::auth::{sessions, two_factor as two_factor_handler};
use crate::http::handlers::your_work;
use crate::models::{DirectoryConfig, ExternalIdentity, OidcProvider, OrgRole, OrganizationMember, User, UserSession};
use crate::services::directory_auth::{DirectoryAuthOutcome, authenticate_via_directories};
use crate::services::two_factor;

#[derive(Serialize)]
struct OidcLoginButtonDto {
    slug: String,
    name: String,
    provider_preset: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct LoginInput {
    #[validate(required, max_length(255))]
    pub email: String,
    #[validate(required)]
    pub password: Password,
    #[serde(default)]
    pub remember: bool,
}

#[laravel::auth::page(login)]
pub async fn show() -> laravel::Result<Page> {
    let oidc_providers: Vec<OidcLoginButtonDto> = OidcProvider::query()
        .filter(OidcProvider::is_active.eq(true))
        .order_by(OidcProvider::name.asc())
        .get()
        .await?
        .into_iter()
        .map(|p| OidcLoginButtonDto {
            slug: p.slug,
            name: p.name,
            provider_preset: p.provider_preset,
        })
        .collect();

    let ldap_enabled = DirectoryConfig::query()
        .filter(DirectoryConfig::is_active.eq(true))
        .exists()
        .await?;

    Ok(inertia::render(
        "Auth/Login",
        props! {
            "oidcProviders" => oidc_providers,
            "ldapEnabled" => ldap_enabled,
        },
    ))
}

pub async fn store(auth: Auth<User>, session: Session, login: ValidRequest<LoginInput>) -> laravel::Result<Redirect> {
    let (form, request) = login.into_parts();
    let raw_identifier = form.email.trim().to_owned();
    let email_lower = raw_identifier.to_ascii_lowercase();
    let limit = Limit::per_minute(10);
    let key = format!("login:{}|{}", email_lower, request.ip());

    rate_limit::check(&key, limit).await??;

    // Look up existing user by lowercased email or by LDAP external_username.
    let existing_by_email = User::first_where(User::email.eq(&email_lower)).await?;
    let existing_user = if existing_by_email.is_some() {
        existing_by_email
    } else if let Some(ext) = ExternalIdentity::first_where(
        ExternalIdentity::provider_type.eq("ldap")
            & (ExternalIdentity::external_username.eq(&raw_identifier)
                | ExternalIdentity::external_username.eq(&email_lower)),
    )
    .await?
    {
        User::find(ext.user_id).await?
    } else {
        None
    };

    let mut authenticated_user: Option<User> = None;

    if let Some(ref candidate) = existing_user
        && candidate.auth_source == "local"
        && candidate.password.is_some()
    {
        let is_break_glass = candidate.is_super_admin
            || OrganizationMember::query()
                .filter(OrganizationMember::user_id.eq(candidate.id) & OrganizationMember::role.eq(OrgRole::Owner))
                .exists()
                .await?;

        // Break-glass local super-admins (and all local password accounts) verify locally before LDAP.
        let _ = is_break_glass;
        let Some(validated) = auth.validate(&candidate.email, &form.password).await? else {
            rate_limit::hit(&key, limit).await?;
            invalid!(email => "These credentials do not match our records.");
        };
        authenticated_user = Some(validated);
    }

    let mut user = if let Some(u) = authenticated_user {
        u
    } else {
        match authenticate_via_directories(&raw_identifier, form.password.as_str()).await? {
            DirectoryAuthOutcome::Authenticated(u) => *u,
            DirectoryAuthOutcome::Suspended(msg) => {
                invalid!(email => msg);
            }
            DirectoryAuthOutcome::NoMatch { .. } => {
                rate_limit::hit(&key, limit).await?;
                invalid!(email => "These credentials do not match our records.");
            }
        }
    };

    if user.suspended_at.is_some() {
        invalid!(email => "This account has been suspended.");
    }

    rate_limit::clear(&key).await?;

    if user.has_two_factor_enabled() {
        two_factor_handler::start_login_challenge(&session, user.id, form.remember);
        return Ok(Redirect::to("/two-factor-challenge"));
    }

    sync_active_organization(&mut user).await?;
    auth.login(&user).remember(form.remember).await?;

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

pub async fn destroy(auth: Auth<User>, session: Session, inertia: Inertia) -> laravel::Result<Redirect> {
    let sid = session.id();
    if let Some(mut tracked) = UserSession::first_where(UserSession::session_id.eq(&sid)).await? {
        let _ = update!(tracked {
            revoked_at: Some(laravel::now()),
        })
        .await;
    }

    auth.logout().await?;
    inertia.clear_history();

    Ok(redirect!(show))
}
