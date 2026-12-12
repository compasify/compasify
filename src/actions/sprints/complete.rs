use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;

use crate::actions::issues::update::record_activity;
use crate::events::SprintUpdated;
use crate::models::{Issue, Sprint, SprintEvent, SprintEventType, SprintState, StatusCategory, User};

#[derive(Clone, Debug, Serialize)]
pub struct SprintCompletionCountsDto {
    pub sprint_id: u64,
    pub total_count: usize,
    pub done_count: usize,
    pub incomplete_count: usize,
}

pub async fn sprint_completion_counts(sprint: &Sprint) -> laravel::Result<SprintCompletionCountsDto> {
    let issues = Issue::query()
        .filter(Issue::project_id.eq(sprint.project_id) & Issue::sprint_id.eq(sprint.id) & Issue::archived_at.is_null())
        .with(Issue::status)
        .get()
        .await?;

    let total_count = issues.len();
    let done_count = issues
        .iter()
        .filter(|i| i.status.category == StatusCategory::Done)
        .count();
    let incomplete_count = total_count.saturating_sub(done_count);

    Ok(SprintCompletionCountsDto {
        sprint_id: sprint.id,
        total_count,
        done_count,
        incomplete_count,
    })
}

pub async fn complete_sprint(
    mut sprint: Sprint,
    actor: &User,
    target_sprint_id: Option<u64>,
) -> laravel::Result<(Sprint, usize, usize)> {
    if sprint.state != SprintState::Active {
        invalid!(state => "Only active sprints can be completed.");
    }

    let target_name = if let Some(tsid) = target_sprint_id {
        if tsid == sprint.id {
            invalid!(target_sprint_id => "Cannot move incomplete issues into the sprint being completed.");
        }
        let Some(target) = Sprint::first_where(Sprint::id.eq(tsid) & Sprint::project_id.eq(sprint.project_id)).await?
        else {
            invalid!(target_sprint_id => "Target sprint not found in this project.");
        };
        if target.state == SprintState::Closed {
            invalid!(target_sprint_id => "Target sprint cannot be a closed sprint.");
        }
        Some(target.name)
    } else {
        None
    };

    let now: Timestamp = laravel::now().into();
    let actor_id = actor.id;
    let old_sprint_name = sprint.name.clone();

    let (completed_sprint, completed_count, rolled_over_count) = db::transaction(async |_| {
        let issues = Issue::query()
            .filter(
                Issue::project_id.eq(sprint.project_id) & Issue::sprint_id.eq(sprint.id) & Issue::archived_at.is_null(),
            )
            .with(Issue::status)
            .get()
            .await?;

        let mut completed_count = 0_usize;
        let mut rolled_over_count = 0_usize;

        for mut issue in issues {
            if issue.status.category == StatusCategory::Done {
                completed_count += 1;
                create!(SprintEvent {
                    sprint_id: sprint.id,
                    issue_id: issue.id,
                    event_type: SprintEventType::Completed,
                    story_points: issue.story_points,
                    occurred_at: now,
                })
                .await?;
            } else {
                rolled_over_count += 1;
                let old_sid = sprint.id;
                create!(SprintEvent {
                    sprint_id: old_sid,
                    issue_id: issue.id,
                    event_type: SprintEventType::Removed,
                    story_points: issue.story_points,
                    occurred_at: now,
                })
                .await?;

                update!(issue {
                    sprint_id: target_sprint_id,
                })
                .await?;

                if let Some(new_sid) = target_sprint_id {
                    create!(SprintEvent {
                        sprint_id: new_sid,
                        issue_id: issue.id,
                        event_type: SprintEventType::Added,
                        story_points: issue.story_points,
                        occurred_at: now,
                    })
                    .await?;
                }

                record_activity(
                    issue.id,
                    actor_id,
                    "sprint_id",
                    Some(json!(old_sid)),
                    target_sprint_id.map(|id| json!(id)),
                    Some(old_sprint_name.clone()),
                    target_name.clone(),
                )
                .await?;
            }
        }

        update!(sprint {
            state: SprintState::Closed,
            closed_at: Some(now),
            completed_by: Some(actor_id),
        })
        .await?;

        Ok((sprint, completed_count, rolled_over_count))
    })
    .await?;

    let _ = broadcast::event(SprintUpdated {
        project_id: completed_sprint.project_id,
        sprint_id: completed_sprint.id,
        state: "closed".to_owned(),
        action: "completed".to_owned(),
        actor_id: actor.id,
    })
    .to_others()
    .await;

    Ok((completed_sprint, completed_count, rolled_over_count))
}
