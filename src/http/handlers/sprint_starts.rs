use laravel::inertia;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;

use crate::actions::sprints::start::start_sprint;
use crate::models::{Sprint, SprintPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StartSprintInput {
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[validate(max_length(1000))]
    pub goal: Option<String>,
    pub start_date: Option<Timestamp>,
    pub end_date: Option<Timestamp>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    sprint: Sprint,
    input: ValidRequest<StartSprintInput>,
) -> laravel::Result<Response> {
    user.authorize(SprintPolicy::manage, &sprint).await?;
    let (form, request) = input.into_parts();

    let started = start_sprint(sprint, &user, form.name, form.goal, form.start_date, form.end_date).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(started).into_response());
    }

    inertia::flash("toast", format!("Sprint '{}' started.", started.name))?;
    Ok(Redirect::back().into_response())
}
