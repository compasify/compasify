use laravel::inertia::{self, props};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{AuditLog, OrganizationPolicy, User, UserSummary};
use crate::support::provenance::ActorType;

#[laravel::query]
pub struct AuditLogQuery {
    pub category: Option<String>,
    pub q: Option<String>,
    pub actor_id: Option<u64>,
    #[default = 1]
    #[validate(min_value(1))]
    pub page: u64,
    #[default = 25]
    #[validate(min_value(1), max_value(100))]
    pub per_page: u64,
}

#[derive(Serialize)]
pub struct AuditLogDto {
    pub id: u64,
    pub organization_id: u64,
    pub actor_id: Option<u64>,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub actor: Option<UserSummary>,
    pub category: String,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub summary: String,
    pub diff: serde_json::Value,
    pub ip_address: Option<String>,
    pub created_at: laravel::time::Timestamp,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(filters): Query<AuditLogQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let mut q = AuditLog::query()
        .filter(AuditLog::organization_id.eq(org.id))
        .with(AuditLog::actor)
        .order_by(AuditLog::id.desc());

    if let Some(ref cat) = filters.category
        && !cat.trim().is_empty()
        && cat.trim() != "all"
    {
        q = q.filter(AuditLog::category.eq(cat.trim()));
    }

    if let Some(aid) = filters.actor_id {
        q = q.filter(AuditLog::actor_id.eq(aid));
    }

    if let Some(ref text) = filters.q
        && !text.trim().is_empty()
    {
        let pat = format!("%{}%", text.trim());
        q = q.filter(AuditLog::summary.like(&pat) | AuditLog::action.like(&pat));
    }

    let paginator = q.paginate(filters.per_page).page(Some(filters.page)).await?;
    let dtos: Vec<AuditLogDto> = paginator
        .items()
        .iter()
        .map(|row| AuditLogDto {
            id: row.id,
            organization_id: row.organization_id,
            actor_id: row.actor_id,
            actor_type: row.actor_type,
            correlation_id: row.correlation_id.clone(),
            actor: row.actor.as_ref().map(User::to_summary),
            category: row.category.clone(),
            action: row.action.clone(),
            target_type: row.target_type.clone(),
            target_id: row.target_id,
            summary: row.summary.clone(),
            diff: row.diff.clone(),
            ip_address: row.ip_address.clone(),
            created_at: row.created_at,
        })
        .collect();

    let result = Paginator::new(dtos, paginator.total(), paginator.per_page(), paginator.current_page());

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(result).into_response());
    }

    Ok(inertia::render(
        "Admin/AuditLog",
        props! {
            "organization" => org,
            "logs" => result,
            "filters" => serde_json::json!({
                "category": filters.category.unwrap_or_else(|| "all".to_owned()),
                "q": filters.q.unwrap_or_default(),
            }),
        },
    )
    .into_response())
}
