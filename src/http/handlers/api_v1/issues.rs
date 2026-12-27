use std::collections::HashMap;

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, UploadedFile};
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, Valid, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::{
    CreateIssueParams, create_user_issue_with_options, create_user_subtask, lock_issue_write_project,
    resolve_mentioned_targets,
};
use crate::actions::issues::update::{UpdateIssueParams, update_description_optimistic, update_issue_from_api};
use crate::actions::issues::worklog::{log_work, parse_jira_duration};
use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::events::{IssueCommented, IssueUpdated};
use crate::http::guards;
use crate::models::{
    ActivityAction, Attachment, Comment, Issue, IssueActivity, IssueKeyRedirect, IssueLink, IssueLinkType, IssuePolicy,
    IssueType, IssueWatcher, OrganizationMember, Project, ProjectPolicy, Status, User, Worklog,
};
use crate::services::file_storage::{self, UploadPolicy};
use crate::services::jql_executor::{JqlExecError, JqlExecutor, NavigatorIssueDto};
use crate::services::tiptap;
use crate::services::workflow_engine::{TransitionError, TransitionInput, WorkflowEngine};

/// Text sent as Markdown or as plain characters, as the document the issue editor stores.
fn text_document(markdown: Option<String>, plain: Option<String>) -> Option<Value> {
    let is_filled = |text: &String| !text.trim().is_empty();
    markdown
        .filter(is_filled)
        .map(|text| tiptap::markdown_to_issue_doc(&text))
        .or_else(|| plain.filter(is_filled).map(|text| tiptap::plain_text_to_doc(&text)))
}

#[laravel::query]
pub struct ApiIssueSearchQuery {
    #[default]
    pub jql: String,
    #[default = 1]
    #[validate(min_value(1), max_value(100000000))]
    pub page: u64,
    pub after_id: Option<u64>,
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
    pub description_markdown: Option<String>,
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
    pub description: Option<String>,
    pub description_markdown: Option<String>,
    pub expected_description_version: Option<i32>,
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
    pub original_estimate_minutes: Sometimes<Option<i32>>,
    pub remaining_estimate_minutes: Sometimes<Option<i32>>,
    pub component_ids: Sometimes<Vec<u64>>,
    pub fix_version_ids: Sometimes<Vec<u64>>,
    pub affects_version_ids: Sometimes<Vec<u64>>,
    pub start_date: Sometimes<Option<Date>>,
    pub due_date: Sometimes<Option<Date>>,
    pub scheduling_mode: Sometimes<crate::models::SchedulingMode>,
    pub constraint_type: Sometimes<crate::models::ScheduleConstraintType>,
    pub constraint_date: Sometimes<Option<Date>>,
    pub deadline_date: Sometimes<Option<Date>>,
    pub task_type: Sometimes<crate::models::ScheduleTaskType>,
    pub effort_driven: Sometimes<bool>,
    pub is_inactive: Sometimes<bool>,
    pub percent_complete_mode: Sometimes<crate::models::PercentCompleteMode>,
    pub manual_percent_complete: Sometimes<Option<i32>>,
    pub duration_minutes: Sometimes<Option<i32>>,
    pub duration_unit: Sometimes<crate::models::DurationUnit>,
    pub duration_basis: Sometimes<crate::models::TimeBasis>,
    pub is_milestone: Sometimes<bool>,
    pub leveling_delay_minutes: Sometimes<i32>,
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
    pub body_markdown: Option<String>,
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

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreAttachmentInput {
    #[validate(required, file, max_kilobytes(16384))]
    pub file: UploadedFile,
}

#[laravel::query]
pub struct ApiAttachmentQuery {
    pub download: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreIssueLinkInput {
    pub target_issue_id: Option<u64>,
    pub target_key: Option<String>,
    pub link_type: IssueLinkType,
    pub dependency_type: Option<crate::models::DependencyKind>,
    pub lag_value: Option<f64>,
    pub lag_unit: Option<crate::models::LagUnit>,
    pub lag_basis: Option<crate::models::TimeBasis>,
    pub delay_days: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiWatcherInput {
    pub user_id: Option<u64>,
}

#[laravel::query]
pub struct ApiWatcherDeleteQuery {
    pub user_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreSubtaskInput {
    #[validate(required, max_length(500))]
    pub summary: String,
    pub description: Option<String>,
    pub description_markdown: Option<String>,
    pub description_json: Option<Value>,
    pub issue_type_id: Option<u64>,
    pub priority_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub story_points: Option<f64>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    #[serde(default)]
    pub labels: Vec<String>,
}

pub async fn work_queue(
    Authenticated(mut user): Authenticated<User>,
    Query(mut q): Query<ApiIssueSearchQuery>,
    request: Request,
) -> laravel::Result<Response> {
    laravel::abort_unless(user.is_agent(), 403)?;
    laravel::abort_unless(q.jql.is_empty(), 422)?;
    if let Some(after) = q.after_id {
        laravel::abort_unless(q.page == 1 && after <= i64::MAX as u64, 422)?;
        let org = ensure_user_has_organization(&mut user).await?;
        let allowed = guards::token_allowed_project_ids(&request).or_abort(403)?;
        let (items, next) = JqlExecutor::assignment_batch(&user, org.id, allowed, after, q.per_page)
            .await
            .map_err(|err| match err {
                JqlExecError::Framework(error) => error,
                JqlExecError::Jql(_) => laravel::abort(500),
            })?;
        let rows = items.iter().map(agent_search_row).collect::<Vec<_>>();
        return Ok(Json(json!({"data":rows,"next_after_id":next})).into_response());
    }
    q.jql = "assignee = currentUser() AND resolution IS EMPTY ORDER BY updated ASC".to_owned();
    issue_page(user, q, request).await
}

pub async fn search(
    Authenticated(user): Authenticated<User>,
    Query(q): Query<ApiIssueSearchQuery>,
    request: Request,
) -> laravel::Result<Response> {
    laravel::abort_unless(q.after_id.is_none(), 422)?;
    issue_page(user, q, request).await
}

async fn issue_page(mut user: User, q: ApiIssueSearchQuery, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let allowed = guards::token_allowed_project_ids(&request);
    laravel::abort_unless(!user.is_agent() || allowed.is_some(), 403)?;
    match JqlExecutor::search_paginated_scoped(&user, org.id, allowed, &q.jql, q.page, q.per_page).await {
        Ok(page) => {
            if user.is_agent() {
                let rows = page.items().iter().map(agent_search_row).collect::<Vec<_>>();
                return Ok(
                    Json(Paginator::new(rows, page.total(), page.per_page(), page.current_page())).into_response(),
                );
            }
            Ok(Json::<Paginator<NavigatorIssueDto>>(page).into_response())
        }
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
    input: ValidRequest<ApiStoreIssueInput>,
) -> laravel::Result<Created<Issue>> {
    let (form, request) = input.into_parts();
    if guards::token_allowed_project_ids(&request).is_some_and(|allowed| !allowed.contains(&form.project_id)) {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }
    let project = Project::find_or_fail(form.project_id).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let issue_type_id = match form.issue_type_id {
        Some(id) => id,
        None => {
            IssueType::for_project(&project, &[])
                .await?
                .into_iter()
                .filter(|t| t.hierarchy_level == 1 && !t.is_subtask)
                .min_by_key(|t| t.id)
                .or_abort(422)?
                .id
        }
    };

    let description_json = form
        .description_json
        .or_else(|| text_document(form.description_markdown, form.description));

    let issue = create_user_issue_with_options(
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

fn agent_search_row(i: &NavigatorIssueDto) -> Value {
    json!({
        "id":i.id, "key":i.key, "summary":i.summary, "project_id":i.project_id,
        "status":i.status.name, "priority":i.priority.name, "issue_type":i.issue_type.name,
        "reporter":{"id":i.reporter.id,"name":i.reporter.name},
        "assignee":i.assignee.as_ref().map(|u| json!({"id":u.id,"name":u.name})),
        "updated_at":i.updated_at,
    })
}

fn agent_issue(i: &Issue) -> Value {
    json!({
        "id":i.id, "key":i.key, "summary":i.summary, "project_id":i.project_id,
        "status_id":i.status_id, "priority_id":i.priority_id, "issue_type_id":i.issue_type_id,
        "reporter":{"id":i.reporter.id,"name":i.reporter.name},
        "assignee":i.assignee.as_ref().map(|u| json!({"id":u.id,"name":u.name})),
        "description_json":i.description_json.as_ref().map(crate::services::tiptap::agent_document),
        "updated_at":i.updated_at,
    })
}

pub async fn show(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Response> {
    let mut issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    if user.is_agent() {
        issue.load((Issue::assignee, Issue::reporter)).await?;
        return Ok(Json(agent_issue(&issue)).into_response());
    }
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
    Ok(Json(issue).into_response())
}

pub async fn update_handler(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    input: ValidRequest<ApiUpdateIssueInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let issue = resolve_issue_param(&mut user, &key).await?;
    laravel::abort_unless(
        guards::token_allowed_project_ids(&request).is_none_or(|allowed| allowed.contains(&issue.project_id)),
        404,
    )?;
    let params = UpdateIssueParams {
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
        original_estimate_minutes: form.original_estimate_minutes,
        remaining_estimate_minutes: form.remaining_estimate_minutes,
        component_ids: form.component_ids,
        fix_version_ids: form.fix_version_ids,
        affects_version_ids: form.affects_version_ids,
        start_date: form.start_date,
        due_date: form.due_date,
        scheduling_mode: form.scheduling_mode,
        constraint_type: form.constraint_type,
        constraint_date: form.constraint_date,
        deadline_date: form.deadline_date,
        task_type: form.task_type,
        effort_driven: form.effort_driven,
        is_inactive: form.is_inactive,
        percent_complete_mode: form.percent_complete_mode,
        manual_percent_complete: form.manual_percent_complete,
        duration_minutes: form.duration_minutes,
        duration_unit: form.duration_unit,
        duration_basis: form.duration_basis,
        is_milestone: form.is_milestone,
        leveling_delay_minutes: form.leveling_delay_minutes,
        labels: form.labels,
        custom_fields: form.custom_fields,
        ..Default::default()
    };
    let changes_description = form.description.is_some() || form.description_markdown.is_some();
    let result = match changes_description.then(|| text_document(form.description_markdown, form.description)) {
        None => update_issue_from_api(issue, &user, params).await,
        Some(doc) => {
            // One transaction, so a stale description or a refused field leaves the issue untouched.
            let outcome = Box::pin(db::transaction(async |_| {
                lock_issue_write_project(issue.project_id).await?;
                let expected = form.expected_description_version.unwrap_or(issue.description_version);
                match update_description_optimistic(issue, &user, doc, expected).await? {
                    Ok(described) => update_issue_from_api(described, &user, params).await.map(Ok),
                    Err(conflict) => Ok(Err(conflict)),
                }
            }))
            .await;
            match outcome {
                Ok(Ok(updated)) => Ok(updated),
                Ok(Err(conflict)) => {
                    return Ok((
                        StatusCode::CONFLICT,
                        Json(json!({
                            "message": "The description changed since it was read. Read the issue again and retry.",
                            "current_description_version": conflict.current_description_version,
                        })),
                    )
                        .into_response());
                }
                Err(err) => Err(err),
            }
        }
    };

    match result {
        Ok(updated) => Ok(Json(updated).into_response()),
        Err(err) => match TransitionError::from_laravel_error(err) {
            TransitionError::NotFound => Err(laravel::abort(404)),
            TransitionError::Forbidden(message) => {
                Ok((StatusCode::FORBIDDEN, Json(json!({ "message": message }))).into_response())
            }
            TransitionError::Validation {
                message,
                requires_screen,
                requires_comment,
                missing_fields,
                transition_fields,
            } => Ok((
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
            TransitionError::Internal(err) => Err(err),
        },
    }
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Value>> {
    let mut issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::delete, &issue).await?;
    let id = issue.id;
    let ikey = issue.key.clone();
    update!(issue {
        deleted_at: Some(laravel::now()),
        deleted_by: Some(user.id),
    })
    .await?;
    compasify_work_core::listeners::project_issues::announce_project_issues(issue.project_id).await;
    Ok(Json(json!({ "deleted": true, "trashed": true, "id": id, "key": ikey })))
}

pub async fn transitions_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let project = Project::find_or_fail(issue.project_id).await?;
    let transitions = WorkflowEngine::available_transitions(&user, &project, &issue).await?;
    Ok(Json(json!({
        "issue_id": issue.id,
        "issue_key": issue.key,
        "current_status_id": issue.status_id,
        "transitions": transitions,
    })))
}

pub async fn transitions(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    input: ValidRequest<ApiTransitionInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let issue = resolve_issue_param(&mut user, &key).await?;
    laravel::abort_unless(
        guards::token_allowed_project_ids(&request).is_none_or(|allowed| allowed.contains(&issue.project_id)),
        404,
    )?;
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
) -> laravel::Result<Json<Vec<Value>>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let project = Project::find_or_fail(issue.project_id).await?;
    let can_view_internal = user.can(ProjectPolicy::view_internal_notes, &project).await?;
    let mut query = Comment::query().filter(Comment::issue_id.eq(issue.id));
    if !can_view_internal {
        query = query.filter(Comment::is_internal.eq(false));
    }
    let mut comments = query.with(Comment::author).order_by(Comment::id.asc()).get().await?;
    let imported = crate::actions::sync::graph::content::Authors::for_issue(&issue).await?;
    if imported.has_journals() {
        comments.sort_by_cached_key(|c| (c.created_at, imported.source_order("comment", c.id)));
    }
    Ok(Json(
        comments
            .into_iter()
            .map(|item| imported.api("comment", json!(item)))
            .collect(),
    ))
}

pub async fn comments_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(form): Valid<ApiCommentInput>,
) -> laravel::Result<Created<Comment>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::comment, &issue).await?;

    let markdown = form
        .body_markdown
        .filter(|text| !text.trim().is_empty())
        .map(|text| tiptap::markdown_to_issue_doc(&text));
    let (body_json, body_text) = match (form.body_json.or(markdown), form.body) {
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
) -> laravel::Result<Json<Vec<Value>>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let logs = Worklog::query()
        .filter(Worklog::issue_id.eq(issue.id))
        .with(Worklog::author)
        .order_by(Worklog::started_at.desc())
        .get()
        .await?;
    let imported = crate::actions::sync::graph::content::Authors::for_issue(&issue).await?;
    Ok(Json(
        logs.into_iter()
            .map(|item| imported.api("worklog", json!(item)))
            .collect(),
    ))
}

pub async fn worklogs_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(form): Valid<ApiWorklogInput>,
) -> laravel::Result<Created<Worklog>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::work, &issue).await?;

    let minutes = form
        .time_spent_minutes
        .or_else(|| form.time_spent.as_deref().and_then(parse_jira_duration))
        .unwrap_or(0);
    if minutes <= 0 {
        invalid!(time_spent_minutes => "Time spent must be greater than 0 minutes.");
    }
    let started_at = form.started_at.unwrap_or_else(|| laravel::now().into());
    let (_, worklog) = log_work(issue, &user, minutes, started_at, form.description, None).await?;

    Ok(Created(worklog))
}

pub async fn attachments_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Vec<Value>>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let items = Attachment::query()
        .filter(Attachment::issue_id.eq(issue.id) & Attachment::deleted_at.is_null())
        .order_by(Attachment::id.asc())
        .get()
        .await?;
    let imported = crate::actions::sync::graph::content::Authors::for_issue(&issue).await?;
    let issue_key = issue.key.clone();
    let payload = items
        .into_iter()
        .map(|a| {
            json!({
                "id": a.id,
                "issue_id": a.issue_id,
                "uploader_id": a.uploader_id,
                "filename": a.filename,
                "mime_type": a.mime_type,
                "size_bytes": a.size_bytes,
                "created_at": a.created_at,
                "url": format!("/api/v1/issues/{issue_key}/attachments/{}", a.id),
                "download_url": format!("/api/v1/issues/{issue_key}/attachments/{}?download=1", a.id),
            })
        })
        .map(|item| imported.api("attachment", item))
        .collect();
    Ok(Json(payload))
}

pub async fn attachments_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(form): Valid<ApiStoreAttachmentInput>,
) -> laravel::Result<Created<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::update, &issue).await?;

    let filename = form.file.client_name().to_owned();
    let bytes = form.file.bytes().await?;
    let dir = format!("attachments/{}", issue.id);
    let attachment = db::transaction(async |_| {
        crate::actions::sync::snapshot::fence::issue_file(&issue).await?;
        let stored = match file_storage::store_validated_bytes(
            issue.organization_id,
            &dir,
            None,
            &filename,
            &bytes,
            UploadPolicy::Attachment,
        )
        .await?
        {
            Ok(stored) => stored,
            Err(rejection) => invalid!(file => rejection.message),
        };

        let attachment = create!(Attachment {
            issue_id: issue.id,
            uploader_id: user.id,
            filename: &filename,
            storage_disk: &stored.storage_disk,
            storage_path: &stored.storage_path,
            mime_type: &stored.mime_type,
            size_bytes: stored.size_bytes,
            created_at: laravel::now(),
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(user.id),
            action: ActivityAction::Attached,
            field_name: Some("attachment"),
            new_value: Some(json!(attachment.id)),
            new_display: Some(filename.clone()),
            created_at: laravel::now(),
        })
        .await?;

        Ok(attachment)
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: user.id,
        updated_fields: vec!["attachments".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    Ok(Created(json!({
        "id": attachment.id,
        "issue_id": attachment.issue_id,
        "filename": attachment.filename,
        "mime_type": attachment.mime_type,
        "size_bytes": attachment.size_bytes,
        "url": format!("/api/v1/issues/{}/attachments/{}", issue.key, attachment.id),
        "download_url": format!("/api/v1/issues/{}/attachments/{}?download=1", issue.key, attachment.id),
    })))
}

pub async fn attachments_show(
    Authenticated(mut user): Authenticated<User>,
    Params((key, attachment_id)): Params<(String, u64)>,
    Query(q): Query<ApiAttachmentQuery>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let attachment = Attachment::find_or_fail(attachment_id).await?;
    if attachment.issue_id != issue.id || attachment.is_deleted() {
        return Err(laravel::abort(404));
    }

    let download_name = (q.download.as_deref() == Some("1")).then_some(attachment.filename.as_str());
    file_storage::imported::issue_response(&attachment, download_name).await
}

pub async fn attachments_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((key, attachment_id)): Params<(String, u64)>,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::update, &issue).await?;
    let mut attachment = Attachment::find_or_fail(attachment_id).await?;
    if attachment.issue_id != issue.id || attachment.is_deleted() {
        return Err(laravel::abort(404));
    }

    let id = attachment.id;
    let filename = attachment.filename.clone();
    update!(attachment {
        deleted_at: Some(laravel::now()),
        deleted_by: Some(user.id),
    })
    .await?;

    let _ = create!(IssueActivity {
        issue_id: issue.id,
        actor_id: Some(user.id),
        action: ActivityAction::Attached,
        field_name: Some("attachment"),
        old_display: Some(filename),
        created_at: laravel::now(),
    })
    .await;

    Ok(Json(json!({ "deleted": true, "trashed": true, "id": id })))
}

pub async fn resolve_link_issue(user: &mut User, key: &str, scope: Option<&[u64]>) -> laravel::Result<Issue> {
    let issue = resolve_issue_param(user, key).await?;
    if scope.is_some_and(|allowed| !allowed.contains(&issue.project_id)) {
        return Err(laravel::abort(404));
    }
    Ok(issue)
}

pub async fn links_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let scope = guards::token_allowed_project_ids(&request);
    let issue = resolve_link_issue(&mut user, &key, scope).await?;
    user.authorize(IssuePolicy::view, &issue).await?;

    let outward_raw = IssueLink::query()
        .filter(IssueLink::source_issue_id.eq(issue.id))
        .order_by(IssueLink::id.asc())
        .get()
        .await?;
    let inward_raw = IssueLink::query()
        .filter(IssueLink::target_issue_id.eq(issue.id))
        .order_by(IssueLink::id.asc())
        .get()
        .await?;

    let mut outward = Vec::new();
    for link in outward_raw {
        if let Some(target) = Issue::find(link.target_issue_id).await?
            && scope.is_none_or(|allowed| allowed.contains(&target.project_id))
            && target.deleted_at.is_none()
            && IssuePolicy::view(&user, &target).await? == Access::allow()
        {
            outward.push(json!({
                "id": link.id,
                "direction": "outward",
                "link_type": link.link_type,
                "delay_days": link.delay_days,
                "target_issue_id": target.id,
                "target_key": target.key,
                "target_summary": target.summary,
                "created_at": link.created_at,
            }));
        }
    }

    let mut inward = Vec::new();
    for link in inward_raw {
        if let Some(source) = Issue::find(link.source_issue_id).await?
            && scope.is_none_or(|allowed| allowed.contains(&source.project_id))
            && source.deleted_at.is_none()
            && IssuePolicy::view(&user, &source).await? == Access::allow()
        {
            inward.push(json!({
                "id": link.id,
                "direction": "inward",
                "link_type": link.link_type,
                "delay_days": link.delay_days,
                "source_issue_id": source.id,
                "source_key": source.key,
                "source_summary": source.summary,
                "created_at": link.created_at,
            }));
        }
    }

    Ok(Json(json!({ "outward": outward, "inward": inward })))
}

pub async fn links_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Created<IssueLink>> {
    let form: ApiStoreIssueLinkInput = request.validate().await?;
    let scope = guards::token_allowed_project_ids(&request);
    let issue = resolve_link_issue(&mut user, &key, scope).await?;
    user.authorize(IssuePolicy::link, &issue).await?;

    let link = db::transaction(async |_| {
        let org_id = issue.organization_id as i64;
        db::query!("SELECT id FROM organizations WHERE id = {org_id} FOR NO KEY UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;

        let target = if let Some(tid) = form.target_issue_id {
            Issue::first_where(
                Issue::id.eq(tid) & Issue::organization_id.eq(issue.organization_id) & Issue::deleted_at.is_null(),
            )
            .await?
        } else if let Some(ref target_key) = form.target_key {
            let upper = target_key.trim().to_uppercase();
            Issue::first_where(
                Issue::key.eq(&upper) & Issue::organization_id.eq(issue.organization_id) & Issue::deleted_at.is_null(),
            )
            .await?
        } else {
            None
        };
        let target = match target.filter(|issue| scope.is_none_or(|allowed| allowed.contains(&issue.project_id))) {
            Some(target) if user.can(IssuePolicy::view, &target).await? => target,
            _ => invalid!(target_key => "Target issue not found in this organization."),
        };

        if target.id == issue.id {
            invalid!(target_key => "An issue cannot be linked to itself.");
        }

        let exists = IssueLink::query()
            .filter(
                IssueLink::source_issue_id.eq(issue.id)
                    & IssueLink::target_issue_id.eq(target.id)
                    & IssueLink::link_type.eq(form.link_type),
            )
            .exists()
            .await?;
        if exists {
            invalid!(target_key => "This issue link already exists.");
        }

        let is_schedule_link = matches!(form.link_type, IssueLinkType::Blocks | IssueLinkType::Precedes);
        let dependency_type = if is_schedule_link {
            form.dependency_type.unwrap_or(crate::models::DependencyKind::Fs)
        } else {
            crate::models::DependencyKind::Fs
        };
        let lag_unit = if is_schedule_link {
            form.lag_unit.unwrap_or(crate::models::LagUnit::Day)
        } else {
            crate::models::LagUnit::Day
        };
        let lag_basis = if is_schedule_link {
            form.lag_basis.unwrap_or(crate::models::TimeBasis::Working)
        } else {
            crate::models::TimeBasis::Working
        };
        let lag_value = if is_schedule_link {
            form.lag_value.or_else(|| form.delay_days.map(f64::from)).unwrap_or(0.0)
        } else {
            0.0
        };
        if !lag_value.is_finite() || lag_value.abs() > 525_600.0 {
            invalid!(lag_value => "Lag exceeds the allowed range.");
        }
        let delay_days = if is_schedule_link {
            match lag_unit {
                crate::models::LagUnit::Day => lag_value.round() as i32,
                crate::models::LagUnit::Week => (lag_value * 5.0).round() as i32,
                _ => 0,
            }
        } else {
            0
        };

        if is_schedule_link
            && crate::actions::issues::dependencies::closes_cycle_for_kind(
                &issue,
                &target,
                false,
                dependency_type,
                None,
            )
            .await?
        {
            invalid!(target_key => "This dependency would create a cycle.");
        }

        let link = create!(IssueLink {
            source_issue_id: issue.id,
            target_issue_id: target.id,
            link_type: form.link_type,
            delay_days,
            dependency_type,
            lag_value,
            lag_unit,
            lag_basis,
            created_by: user.id,
            created_at: laravel::now(),
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(user.id),
            action: ActivityAction::Linked,
            field_name: Some("link"),
            new_value: Some(json!(target.key)),
            new_display: Some(format!("{:?} {}", form.link_type, target.key)),
            created_at: laravel::now(),
        })
        .await?;

        Ok(link)
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key,
        actor_id: user.id,
        updated_fields: vec!["links".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    Ok(Created(link))
}

pub async fn links_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((key, link_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let scope = guards::token_allowed_project_ids(&request);
    let issue = resolve_link_issue(&mut user, &key, scope).await?;
    user.authorize(IssuePolicy::link, &issue).await?;
    let link = IssueLink::find_or_fail(link_id).await?;
    let other_id = if link.source_issue_id == issue.id {
        link.target_issue_id
    } else if link.target_issue_id == issue.id {
        link.source_issue_id
    } else {
        return Err(laravel::abort(404));
    };
    if let Some(allowed) = scope
        && !allowed.contains(&Issue::find_or_fail(other_id).await?.project_id)
    {
        return Err(laravel::abort(404));
    }
    let id = link.id;
    link.delete().await?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

pub async fn watchers_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;

    let watcher_ids = IssueWatcher::watcher_ids(issue.id).await?;
    let watchers = if watcher_ids.is_empty() {
        Vec::new()
    } else {
        User::find_many(watcher_ids)
            .await?
            .into_iter()
            .map(|u| u.to_summary())
            .collect()
    };

    Ok(Json(json!({
        "issue_id": issue.id,
        "count": watchers.len(),
        "watchers": watchers,
    })))
}

pub async fn watchers_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Valid(form): Valid<ApiWatcherInput>,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let target_id = form.user_id.unwrap_or(user.id);

    if target_id == user.id {
        user.authorize(IssuePolicy::view, &issue).await?;
    } else {
        user.authorize(IssuePolicy::manage_watchers, &issue).await?;
        let in_org = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(issue.organization_id)
                    & OrganizationMember::user_id.eq(target_id),
            )
            .exists()
            .await?;
        if !in_org {
            invalid!(user_id => "Watcher must be a member of this organization.");
        }
    }

    IssueWatcher::watch(issue.id, target_id).await?;
    Ok(Json(json!({ "watching": true, "user_id": target_id })))
}

pub async fn watchers_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    Query(q): Query<ApiWatcherDeleteQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let body_uid = request.json::<ApiWatcherInput>().ok().and_then(|v| v.user_id);
    let target_id = body_uid.or(q.user_id).unwrap_or(user.id);

    if target_id == user.id {
        user.authorize(IssuePolicy::view, &issue).await?;
    } else {
        user.authorize(IssuePolicy::manage_watchers, &issue).await?;
    }

    IssueWatcher::unwatch(issue.id, target_id).await?;
    Ok(Json(json!({ "watching": false, "user_id": target_id })))
}

pub async fn subtasks_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let scope = guards::token_allowed_project_ids(&request);
    let parent = resolve_issue_param(&mut user, &key).await?;
    laravel::abort_unless(scope.is_none_or(|allowed| allowed.contains(&parent.project_id)), 404)?;
    user.authorize(IssuePolicy::view, &parent).await?;

    let children = Issue::query()
        .filter(Issue::parent_id.eq(parent.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .order_by(Issue::id.asc());
    let children = if let Some(allowed) = scope {
        children.filter(Issue::project_id.is_in(allowed))
    } else {
        children
    };
    let raw = if user.is_agent() {
        children
            .filter(Issue::project_id.eq(parent.project_id))
            .with((Issue::assignee, Issue::reporter))
            .get()
            .await?
    } else {
        children
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .get()
            .await?
    };
    let mut visible = Vec::new();
    for child in raw {
        if user.can(IssuePolicy::view, &child).await? {
            visible.push(child);
        }
    }
    if user.is_agent() {
        return Ok(Json(visible.iter().map(agent_issue).collect::<Vec<_>>()).into_response());
    }
    Ok(Json(visible).into_response())
}

pub async fn subtasks_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    input: ValidRequest<ApiStoreSubtaskInput>,
) -> laravel::Result<Created<Issue>> {
    let (form, request) = input.into_parts();
    let parent = resolve_issue_param(&mut user, &key).await?;
    laravel::abort_unless(
        guards::token_allowed_project_ids(&request).is_none_or(|allowed| allowed.contains(&parent.project_id)),
        404,
    )?;
    user.authorize(IssuePolicy::view, &parent).await?;
    let project = Project::find_or_fail(parent.project_id).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let issue_type_id = match form.issue_type_id {
        Some(id) => id,
        None => {
            IssueType::for_project(&project, &[])
                .await?
                .into_iter()
                .find(|t| t.is_subtask || t.hierarchy_level == 0)
                .or_abort(422)?
                .id
        }
    };

    let description_json = form
        .description_json
        .or_else(|| text_document(form.description_markdown, form.description));

    let subtask = create_user_subtask(CreateIssueParams {
        project,
        reporter: user,
        issue_type_id,
        status_id: None,
        priority_id: form.priority_id,
        summary: form.summary,
        description_json,
        assignee_id: form.assignee_id,
        team_id: None,
        parent_id: Some(parent.id),
        epic_id: None,
        story_points: form.story_points,
        original_estimate_minutes: None,
        start_date: form.start_date,
        due_date: form.due_date,
        labels: form.labels,
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    Ok(Created(subtask))
}

pub(crate) async fn issue_dev_links_payload(user: &User, issue: &Issue) -> laravel::Result<Value> {
    user.authorize(IssuePolicy::view, issue).await?;

    let dev_links = crate::models::IssueDevLink::query()
        .filter(
            crate::models::IssueDevLink::issue_id.eq(issue.id)
                & crate::models::IssueDevLink::verified_source_association(),
        )
        .order_by(crate::models::IssueDevLink::occurred_at.desc())
        .limit(50)
        .get()
        .await?;

    let pipelines = crate::models::DevPipeline::query()
        .filter(
            crate::models::DevPipeline::issue_id.eq(issue.id)
                & crate::models::DevPipeline::project_id.eq(issue.project_id)
                & crate::models::DevPipeline::organization_id.eq(issue.organization_id)
                & crate::services::enterprise_integrations::verified_ci_association("dev_pipelines"),
        )
        .order_by(crate::models::DevPipeline::occurred_at.desc())
        .limit(20)
        .get()
        .await?;

    let deployments = crate::models::DevDeployment::query()
        .filter(
            crate::models::DevDeployment::issue_id.eq(issue.id)
                & crate::models::DevDeployment::project_id.eq(issue.project_id)
                & crate::models::DevDeployment::organization_id.eq(issue.organization_id)
                & crate::services::enterprise_integrations::verified_ci_association("dev_deployments"),
        )
        .order_by(crate::models::DevDeployment::occurred_at.desc())
        .limit(20)
        .get()
        .await?;

    let confluence_links = crate::models::IssueConfluenceLink::query()
        .filter(
            crate::models::IssueConfluenceLink::organization_id.eq(issue.organization_id)
                & crate::models::IssueConfluenceLink::issue_id.eq(issue.id),
        )
        .order_by(crate::models::IssueConfluenceLink::id.desc())
        .limit(50)
        .get()
        .await?;

    let gitlab_links = crate::models::GitLabIssueSyncLink::query()
        .filter(
            crate::models::GitLabIssueSyncLink::organization_id.eq(issue.organization_id)
                & crate::models::GitLabIssueSyncLink::issue_id.eq(issue.id),
        )
        .order_by(crate::models::GitLabIssueSyncLink::id.desc())
        .limit(50)
        .get()
        .await?;

    let doc_links = crate::services::docs::linked_docs_for_issue(user, issue).await?;
    let designs = compasify_docs::services::design_library::on_issue(user, issue.organization_id, issue.id).await?;

    Ok(json!({
        "issue_id": issue.id,
        "issue_key": issue.key,
        "dev_links": dev_links,
        "pipelines": pipelines,
        "deployments": deployments,
        "confluence_links": confluence_links,
        "gitlab_links": gitlab_links,
        "doc_links": doc_links,
        "designs": designs,
    }))
}

pub async fn dev_links_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    laravel::abort_unless(
        guards::token_allowed_project_ids(&request).is_none_or(|allowed| allowed.contains(&issue.project_id)),
        404,
    )?;
    Ok(Json(issue_dev_links_payload(&user, &issue).await?))
}

pub(super) async fn resolve_issue_param(user: &mut User, raw_key: &str) -> laravel::Result<Issue> {
    let trimmed = raw_key.trim();
    if let Ok(id) = trimmed.parse::<u64>() {
        let issue = Issue::find_or_fail(id).await?;
        if issue.deleted_at.is_some() {
            return Err(laravel::abort(404));
        }
        return Ok(issue);
    }

    let upper = trimmed.to_ascii_uppercase();
    let org = ensure_user_has_organization(user).await?;

    if let Some(issue) =
        Issue::first_where(Issue::organization_id.eq(org.id) & Issue::key.eq(&upper) & Issue::deleted_at.is_null())
            .await?
    {
        return Ok(issue);
    }

    if let Some(redir) = IssueKeyRedirect::first_where(
        IssueKeyRedirect::organization_id.eq(org.id) & IssueKeyRedirect::old_key.eq(&upper),
    )
    .await?
    {
        let issue = Issue::find_or_fail(redir.issue_id).await?;
        if issue.deleted_at.is_some() {
            return Err(laravel::abort(404));
        }
        return Ok(issue);
    }

    // Fallback: check any org the user belongs to
    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;
    if !org_ids.is_empty()
        && let Some(issue) = Issue::first_where(
            Issue::organization_id.is_in(org_ids) & Issue::key.eq(&upper) & Issue::deleted_at.is_null(),
        )
        .await?
    {
        return Ok(issue);
    }

    Err(laravel::abort(404))
}
