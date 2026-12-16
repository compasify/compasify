use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{ActivityAction, Issue, IssueActivity, IssuePolicy, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    set_flag(&user, issue, true, &request).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    set_flag(&user, issue, false, &request).await
}

async fn set_flag(user: &User, mut issue: Issue, flagged: bool, request: &Request) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;

    if issue.is_flagged != flagged {
        db::transaction(async |_| {
            update!(issue { is_flagged: flagged }).await?;
            create!(IssueActivity {
                issue_id: issue.id,
                actor_id: Some(user.id),
                action: ActivityAction::Updated,
                field_name: Some("flagged"),
                old_value: Some(json!(!flagged)),
                new_value: Some(json!(flagged)),
                old_display: Some(if flagged { "No" } else { "Yes" }),
                new_display: Some(if flagged { "Yes" } else { "No" }),
                created_at: laravel::now(),
            })
            .await?;
            Ok(())
        })
        .await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "id": issue.id, "is_flagged": issue.is_flagged })).into_response());
    }
    Ok(Redirect::back().into_response())
}
