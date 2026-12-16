use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use serde_json::Value;

#[async_trait]
pub trait AutomationHost: Send + Sync {
    async fn enqueue_scheduled_agent_signal(
        &self,
        organization_id: u64,
        project_id: u64,
        event_key: String,
        issue_id: Option<u64>,
        page_id: Option<u64>,
        payload_json: Value,
    ) -> laravel::Result<()>;
}

struct UnregisteredAutomationHost;

#[async_trait]
impl AutomationHost for UnregisteredAutomationHost {
    async fn enqueue_scheduled_agent_signal(
        &self,
        _organization_id: u64,
        _project_id: u64,
        _event_key: String,
        _issue_id: Option<u64>,
        _page_id: Option<u64>,
        _payload_json: Value,
    ) -> laravel::Result<()> {
        Err(laravel::Error::msg(
            "compasify-automation: AutomationHost bridge not registered",
        ))
    }
}

static HOST: OnceLock<Arc<dyn AutomationHost>> = OnceLock::new();
static FALLBACK: OnceLock<Arc<dyn AutomationHost>> = OnceLock::new();

pub fn register(host: Arc<dyn AutomationHost>) {
    let _ = HOST.set(host);
}

pub fn current() -> Arc<dyn AutomationHost> {
    HOST.get()
        .cloned()
        .unwrap_or_else(|| FALLBACK.get_or_init(|| Arc::new(UnregisteredAutomationHost)).clone())
}
