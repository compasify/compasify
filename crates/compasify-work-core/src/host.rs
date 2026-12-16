use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use compasify_core::models::{Project, User};

use crate::models::{Issue, IssueActivity};

#[derive(Clone, Debug)]
pub struct LockedAutomationRule {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub is_enabled: bool,
    pub actor_user_id: u64,
}

#[async_trait]
pub trait WorkHost: Send + Sync + 'static {
    async fn recalculate_goal_rollups_for_issue(&self, issue: &Issue) -> laravel::Result<()>;

    async fn recalculate_goal_rollups(&self, issue_ids: &[u64], project_ids: &[u64]) -> laravel::Result<()>;

    async fn cleanup_goal_links_for_issues(&self, issue_ids: &[u64]) -> laravel::Result<Vec<u64>>;

    async fn recalculate_goal_ids(&self, goal_ids: &[u64]) -> laravel::Result<()>;

    async fn record_human_assignment(
        &self,
        activity: &IssueActivity,
        actor: &User,
        assignee_id: u64,
    ) -> laravel::Result<()>;

    async fn enqueue_agent_delivery(&self, activity: &IssueActivity) -> laravel::Result<()>;

    async fn resolve_assignable_agent_user(
        &self,
        organization_id: u64,
        project: &Project,
        agent_account_id: Option<u64>,
        user_id: Option<u64>,
        skill: Option<&str>,
    ) -> laravel::Result<Option<User>>;

    async fn lock_automation_rule(&self, rule_id: u64) -> laravel::Result<LockedAutomationRule>;

    async fn authorize_automation_actor(
        &self,
        rule: &LockedAutomationRule,
        actor_id: u64,
        organization_id: u64,
    ) -> laravel::Result<User>;

    async fn ensure_organization_metadata_defaults(&self, organization_id: u64) -> laravel::Result<()>;

    async fn ensure_project_docs_space(&self, project: &Project, creator_id: u64) -> laravel::Result<()>;

    async fn can_view_page(&self, user: &User, page_id: u64) -> laravel::Result<bool>;
}

struct FailClosedWorkHost;

#[async_trait]
impl WorkHost for FailClosedWorkHost {
    async fn recalculate_goal_rollups_for_issue(&self, _issue: &Issue) -> laravel::Result<()> {
        Ok(())
    }

    async fn recalculate_goal_rollups(&self, _issue_ids: &[u64], _project_ids: &[u64]) -> laravel::Result<()> {
        Ok(())
    }

    async fn cleanup_goal_links_for_issues(&self, _issue_ids: &[u64]) -> laravel::Result<Vec<u64>> {
        Ok(Vec::new())
    }

    async fn recalculate_goal_ids(&self, _goal_ids: &[u64]) -> laravel::Result<()> {
        Ok(())
    }

    async fn record_human_assignment(
        &self,
        _activity: &IssueActivity,
        _actor: &User,
        _assignee_id: u64,
    ) -> laravel::Result<()> {
        Ok(())
    }

    async fn enqueue_agent_delivery(&self, _activity: &IssueActivity) -> laravel::Result<()> {
        Ok(())
    }

    async fn resolve_assignable_agent_user(
        &self,
        _organization_id: u64,
        _project: &Project,
        _agent_account_id: Option<u64>,
        _user_id: Option<u64>,
        _skill: Option<&str>,
    ) -> laravel::Result<Option<User>> {
        Ok(None)
    }

    async fn lock_automation_rule(&self, _rule_id: u64) -> laravel::Result<LockedAutomationRule> {
        Err(laravel::abort(404))
    }

    async fn authorize_automation_actor(
        &self,
        _rule: &LockedAutomationRule,
        _actor_id: u64,
        _organization_id: u64,
    ) -> laravel::Result<User> {
        Err(laravel::abort(403))
    }

    async fn ensure_organization_metadata_defaults(&self, _organization_id: u64) -> laravel::Result<()> {
        Ok(())
    }

    async fn ensure_project_docs_space(&self, _project: &Project, _creator_id: u64) -> laravel::Result<()> {
        Ok(())
    }

    async fn can_view_page(&self, _user: &User, _page_id: u64) -> laravel::Result<bool> {
        Ok(false)
    }
}

static WORK_HOST: OnceLock<Arc<dyn WorkHost>> = OnceLock::new();
static FALLBACK_HOST: OnceLock<Arc<dyn WorkHost>> = OnceLock::new();

pub fn register(host: Arc<dyn WorkHost>) {
    let _ = WORK_HOST.set(host);
}

pub fn current() -> &'static dyn WorkHost {
    if let Some(host) = WORK_HOST.get() {
        return host.as_ref();
    }
    FALLBACK_HOST.get_or_init(|| Arc::new(FailClosedWorkHost)).as_ref()
}
