use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::models::{Issue, IssuePolicy, IssueWatcher, OrganizationMember, User};

#[laravel::input]
#[validate(authenticated)]
pub struct WatcherInput {
    pub user_id: Option<u64>,
}

#[laravel::query]
pub struct WatcherDeleteQuery {
    pub user_id: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<WatcherInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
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

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "watching": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Query(q): Query<WatcherDeleteQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let body_uid = request.json::<WatcherInput>().ok().and_then(|v| v.user_id);
    let target_id = body_uid.or(q.user_id).unwrap_or(user.id);

    if target_id == user.id {
        user.authorize(IssuePolicy::view, &issue).await?;
    } else {
        user.authorize(IssuePolicy::manage_watchers, &issue).await?;
    }

    IssueWatcher::unwatch(issue.id, target_id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "watching": false })).into_response());
    }

    Ok(Redirect::back().into_response())
}
