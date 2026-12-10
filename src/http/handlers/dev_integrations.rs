use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest};
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{DevIntegration, DevIntegrationPolicy, DevProvider, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[derive(Serialize)]
pub struct DevIntegrationDto {
    pub id: u64,
    pub organization_id: u64,
    pub provider: DevProvider,
    pub name: String,
    pub repo_filter: Option<String>,
    pub smart_transitions_enabled: bool,
    pub is_active: bool,
    pub webhook_url: String,
    pub has_api_token: bool,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDevIntegrationInput {
    pub provider: DevProvider,
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(255))]
    pub webhook_secret: String,
    pub api_token: Option<String>,
    pub repo_filter: Option<String>,
    pub smart_transitions_enabled: Option<bool>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDevIntegrationInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    pub webhook_secret: Sometimes<String>,
    pub api_token: Sometimes<Option<String>>,
    pub repo_filter: Sometimes<Option<String>>,
    pub smart_transitions_enabled: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
}

fn to_dto(i: DevIntegration) -> DevIntegrationDto {
    let cfg = laravel::config();
    let base = cfg.app.url.trim_end_matches('/');
    let path_provider = match i.provider {
        DevProvider::Github => "github",
        DevProvider::Gitlab => "gitlab",
    };
    DevIntegrationDto {
        id: i.id,
        organization_id: i.organization_id,
        provider: i.provider,
        name: i.name,
        repo_filter: i.repo_filter,
        smart_transitions_enabled: i.smart_transitions_enabled,
        is_active: i.is_active,
        webhook_url: format!("{base}/webhooks/{path_provider}/{}", i.id),
        has_api_token: i.api_token.is_some(),
        created_at: i.created_at,
        updated_at: i.updated_at,
    }
}

pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let items = DevIntegration::query()
        .filter(DevIntegration::organization_id.eq(org.id))
        .order_by(DevIntegration::id.desc())
        .get()
        .await?;
    let dtos: Vec<DevIntegrationDto> = items.into_iter().map(to_dto).collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dtos).into_response());
    }

    Ok(inertia::render(
        "Admin/Integrations",
        props! {
            "organization" => org,
            "integrations" => dtos,
        },
    )
    .into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreDevIntegrationInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let integration = create!(DevIntegration {
        organization_id: org.id,
        provider: form.provider,
        name: form.name.trim(),
        webhook_secret: form.webhook_secret.trim(),
        api_token: form.api_token.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        repo_filter: form.repo_filter.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        smart_transitions_enabled: form.smart_transitions_enabled.unwrap_or(true),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "integrations",
        "dev_integration.created",
        Some("DevIntegration"),
        Some(integration.id),
        format!("Created {:?} integration '{}'", integration.provider, integration.name),
        json!({ "repo_filter": integration.repo_filter }),
    )
    .await;

    let dto = to_dto(integration);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", format!("Integration '{}' created.", dto.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut integration: DevIntegration,
    input: ValidRequest<UpdateDevIntegrationInput>,
) -> laravel::Result<Response> {
    user.authorize(DevIntegrationPolicy::manage, &integration).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(name) = form.name {
        update!(integration { name: name.trim() }).await?;
    }
    if let Sometimes::Present(secret) = form.webhook_secret
        && !secret.trim().is_empty()
    {
        update!(integration {
            webhook_secret: secret.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(token) = form.api_token {
        update!(integration {
            api_token: token.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(rf) = form.repo_filter {
        update!(integration {
            repo_filter: rf.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(smart) = form.smart_transitions_enabled {
        update!(integration {
            smart_transitions_enabled: smart,
        })
        .await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(integration { is_active: active }).await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        integration.organization_id,
        user.id,
        "integrations",
        "dev_integration.updated",
        Some("DevIntegration"),
        Some(integration.id),
        format!("Updated integration '{}'", integration.name),
        json!({ "is_active": integration.is_active, "smart_transitions_enabled": integration.smart_transitions_enabled }),
    )
    .await;

    let dto = to_dto(integration);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", format!("Integration '{}' updated.", dto.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    integration: DevIntegration,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DevIntegrationPolicy::manage, &integration).await?;
    let org_id = integration.organization_id;
    let id = integration.id;
    let name = integration.name.clone();
    integration.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "integrations",
        "dev_integration.deleted",
        Some("DevIntegration"),
        Some(id),
        format!("Deleted integration '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Integration '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}
