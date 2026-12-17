use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Issue, Organization, OrganizationMember, Page, Project, ProjectPermission, User};
use crate::services::permissions::PermissionService;
use crate::support::provenance::ActorType;

const WEBHOOK_TOKEN_PREFIX: &str = "jc_hook_";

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
    #[serde(skip_serializing)]
    pub trigger_config: Value,
    #[default]
    #[serde(skip_serializing)]
    pub rule_tree: Value,
    #[serde(skip_serializing)]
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

impl AutomationRule {
    pub async fn lock_for_execution(rule_id: u64) -> laravel::Result<Self> {
        Self::query()
            .filter(Self::id.eq(rule_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)
    }

    pub async fn authorize_execution_actor(&self, actor_id: u64, organization_id: u64) -> laravel::Result<User> {
        laravel::abort_unless(
            self.is_enabled && self.actor_user_id == actor_id && self.organization_id == organization_id,
            403,
        )?;
        let actor = User::find_or_fail(actor_id).await?;
        laravel::abort_unless(actor.suspended_at.is_none(), 403)?;
        actor.authorize(AutomationRulePolicy::manage, self).await?;
        Ok(actor)
    }

    pub(crate) fn within_json_budget(root: &Value, max_depth: usize, max_values: usize, max_text_bytes: usize) -> bool {
        let mut pending = vec![(root, 0)];
        let mut remaining = max_values;
        let mut text_bytes = 0;
        while let Some((value, depth)) = pending.pop() {
            if depth > max_depth || remaining == 0 {
                return false;
            }
            remaining -= 1;
            let children = match value {
                Value::Object(entries) => entries.len(),
                Value::Array(entries) => entries.len(),
                _ => 0,
            };
            if children > remaining - pending.len() {
                return false;
            }
            match value {
                Value::Object(entries) => {
                    text_bytes += entries.keys().map(String::len).sum::<usize>();
                    pending.extend(entries.values().map(|entry| (entry, depth + 1)));
                }
                Value::Array(entries) => pending.extend(entries.iter().map(|entry| (entry, depth + 1))),
                Value::String(text) => text_bytes += text.len(),
                _ => {}
            }
            if text_bytes > max_text_bytes {
                return false;
            }
        }
        true
    }

    pub(crate) fn generate_webhook_token() -> String {
        format!("{WEBHOOK_TOKEN_PREFIX}{}", laravel::str::random(36))
    }

    pub(crate) fn is_current_webhook_token(token: &str) -> bool {
        token.starts_with(WEBHOOK_TOKEN_PREFIX)
    }
}

#[model]
pub struct AutomationRuleRun {
    pub id: u64,
    pub automation_rule_id: u64,
    pub trigger_issue_id: Option<u64>,
    pub trigger_page_id: Option<u64>,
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
    #[belongs_to(foreign_key = "trigger_page_id")]
    pub trigger_page: BelongsTo<Option<Page>>,
}

#[model]
pub struct AutomationDelayedStep {
    pub id: u64,
    pub automation_rule_id: u64,
    pub automation_rule_run_id: Option<u64>,
    pub organization_id: u64,
    pub issue_id: Option<u64>,
    pub resume_at: Timestamp,
    #[default]
    pub remaining_steps: Value,
    #[default]
    pub context_json: Value,
    pub status: String,
    pub executed_at: Option<Timestamp>,
    pub error_message: Option<String>,
    pub created_at: Timestamp,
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
