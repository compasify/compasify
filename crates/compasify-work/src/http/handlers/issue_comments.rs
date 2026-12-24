use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::resolve_mentioned_targets;
use crate::events::{IssueCommented, IssueUpdated};
use crate::http::handlers::issue_commands::apply_quick_actions;
use crate::models::{
    ActivityAction, Comment, CommentPolicy, Issue, IssueActivity, IssuePolicy, IssueWatcher, Project, ProjectPolicy,
    User,
};
use crate::services::quick_actions::parse_quick_actions;
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCommentInput {
    pub body_json: Option<Value>,
    pub body_text: Option<String>,
    pub parent_comment_id: Option<u64>,
    #[serde(default)]
    pub is_internal: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateCommentInput {
    pub comment_id: Option<u64>,
    pub body_json: Option<Value>,
    pub body_markdown: Option<String>,
    pub body_text: Option<String>,
}

impl UpdateCommentInput {
    fn document(&mut self) -> Option<Value> {
        self.body_json.take().or_else(|| {
            self.body_markdown
                .take()
                .map(|text| tiptap::markdown_to_issue_doc(&text))
        })
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteCommentInput {
    pub comment_id: u64,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreCommentInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::comment, &issue).await?;
    let (form, request) = input.into_parts();

    if form.is_internal {
        let project = Project::find_or_fail(issue.project_id).await?;
        user.authorize(ProjectPolicy::view_internal_notes, &project).await?;
    }
    if let Some(pid) = form.parent_comment_id {
        let parent = Comment::first_where(Comment::id.eq(pid) & Comment::issue_id.eq(issue.id))
            .await?
            .or_abort(404)?;
        if parent.is_internal {
            let project = Project::find_or_fail(issue.project_id).await?;
            user.authorize(ProjectPolicy::view_internal_notes, &project).await?;
        }
    }

    let (mut body_json, mut body_text) = normalize_comment_body(form.body_json, form.body_text)?;

    let today = laravel::now()
        .timestamp()
        .in_tz("UTC")
        .map(|z| z.date())
        .unwrap_or(laravel::time::civil::Date::ZERO);
    let parsed_actions = parse_quick_actions(&body_text, today);
    let mut applied_actions: Vec<String> = Vec::new();
    let is_silent = parsed_actions.silent;

    if !parsed_actions.commands.is_empty() {
        let outcome = apply_quick_actions(&user, issue.clone(), &parsed_actions, false).await?;
        applied_actions = outcome.applied;
        if parsed_actions.remaining_body.is_empty() {
            if request.wants_json() && request.header("x-inertia").is_none() {
                return Ok(Json(json!({
                    "comment": null,
                    "applied_actions": applied_actions,
                    "silent": is_silent,
                }))
                .into_response());
            }
            return Ok(Redirect::back().into_response());
        }
        body_text = parsed_actions.remaining_body;
        body_json = tiptap::plain_text_to_doc(&body_text);
    }

    let mentions = tiptap::extract_mentions(&body_json);
    let (mentioned_user_ids, mentioned_team_ids) = if is_silent {
        (Vec::new(), Vec::new())
    } else {
        resolve_mentioned_targets(issue.organization_id, &mentions).await?
    };

    let excerpt: String = body_text.chars().take(180).collect();

    let comment = db::transaction(async |_| {
        let comment = create!(Comment {
            issue_id: issue.id,
            author_id: user.id,
            parent_comment_id: form.parent_comment_id,
            is_internal: form.is_internal,
            body_json: body_json.clone(),
            body_text: &body_text,
        })
        .await?;

        IssueWatcher::watch(issue.id, user.id).await?;
        watch_mentioned_users(&issue, &mentioned_user_ids).await?;

        if !form.is_internal {
            create!(IssueActivity {
                issue_id: issue.id,
                actor_id: Some(user.id),
                action: ActivityAction::Commented,
                field_name: Some("comment"),
                new_value: Some(json!(comment.id)),
                new_display: Some(excerpt.clone()),
                created_at: laravel::now(),
            })
            .await?;
        }

        Ok(comment)
    })
    .await?;

    if !is_silent && !form.is_internal {
        let _ = broadcast::event(IssueCommented {
            issue_id: issue.id,
            comment_id: comment.id,
            organization_id: issue.organization_id,
            project_id: issue.project_id,
            issue_key: issue.key.clone(),
            actor_id: user.id,
            excerpt,
            mentioned_user_ids,
            mentioned_team_ids,
            automation_depth: 0,
        })
        .to_others()
        .await;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        if !applied_actions.is_empty() || is_silent {
            let mut val = serde_json::to_value(&comment).unwrap_or_else(|_| json!({}));
            if let Some(obj) = val.as_object_mut() {
                obj.insert("applied_actions".into(), json!(applied_actions));
                obj.insert("silent".into(), json!(is_silent));
            }
            return Ok(Created(val).into_response());
        }
        return Ok(Created(comment).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<UpdateCommentInput>,
) -> laravel::Result<Response> {
    let (mut form, request) = input.into_parts();
    let comment_id = form.comment_id.or_abort(422)?;
    let comment = Comment::first_where(Comment::id.eq(comment_id) & Comment::issue_id.eq(issue.id))
        .await?
        .or_abort(404)?;
    perform_update(user, issue, comment, form.document(), form.body_text, &request).await
}

pub async fn update_by_id(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    comment: Comment,
    input: ValidRequest<UpdateCommentInput>,
) -> laravel::Result<Response> {
    if comment.issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    let (mut form, request) = input.into_parts();
    perform_update(user, issue, comment, form.document(), form.body_text, &request).await
}

async fn perform_update(
    user: User,
    issue: Issue,
    mut comment: Comment,
    body_json: Option<Value>,
    body_text: Option<String>,
    request: &Request,
) -> laravel::Result<Response> {
    user.authorize(CommentPolicy::update, &comment).await?;

    let (next_json, next_text) = normalize_comment_body(body_json, body_text)?;
    let (mentioned_user_ids, mentioned_team_ids) = if comment.is_internal {
        (Vec::new(), Vec::new())
    } else {
        newly_mentioned_targets(issue.organization_id, &comment.body_json, &next_json).await?
    };
    let now = laravel::now();
    update!(comment {
        body_json: next_json,
        body_text: &next_text,
        edited_at: Some(now),
    })
    .await?;
    watch_mentioned_users(&issue, &mentioned_user_ids).await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key,
        actor_id: user.id,
        updated_fields: vec!["comment".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids,
        mentioned_team_ids,
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(comment).into_response());
    }

    Ok(Redirect::back().into_response())
}

/// The people and teams an edit adds; anyone already mentioned was told when the comment was first posted.
async fn newly_mentioned_targets(
    organization_id: u64,
    before: &Value,
    after: &Value,
) -> laravel::Result<(Vec<u64>, Vec<u64>)> {
    let (known_users, known_teams) =
        resolve_mentioned_targets(organization_id, &tiptap::extract_mentions(before)).await?;
    let (mut user_ids, mut team_ids) =
        resolve_mentioned_targets(organization_id, &tiptap::extract_mentions(after)).await?;
    user_ids.retain(|id| !known_users.contains(id));
    team_ids.retain(|id| !known_teams.contains(id));
    Ok((user_ids, team_ids))
}

async fn watch_mentioned_users(issue: &Issue, user_ids: &[u64]) -> laravel::Result<()> {
    for &uid in user_ids {
        if let Some(candidate) = User::find(uid).await?
            && IssuePolicy::view(&candidate, issue).await? == Access::allow()
        {
            IssueWatcher::watch(issue.id, uid).await?;
        }
    }
    Ok(())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<DeleteCommentInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let comment = Comment::first_where(Comment::id.eq(form.comment_id) & Comment::issue_id.eq(issue.id))
        .await?
        .or_abort(404)?;
    perform_delete(user, issue, comment, &request).await
}

pub async fn destroy_by_id(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    comment: Comment,
    request: Request,
) -> laravel::Result<Response> {
    if comment.issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    perform_delete(user, issue, comment, &request).await
}

async fn perform_delete(user: User, issue: Issue, comment: Comment, request: &Request) -> laravel::Result<Response> {
    user.authorize(CommentPolicy::delete, &comment).await?;
    comment.delete().await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key,
        actor_id: user.id,
        updated_fields: vec!["comment".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn resolve(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    mut comment: Comment,
    request: Request,
) -> laravel::Result<Response> {
    if comment.issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    user.authorize(IssuePolicy::comment, &issue).await?;
    if comment.is_internal {
        let project = Project::find_or_fail(issue.project_id).await?;
        user.authorize(ProjectPolicy::view_internal_notes, &project).await?;
    }
    update!(comment {
        resolved_at: Some(laravel::now()),
        resolved_by: Some(user.id),
    })
    .await?;
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(comment).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn reopen(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    mut comment: Comment,
    request: Request,
) -> laravel::Result<Response> {
    if comment.issue_id != issue.id {
        return Err(laravel::abort(404));
    }
    user.authorize(IssuePolicy::comment, &issue).await?;
    if comment.is_internal {
        let project = Project::find_or_fail(issue.project_id).await?;
        user.authorize(ProjectPolicy::view_internal_notes, &project).await?;
    }
    update!(comment {
        resolved_at: None::<laravel::time::Timestamp>,
        resolved_by: None::<u64>,
    })
    .await?;
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(comment).into_response());
    }
    Ok(Redirect::back().into_response())
}

fn normalize_comment_body(body_json: Option<Value>, body_text: Option<String>) -> laravel::Result<(Value, String)> {
    match (body_json, body_text) {
        (Some(doc), _) => {
            let text = tiptap::extract_text(&doc);
            if text.trim().is_empty() {
                invalid!(body_json => "Comment cannot be empty.");
            }
            Ok((doc, text))
        }
        (None, Some(text)) if !text.trim().is_empty() => {
            let trimmed = text.trim().to_owned();
            let doc = tiptap::plain_text_to_doc(&trimmed);
            Ok((doc, trimmed))
        }
        _ => invalid!(body_json => "Comment cannot be empty."),
    }
}
