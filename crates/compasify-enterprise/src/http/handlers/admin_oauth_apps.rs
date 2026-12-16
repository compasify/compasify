use integration_sdk::{OAUTH_SCOPES, generate_random_urlsafe_token, hash_secret_sha256};
use laravel::db::Json as DbJson;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::handlers::dev_integrations::oauth_app_to_dto;
use crate::models::{OauthApp, OauthAppPolicy, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreOauthAppInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    #[serde(default)]
    pub allowed_scopes: Vec<String>,
    pub is_confidential: Option<bool>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateOauthAppInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub redirect_uris: Sometimes<Vec<String>>,
    pub allowed_scopes: Sometimes<Vec<String>>,
    pub is_confidential: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
}

fn normalize_redirect_uris(raw: Vec<String>) -> laravel::Result<Vec<String>> {
    let cleaned: Vec<String> = raw
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned.is_empty() {
        invalid!(redirect_uris => "At least one redirect URI is required.");
    }
    for uri in &cleaned {
        let Ok(parsed) = url::Url::parse(uri) else {
            invalid!(redirect_uris => format!("Invalid redirect URI: '{uri}'"));
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            invalid!(redirect_uris => "Redirect URIs must use http or https.");
        }
    }
    Ok(cleaned)
}

fn normalize_allowed_scopes(raw: Vec<String>) -> laravel::Result<Vec<String>> {
    let scopes: Vec<String> = if raw.is_empty() {
        vec![
            "read:user".to_owned(),
            "read:projects".to_owned(),
            "read:issues".to_owned(),
        ]
    } else {
        raw.into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    };
    for s in &scopes {
        if !OAUTH_SCOPES.contains(&s.as_str()) {
            invalid!(allowed_scopes => format!("Unsupported OAuth scope '{s}'."));
        }
    }
    Ok(scopes)
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreOauthAppInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let redirect_uris = normalize_redirect_uris(form.redirect_uris)?;
    let allowed_scopes = normalize_allowed_scopes(form.allowed_scopes)?;
    let is_confidential = form.is_confidential.unwrap_or(true);

    let client_id = format!("jc_app_{}", generate_random_urlsafe_token(16));
    let client_secret = if is_confidential {
        Some(format!("jc_sec_{}", generate_random_urlsafe_token(32)))
    } else {
        None
    };
    let client_secret_hash = client_secret.as_deref().map(hash_secret_sha256).unwrap_or_default();

    let app = create!(OauthApp {
        organization_id: org.id,
        created_by: user.id,
        name: form.name.trim(),
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        client_id: &client_id,
        client_secret_hash: &client_secret_hash,
        redirect_uris: DbJson(redirect_uris),
        allowed_scopes: DbJson(allowed_scopes),
        is_confidential,
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "oauth",
        "oauth_app.created",
        Some("OauthApp"),
        Some(app.id),
        format!("Created OAuth 3LO app '{}'", app.name),
        json!({ "client_id": app.client_id, "is_confidential": app.is_confidential }),
    )
    .await;

    let dto = oauth_app_to_dto(&app);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "app": dto,
            "client_secret": client_secret,
        }))
        .into_response());
    }

    if let Some(sec) = client_secret {
        inertia::flash("new_oauth_client_secret", sec)?;
    }
    inertia::flash("toast", format!("OAuth app '{}' created.", app.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut oauth_app: OauthApp,
    input: ValidRequest<UpdateOauthAppInput>,
) -> laravel::Result<Response> {
    user.authorize(OauthAppPolicy::manage, &oauth_app).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(name) = form.name
        && !name.trim().is_empty()
    {
        update!(oauth_app { name: name.trim() }).await?;
    }
    if let Sometimes::Present(desc) = form.description {
        update!(oauth_app {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(uris) = form.redirect_uris {
        let normalized = normalize_redirect_uris(uris)?;
        update!(oauth_app {
            redirect_uris: DbJson(normalized),
        })
        .await?;
    }
    if let Sometimes::Present(scopes) = form.allowed_scopes {
        let normalized = normalize_allowed_scopes(scopes)?;
        update!(oauth_app {
            allowed_scopes: DbJson(normalized),
        })
        .await?;
    }
    if let Sometimes::Present(conf) = form.is_confidential {
        update!(oauth_app { is_confidential: conf }).await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(oauth_app { is_active: active }).await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        oauth_app.organization_id,
        user.id,
        "oauth",
        "oauth_app.updated",
        Some("OauthApp"),
        Some(oauth_app.id),
        format!("Updated OAuth 3LO app '{}'", oauth_app.name),
        json!({ "is_active": oauth_app.is_active }),
    )
    .await;

    let dto = oauth_app_to_dto(&oauth_app);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", format!("OAuth app '{}' updated.", oauth_app.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    oauth_app: OauthApp,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(OauthAppPolicy::manage, &oauth_app).await?;
    let org_id = oauth_app.organization_id;
    let id = oauth_app.id;
    let name = oauth_app.name.clone();
    oauth_app.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "oauth",
        "oauth_app.deleted",
        Some("OauthApp"),
        Some(id),
        format!("Deleted OAuth 3LO app '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("OAuth app '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}
