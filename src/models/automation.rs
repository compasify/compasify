use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Issue, Organization, OrganizationMember, Project, ProjectPermission, User};
use crate::services::permissions::PermissionService;
use crate::support::provenance::ActorType;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AutomationRunStatus {
    #[default]
    Queued,
    Running,
    Success,
    Partial,
    Failed,
    SkippedCycleGuard,
}

#[model]
pub struct AutomationRule {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub is_enabled: bool,
    pub trigger_type: String,
    #[default]
    pub trigger_config: Value,
    #[default]
    pub rule_tree: Value,
    pub webhook_token: Option<String>,
    pub actor_user_id: u64,
    pub last_triggered_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[belongs_to(foreign_key = "actor_user_id")]
    pub actor: BelongsTo<User>,
    #[has_many]
    pub runs: HasMany<AutomationRuleRun>,
}

#[model]
pub struct AutomationRuleRun {
    pub id: u64,
    pub automation_rule_id: u64,
    pub trigger_issue_id: Option<u64>,
    pub workflow_run_id: Option<String>,
    #[default]
    pub status: AutomationRunStatus,
    #[default]
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub duration_ms: Option<i32>,
    #[default]
    pub attempts: i32,
    #[default]
    pub steps_log: Value,
    pub error_message: Option<String>,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,

    #[belongs_to]
    pub automation_rule: BelongsTo<AutomationRule>,
    #[belongs_to(foreign_key = "trigger_issue_id")]
    pub trigger_issue: BelongsTo<Option<Issue>>,
}

pub struct AutomationRulePolicy;

#[policy]
impl AutomationRulePolicy {
    pub async fn view(user: &User, rule: &AutomationRule) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(rule.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            return Ok(Access::allow());
        }

        if let Some(pid) = rule.project_id
            && let Some(project) = Project::find(pid).await?
        {
            return PermissionService::authorize_project(user, &project, ProjectPermission::AdministerProjects).await;
        }

        Ok(Access::deny(
            "Only organization or project administrators can view automation rules.",
        ))
    }

    pub async fn manage(user: &User, rule: &AutomationRule) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(rule.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            return Ok(Access::allow());
        }

        if let Some(pid) = rule.project_id
            && let Some(project) = Project::find(pid).await?
        {
            return PermissionService::authorize_project(user, &project, ProjectPermission::AdministerProjects).await;
        }

        Ok(Access::deny(
            "Only organization or project administrators can manage automation rules.",
        ))
    }
}

#[factory(AutomationRule)]
pub struct AutomationRuleFactory;

impl AutomationRuleFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AutomationRule> {
        create!(AutomationRule {
            organization: Organization::factory(),
            name: fake.sentence(),
            is_enabled: true,
            trigger_type: "issue_created",
            trigger_config: json!({}),
            rule_tree: json!({ "conditions": [], "branches": [], "actions": [] }),
            actor: User::factory(),
        })
    }
}
