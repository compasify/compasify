use std::future::Future;

use laravel::http::Request;

#[derive(Clone, Debug)]
pub struct TokenScopeContext {
    pub token_id: Option<u64>,
    pub scopes: Vec<String>,
    pub project_ids: Option<Vec<u64>>,
}

pub fn token_allowed_project_ids(request: &Request) -> Option<&[u64]> {
    request
        .extension::<TokenScopeContext>()
        .and_then(|ctx| ctx.project_ids.as_deref())
        .filter(|ids| !ids.is_empty())
}

tokio::task_local! {
    static ISSUE_HIERARCHY_PROJECT_IDS: Vec<u64>;
}

pub async fn scope_issue_hierarchy_projects<F, T>(projects: Vec<u64>, fut: F) -> T
where
    F: Future<Output = T>,
{
    ISSUE_HIERARCHY_PROJECT_IDS.scope(projects, fut).await
}

pub fn has_issue_hierarchy_scope() -> bool {
    ISSUE_HIERARCHY_PROJECT_IDS.try_with(|_| ()).is_ok()
}

pub fn check_token_epic_project(project_id: u64) -> laravel::Result<()> {
    let allowed = ISSUE_HIERARCHY_PROJECT_IDS.try_with(|projects| projects.contains(&project_id));
    laravel::abort_unless(allowed.unwrap_or(true), 404)
}
