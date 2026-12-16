pub mod board_events;
pub mod issue_events;
pub mod page_events;

use laravel::event::Event;

pub use board_events::{BoardCardMoved, ReleasePublished, SprintUpdated};
pub use issue_events::{IssueCommented, IssueCreated, IssueUpdated, UserNotificationCreated};
pub use page_events::*;

#[derive(Event)]
pub struct ExampleEvent {
    pub id: u64,
}
