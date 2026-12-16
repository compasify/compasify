use std::sync::Arc;

use async_trait::async_trait;
use compasify_apps::{AppsHost, IssueAccessRef};
use laravel::auth::Access;

use crate::models::{Issue, IssuePolicy, User};

pub struct AppAppsHost;

pub fn register_apps_host() {
    compasify_apps::register_host(Arc::new(AppAppsHost));
}

#[async_trait]
impl AppsHost for AppAppsHost {
    async fn resolve_issue_access(&self, user: &User, issue_id: u64) -> laravel::Result<Option<IssueAccessRef>> {
        let Some(issue) = Issue::find(issue_id).await? else {
            return Ok(None);
        };
        let can_view = IssuePolicy::view(user, &issue).await? == Access::allow();
        let can_update = if can_view {
            IssuePolicy::update(user, &issue).await? == Access::allow()
        } else {
            false
        };
        Ok(Some(IssueAccessRef {
            id: issue.id,
            organization_id: issue.organization_id,
            project_id: issue.project_id,
            can_view,
            can_update,
        }))
    }
}
