use laravel::broadcast;
use laravel::db;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::json;

use crate::events::{BoardCardMoved, IssueUpdated};
use crate::models::{ActivityAction, Issue, IssueActivity, IssuePolicy, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;

    if issue.archived_at.is_none() {
        let now = laravel::now();
        let uid = user.id;
        db::transaction(async |_| {
            update!(issue {
                archived_at: Some(now.clone()),
                archived_by: Some(uid),
            })
            .await?;

            create!(IssueActivity {
                issue_id: issue.id,
                actor_id: Some(uid),
                action: ActivityAction::Updated,
                field_name: Some("archived"),
                old_value: Some(json!(false)),
                new_value: Some(json!(true)),
                old_display: Some("Active"),
                new_display: Some("Archived"),
                created_at: now,
            })
            .await?;

            Ok(())
        })
        .await?;

        broadcast_archive_change(&issue, user.id).await;
        crate::actions::goals::rollup::recalculate_for_issue(&issue).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "archived": true,
            "id": issue.id,
            "key": issue.key,
            "archived_at": issue.archived_at,
            "archived_by": issue.archived_by,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("{} archived.", issue.key))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    mut issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;

    if issue.archived_at.is_some() {
        let now = laravel::now();
        let uid = user.id;
        db::transaction(async |_| {
            update!(issue {
                archived_at: None,
                archived_by: None,
            })
            .await?;

            create!(IssueActivity {
                issue_id: issue.id,
                actor_id: Some(uid),
                action: ActivityAction::Updated,
                field_name: Some("archived"),
                old_value: Some(json!(true)),
                new_value: Some(json!(false)),
                old_display: Some("Archived"),
                new_display: Some("Active"),
                created_at: now,
            })
            .await?;

            Ok(())
        })
        .await?;

        broadcast_archive_change(&issue, user.id).await;
        crate::actions::goals::rollup::recalculate_for_issue(&issue).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "archived": false,
            "id": issue.id,
            "key": issue.key,
            "archived_at": issue.archived_at,
            "archived_by": issue.archived_by,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("{} restored.", issue.key))?;
    Ok(Redirect::back().into_response())
}

async fn broadcast_archive_change(issue: &Issue, actor_id: u64) {
    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id,
        updated_fields: vec!["archived".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    let _ = broadcast::event(BoardCardMoved {
        project_id: issue.project_id,
        issue_id: issue.id,
        issue_key: issue.key.clone(),
        status_id: issue.status_id,
        sprint_id: issue.sprint_id,
        rank: issue.rank.clone(),
        actor_id,
    })
    .to_others()
    .await;
}
