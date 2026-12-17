use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::sprints::cadence::{ensure_upcoming_cycles, process_cycle_cadences};
use crate::models::{Project, ProjectCycleCadence, ProjectPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertCycleCadenceInput {
    pub enabled: bool,
    pub duration_days: i32,
    pub cooldown_days: i32,
    pub upcoming_count: i32,
    pub auto_rollover: bool,
    #[validate(max_length(80))]
    pub name_prefix: Option<String>,
    pub anchor_start_date: Option<Date>,
}

pub async fn show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let cadence = ProjectCycleCadence::first_where(ProjectCycleCadence::project_id.eq(project.id)).await?;
    Ok(Json(json!({ "cadence": cadence })).into_response())
}

pub async fn upsert(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<UpsertCycleCadenceInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::manage_sprints, &project).await?;
    let (form, _) = input.into_parts();

    let prefix = form
        .name_prefix
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Cycle")
        .to_owned();

    let duration_days = form.duration_days.clamp(1, 90);
    let cooldown_days = form.cooldown_days.clamp(0, 30);
    let upcoming_count = form.upcoming_count.clamp(1, 6);

    let mut cadence = match ProjectCycleCadence::first_where(ProjectCycleCadence::project_id.eq(project.id)).await? {
        Some(mut existing) => {
            update!(existing {
                enabled: form.enabled,
                duration_days,
                cooldown_days,
                upcoming_count,
                auto_rollover: form.auto_rollover,
                name_prefix: &prefix,
                anchor_start_date: form.anchor_start_date,
            })
            .await?;
            existing
        }
        None => {
            create!(ProjectCycleCadence {
                organization_id: project.organization_id,
                project_id: project.id,
                enabled: form.enabled,
                duration_days,
                cooldown_days,
                upcoming_count,
                auto_rollover: form.auto_rollover,
                name_prefix: &prefix,
                next_cycle_number: 1,
                anchor_start_date: form.anchor_start_date,
            })
            .await?
        }
    };

    let created_cycles = if cadence.enabled {
        ensure_upcoming_cycles(&mut cadence).await?
    } else {
        0
    };

    Ok(Json(json!({
        "cadence": cadence,
        "cycles_created": created_cycles,
    }))
    .into_response())
}

pub async fn run_tick(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::manage_sprints, &project).await?;
    let stats = process_cycle_cadences(Some(project.id)).await?;
    Ok(Json(stats).into_response())
}
