use compasify_agent_runtime::ActionMode;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::{Valid, ValidRequest};
use serde_json::json;

use crate::actions::{agent_approvals, agent_dead_letters};
use crate::models::{AgentAccount, Project, User};

#[laravel::query]
pub struct QueueQuery {
    pub approval_before: Option<i64>,
    pub suggestion_before: Option<i64>,
    pub run_before: Option<i64>,
    pub focus_run: Option<i64>,
    pub event_before: Option<i64>,
    pub dead_before: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PolicyInput {
    pub agent_account_id: Option<u64>,
    pub action: String,
    pub mode: String,
    pub version: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DecisionInput {
    pub version: i64,
    pub decision: String,
    #[validate(required, max_length(500))]
    pub reason: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ControlInput {
    pub version: i64,
    pub command: String,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<QueueQuery>,
    request: Request,
) -> laravel::Result<Response> {
    agent_approvals::require_admin(&user, &project, false).await?;
    let can_edit_policy = agent_approvals::require_admin(&user, &project, true).await.is_ok();
    let (approvals, approval_next) = agent_approvals::queue(&user, &project, query.approval_before).await?;
    let (suggestions, suggestion_next) = agent_approvals::suggestions(&user, &project, query.suggestion_before).await?;
    let (runs, run_next) = agent_approvals::console(&user, &project, query.run_before).await?;
    let (dead_letters, dead_next) = agent_dead_letters::list(&user, &project, query.dead_before).await?;
    let (events, event_next) = if let Some(id) = query.focus_run {
        agent_approvals::event_page(&user, &project, id, query.event_before).await?
    } else {
        (Vec::new(), None)
    };
    let policies = if can_edit_policy {
        agent_approvals::policies(project.id).await?
    } else {
        Vec::new()
    };
    let accounts = if can_edit_policy {
        AgentAccount::query()
            .filter(AgentAccount::project_id.eq(project.id) & AgentAccount::revoked_at.is_null())
            .order_by(AgentAccount::id.asc())
            .limit(100)
            .get()
            .await?
            .into_iter()
            .map(|row| row.id)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(
            Json(json!({"approvals":approvals,"approvalNext":approval_next,"suggestions":suggestions,"suggestionNext":suggestion_next,"runs":runs,
            "runNext":run_next,"policies":policies,"accounts":accounts,"events":events,"eventNext":event_next,"deadLetters":dead_letters,"deadNext":dead_next}))
            .into_response()
            .with_header("cache-control", "private, no-store"),
        );
    }
    Ok(inertia::render(
        "Projects/AgentRuns",
        props! {
            "project" => project, "approvals" => approvals, "approvalNext" => approval_next,
            "suggestions" => suggestions, "suggestionNext" => suggestion_next,
            "runs" => runs,
            "runNext" => run_next, "policies" => policies, "accounts" => accounts, "canEditPolicy" => can_edit_policy,
            "events" => events, "eventNext" => event_next, "focusRun" => query.focus_run, "deadLetters" => dead_letters, "deadNext" => dead_next,
        },
    )
    .into_response()
    .with_header("cache-control", "private, no-store"))
}

pub async fn policy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<PolicyInput>,
) -> laravel::Result<Redirect> {
    agent_approvals::save_policy(
        &user,
        &project,
        input.agent_account_id,
        &input.action,
        match input.mode.as_str() {
            "preview" => ActionMode::Preview,
            "approval" => ActionMode::Approval,
            "automatic" => ActionMode::Automatic,
            _ => return Err(laravel::abort(422)),
        },
        input.version,
    )
    .await?;
    Ok(Redirect::back())
}

pub async fn decide(
    Authenticated(user): Authenticated<User>,
    project: Project,
    form: ValidRequest<DecisionInput>,
) -> laravel::Result<Response> {
    let (input, request) = form.into_parts();
    let id = request
        .route("approval_id")
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .or_abort(404)?;
    let state =
        agent_approvals::decide(&user, &project, id, input.version, &input.decision, input.reason.trim()).await?;
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({"state":state}))
            .into_response()
            .with_header("cache-control", "private, no-store"));
    }
    Ok(Redirect::back().into_response())
}

pub async fn control(
    Authenticated(user): Authenticated<User>,
    project: Project,
    form: ValidRequest<ControlInput>,
) -> laravel::Result<Redirect> {
    let (input, request) = form.into_parts();
    let id = request
        .route("run_id")
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .or_abort(404)?;
    agent_approvals::update_control(&user, &project, id, input.version, &input.command).await?;
    Ok(Redirect::back())
}

pub async fn rollback(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Redirect> {
    let id = request
        .route("run_id")
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .or_abort(404)?;
    agent_approvals::rollback_summary(&user, &project, id).await?;
    Ok(Redirect::back())
}

#[laravel::input]
#[validate(authenticated)]
pub struct RedriveInput {
    pub attempts: i32,
    #[validate(required, max_length(500))]
    pub reason: String,
}

pub async fn redrive(
    Authenticated(user): Authenticated<User>,
    project: Project,
    form: ValidRequest<RedriveInput>,
) -> laravel::Result<Redirect> {
    let (input, request) = form.into_parts();
    let id = request
        .route("delivery_id")
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .or_abort(404)?;
    agent_dead_letters::redrive(&user, &project, id, input.attempts, input.reason.trim()).await?;
    Ok(Redirect::back())
}

pub async fn dismiss_suggestion(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    let id = request
        .route("delivery_id")
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .or_abort(404)?;
    agent_approvals::dismiss_suggestion(&user, &project, id).await?;
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({"dismissed":true}))
            .into_response()
            .with_header("cache-control", "private, no-store"));
    }
    Ok(Redirect::back().into_response())
}
