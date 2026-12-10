use std::collections::HashMap;

use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationPolicy, Project, User, Webhook, WebhookDelivery, WebhookPolicy};
use crate::services::audit_logger::AuditLogger;
use crate::services::url_safety::validate_outbound_url;

#[derive(Serialize)]
pub struct WebhookDto {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub name: String,
    pub url: String,
    pub events: Value,
    pub is_active: bool,
    pub created_at: laravel::time::Timestamp,
    pub deliveries: Vec<WebhookDelivery>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWebhookInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, url, max_length(1000))]
    pub url: String,
    #[validate(required, max_length(255))]
    pub secret: String,
    pub project_id: Option<u64>,
    #[serde(default)]
    pub events: Vec<String>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateWebhookInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(required, url, max_length(1000))]
    pub url: Sometimes<String>,
    pub secret: Sometimes<String>,
    pub events: Sometimes<Vec<String>>,
    pub is_active: Sometimes<bool>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let hooks = Webhook::query()
        .filter(Webhook::organization_id.eq(org.id))
        .order_by(Webhook::id.desc())
        .get()
        .await?;

    let hook_ids: Vec<u64> = hooks.iter().map(|h| h.id).collect();
    let mut deliveries_map: HashMap<u64, Vec<WebhookDelivery>> = HashMap::new();
    if !hook_ids.is_empty() {
        let deliveries = WebhookDelivery::query()
            .filter(WebhookDelivery::webhook_id.is_in(hook_ids))
            .order_by(WebhookDelivery::id.desc())
            .limit(200)
            .get()
            .await?;
        for d in deliveries {
            let list = deliveries_map.entry(d.webhook_id).or_default();
            if list.len() < 15 {
                list.push(d);
            }
        }
    }

    let dtos: Vec<WebhookDto> = hooks
        .into_iter()
        .map(|h| WebhookDto {
            deliveries: deliveries_map.remove(&h.id).unwrap_or_default(),
            id: h.id,
            organization_id: h.organization_id,
            project_id: h.project_id,
            name: h.name,
            url: h.url,
            events: h.events,
            is_active: h.is_active,
            created_at: h.created_at,
        })
        .collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dtos).into_response());
    }

    let projects = Project::query()
        .filter(Project::organization_id.eq(org.id) & Project::archived_at.is_null())
        .order_by(Project::name)
        .get()
        .await?;

    Ok(inertia::render(
        "Admin/Webhooks",
        props! {
            "organization" => org,
            "webhooks" => dtos,
            "projects" => projects,
        },
    )
    .into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreWebhookInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    if let Err(msg) = validate_outbound_url(&form.url) {
        invalid!(url => msg);
    }

    let project_id = if let Some(pid) = form.project_id {
        let p = Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(org.id))
            .await?
            .or_abort(422)?;
        Some(p.id)
    } else {
        None
    };

    let events = if form.events.is_empty() {
        vec!["issue.created".to_owned(), "issue.updated".to_owned()]
    } else {
        form.events
    };

    let hook = create!(Webhook {
        organization_id: org.id,
        project_id,
        name: form.name.trim(),
        url: form.url.trim(),
        secret: form.secret.trim(),
        events: json!(events),
        is_active: form.is_active.unwrap_or(true),
        created_by: user.id,
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "webhooks",
        "webhook.created",
        Some("Webhook"),
        Some(hook.id),
        format!("Created outbound webhook '{}' ({})", hook.name, hook.url),
        json!({ "events": hook.events }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(hook).into_response());
    }

    inertia::flash("toast", format!("Webhook '{}' created.", hook.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut webhook: Webhook,
    input: ValidRequest<UpdateWebhookInput>,
) -> laravel::Result<Response> {
    user.authorize(WebhookPolicy::manage, &webhook).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(name) = form.name {
        update!(webhook { name: name.trim() }).await?;
    }
    if let Sometimes::Present(url) = form.url {
        if let Err(msg) = validate_outbound_url(&url) {
            invalid!(url => msg);
        }
        update!(webhook { url: url.trim() }).await?;
    }
    if let Sometimes::Present(secret) = form.secret
        && !secret.trim().is_empty()
    {
        update!(webhook { secret: secret.trim() }).await?;
    }
    if let Sometimes::Present(events) = form.events {
        update!(webhook { events: json!(events) }).await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(webhook { is_active: active }).await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        webhook.organization_id,
        user.id,
        "webhooks",
        "webhook.updated",
        Some("Webhook"),
        Some(webhook.id),
        format!("Updated outbound webhook '{}'", webhook.name),
        json!({ "is_active": webhook.is_active }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(webhook).into_response());
    }

    inertia::flash("toast", format!("Webhook '{}' updated.", webhook.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    webhook: Webhook,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(WebhookPolicy::manage, &webhook).await?;
    let org_id = webhook.organization_id;
    let id = webhook.id;
    let name = webhook.name.clone();
    webhook.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "webhooks",
        "webhook.deleted",
        Some("Webhook"),
        Some(id),
        format!("Deleted outbound webhook '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Webhook '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}
