use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use compasify_core::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IssueAccessRef {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub can_view: bool,
    pub can_update: bool,
}

#[async_trait]
pub trait AppsHost: Send + Sync + 'static {
    async fn resolve_issue_access(&self, user: &User, issue_id: u64) -> laravel::Result<Option<IssueAccessRef>>;
}

struct FailClosedAppsHost;

#[async_trait]
impl AppsHost for FailClosedAppsHost {
    async fn resolve_issue_access(&self, _user: &User, _issue_id: u64) -> laravel::Result<Option<IssueAccessRef>> {
        Ok(None)
    }
}

static APPS_HOST: OnceLock<Arc<dyn AppsHost>> = OnceLock::new();
static FALLBACK_HOST: OnceLock<Arc<dyn AppsHost>> = OnceLock::new();

pub fn register(host: Arc<dyn AppsHost>) {
    let _ = APPS_HOST.set(host);
}

pub fn current() -> &'static dyn AppsHost {
    if let Some(host) = APPS_HOST.get() {
        return host.as_ref();
    }
    FALLBACK_HOST.get_or_init(|| Arc::new(FailClosedAppsHost)).as_ref()
}
