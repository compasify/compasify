pub mod agent_events;
pub mod automation_triggers;
pub mod chatops_notifications;
pub mod issue_notifications;

use laravel::event::{Event, listener};

use crate::events::ExampleEvent;

#[listener]
pub async fn handle_example(event: Event<ExampleEvent>) {
    tracing::info!(id = event.id, "Example event received");
}
