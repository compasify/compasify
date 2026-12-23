use std::sync::Arc;

use async_trait::async_trait;
use compasify_work_core::{LockedAutomationRule, WorkHost};

use crate::models::{AgentAccount, AgentDelivery, AutomationRule, Issue, IssueActivity, Project, User};

pub struct AppWorkHost;

pub fn register_work_host() {
    compasify_work_core::register_host(Arc::new(AppWorkHost));
    compasify_work::support::approval_adapter::register();
}

#[async_trait]
impl WorkHost for AppWorkHost {
    async fn recalculate_goal_rollups_for_issue(&self, issue: &Issue) -> laravel::Result<()> {
        crate::actions::goals::rollup::recalculate_for_issue(issue).await
    }

    async fn recalculate_goal_rollups(&self, issue_ids: &[u64], project_ids: &[u64]) -> laravel::Result<()> {
        crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(issue_ids, project_ids).await
    }

    async fn cleanup_goal_links_for_issues(&self, issue_ids: &[u64]) -> laravel::Result<Vec<u64>> {
        crate::actions::goals::rollup::cleanup_links_for_issues(issue_ids).await
    }

    async fn recalculate_goal_ids(&self, goal_ids: &[u64]) -> laravel::Result<()> {
        crate::actions::goals::rollup::recalculate_goal_ids(goal_ids).await
    }

    async fn record_human_assignment(
        &self,
        activity: &IssueActivity,
        actor: &User,
        assignee_id: u64,
    ) -> laravel::Result<()> {
        #[cfg(feature = "agent-runtime")]
        {
            crate::actions::agent_runs::record_human_assignment(activity, actor, assignee_id).await?;
        }
        #[cfg(not(feature = "agent-runtime"))]
        let _ = (activity, actor, assignee_id);
        Ok(())
    }

    async fn enqueue_agent_delivery(&self, activity: &IssueActivity) -> laravel::Result<()> {
        AgentDelivery::enqueue(activity).await
    }

    async fn resolve_assignable_agent_user(
        &self,
        organization_id: u64,
        project: &Project,
        agent_account_id: Option<u64>,
        user_id: Option<u64>,
        skill: Option<&str>,
    ) -> laravel::Result<Option<User>> {
        AgentAccount::resolve_assignable_user(organization_id, project, agent_account_id, user_id, skill).await
    }

    async fn lock_automation_rule(&self, rule_id: u64) -> laravel::Result<LockedAutomationRule> {
        let rule = AutomationRule::lock_for_execution(rule_id).await?;
        Ok(LockedAutomationRule {
            id: rule.id,
            organization_id: rule.organization_id,
            project_id: rule.project_id,
            is_enabled: rule.is_enabled,
            actor_user_id: rule.actor_user_id,
        })
    }

    async fn authorize_automation_actor(
        &self,
        rule: &LockedAutomationRule,
        actor_id: u64,
        organization_id: u64,
    ) -> laravel::Result<User> {
        let model = AutomationRule::find_or_fail(rule.id).await?;
        model.authorize_execution_actor(actor_id, organization_id).await
    }

    async fn ensure_organization_metadata_defaults(&self, organization_id: u64) -> laravel::Result<()> {
        crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults(organization_id).await
    }

    async fn ensure_project_docs_space(&self, project: &Project, creator_id: u64) -> laravel::Result<()> {
        crate::services::docs_spaces::ensure_project_space(project, creator_id).await?;
        Ok(())
    }

    async fn can_view_page(&self, user: &User, page_id: u64) -> laravel::Result<bool> {
        let Some(page) = crate::models::Page::find(page_id).await? else {
            return Ok(false);
        };
        Ok(crate::models::PagePolicy::view(user, &page).await? == laravel::auth::Access::allow())
    }
}
