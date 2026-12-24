//! Issue operations the web app already has, for API callers that name an issue by its key.
//! Each one resolves the key and hands over to the handler behind the same button in the app.

use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use super::issues::resolve_issue_param;
use crate::http::guards;
use crate::http::handlers::issue_checklists::{self, StoreChecklistItemInput, UpdateChecklistItemInput};
use crate::http::handlers::issue_clones::{self, CloneIssueInput};
use crate::http::handlers::issue_comments::{self, UpdateCommentInput};
use crate::http::handlers::issue_moves::{self, MoveIssueInput};
use crate::http::handlers::issue_web_links::{self, StoreIssueWebLinkInput};
use crate::http::handlers::{issue_archives, issue_flags, issue_worklogs, issues};
use crate::models::{Comment, Component, IssuePolicy, IssueWebLink, Project, ProjectPolicy, User, Version, Worklog};

/// The shared handlers answer a browser form with a redirect, so an API caller has to ask for JSON.
#[middleware]
pub async fn require_json_response(request: Request, next: Next) -> laravel::Result<Response> {
    if !request.wants_json() {
        return Err(laravel::abort_with(406, "Send the header Accept: application/json."));
    }
    Ok(next.run(request).await)
}

pub async fn activity(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<issues::IssueActivityPanel>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issues::activity(Authenticated(user), issue).await
}

pub async fn comments_update(
    Authenticated(mut user): Authenticated<User>,
    Params((key, comment)): Params<(String, u64)>,
    input: ValidRequest<UpdateCommentInput>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let comment = Comment::find_or_fail(comment).await?;
    issue_comments::update_by_id(Authenticated(user), issue, comment, input).await
}

pub async fn comments_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((key, comment)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let comment = Comment::find_or_fail(comment).await?;
    issue_comments::destroy_by_id(Authenticated(user), issue, comment, request).await
}

pub async fn comments_resolve(
    Authenticated(mut user): Authenticated<User>,
    Params((key, comment)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let comment = Comment::find_or_fail(comment).await?;
    issue_comments::resolve(Authenticated(user), issue, comment, request).await
}

pub async fn comments_reopen(
    Authenticated(mut user): Authenticated<User>,
    Params((key, comment)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let comment = Comment::find_or_fail(comment).await?;
    issue_comments::reopen(Authenticated(user), issue, comment, request).await
}

pub async fn worklogs_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((key, worklog)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let worklog = Worklog::find_or_fail(worklog).await?;
    issue_worklogs::destroy_by_id(Authenticated(user), issue, worklog, request).await
}

pub async fn checklists_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_checklists::index(Authenticated(user), issue).await
}

pub async fn checklists_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    input: ValidRequest<StoreChecklistItemInput>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_checklists::store(Authenticated(user), issue, input).await
}

pub async fn checklists_update(
    Authenticated(mut user): Authenticated<User>,
    Params((key, _)): Params<(String, u64)>,
    input: ValidRequest<UpdateChecklistItemInput>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_checklists::update(Authenticated(user), issue, input).await
}

pub async fn checklists_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((key, _)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_checklists::destroy(Authenticated(user), issue, request).await
}

pub async fn checklists_convert(
    Authenticated(mut user): Authenticated<User>,
    Params((key, _)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_checklists::convert_to_subtask(Authenticated(user), issue, request).await
}

pub async fn clone(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    input: ValidRequest<CloneIssueInput>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_clones::store(Authenticated(user), issue, input).await
}

pub async fn move_to_project(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    input: ValidRequest<MoveIssueInput>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let (form, request) = input.into_parts();
    laravel::abort_unless(
        guards::token_allowed_project_ids(&request).is_none_or(|allowed| allowed.contains(&form.target_project_id)),
        404,
    )?;
    issue_moves::move_issue_to(&user, issue, form, &request).await
}

pub async fn archive(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_archives::store(Authenticated(user), issue, request).await
}

pub async fn unarchive(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_archives::destroy(Authenticated(user), issue, request).await
}

pub async fn flag(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_flags::store(Authenticated(user), issue, request).await
}

pub async fn unflag(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_flags::destroy(Authenticated(user), issue, request).await
}

pub async fn web_links_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    let links = IssueWebLink::query()
        .filter(IssueWebLink::issue_id.eq(issue.id))
        .order_by(IssueWebLink::id)
        .get()
        .await?;
    Ok(Json(json!({ "web_links": links })))
}

pub async fn web_links_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    input: ValidRequest<StoreIssueWebLinkInput>,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    issue_web_links::store(Authenticated(user), issue, input).await
}

pub async fn web_links_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((key, link)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, &key).await?;
    let link = IssueWebLink::find_or_fail(link).await?;
    issue_web_links::destroy(Authenticated(user), issue, link, request).await
}

pub async fn components_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let components = Component::query()
        .filter(Component::project_id.eq(project.id))
        .order_by(Component::name)
        .get()
        .await?;
    Ok(Json(json!({ "components": components })))
}

pub async fn components_destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    component: Component,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(component.project_id == project.id, 404)?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    component.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}

pub async fn releases_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let versions = Version::query()
        .filter(Version::project_id.eq(project.id))
        .order_by(Version::id.desc())
        .get()
        .await?;
    Ok(Json(json!({ "releases": versions })))
}

pub async fn releases_destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    version: Version,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(version.project_id == project.id, 404)?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    version.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}
