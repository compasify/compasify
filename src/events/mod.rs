pub use compasify_docs::events::page_events;
pub use compasify_work_core::events::{board_events, issue_events};

use laravel::event::Event;

pub use board_events::{BoardCardMoved, ReleasePublished, SprintUpdated};
pub use compasify_work_core::events::WhiteboardChanged;
pub use issue_events::{IssueCommented, IssueCreated, IssueUpdated, UserNotificationCreated};
pub use page_events::*;

#[derive(Event)]
pub struct ExampleEvent {
    pub id: u64,
}
