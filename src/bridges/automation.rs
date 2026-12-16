use std::sync::Arc;

use async_trait::async_trait;
use compasify_automation::AutomationHost;
use serde_json::Value;

use crate::models::{AgentDelivery, SignalEvent};

pub struct AppAutomationHost;

pub fn register_automation_host() {
    compasify_automation::register_host(Arc::new(AppAutomationHost));
}

#[async_trait]
impl AutomationHost for AppAutomationHost {
    async fn enqueue_scheduled_agent_signal(
        &self,
        organization_id: u64,
        project_id: u64,
        event_key: String,
        issue_id: Option<u64>,
        page_id: Option<u64>,
        payload_json: Value,
    ) -> laravel::Result<()> {
        let _ = AgentDelivery::enqueue_signal(SignalEvent {
            organization_id,
            project_id,
            event_kind: AgentDelivery::SCHEDULE_TRIGGERED,
            event_key,
            target_agent_user_ids: None,
            issue_id,
            page_id,
            payload_json,
        })
        .await;
        Ok(())
    }
}
