use laravel::http::Response;
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::issues::move_issue::move_issue;
use crate::models::{Issue, IssuePolicy, Project, ProjectPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct MoveIssueInput {
    pub target_project_id: u64,
    pub issue_type_id: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<MoveIssueInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    move_issue_to(&user, issue, form, &request).await
}

pub async fn move_issue_to(
    user: &User,
    issue: Issue,
    form: MoveIssueInput,
    request: &Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let target_project = Project::find_or_fail(form.target_project_id).await?;
    user.authorize(ProjectPolicy::create_issues, &target_project).await?;

    let moved = move_issue(issue, target_project, form.issue_type_id, user).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "id": moved.id,
            "key": moved.key,
            "project_id": moved.project_id,
            "url": format!("/browse/{}", moved.key),
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Issue moved to {}.", moved.key))?;
    Ok(Redirect::to(format!("/browse/{}", moved.key)).into_response())
}
