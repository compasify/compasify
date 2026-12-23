use laravel::http::{Created, Response};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::actions::issues::worklog::{
    LogWorkOptions, delete_worklog, invalid_duration_message, log_work_with_options, parse_entered_duration,
};
use crate::models::{Issue, IssuePolicy, User, Worklog, WorklogPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWorklogInput {
    pub time_spent: Option<String>,
    pub time_spent_minutes: Option<i32>,
    pub started_at: Option<Timestamp>,
    #[validate(max_length(2000))]
    pub description: Option<String>,
    pub remaining_estimate: Option<String>,
    pub remaining_estimate_minutes: Option<i32>,
    pub activity_type_id: Option<u64>,
    pub is_billable: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteWorklogInput {
    pub worklog_id: u64,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreWorklogInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::work, &issue).await?;
    let (form, request) = input.into_parts();

    let minutes = form
        .time_spent_minutes
        .filter(|&m| m > 0)
        .or_else(|| form.time_spent.as_deref().and_then(parse_entered_duration))
        .filter(|&m| m > 0);

    let Some(minutes) = minutes else {
        invalid!(time_spent => invalid_duration_message(&user.locale));
    };

    let entered_remaining = form.remaining_estimate.as_deref().map(str::trim).unwrap_or_default();
    let remaining = match form.remaining_estimate_minutes {
        Some(minutes) => Some(minutes),
        None if entered_remaining.is_empty() => None,
        None => match parse_entered_duration(entered_remaining) {
            Some(minutes) => Some(minutes),
            None => invalid!(remaining_estimate => invalid_duration_message(&user.locale)),
        },
    };

    let started_at: Timestamp = form.started_at.unwrap_or_else(|| laravel::now().into());
    let opts = LogWorkOptions {
        activity_type_id: form.activity_type_id,
        is_billable: form.is_billable.unwrap_or(true),
    };

    let (updated_issue, worklog) =
        log_work_with_options(issue, &user, minutes, started_at, form.description, remaining, opts).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "worklog": worklog,
            "time_spent_minutes": updated_issue.time_spent_minutes,
            "remaining_estimate_minutes": updated_issue.remaining_estimate_minutes,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<DeleteWorklogInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let worklog = Worklog::first_where(Worklog::id.eq(form.worklog_id) & Worklog::issue_id.eq(issue.id))
        .await?
        .or_abort(404)?;

    user.authorize(WorklogPolicy::delete, &worklog).await?;
    delete_worklog(issue, worklog, &user).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn destroy_by_id(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    worklog: Worklog,
    request: Request,
) -> laravel::Result<Response> {
    if worklog.issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    user.authorize(WorklogPolicy::delete, &worklog).await?;
    delete_worklog(issue, worklog, &user).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}
