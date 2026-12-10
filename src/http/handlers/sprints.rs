use laravel::broadcast;
use laravel::db;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::events::SprintUpdated;
use crate::models::{Project, ProjectPolicy, Sprint, SprintPolicy, SprintState, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSprintInput {
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[validate(max_length(1000))]
    pub goal: Option<String>,
    pub start_date: Option<Timestamp>,
    pub end_date: Option<Timestamp>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSprintInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub goal: Sometimes<Option<String>>,
    pub start_date: Sometimes<Option<Timestamp>>,
    pub end_date: Sometimes<Option<Timestamp>>,
    pub position: Sometimes<i32>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreSprintInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::manage_sprints, &project).await?;
    let (form, request) = input.into_parts();

    let count = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .count()
        .await?;
    let next_num = count + 1;

    let name = form
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} Sprint {}", project.key, next_num));
    let goal = form.goal.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let sprint = create!(Sprint {
        project_id: project.id,
        name: &name,
        goal,
        state: SprintState::Future,
        position: next_num as i32,
        start_date: form.start_date,
        end_date: form.end_date,
    })
    .await?;

    let _ = broadcast::event(SprintUpdated {
        project_id: project.id,
        sprint_id: sprint.id,
        state: "future".to_owned(),
        action: "created".to_owned(),
        actor_id: user.id,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(sprint).into_response());
    }

    inertia::flash("toast", format!("Sprint '{}' created.", sprint.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut sprint: Sprint,
    input: ValidRequest<UpdateSprintInput>,
) -> laravel::Result<Response> {
    user.authorize(SprintPolicy::manage, &sprint).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(ref name) = form.name {
        update!(sprint { name: name.trim() }).await?;
    }
    if let Sometimes::Present(ref goal) = form.goal {
        update!(sprint {
            goal: goal.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(sd) = form.start_date {
        update!(sprint { start_date: sd }).await?;
    }
    if let Sometimes::Present(ed) = form.end_date {
        update!(sprint { end_date: ed }).await?;
    }
    if let Sometimes::Present(pos) = form.position {
        update!(sprint { position: pos }).await?;
    }

    let _ = broadcast::event(SprintUpdated {
        project_id: sprint.project_id,
        sprint_id: sprint.id,
        state: match sprint.state {
            SprintState::Future => "future",
            SprintState::Active => "active",
            SprintState::Closed => "closed",
        }
        .to_owned(),
        action: "updated".to_owned(),
        actor_id: user.id,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(sprint).into_response());
    }

    inertia::flash("toast", "Sprint updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    sprint: Sprint,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(SprintPolicy::manage, &sprint).await?;

    if sprint.state == SprintState::Active {
        invalid!(sprint => "Active sprints cannot be deleted. Complete the sprint first.");
    }

    let sid = sprint.id as i64;
    let project_id = sprint.project_id;
    let sprint_id = sprint.id;
    db::transaction(async |_| {
        db::query!("UPDATE issues SET sprint_id = NULL WHERE sprint_id = {sid}")
            .update()
            .await?;
        sprint.delete().await?;
        Ok(())
    })
    .await?;

    let _ = broadcast::event(SprintUpdated {
        project_id,
        sprint_id,
        state: "deleted".to_owned(),
        action: "deleted".to_owned(),
        actor_id: user.id,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Sprint deleted.")?;
    Ok(Redirect::back().into_response())
}
