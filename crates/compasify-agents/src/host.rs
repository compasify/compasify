use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use compasify_core::models::User;
use compasify_work_core::models::Issue;
use laravel::inertia::Page;

#[async_trait]
pub trait AgentsHost: Send + Sync {
    async fn oauth_access_token_scopes(&self, token_hash: &str) -> laravel::Result<Vec<String>>;
    async fn render_issue_show(&self, user: &User, issue: Issue) -> laravel::Result<Page>;
}

struct UnregisteredAgentsHost;

#[async_trait]
impl AgentsHost for UnregisteredAgentsHost {
    async fn oauth_access_token_scopes(&self, _token_hash: &str) -> laravel::Result<Vec<String>> {
        Err(laravel::Error::msg(
            "compasify-agents: AgentsHost bridge not registered",
        ))
    }

    async fn render_issue_show(&self, _user: &User, _issue: Issue) -> laravel::Result<Page> {
        Err(laravel::Error::msg(
            "compasify-agents: AgentsHost bridge not registered",
        ))
    }
}

static HOST: OnceLock<Arc<dyn AgentsHost>> = OnceLock::new();
static FALLBACK: OnceLock<Arc<dyn AgentsHost>> = OnceLock::new();

pub fn register(host: Arc<dyn AgentsHost>) {
    let _ = HOST.set(host);
}

pub fn current() -> Arc<dyn AgentsHost> {
    HOST.get()
        .cloned()
        .unwrap_or_else(|| FALLBACK.get_or_init(|| Arc::new(UnregisteredAgentsHost)).clone())
}
