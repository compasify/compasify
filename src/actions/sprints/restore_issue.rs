use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::json;

use crate::actions::issues::update::record_activity;
use crate::models::{Issue, Sprint, SprintEvent, SprintEventType, SprintState, Status, StatusCategory};

pub async fn lock_issue_for_restore(project_id: u64, issue_id: u64) -> laravel::Result<Issue> {
    super::lock_project(project_id).await?;
    let pid = project_id as i64;
    let iid = issue_id as i64;
    db::query!("SELECT * FROM issues WHERE id = {iid} AND project_id = {pid} FOR UPDATE")
        .select_one_as::<Issue>()
        .await?
        .or_abort(404)
}

// The project and issue must already be locked, in that order.
pub async fn return_incomplete_issue_to_backlog(issue: &mut Issue, actor_id: u64) -> laravel::Result<bool> {
    let Some(sprint_id) = issue.sprint_id else {
        return Ok(false);
    };
    let sprint = Sprint::find_or_fail(sprint_id).await?;
    if sprint.state != SprintState::Closed
        || Status::find_or_fail(issue.status_id).await?.category == StatusCategory::Done
    {
        return Ok(false);
    }

    update!(issue { sprint_id: None::<u64> }).await?;
    create!(SprintEvent {
        sprint_id,
        issue_id: issue.id,
        event_type: SprintEventType::Removed,
        story_points: issue.story_points,
        occurred_at: laravel::now(),
    })
    .await?;
    record_activity(
        issue.id,
        actor_id,
        "sprint_id",
        Some(json!(sprint_id)),
        None,
        Some(sprint.name),
        None,
    )
    .await?;
    Ok(true)
}
