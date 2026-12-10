use std::collections::HashMap;

use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::models::{Issue, IssuePolicy, Project, User};
use crate::services::workflow_engine::{TransitionError, TransitionInput, WorkflowEngine};

#[laravel::input]
#[validate(authenticated)]
pub struct ExecuteTransitionInput {
    pub transition_id: Option<u64>,
    pub to_status_id: Option<u64>,
    pub resolution_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub priority_id: Option<u64>,
    pub team_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub story_points: Option<f64>,
    pub original_estimate_minutes: Option<i32>,
    pub remaining_estimate_minutes: Option<i32>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub comment: Option<String>,
    #[serde(default)]
    pub fields: HashMap<String, Value>,
}

pub async fn index(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Json<Value>> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let project = Project::find_or_fail(issue.project_id).await?;
    let transitions = WorkflowEngine::available_transitions(&user, &project, &issue).await?;
    Ok(Json(json!({ "transitions": transitions })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<ExecuteTransitionInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let (form, request) = input.into_parts();

    let result = WorkflowEngine::execute_transition(
        issue,
        &user,
        TransitionInput {
            transition_id: form.transition_id,
            to_status_id: form.to_status_id,
            resolution_id: form.resolution_id,
            assignee_id: form.assignee_id,
            priority_id: form.priority_id,
            team_id: form.team_id,
            epic_id: form.epic_id,
            story_points: form.story_points,
            original_estimate_minutes: form.original_estimate_minutes,
            remaining_estimate_minutes: form.remaining_estimate_minutes,
            start_date: form.start_date,
            due_date: form.due_date,
            comment: form.comment,
            fields: form.fields,
        },
        0,
    )
    .await;

    match result {
        Ok(updated) => {
            if request.wants_json() && request.header("x-inertia").is_none() {
                Ok(Json(updated).into_response())
            } else {
                Ok(Redirect::back().into_response())
            }
        }
        Err(TransitionError::NotFound) => Err(laravel::abort(404)),
        Err(TransitionError::Forbidden(msg)) => {
            if request.wants_json() && request.header("x-inertia").is_none() {
                Ok((StatusCode::FORBIDDEN, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(laravel::abort(403))
            }
        }
        Err(TransitionError::Validation {
            message,
            requires_screen,
            requires_comment,
            missing_fields,
            transition_fields,
        }) => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "message": message,
                "requires_screen": requires_screen,
                "requires_comment": requires_comment,
                "missing_fields": missing_fields,
                "transition_fields": transition_fields,
            })),
        )
            .into_response()),
        Err(TransitionError::Internal(err)) => Err(err),
    }
}
