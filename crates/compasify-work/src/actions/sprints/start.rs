use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::invalid;

use crate::events::SprintUpdated;
use crate::models::{Issue, Sprint, SprintEvent, SprintEventType, SprintPolicy, SprintState, User};

pub async fn start_sprint(
    sprint: Sprint,
    actor: &User,
    name: Option<String>,
    goal: Option<String>,
    start_date: Option<Timestamp>,
    end_date: Option<Timestamp>,
) -> laravel::Result<Sprint> {
    let started = db::transaction(async |_| {
        super::lock_project(sprint.project_id).await?;
        let mut sprint = Sprint::find_or_fail(sprint.id).await?;
        actor.authorize(SprintPolicy::manage, &sprint).await?;
        if sprint.state != SprintState::Future {
            invalid!(state => "Only future sprints can be started.");
        }

        let has_active = Sprint::query()
            .filter(
                Sprint::project_id.eq(sprint.project_id)
                    & Sprint::state.eq(SprintState::Active)
                    & Sprint::id.ne(sprint.id),
            )
            .exists()
            .await?;
        if has_active {
            invalid!(sprint => "Another sprint is already active in this project.");
        }

        let now: Timestamp = laravel::now().into();
        let effective_start = start_date.or(sprint.start_date).unwrap_or(now);
        let effective_end = end_date
            .or(sprint.end_date)
            .unwrap_or_else(|| effective_start.plus(14.days()));
        super::create::validate_sprint_dates(Some(effective_start), Some(effective_end))?;

        let next_name = name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| sprint.name.clone());
        let next_goal = goal
            .as_deref()
            .map(str::trim)
            .map(|s| if s.is_empty() { None } else { Some(s.to_owned()) })
            .unwrap_or_else(|| sprint.goal.clone());

        update!(sprint {
            name: &next_name,
            goal: next_goal,
            state: SprintState::Active,
            start_date: Some(effective_start),
            end_date: Some(effective_end),
            started_at: Some(now),
        })
        .await?;

        let existing_added: Vec<u64> = SprintEvent::query()
            .filter(SprintEvent::sprint_id.eq(sprint.id) & SprintEvent::event_type.eq(SprintEventType::Added))
            .pluck(SprintEvent::issue_id)
            .await?;

        let sprint_issues = Issue::query()
            .filter(
                Issue::project_id.eq(sprint.project_id)
                    & Issue::sprint_id.eq(sprint.id)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
            .get()
            .await?;

        for iss in sprint_issues {
            if !existing_added.contains(&iss.id) {
                create!(SprintEvent {
                    sprint_id: sprint.id,
                    issue_id: iss.id,
                    event_type: SprintEventType::Added,
                    story_points: iss.story_points,
                    occurred_at: now,
                })
                .await?;
            }
        }

        Ok(sprint)
    })
    .await?;

    let _ = broadcast::event(SprintUpdated {
        project_id: started.project_id,
        sprint_id: started.id,
        state: "active".to_owned(),
        action: "started".to_owned(),
        actor_id: actor.id,
    })
    .to_others()
    .await;

    Ok(started)
}
