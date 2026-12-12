use laravel::inertia;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Project, ProjectFavorite, ProjectPolicy, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ProjectFavorite::star(project.id, user.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "starred": true })).into_response());
    }

    inertia::flash("toast", "Added to starred projects.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ProjectFavorite::unstar(project.id, user.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "starred": false })).into_response());
    }

    inertia::flash("toast", "Removed from starred projects.")?;
    Ok(Redirect::back().into_response())
}
