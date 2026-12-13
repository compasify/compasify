use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::models::{Project, ProjectPolicy, Sprint, SprintState, User};

pub async fn create_sprint(
    project_id: u64,
    actor: &User,
    name: Option<&str>,
    goal: Option<&str>,
    start_date: Option<Timestamp>,
    end_date: Option<Timestamp>,
) -> laravel::Result<Sprint> {
    validate_sprint_dates(start_date, end_date)?;
    db::transaction(async |_| {
        super::lock_project(project_id).await?;
        let project = Project::find_or_fail(project_id).await?;
        actor.authorize(ProjectPolicy::manage_sprints, &project).await?;
        let last_position = Sprint::query()
            .filter(Sprint::project_id.eq(project_id))
            .order_by(Sprint::position.desc())
            .first()
            .await?
            .map_or(0, |sprint| sprint.position);
        let Some(position) = last_position.checked_add(1) else {
            invalid!(position => "No sprint positions are available after the last sprint.");
        };
        let name = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} Sprint {}", project.key, position));
        let goal = goal.map(str::trim).filter(|s| !s.is_empty());
        create!(Sprint {
            project_id,
            name: &name,
            goal,
            state: SprintState::Future,
            position,
            start_date,
            end_date
        })
        .await
    })
    .await
}

pub(crate) fn validate_sprint_dates(start: Option<Timestamp>, end: Option<Timestamp>) -> laravel::Result<()> {
    if let (Some(start), Some(end)) = (start, end)
        && end < start
    {
        invalid!(end_date => "End date must be on or after start date.");
    }
    Ok(())
}
