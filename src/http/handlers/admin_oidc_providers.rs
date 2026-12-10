use integration_sdk::SsrfPolicy;
use laravel::db::Json as DbJson;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::handlers::dev_integrations::oidc_provider_to_dto;
use crate::models::{OidcProvider, OidcProviderPolicy, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::oidc;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreOidcProviderInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, max_length(64), alpha_dash)]
    pub slug: String,
    pub provider_preset: Option<String>,
    #[validate(required, max_length(500))]
    pub issuer_url: String,
    #[validate(required, max_length(500))]
    pub discovery_url: String,
    #[validate(required, max_length(255))]
    pub client_id: String,
    pub client_secret: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: Option<bool>,
    #[serde(default)]
    pub ssrf_allowlist: Vec<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    pub group_claim: Option<String>,
    #[serde(default)]
    pub group_mapping: Value,
    pub auto_provision: Option<bool>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateOidcProviderInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    pub provider_preset: Sometimes<String>,
    #[validate(max_length(500))]
    pub issuer_url: Sometimes<String>,
    #[validate(max_length(500))]
    pub discovery_url: Sometimes<String>,
    #[validate(max_length(255))]
    pub client_id: Sometimes<String>,
    pub client_secret: Sometimes<Option<String>>,
    pub custom_ca_pem: Sometimes<Option<String>>,
    pub allow_insecure_tls: Sometimes<bool>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
    pub scopes: Sometimes<Vec<String>>,
    pub group_claim: Sometimes<String>,
    pub group_mapping: Sometimes<Value>,
    pub auto_provision: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
}

fn validate_oidc_urls(issuer_url: &str, discovery_url: &str, allowlist: &[String]) -> laravel::Result<()> {
    let policy = SsrfPolicy::new(allowlist.to_vec());
    if let Err(err) = policy.validate_http_url(issuer_url) {
        invalid!(issuer_url => err.to_string());
    }
    if let Err(err) = policy.validate_http_url(discovery_url) {
        invalid!(discovery_url => err.to_string());
    }
    Ok(())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreOidcProviderInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let slug = form.slug.trim().to_ascii_lowercase();
    if OidcProvider::query()
        .filter(OidcProvider::slug.eq(&slug))
        .exists()
        .await?
    {
        invalid!(slug => "This OIDC provider slug is already taken.");
    }

    let allowlist: Vec<String> = form
        .ssrf_allowlist
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    validate_oidc_urls(form.issuer_url.trim(), form.discovery_url.trim(), &allowlist)?;

    let secret_ciphertext = form
        .client_secret
        .as_deref()
        .map(|s| oidc::encrypt_client_secret(org.id, s))
        .transpose()
        .map_err(|err| laravel::Error::msg(err.to_string()))?
        .flatten();

    let scopes = if form.scopes.is_empty() {
        vec![
            "openid".to_owned(),
            "profile".to_owned(),
            "email".to_owned(),
            "groups".to_owned(),
        ]
    } else {
        form.scopes
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    };

    let provider = create!(OidcProvider {
        organization_id: org.id,
        name: form.name.trim(),
        slug: &slug,
        provider_preset: form.provider_preset.as_deref().unwrap_or("generic"),
        issuer_url: form.issuer_url.trim(),
        discovery_url: form.discovery_url.trim(),
        client_id: form.client_id.trim(),
        client_secret_ciphertext: secret_ciphertext.as_deref(),
        custom_ca_pem: form.custom_ca_pem.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        allow_insecure_tls: form.allow_insecure_tls.unwrap_or(false),
        ssrf_allowlist: DbJson(allowlist),
        scopes: DbJson(scopes),
        group_claim: form
            .group_claim
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("groups"),
        group_mapping: if form.group_mapping.is_object() {
            form.group_mapping
        } else {
            json!({})
        },
        auto_provision: form.auto_provision.unwrap_or(true),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "oidc",
        "oidc_provider.created",
        Some("OidcProvider"),
        Some(provider.id),
        format!("Created OIDC provider '{}' ({})", provider.name, provider.slug),
        json!({ "slug": provider.slug, "preset": provider.provider_preset }),
    )
    .await;

    let dto = oidc_provider_to_dto(&provider);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", format!("OIDC provider '{}' created.", provider.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut provider: OidcProvider,
    input: ValidRequest<UpdateOidcProviderInput>,
) -> laravel::Result<Response> {
    user.authorize(OidcProviderPolicy::manage, &provider).await?;
    let (form, request) = input.into_parts();

    let next_allowlist = match form.ssrf_allowlist {
        Sometimes::Present(list) => list
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        Sometimes::Missing => provider.ssrf_allowlist.0.clone(),
    };
    let next_issuer = match &form.issuer_url {
        Sometimes::Present(u) => u.trim().to_owned(),
        Sometimes::Missing => provider.issuer_url.clone(),
    };
    let next_discovery = match &form.discovery_url {
        Sometimes::Present(u) => u.trim().to_owned(),
        Sometimes::Missing => provider.discovery_url.clone(),
    };
    validate_oidc_urls(&next_issuer, &next_discovery, &next_allowlist)?;

    update!(provider {
        issuer_url: &next_issuer,
        discovery_url: &next_discovery,
        ssrf_allowlist: DbJson(next_allowlist),
    })
    .await?;

    if let Sometimes::Present(name) = form.name
        && !name.trim().is_empty()
    {
        update!(provider { name: name.trim() }).await?;
    }
    if let Sometimes::Present(preset) = form.provider_preset {
        update!(provider {
            provider_preset: preset.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(client_id) = form.client_id {
        update!(provider {
            client_id: client_id.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(secret_opt) = form.client_secret {
        let encrypted = match secret_opt.as_deref().filter(|s| !s.is_empty()) {
            Some(sec) => oidc::encrypt_client_secret(provider.organization_id, sec)
                .map_err(|err| laravel::Error::msg(err.to_string()))?,
            None => None,
        };
        update!(provider {
            client_secret_ciphertext: encrypted.as_deref(),
        })
        .await?;
    }
    if let Sometimes::Present(pem) = form.custom_ca_pem {
        update!(provider {
            custom_ca_pem: pem.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(insecure) = form.allow_insecure_tls {
        update!(provider {
            allow_insecure_tls: insecure,
        })
        .await?;
    }
    if let Sometimes::Present(scopes) = form.scopes
        && !scopes.is_empty()
    {
        let cleaned: Vec<String> = scopes
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        update!(provider {
            scopes: DbJson(cleaned),
        })
        .await?;
    }
    if let Sometimes::Present(gc) = form.group_claim {
        update!(provider { group_claim: gc.trim() }).await?;
    }
    if let Sometimes::Present(gm) = form.group_mapping
        && gm.is_object()
    {
        update!(provider { group_mapping: gm }).await?;
    }
    if let Sometimes::Present(ap) = form.auto_provision {
        update!(provider { auto_provision: ap }).await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(provider { is_active: active }).await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        provider.organization_id,
        user.id,
        "oidc",
        "oidc_provider.updated",
        Some("OidcProvider"),
        Some(provider.id),
        format!("Updated OIDC provider '{}'", provider.name),
        json!({ "is_active": provider.is_active }),
    )
    .await;

    let dto = oidc_provider_to_dto(&provider);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", format!("OIDC provider '{}' updated.", provider.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    provider: OidcProvider,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(OidcProviderPolicy::manage, &provider).await?;
    let org_id = provider.organization_id;
    let id = provider.id;
    let name = provider.name.clone();
    provider.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "oidc",
        "oidc_provider.deleted",
        Some("OidcProvider"),
        Some(id),
        format!("Deleted OIDC provider '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("OIDC provider '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}

pub async fn test_discovery(
    Authenticated(user): Authenticated<User>,
    provider: OidcProvider,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(OidcProviderPolicy::manage, &provider).await?;
    let payload = match oidc::fetch_discovery(&provider).await {
        Ok(doc) => {
            let jwks_ok = oidc::fetch_jwks(&provider, &doc.jwks_uri).await.map(|j| j.keys.len());
            match jwks_ok {
                Ok(key_count) => json!({
                    "ok": true,
                    "issuer": doc.issuer,
                    "authorization_endpoint": doc.authorization_endpoint,
                    "token_endpoint": doc.token_endpoint,
                    "jwks_uri": doc.jwks_uri,
                    "userinfo_endpoint": doc.userinfo_endpoint,
                    "discovery": doc,
                    "jwks_key_count": key_count,
                    "error": null,
                }),
                Err(err) => json!({
                    "ok": false,
                    "issuer": doc.issuer,
                    "authorization_endpoint": doc.authorization_endpoint,
                    "token_endpoint": doc.token_endpoint,
                    "jwks_uri": doc.jwks_uri,
                    "userinfo_endpoint": doc.userinfo_endpoint,
                    "discovery": doc,
                    "jwks_key_count": 0,
                    "error": err.to_string(),
                }),
            }
        }
        Err(err) => json!({
            "ok": false,
            "issuer": null,
            "authorization_endpoint": null,
            "token_endpoint": null,
            "jwks_uri": null,
            "userinfo_endpoint": null,
            "discovery": null,
            "jwks_key_count": 0,
            "error": err.to_string(),
        }),
    };

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    inertia::flash(
        "toast",
        if payload["ok"] == true {
            "OIDC discovery and JWKS verified."
        } else {
            "OIDC discovery verification failed."
        },
    )?;
    Ok(Redirect::back().into_response())
}
