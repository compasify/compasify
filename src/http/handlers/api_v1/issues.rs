use std::collections::HashMap;

use laravel::broadcast;
use laravel::db;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, Valid, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue_with_options, resolve_mentioned_targets};
use crate::actions::issues::update::{UpdateIssueParams, record_activity, update_issue};
use crate::actions::issues::worklog::parse_jira_duration;
use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::events::IssueCommented;
use crate::models::{
    ActivityAction, Comment, Issue, IssueActivity, IssueKeyRedirect, IssuePolicy, IssueType, IssueWatcher,
    OrganizationMember, Project, ProjectPolicy, Sprint, SprintState, Status, User, Worklog,
};
use crate::services::jql_executor::{JqlExecError, JqlExecutor, NavigatorIssueDto};
use crate::services::tiptap;
use crate::services::workflow_engine::{TransitionError, TransitionInput, WorkflowEngine};

#[laravel::query]
pub struct ApiIssueSearchQuery {
    #[default]
    pub jql: String,
    #[default = 1]
    #[validate(min_value(1))]
    pub page: u64,
    #[default = 25]
    #[validate(min_value(1), max_value(100))]
    pub per_page: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreIssueInput {
    pub project_id: u64,
    pub issue_type_id: Option<u64>,
    pub status_id: Option<u64>,
    pub priority_id: Option<u64>,
    #[validate(required, max_length(500))]
    pub summary: String,
    pub description: Option<String>,
    pub description_json: Option<Value>,
    pub assignee_id: Option<u64>,
    pub team_id: Option<u64>,
    pub parent_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub sprint_id: Option<u64>,
    pub story_points: Option<f64>,
    pub original_estimate_minutes: Option<i32>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub component_ids: Vec<u64>,
    #[serde(default)]
    pub fix_version_ids: Vec<u64>,
    #[serde(default)]
    pub affects_version_ids: Vec<u64>,
    pub security_level_id: Option<u64>,
    #[serde(default)]
    pub custom_fields: serde_json::Map<String, Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdateIssueInput {
    #[validate(required, max_length(500))]
    pub summary: Sometimes<String>,
    pub issue_type_id: Sometimes<u64>,
    pub status_id: Sometimes<u64>,
    pub priority_id: Sometimes<u64>,
    pub resolution_id: Sometimes<Option<u64>>,
    pub assignee_id: Sometimes<Option<u64>>,
    pub team_id: Sometimes<Option<u64>>,
    pub parent_id: Sometimes<Option<u64>>,
    pub epic_id: Sometimes<Option<u64>>,
    pub sprint_id: Sometimes<Option<u64>>,
    pub story_points: Sometimes<Option<f64>>,
    pub start_date: Sometimes<Option<Date>>,
    pub due_date: Sometimes<Option<Date>>,
    pub labels: Sometimes<Vec<String>>,
    #[serde(default)]
    pub custom_fields: Sometimes<serde_json::Map<String, Value>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiTransitionInput {
    pub transition_id: Option<u64>,
    pub to_status_id: Option<u64>,
    pub status_name: Option<String>,
    pub resolution_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub comment: Option<String>,
    #[serde(default)]
    pub fields: HashMap<String, Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiCommentInput {
    pub body: Option<String>,
    pub body_json: Option<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiWorklogInput {
    pub time_spent_minutes: Option<i32>,
    pub time_spent: Option<String>,
    pub started_at: Option<Timestamp>,
    pub description: Option<String>,
}

pub async fn search(
    Authenticated(mut user): Authenticated<User>,
    Query(q): Query<ApiIssueSearchQuery>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    match JqlExecutor::search_paginated(&user, org.id, &q.jql, q.page, q.per_page).await {
        Ok(page) => Ok(Json::<Paginator<NavigatorIssueDto>>(page).into_response()),
        Err(JqlExecError::Jql(err)) => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "message": err.to_string() })),
        )
            .into_response()),
        Err(JqlExecError::Framework(err)) => Err(err),
    }
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<ApiStoreIssueInput>,
) -> laravel::Result<Created<Issue>> {
    let project = Project::find_or_fail(form.project_id).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let issue_type_id = match form.issue_type_id {
        Some(id) => id,
        None => {
            IssueType::query()
                .filter(
                    IssueType::organization_id.eq(project.organization_id)
                        & IssueType::hierarchy_level.eq(1)
                        & IssueType::is_subtask.eq(false),
                )
                .order_by(IssueType::id.asc())
                .first()
                .await?
                .or_abort(422)?
                .id
        }
    };

    let description_json = match (form.description_json, form.description) {
        (Some(doc), _) => Some(doc),
        (None, Some(text)) if !text.trim().is_empty() => Some(tiptap::plain_text_to_doc(&text)),
        _ => None,
    };

    let issue = create_issue_with_options(
        CreateIssueParams {
            project,
            reporter: user,
            issue_type_id,
            status_id: form.status_id,
            priority_id: form.priority_id,
            summary: form.summary,
            description_json,
            assignee_id: form.assignee_id,
            team_id: form.team_id,
            parent_id: form.parent_id,
            epic_id: form.epic_id,
            story_points: form.story_points,
            original_estimate_minutes: form.original_estimate_minutes,
            start_date: form.start_date,
            due_date: form.due_date,
            labels: form.labels,
            component_ids: form.component_ids,
            fix_version_ids: form.fix_version_ids,
            affects_version_ids: form.affects_version_ids,
            automation_depth: 0,
        },
        form.sprint_id,
        form.custom_fields,
        form.security_level_id,
    )
    .await?;

    Ok(Created(issue))
}

pub async fn show(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Issue>> {
    let mut issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    issue
        .load((
            Issue::project,
            Issue::issue_type,
            Issue::status,
            Issue::priority,
            Issue::assignee,
            Issue::reporter,
            Issue::labels,
        ))
        .await?;
    Ok(Json(issue))
}

pub async fn update_handler(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(mut form): Valid<ApiUpdateIssueInput>,
) -> laravel::Result<Response> {
    let mut issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::update, &issue).await?;
    if form.assignee_id.present().is_some() || form.team_id.present().is_some() {
        user.authorize(IssuePolicy::assign, &issue).await?;
    }

    let project = Project::find_or_fail(issue.project_id).await?;
    if let Sometimes::Present(next_sprint_opt) = form.sprint_id {
        user.authorize(ProjectPolicy::manage_sprints, &project).await?;
        if let Some(sid) = next_sprint_opt {
            let Some(sprint) =
                Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(issue.project_id)).await?
            else {
                invalid!(sprint_id => "Sprint does not belong to this project.");
            };
            if sprint.state == SprintState::Closed {
                invalid!(sprint_id => "Cannot move issue into a closed sprint.");
            }
        }
    }

    if let Sometimes::Present(target_status_id) = form.status_id {
        user.authorize(IssuePolicy::transition, &issue).await?;
        if target_status_id != issue.status_id {
            let res = WorkflowEngine::execute_transition(
                issue,
                &user,
                TransitionInput {
                    to_status_id: Some(target_status_id),
                    resolution_id: form.resolution_id.present().and_then(|r| *r),
                    assignee_id: form.assignee_id.present().and_then(|a| *a),
                    ..Default::default()
                },
                0,
            )
            .await;

            match res {
                Ok(transitioned) => {
                    issue = transitioned;
                }
                Err(TransitionError::NotFound) => return Err(laravel::abort(404)),
                Err(TransitionError::Forbidden(msg)) => {
                    return Ok((StatusCode::FORBIDDEN, Json(json!({ "message": msg }))).into_response());
                }
                Err(TransitionError::Validation {
                    message,
                    requires_screen,
                    requires_comment,
                    missing_fields,
                    transition_fields,
                }) => {
                    return Ok((
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({
                            "message": message,
                            "requires_screen": requires_screen,
                            "requires_comment": requires_comment,
                            "missing_fields": missing_fields,
                            "transition_fields": transition_fields,
                        })),
                    )
                        .into_response());
                }
                Err(TransitionError::Internal(err)) => return Err(err),
            }
        }
        form.status_id = Sometimes::Missing;
    }

    let updated = update_issue(
        issue,
        &user,
        UpdateIssueParams {
            summary: form.summary,
            issue_type_id: form.issue_type_id,
            status_id: form.status_id,
            priority_id: form.priority_id,
            resolution_id: form.resolution_id,
            assignee_id: form.assignee_id,
            team_id: form.team_id,
            parent_id: form.parent_id,
            epic_id: form.epic_id,
            sprint_id: form.sprint_id,
            story_points: form.story_points,
            start_date: form.start_date,
            due_date: form.due_date,
            labels: form.labels,
            custom_fields: form.custom_fields,
            ..Default::default()
        },
        0,
    )
    .await?;

    Ok(Json(updated).into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::delete, &issue).await?;
    let id = issue.id;
    let ikey = issue.key.clone();
    issue.delete().await?;
    Ok(Json(json!({ "deleted": true, "id": id, "key": ikey })))
}

pub async fn transitions(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(form): Valid<ApiTransitionInput>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let mut to_status_id = form.to_status_id;
    if to_status_id.is_none()
        && form.transition_id.is_none()
        && let Some(ref sname) = form.status_name
    {
        let statuses = Status::query()
            .filter(Status::organization_id.eq(issue.organization_id))
            .get()
            .await?;
        if let Some(found) = statuses.into_iter().find(|s| s.name.eq_ignore_ascii_case(sname.trim())) {
            to_status_id = Some(found.id);
        }
    }

    let res = WorkflowEngine::execute_transition(
        issue,
        &user,
        TransitionInput {
            transition_id: form.transition_id,
            to_status_id,
            resolution_id: form.resolution_id,
            assignee_id: form.assignee_id,
            comment: form.comment,
            fields: form.fields,
            ..Default::default()
        },
        0,
    )
    .await;

    match res {
        Ok(updated) => Ok(Json(updated).into_response()),
        Err(TransitionError::NotFound) => Err(laravel::abort(404)),
        Err(TransitionError::Forbidden(msg)) => {
            Ok((StatusCode::FORBIDDEN, Json(json!({ "message": msg }))).into_response())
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

pub async fn comments_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Vec<Comment>>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let comments = Comment::query()
        .filter(Comment::issue_id.eq(issue.id))
        .with(Comment::author)
        .order_by(Comment::id.asc())
        .get()
        .await?;
    Ok(Json(comments))
}

pub async fn comments_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(form): Valid<ApiCommentInput>,
) -> laravel::Result<Created<Comment>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::comment, &issue).await?;

    let (body_json, body_text) = match (form.body_json, form.body) {
        (Some(doc), _) => {
            let txt = tiptap::extract_text(&doc);
            if txt.trim().is_empty() {
                invalid!(body => "Comment cannot be empty.");
            }
            (doc, txt)
        }
        (None, Some(txt)) if !txt.trim().is_empty() => {
            let trimmed = txt.trim().to_owned();
            (tiptap::plain_text_to_doc(&trimmed), trimmed)
        }
        _ => invalid!(body => "Comment cannot be empty."),
    };

    let mentions = tiptap::extract_mentions(&body_json);
    let (mentioned_user_ids, mentioned_team_ids) = resolve_mentioned_targets(issue.organization_id, &mentions).await?;
    let excerpt: String = body_text.chars().take(180).collect();

    let comment = db::transaction(async |_| {
        let c = create!(Comment {
            issue_id: issue.id,
            author_id: user.id,
            body_json: body_json.clone(),
            body_text: &body_text,
        })
        .await?;
        IssueWatcher::watch(issue.id, user.id).await?;
        for &uid in &mentioned_user_ids {
            IssueWatcher::watch(issue.id, uid).await?;
        }
        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(user.id),
            action: ActivityAction::Commented,
            field_name: Some("comment"),
            new_value: Some(json!(c.id)),
            new_display: Some(excerpt.clone()),
            created_at: laravel::now(),
        })
        .await?;
        Ok(c)
    })
    .await?;

    let _ = broadcast::event(IssueCommented {
        issue_id: issue.id,
        comment_id: comment.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key,
        actor_id: user.id,
        excerpt,
        mentioned_user_ids,
        mentioned_team_ids,
        automation_depth: 0,
    })
    .await;

    Ok(Created(comment))
}

pub async fn worklogs_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Vec<Worklog>>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let logs = Worklog::query()
        .filter(Worklog::issue_id.eq(issue.id))
        .with(Worklog::author)
        .order_by(Worklog::started_at.desc())
        .get()
        .await?;
    Ok(Json(logs))
}

pub async fn worklogs_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(form): Valid<ApiWorklogInput>,
) -> laravel::Result<Created<Worklog>> {
    let mut issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::work, &issue).await?;

    let minutes = form
        .time_spent_minutes
        .or_else(|| form.time_spent.as_deref().and_then(parse_jira_duration))
        .unwrap_or(0);
    if minutes <= 0 {
        invalid!(time_spent_minutes => "Time spent must be greater than 0 minutes.");
    }
    let started_at = form.started_at.unwrap_or_else(|| laravel::now().into());
    let next_spent = issue.time_spent_minutes + minutes;
    let next_rem = issue.remaining_estimate_minutes.map(|r| (r - minutes).max(0));

    let worklog = db::transaction(async |_| {
        let w = create!(Worklog {
            issue_id: issue.id,
            author_id: user.id,
            time_spent_minutes: minutes,
            started_at,
            description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
        update!(issue {
            time_spent_minutes: next_spent,
            remaining_estimate_minutes: next_rem,
        })
        .await?;
        record_activity(
            issue.id,
            user.id,
            "time_spent_minutes",
            None,
            Some(json!(minutes)),
            None,
            Some(format!("{minutes}m")),
        )
        .await?;
        Ok(w)
    })
    .await?;

    Ok(Created(worklog))
}

async fn resolve_issue_param(user: &mut User, raw_key: &str) -> laravel::Result<Issue> {
    let trimmed = raw_key.trim();
    if let Ok(id) = trimmed.parse::<u64>() {
        return Issue::find_or_fail(id).await;
    }

    let upper = trimmed.to_ascii_uppercase();
    let org = ensure_user_has_organization(user).await?;

    if let Some(issue) = Issue::first_where(Issue::organization_id.eq(org.id) & Issue::key.eq(&upper)).await? {
        return Ok(issue);
    }

    if let Some(redir) = IssueKeyRedirect::first_where(
        IssueKeyRedirect::organization_id.eq(org.id) & IssueKeyRedirect::old_key.eq(&upper),
    )
    .await?
    {
        return Issue::find_or_fail(redir.issue_id).await;
    }

    // Fallback: check any org the user belongs to
    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;
    if !org_ids.is_empty()
        && let Some(issue) = Issue::first_where(Issue::organization_id.is_in(org_ids) & Issue::key.eq(&upper)).await?
    {
        return Ok(issue);
    }

    Err(laravel::abort(404))
}
