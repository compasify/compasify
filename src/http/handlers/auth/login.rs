use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::http::handlers::auth::sessions;
use crate::http::handlers::{invitation_accepts, your_work};
use compasify_core::services::organization_lifecycle;

use crate::models::{
    DirectoryConfig, ExternalIdentity, OidcProvider, OrgRole, Organization, OrganizationDomain, OrganizationMember,
    SystemSetting, User, UserSession,
};
use crate::services::directory_auth::{DirectoryAuthOutcome, authenticate_via_directories_scoped};
use crate::services::two_factor;

#[derive(Serialize)]
struct OidcLoginButtonDto {
    slug: String,
    name: String,
    provider_preset: String,
}

#[derive(Serialize)]
struct OrgLoginContextDto {
    slug: String,
    name: String,
    icon_url: Option<String>,
}

#[laravel::query]
pub struct LoginQuery {
    pub org: Option<String>,
    pub email: Option<String>,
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
    #[validate(max_length(80))]
    pub org_slug: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct SsoDiscoverInput {
    #[validate(required, max_length(255))]
    pub identifier: String,
}

async fn render_login_page(
    session: &Session,
    org_slug: Option<&str>,
    prefill_email: Option<&str>,
) -> laravel::Result<Page> {
    let cleaned_org = org_slug.map(str::trim).filter(|s| !s.is_empty());
    let cleaned_email = prefill_email
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 255)
        .map(str::to_owned);

    let settings = SystemSetting::find(1).await?;
    let allow_password_login = settings.as_ref().map(|s| s.allow_password_login).unwrap_or(true);
    let allow_public_registration = settings.as_ref().is_some_and(|s| s.allow_public_registration)
        || invitation_accepts::pending_for_guest(session).await?.is_some();
    let login_welcome_message = settings.as_ref().and_then(|s| s.login_welcome_message.clone());

    if let Some(slug) = cleaned_org {
        let org = Organization::first_where(Organization::slug.eq(slug) & Organization::disabled_at.is_null())
            .await?
            .or_abort(404)?;

        let oidc_providers: Vec<OidcLoginButtonDto> = OidcProvider::query()
            .filter(OidcProvider::organization_id.eq(org.id) & OidcProvider::is_active.eq(true))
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
            .filter(DirectoryConfig::organization_id.eq(org.id) & DirectoryConfig::is_active.eq(true))
            .exists()
            .await?;

        let icon_url = org
            .icon_path
            .as_ref()
            .map(|_| format!("/organizations/{}/logo", org.id));

        return Ok(inertia::render(
            "Auth/Login",
            props! {
                "oidcProviders" => oidc_providers,
                "hasSsoProviders" => false,
                "ldapEnabled" => ldap_enabled,
                "allowPasswordLogin" => allow_password_login,
                "allowPublicRegistration" => allow_public_registration,
                "loginWelcomeMessage" => login_welcome_message,
                "orgContext" => Some(OrgLoginContextDto {
                    slug: org.slug,
                    name: org.name,
                    icon_url,
                }),
                "prefillEmail" => cleaned_email,
            },
        ));
    }

    let display_mode = settings
        .map(|s| s.oidc_login_display_mode)
        .unwrap_or_else(|| "sso_button".to_owned());

    let disabled = organization_lifecycle::disabled_ids().await?;
    let (oidc_providers, has_sso_providers, ldap_enabled) = if display_mode == "direct_buttons" {
        let providers: Vec<OidcLoginButtonDto> = OidcProvider::query()
            .filter(OidcProvider::is_active.eq(true) & OidcProvider::organization_id.is_not_in(&disabled))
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
        let ldap = DirectoryConfig::query()
            .filter(DirectoryConfig::is_active.eq(true) & DirectoryConfig::organization_id.is_not_in(&disabled))
            .exists()
            .await?;
        (providers, false, ldap)
    } else {
        let has_oidc = OidcProvider::query()
            .filter(OidcProvider::is_active.eq(true) & OidcProvider::organization_id.is_not_in(&disabled))
            .exists()
            .await?;
        let has_ldap = DirectoryConfig::query()
            .filter(DirectoryConfig::is_active.eq(true) & DirectoryConfig::organization_id.is_not_in(&disabled))
            .exists()
            .await?;
        (Vec::new(), has_oidc || has_ldap, false)
    };

    Ok(inertia::render(
        "Auth/Login",
        props! {
            "oidcProviders" => oidc_providers,
            "hasSsoProviders" => has_sso_providers,
            "ldapEnabled" => ldap_enabled,
            "allowPasswordLogin" => allow_password_login,
            "allowPublicRegistration" => allow_public_registration,
            "loginWelcomeMessage" => login_welcome_message,
            "orgContext" => Option::<OrgLoginContextDto>::None,
            "prefillEmail" => cleaned_email,
        },
    ))
}

#[laravel::auth::page(login)]
pub async fn show(session: Session, Query(query): Query<LoginQuery>) -> laravel::Result<Page> {
    render_login_page(&session, query.org.as_deref(), query.email.as_deref()).await
}

pub async fn show_org(
    session: Session,
    Params(slug): Params<String>,
    Query(query): Query<LoginQuery>,
) -> laravel::Result<Page> {
    render_login_page(&session, Some(&slug), query.email.as_deref()).await
}

pub async fn sso_show() -> laravel::Result<Page> {
    Ok(inertia::render("Auth/SsoLogin", props! {}))
}

pub async fn sso_discover(input: ValidRequest<SsoDiscoverInput>) -> laravel::Result<Redirect> {
    let (form, request) = input.into_parts();
    let raw = form.identifier.trim().to_ascii_lowercase();
    let is_inertia = request.header("x-inertia").is_some();

    let neutral_error = "No SSO configuration was found for this email domain or organization. Sign in with email and password or contact your administrator.";

    let (org, login_hint) = if let Some((_, domain_part)) = raw.split_once('@') {
        let domain = domain_part.trim();
        if domain.is_empty() {
            invalid!(identifier => neutral_error);
        }
        let Some(org_domain) = OrganizationDomain::first_where(
            OrganizationDomain::domain.eq(domain) & OrganizationDomain::verified_at.is_not_null(),
        )
        .await?
        else {
            invalid!(identifier => neutral_error);
        };
        let Some(org) = Organization::first_where(
            Organization::id.eq(org_domain.organization_id) & Organization::disabled_at.is_null(),
        )
        .await?
        else {
            invalid!(identifier => neutral_error);
        };
        (org, Some(raw.clone()))
    } else {
        let Some(org) =
            Organization::first_where(Organization::slug.eq(&raw) & Organization::disabled_at.is_null()).await?
        else {
            invalid!(identifier => neutral_error);
        };
        (org, None)
    };

    let active_oidc = OidcProvider::query()
        .filter(OidcProvider::organization_id.eq(org.id) & OidcProvider::is_active.eq(true))
        .order_by(OidcProvider::name.asc())
        .get()
        .await?;

    let has_ldap = DirectoryConfig::query()
        .filter(DirectoryConfig::organization_id.eq(org.id) & DirectoryConfig::is_active.eq(true))
        .exists()
        .await?;

    if active_oidc.is_empty() && !has_ldap {
        invalid!(identifier => neutral_error);
    }

    if active_oidc.len() == 1 && !has_ldap {
        let provider = &active_oidc[0];
        let mut target = format!("/auth/oidc/{}/redirect", provider.slug);
        if let Some(hint) = login_hint {
            let encoded: String = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("login_hint", &hint)
                .finish();
            target.push('?');
            target.push_str(&encoded);
        }
        return if is_inertia {
            Ok(Redirect::to(target.clone())
                .status(409)
                .with_header("x-inertia-location", target))
        } else {
            Ok(Redirect::to(target))
        };
    }

    let mut target = format!("/login/org/{}", org.slug);
    if let Some(hint) = login_hint {
        let encoded: String = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("email", &hint)
            .finish();
        target.push('?');
        target.push_str(&encoded);
    }

    Ok(Redirect::to(target))
}

pub async fn store(auth: Auth<User>, session: Session, login: ValidRequest<LoginInput>) -> laravel::Result<Redirect> {
    let (form, request) = login.into_parts();
    let raw_identifier = form.email.trim().to_owned();
    let email_lower = raw_identifier.to_ascii_lowercase();
    // Same limit as `Auth::validate`, so a throttled login never tells local accounts from unknown ones.
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", email_lower, request.ip_network());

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

    let scoped_org_id = if let Some(slug) = form.org_slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Organization::first_where(Organization::slug.eq(slug) & Organization::disabled_at.is_null())
            .await?
            .map(|o| o.id)
    } else {
        None
    };

    // Enforce organization SSO when the email domain is verified and sso_enforced = true
    // (break-glass: super-admins and owners of that organization can still sign in locally).
    if let Some((_, domain_part)) = email_lower.split_once('@')
        && !domain_part.is_empty()
        && let Some(enforced_domain) = OrganizationDomain::first_where(
            OrganizationDomain::domain.eq(domain_part)
                & OrganizationDomain::verified_at.is_not_null()
                & OrganizationDomain::sso_enforced.eq(true)
                & OrganizationDomain::organization_id.is_not_in(organization_lifecycle::disabled_ids().await?),
        )
        .await?
    {
        let org_has_oidc = OidcProvider::query()
            .filter(
                OidcProvider::organization_id.eq(enforced_domain.organization_id) & OidcProvider::is_active.eq(true),
            )
            .exists()
            .await?;

        if org_has_oidc {
            let is_break_glass = if let Some(ref candidate) = existing_user {
                candidate.is_super_admin
                    || OrganizationMember::query()
                        .filter(
                            OrganizationMember::organization_id.eq(enforced_domain.organization_id)
                                & OrganizationMember::user_id.eq(candidate.id)
                                & OrganizationMember::role.eq(OrgRole::Owner),
                        )
                        .exists()
                        .await?
            } else {
                false
            };

            if !is_break_glass {
                invalid!(email => "Your organization requires Single Sign-On (SSO). Please use 'Continue with SSO' to sign in.");
            }
        }
    }

    // Enforce system-wide password login policy (super-admins retain break-glass password access).
    let allow_password_login = SystemSetting::find(1)
        .await?
        .map(|s| s.allow_password_login)
        .unwrap_or(true);
    let is_super_admin_break_glass = existing_user.as_ref().is_some_and(|u| u.is_super_admin);

    let mut authenticated_user: Option<User> = None;

    if let Some(ref candidate) = existing_user
        && candidate.auth_source == "local"
        && candidate.password.is_some()
    {
        if !allow_password_login && !is_super_admin_break_glass {
            invalid!(email => "Password sign-in is disabled by your administrator. Please sign in with SSO.");
        }
        let Some(validated) = auth.validate(&candidate.email, &form.password).await? else {
            rate_limit::hit(&key, limit).await?;
            invalid!(email => "These credentials do not match our records.");
        };
        authenticated_user = Some(validated);
    }

    let mut user = if let Some(u) = authenticated_user {
        u
    } else {
        match authenticate_via_directories_scoped(&raw_identifier, form.password.as_str(), scoped_org_id).await? {
            DirectoryAuthOutcome::Authenticated(u) => *u,
            DirectoryAuthOutcome::Suspended(msg) => {
                invalid!(email => msg);
            }
            DirectoryAuthOutcome::NoMatch { .. } => {
                if !allow_password_login && !is_super_admin_break_glass {
                    invalid!(email => "Password sign-in is disabled by your administrator. Please sign in with SSO.");
                }
                rate_limit::hit(&key, limit).await?;
                invalid!(email => "These credentials do not match our records.");
            }
        }
    };

    if user.suspended_at.is_some() {
        invalid!(email => "This account has been suspended.");
    }

    rate_limit::clear(&key).await?;

    sync_active_organization(&mut user).await?;
    auth.login(&user).with_two_factor().remember(form.remember).await?;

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
