use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::json;

use crate::actions::organizations::bootstrap::{ensure_user_has_organization, sync_active_organization};
use crate::http::handlers::saved_filters::{validate_filter_share_target, validate_jql};
use crate::models::{
    AgentAccount, Dashboard, DashboardLayout, DashboardPolicy, DashboardShareScope, FilterShareScope, Organization,
    OrganizationMember, OrganizationPolicy, Project, SavedFilter, SavedFilterPolicy, User, Webhook, WebhookPolicy,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::url_safety::validate_outbound_url;

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreFilterInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(required)]
    pub jql: String,
    pub share_scope: Option<FilterShareScope>,
    pub share_target_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreDashboardInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    pub layout: Option<DashboardLayout>,
    pub share_scope: Option<DashboardShareScope>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreWebhookInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, url, max_length(1000))]
    pub url: String,
    #[validate(required, max_length(255))]
    pub secret: String,
    pub project_id: Option<u64>,
    #[serde(default)]
    pub events: Vec<String>,
}

async fn ensure_non_guest_organization(user: &mut User) -> laravel::Result<Organization> {
    let org = ensure_user_has_organization(user).await?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    if member.is_some_and(|m| m.role.is_guest()) {
        return Err(laravel::abort(403));
    }
    Ok(org)
}

pub async fn me(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    if user.is_agent() {
        let agent = AgentAccount::for_user(&user).await?.or_abort(401)?;
        return Ok(Json(json!({
            "user": user.to_summary(),
            "agent": agent,
            "actor_type": "agent",
            "is_guest": false,
        })));
    }
    let active = sync_active_organization(&mut user).await?;
    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .with(OrganizationMember::organization)
        .get()
        .await?;

    let is_guest = active.as_ref().is_some_and(|ao| {
        memberships
            .iter()
            .find(|m| m.organization_id == ao.id)
            .is_some_and(|m| m.role.is_guest())
    });

    let active_org = active.map(|org| json!({ "id": org.id, "name": org.name, "slug": org.slug }));
    let organizations: Vec<serde_json::Value> = memberships
        .into_iter()
        .map(|m| {
            json!({
                "id": m.organization.id,
                "name": m.organization.name,
                "slug": m.organization.slug,
                "role": m.role,
            })
        })
        .collect();

    Ok(Json(json!({
        "user": user.to_summary(),
        "active_organization": active_org,
        "organizations": organizations,
        "is_guest": is_guest,
    })))
}

pub async fn users_index(
    Authenticated(mut user): Authenticated<User>,
) -> laravel::Result<Json<Vec<serde_json::Value>>> {
    let org = ensure_non_guest_organization(&mut user).await?;
    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .order_by(OrganizationMember::joined_at)
        .get()
        .await?;

    let users = memberships
        .into_iter()
        .map(|m| {
            json!({
                "id": m.user.id,
                "name": m.user.name,
                "email": m.user.email,
                "avatar_url": m.user.avatar_url(),
                "job_title": m.user.job_title,
                "department": m.user.department,
                "role": m.role,
                "is_guest": m.role.is_guest(),
                "joined_at": m.joined_at,
            })
        })
        .collect();

    Ok(Json(users))
}

pub async fn filters_index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Vec<SavedFilter>>> {
    let org = ensure_non_guest_organization(&mut user).await?;
    let all = SavedFilter::query()
        .filter(SavedFilter::organization_id.eq(org.id))
        .order_by(SavedFilter::id.desc())
        .get()
        .await?;
    let mut visible = Vec::new();
    for f in all {
        if user.can(SavedFilterPolicy::view, &f).await? {
            visible.push(f);
        }
    }
    Ok(Json(visible))
}

pub async fn filters_store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ApiStoreFilterInput>,
) -> laravel::Result<Created<SavedFilter>> {
    let org = ensure_non_guest_organization(&mut user).await?;
    validate_jql(&user, org.id, &form.jql).await?;
    let share_scope = form.share_scope.unwrap_or_default();
    let share_target_id = validate_filter_share_target(org.id, share_scope, form.share_target_id).await?;

    let filter = create!(SavedFilter {
        organization_id: org.id,
        owner_id: user.id,
        name: form.name.trim(),
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        jql: form.jql.trim(),
        columns: json!(["key", "summary", "status", "priority", "assignee"]),
        share_scope: share_scope,
        share_target_id: share_target_id,
    })
    .await?;

    Ok(Created(filter))
}

pub async fn dashboards_index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Vec<Dashboard>>> {
    let org = ensure_non_guest_organization(&mut user).await?;
    let all = Dashboard::query()
        .filter(Dashboard::organization_id.eq(org.id))
        .order_by(Dashboard::id.desc())
        .get()
        .await?;
    let mut visible = Vec::new();
    for d in all {
        if user.can(DashboardPolicy::view, &d).await? {
            visible.push(d);
        }
    }
    Ok(Json(visible))
}

pub async fn dashboards_store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ApiStoreDashboardInput>,
) -> laravel::Result<Created<Dashboard>> {
    let org = ensure_non_guest_organization(&mut user).await?;
    let dash = create!(Dashboard {
        organization_id: org.id,
        owner_id: user.id,
        name: form.name.trim(),
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        layout: form.layout.unwrap_or(DashboardLayout::Col2),
        share_scope: form.share_scope.unwrap_or(DashboardShareScope::Private),
        is_favorite: false,
    })
    .await?;

    Ok(Created(dash))
}

pub async fn webhooks_index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Vec<Webhook>>> {
    let org = ensure_non_guest_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let hooks = Webhook::query()
        .filter(Webhook::organization_id.eq(org.id))
        .order_by(Webhook::id.desc())
        .get()
        .await?;
    Ok(Json(hooks))
}

pub async fn webhooks_store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ApiStoreWebhookInput>,
) -> laravel::Result<Created<Webhook>> {
    let org = ensure_non_guest_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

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
        is_active: true,
        created_by: user.id,
    })
    .await?;

    let _ = AuditLogger::record(
        org.id,
        Some(user.id),
        "webhooks",
        "webhook.created_api",
        Some("Webhook"),
        Some(hook.id),
        format!("Created webhook '{}' via API", hook.name),
        json!({}),
        None,
    )
    .await;

    Ok(Created(hook))
}

pub async fn webhooks_destroy(
    Authenticated(user): Authenticated<User>,
    webhook: Webhook,
) -> laravel::Result<Json<serde_json::Value>> {
    let caller_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(webhook.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    if caller_member.is_some_and(|m| m.role.is_guest()) {
        return Err(laravel::abort(403));
    }
    user.authorize(WebhookPolicy::manage, &webhook).await?;
    let org_id = webhook.organization_id;
    let id = webhook.id;
    let name = webhook.name.clone();
    webhook.delete().await?;

    let _ = AuditLogger::record(
        org_id,
        Some(user.id),
        "webhooks",
        "webhook.deleted_api",
        Some("Webhook"),
        Some(id),
        format!("Deleted webhook '{name}' via API"),
        json!({}),
        None,
    )
    .await;

    Ok(Json(json!({ "deleted": true, "id": id })))
}
