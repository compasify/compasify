use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::sprints::complete::{SprintCompletionCountsDto, complete_sprint, sprint_completion_counts};
use crate::models::{Sprint, SprintPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct CompleteSprintInput {
    pub target_sprint_id: Option<u64>,
}

pub async fn summary(
    Authenticated(user): Authenticated<User>,
    sprint: Sprint,
) -> laravel::Result<Json<SprintCompletionCountsDto>> {
    user.authorize(SprintPolicy::view, &sprint).await?;
    let counts = sprint_completion_counts(&sprint).await?;
    Ok(Json(counts))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    sprint: Sprint,
    input: ValidRequest<CompleteSprintInput>,
) -> laravel::Result<Response> {
    user.authorize(SprintPolicy::manage, &sprint).await?;
    let (form, request) = input.into_parts();

    let (completed, completed_count, rolled_over_count) = complete_sprint(sprint, &user, form.target_sprint_id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "sprint": completed,
            "completed_count": completed_count,
            "rolled_over_count": rolled_over_count,
        }))
        .into_response());
    }

    inertia::flash(
        "toast",
        format!(
            "Sprint '{}' completed ({} done, {} rolled over).",
            completed.name, completed_count, rolled_over_count
        ),
    )?;
    Ok(Redirect::back().into_response())
}
