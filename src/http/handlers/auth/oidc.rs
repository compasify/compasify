use integration_sdk::{constant_time_eq, generate_pkce_s256_pair, generate_random_urlsafe_token};
use laravel::auth::Auth;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::actions::directory::sync::{ensure_org_membership, reconcile_user_mapped_groups};
use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::http::handlers::auth::{login, sessions};
use crate::http::handlers::your_work;
use crate::models::{ExternalIdentity, OidcProvider, OrgRole, OrganizationMember, User};
use crate::services::{oidc, two_factor};
use compasify_core::services::organization_lifecycle;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct OidcPendingSession {
    state: String,
    nonce: String,
    code_verifier: String,
}

#[laravel::query]
pub struct OidcRedirectQuery {
    pub login_hint: Option<String>,
}

#[laravel::query]
pub struct OidcCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub async fn redirect(
    Params(slug): Params<String>,
    Query(query): Query<OidcRedirectQuery>,
    session: Session,
) -> laravel::Result<Response> {
    let provider = OidcProvider::first_where(OidcProvider::slug.eq(&slug) & OidcProvider::is_active.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(provider.organization_id).await?;

    let discovery = match oidc::fetch_discovery(&provider).await {
        Ok(doc) => doc,
        Err(err) => {
            tracing::warn!(oidc_slug = %provider.slug, error = %err, "OIDC discovery failed during redirect");
            return Ok(redirect!(login::show)
                .with(
                    "status",
                    format!("OIDC provider '{}' is currently unavailable.", provider.name),
                )
                .into_response());
        }
    };

    let state = generate_random_urlsafe_token(24);
    let nonce = generate_random_urlsafe_token(24);
    let (code_verifier, code_challenge) = generate_pkce_s256_pair();

    session.put(
        &format!("oidc_auth.{}", provider.slug),
        OidcPendingSession {
            state: state.clone(),
            nonce: nonce.clone(),
            code_verifier,
        },
    );

    let redirect_uri = route!(callback, &provider.slug)?;
    let scope_str = if provider.scopes.0.is_empty() {
        "openid profile email".to_owned()
    } else {
        provider.scopes.0.join(" ")
    };

    let mut auth_url = url::Url::parse(&discovery.authorization_endpoint)
        .map_err(|err| laravel::Error::msg(format!("invalid OIDC authorization_endpoint: {err}")))?;
    {
        let mut pairs = auth_url.query_pairs_mut();
        pairs
            .append_pair("response_type", "code")
            .append_pair("client_id", &provider.client_id)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("scope", &scope_str)
            .append_pair("state", &state)
            .append_pair("nonce", &nonce)
            .append_pair("code_challenge", &code_challenge)
            .append_pair("code_challenge_method", "S256");

        if let Some(hint) = query
            .login_hint
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty() && h.len() <= 255 && !h.chars().any(char::is_control))
        {
            pairs.append_pair("login_hint", hint);
        }
    }

    Ok(Redirect::to(auth_url.to_string()).into_response())
}

pub async fn callback(
    Params(slug): Params<String>,
    Query(query): Query<OidcCallbackQuery>,
    auth: Auth<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Redirect> {
    let provider = OidcProvider::first_where(OidcProvider::slug.eq(&slug) & OidcProvider::is_active.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(provider.organization_id).await?;

    if let Some(err_code) = query.error.as_deref() {
        let msg = query
            .error_description
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(err_code);
        return Ok(redirect!(login::show).with("status", format!("OIDC sign-in failed: {msg}")));
    }

    let pending: OidcPendingSession = session.pull(&format!("oidc_auth.{}", provider.slug)).or_abort(403)?;

    let incoming_state = query.state.as_deref().unwrap_or("");
    laravel::abort_unless(
        !incoming_state.is_empty() && constant_time_eq(pending.state.as_bytes(), incoming_state.as_bytes()),
        403,
    )?;

    let code = query
        .code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_abort(400)?;
    let redirect_uri = route!(callback, &provider.slug)?;

    let discovery = match oidc::fetch_discovery(&provider).await {
        Ok(doc) => doc,
        Err(err) => {
            tracing::warn!(oidc_slug = %provider.slug, error = %err, "OIDC discovery failed during callback");
            return Ok(redirect!(login::show).with("status", "OIDC discovery failed during sign-in."));
        }
    };

    let token_resp = match oidc::exchange_authorization_code(
        &provider,
        &discovery.token_endpoint,
        code,
        &redirect_uri,
        &pending.code_verifier,
    )
    .await
    {
        Ok(resp) => resp,
        Err(err) => {
            tracing::warn!(oidc_slug = %provider.slug, error = %err, "OIDC token exchange failed");
            return Ok(redirect!(login::show).with("status", "OIDC token exchange failed."));
        }
    };

    let Some(id_token) = token_resp.id_token.as_deref().filter(|s| !s.trim().is_empty()) else {
        return Ok(redirect!(login::show).with("status", "OIDC provider did not return an ID token."));
    };

    let jwks = match oidc::fetch_jwks(&provider, &discovery.jwks_uri).await {
        Ok(set) => set,
        Err(err) => {
            tracing::warn!(oidc_slug = %provider.slug, error = %err, "OIDC JWKS fetch failed");
            return Ok(redirect!(login::show).with("status", "Failed to verify OIDC signing keys."));
        }
    };

    let mut verified = match oidc::verify_id_token_with_context(
        id_token,
        &jwks,
        &discovery.issuer,
        &provider.client_id,
        &pending.nonce,
        &provider.group_claim,
        Some(&provider.provider_preset),
        Some(&provider.issuer_url),
    ) {
        Ok(id) => id,
        Err(err) => {
            tracing::warn!(oidc_slug = %provider.slug, error = %err, "OIDC ID token verification failed");
            return Ok(redirect!(login::show).with("status", "OIDC ID token verification failed."));
        }
    };

    if let (Some(userinfo_url), Some(access_token)) = (
        discovery.userinfo_endpoint.as_deref(),
        token_resp.access_token.as_deref(),
    ) && (verified.email.is_none() || verified.groups.is_empty())
        && let Ok(ui) = oidc::fetch_userinfo(&provider, userinfo_url, access_token).await
    {
        let ui_sub = ui.get("sub").and_then(Value::as_str).map(str::trim);
        if ui_sub.is_none_or(|s| s == verified.sub) {
            if verified.email.is_none()
                && let Some(e) = ui
                    .get("email")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                && !e.is_empty()
            {
                verified.email = Some(e);
                verified.email_verified = ui
                    .get("email_verified")
                    .and_then(Value::as_bool)
                    .unwrap_or(verified.email_verified);
            }
            if verified.name.is_none() {
                verified.name = ui
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
            }
            if verified.groups.is_empty() {
                verified.groups = oidc::extract_groups_from_claims(&ui, &provider.group_claim);
            }
        }
    }

    let provider_key = format!("oidc:{}", provider.slug);
    let now = laravel::now();

    let mut user = if let Some(mut ei) = ExternalIdentity::first_where(
        ExternalIdentity::provider_type.eq("oidc")
            & ExternalIdentity::provider_key.eq(&provider_key)
            & ExternalIdentity::external_subject.eq(&verified.sub),
    )
    .await?
    {
        let Some(mut existing) = User::find(ei.user_id).await? else {
            return Ok(redirect!(login::show).with("status", "Linked user account could not be found."));
        };
        if existing.auth_source == "local" && existing.is_super_admin {
            return Ok(redirect!(login::show).with(
                "status",
                "OIDC login cannot access a local break-glass super-admin account.",
            ));
        }
        if existing.suspended_at.is_some() || ei.suspended_by_directory {
            return Ok(redirect!(login::show).with("status", "This account has been suspended."));
        }
        if let Some(ref name) = verified.name {
            update!(existing { name: name.as_str() }).await?;
        }
        update!(ei {
            raw_attributes: verified.raw_claims.clone(),
            last_synced_at: Some(now),
        })
        .await?;
        ensure_org_membership(provider.organization_id, existing.id).await?;
        existing
    } else {
        if !verified.email_verified {
            return Ok(redirect!(login::show).with(
                "status",
                "OIDC sign-in requires a verified email address before linking your account.",
            ));
        }
        let Some(ref email_lower) = verified.email else {
            return Ok(redirect!(login::show).with("status", "OIDC provider did not supply an email address."));
        };

        if let Some(mut existing) = User::first_where(User::email.eq(email_lower)).await? {
            if existing.auth_source == "local" && existing.is_super_admin {
                return Ok(redirect!(login::show).with(
                    "status",
                    "OIDC login cannot link to a local break-glass super-admin account.",
                ));
            }
            if existing.suspended_at.is_some() {
                return Ok(redirect!(login::show).with("status", "This account has been suspended."));
            }
            if existing.email_verified_at.is_none() {
                update!(existing {
                    email_verified_at: Some(now.clone()),
                })
                .await?;
            }
            create!(ExternalIdentity {
                organization_id: provider.organization_id,
                user_id: existing.id,
                provider_type: "oidc",
                provider_key: &provider_key,
                external_subject: &verified.sub,
                external_username: Some(email_lower.as_str()),
                raw_attributes: verified.raw_claims.clone(),
                suspended_by_directory: false,
                last_synced_at: Some(now.clone()),
            })
            .await?;
            ensure_org_membership(provider.organization_id, existing.id).await?;
            existing
        } else {
            if !provider.auto_provision {
                return Ok(
                    redirect!(login::show).with("status", "Your account is not provisioned for this organization.")
                );
            }

            let display_name = verified.name.clone().unwrap_or_else(|| email_lower.clone());

            let created = create!(User {
                name: &display_name,
                email: email_lower.as_str(),
                email_verified_at: Some(now.clone()),
                timezone: "UTC",
                locale: "en",
                theme: "system",
                auth_source: "oidc",
                is_super_admin: false,
                active_organization_id: Some(provider.organization_id),
            })
            .await?;

            create!(OrganizationMember {
                organization_id: provider.organization_id,
                user_id: created.id,
                role: OrgRole::Member,
                joined_at: now.clone(),
            })
            .await?;

            create!(ExternalIdentity {
                organization_id: provider.organization_id,
                user_id: created.id,
                provider_type: "oidc",
                provider_key: &provider_key,
                external_subject: &verified.sub,
                external_username: Some(email_lower.as_str()),
                raw_attributes: verified.raw_claims.clone(),
                suspended_by_directory: false,
                last_synced_at: Some(now),
            })
            .await?;

            created
        }
    };

    reconcile_user_mapped_groups(
        provider.organization_id,
        user.id,
        &verified.groups,
        &provider.group_mapping,
    )
    .await?;

    sync_active_organization(&mut user).await?;
    auth.login(&user).with_two_factor().remember(true).await?;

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
