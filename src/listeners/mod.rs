pub use compasify_agents::listeners::agent_events;
pub use compasify_automation::listeners::{automation_triggers, chatops_notifications};
pub mod issue_notifications;
mod notification_text;

use laravel::event::{Event, listener};

use crate::events::ExampleEvent;

#[listener]
pub async fn handle_example(event: Event<ExampleEvent>) {
    tracing::info!(id = event.id, "Example event received");
}
