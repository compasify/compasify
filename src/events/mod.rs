pub mod board_events;
pub mod issue_events;

use laravel::event::Event;

pub use board_events::{BoardCardMoved, SprintUpdated};
pub use issue_events::{IssueCommented, IssueCreated, IssueUpdated, UserNotificationCreated};

#[derive(Event)]
pub struct ExampleEvent {
    pub id: u64,
}
