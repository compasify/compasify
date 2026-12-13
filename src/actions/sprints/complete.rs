use std::collections::HashSet;

use laravel::auth::{Access, Authorizable};
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;

use crate::actions::issues::update::record_activity;
use crate::events::SprintUpdated;
use crate::models::{
    Issue, IssuePolicy, Project, ProjectPermission, ProjectPolicy, Sprint, SprintEvent, SprintEventType, SprintState,
    StatusCategory, User,
};
use crate::services::permissions::{IssueSecurityService, PermissionService};

#[derive(Clone, Debug, Serialize)]
pub struct SprintCompletionCountsDto {
    pub sprint_id: u64,
    pub total_count: usize,
    pub done_count: usize,
    pub incomplete_count: usize,
}

async fn sprint_issues(sprint: &Sprint) -> laravel::Result<Vec<Issue>> {
    Issue::query()
        .filter(
            Issue::project_id.eq(sprint.project_id)
                & Issue::sprint_id.eq(sprint.id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .with(Issue::status)
        .get()
        .await
}

pub async fn sprint_completion_counts(
    sprint: &Sprint,
    project: &Project,
    viewer: &User,
) -> laravel::Result<SprintCompletionCountsDto> {
    laravel::abort_unless(sprint.project_id == project.id, 404)?;
    let issues = visible_sprint_issues(viewer, project, sprint_issues(sprint).await?).await?;
    let total_count = issues.len();
    let done_count = issues
        .iter()
        .filter(|i| i.status.category == StatusCategory::Done)
        .count();

    Ok(SprintCompletionCountsDto {
        sprint_id: sprint.id,
        total_count,
        done_count,
        incomplete_count: total_count - done_count,
    })
}

async fn visible_sprint_issues(viewer: &User, project: &Project, issues: Vec<Issue>) -> laravel::Result<Vec<Issue>> {
    if PermissionService::authorize_project(viewer, project, ProjectPermission::BrowseProjects).await?
        == Access::allow()
    {
        return IssueSecurityService::filter_visible_issues(viewer, project.organization_id, issues).await;
    }

    // A sprint manager without project-wide browse may still have issue-specific grants.
    let mut visible_issues = Vec::new();
    for issue in issues {
        if IssuePolicy::view(viewer, &issue).await? == Access::allow() {
            visible_issues.push(issue);
        }
    }
    Ok(visible_issues)
}

pub async fn complete_sprint(
    sprint: Sprint,
    actor: &User,
    target_sprint_id: Option<u64>,
) -> laravel::Result<(Sprint, usize, usize)> {
    let actor_id = actor.id;
    let project_id = sprint.project_id as i64;

    let (completed_sprint, completed_count, rolled_over_count) = db::transaction(async |_| {
        // A rank operation must see either the full rollover or the active sprint.
        let project = db::query!("SELECT * FROM projects WHERE id = {project_id} FOR NO KEY UPDATE")
            .select_one_as::<Project>()
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        actor.authorize(ProjectPolicy::manage_sprints, &project).await?;
        let mut sprint = Sprint::find_or_fail(sprint.id).await?;
        if sprint.state != SprintState::Active {
            invalid!(state => "Only active sprints can be completed.");
        }

        let target_name = if let Some(tsid) = target_sprint_id {
            if tsid == sprint.id {
                invalid!(target_sprint_id => "Cannot move incomplete issues into the sprint being completed.");
            }
            let Some(target) =
                Sprint::first_where(Sprint::id.eq(tsid) & Sprint::project_id.eq(sprint.project_id)).await?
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

        let old_sprint_name = sprint.name.clone();
        let sprint_id = sprint.id as i64;
        // Lock even inactive rows so they cannot be restored during rollover.
        let _: Vec<i64> = db::table("issues")
            .filter(db::col("project_id").eq(project_id) & db::col("sprint_id").eq(sprint_id))
            .order_by(db::col("id").asc())
            .lock_for_update()
            .pluck("id")
            .await?;
        let issues = sprint_issues(&sprint).await?;
        let visible_ids: HashSet<_> = visible_sprint_issues(actor, &project, issues.clone())
            .await?
            .into_iter()
            .map(|issue| issue.id)
            .collect();
        let now: Timestamp = laravel::now().into();

        let mut completed_count = 0_usize;
        let mut rolled_over_count = 0_usize;

        for mut issue in issues {
            // Completion is project-wide; its response only counts issues the actor can see.
            let visible = visible_ids.contains(&issue.id);
            if issue.status.category == StatusCategory::Done {
                completed_count += usize::from(visible);
                create!(SprintEvent {
                    sprint_id: sprint.id,
                    issue_id: issue.id,
                    event_type: SprintEventType::Completed,
                    story_points: issue.story_points,
                    occurred_at: now,
                })
                .await?;
            } else {
                rolled_over_count += usize::from(visible);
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
