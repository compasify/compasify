use laravel::auth::{Access, policy};
use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, HasMany, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Organization, OrganizationMember, Project, ProjectPermission, User};
use crate::services::permissions::PermissionService;
use crate::support::provenance::ActorType;

#[model]
pub struct AuditLog {
    pub id: u64,
    pub organization_id: u64,
    pub actor_id: Option<u64>,
    #[default]
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub category: String,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub summary: String,
    #[default]
    pub diff: Value,
    pub ip_address: Option<String>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "actor_id")]
    pub actor: BelongsTo<Option<User>>,
}

#[model]
pub struct Webhook {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub name: String,
    pub url: String,
    #[serde(skip)]
    pub secret: Encrypted<String>,
    #[default]
    pub events: Value,
    #[default]
    pub is_active: bool,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
    #[has_many]
    pub deliveries: HasMany<WebhookDelivery>,
}

#[model]
pub struct WebhookDelivery {
    pub id: u64,
    pub webhook_id: u64,
    pub event_name: String,
    #[default]
    pub payload: Value,
    pub response_status: Option<i32>,
    pub response_body: Option<String>,
    #[default]
    pub attempt: i32,
    pub delivered_at: Timestamp,
    pub error_message: Option<String>,

    #[belongs_to]
    pub webhook: BelongsTo<Webhook>,
}

pub struct WebhookPolicy;

#[policy]
impl WebhookPolicy {
    pub async fn manage(user: &User, webhook: &Webhook) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(webhook.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            return Ok(Access::allow());
        }

        if let Some(pid) = webhook.project_id
            && let Some(project) = Project::find(pid).await?
        {
            return PermissionService::authorize_project(user, &project, ProjectPermission::AdministerProjects).await;
        }

        Ok(Access::deny(
            "Only organization or project administrators can manage webhooks.",
        ))
    }
}
