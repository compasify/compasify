use laravel::broadcast;
use laravel::event::{Event, listener};

use crate::events::{IssueCreated, IssueUpdated, ProjectIssuesChanged};

/// Fields that no list, board or backlog shows. Descriptions also save while someone types.
const NOT_LISTED: [&str; 3] = ["description", "comment", "comment_reaction"];

/// Tells open lists, boards and backlogs of the project to load their issues again.
pub async fn announce_project_issues(project_id: u64) {
    let _ = broadcast::event(ProjectIssuesChanged { project_id }).to_others().await;
}

#[listener]
pub async fn on_issue_created(event: Event<IssueCreated>) {
    announce_project_issues(event.project_id).await;
}

#[listener]
pub async fn on_issue_updated(event: Event<IssueUpdated>) {
    if event
        .updated_fields
        .iter()
        .any(|field| !NOT_LISTED.contains(&field.as_str()))
    {
        announce_project_issues(event.project_id).await;
    }
}
