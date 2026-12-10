use laravel::http::Response;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Issue, IssuePolicy, IssueVote, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    IssueVote::vote(issue.id, user.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "voted": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    IssueVote::unvote(issue.id, user.id).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "voted": false })).into_response());
    }

    Ok(Redirect::back().into_response())
}
