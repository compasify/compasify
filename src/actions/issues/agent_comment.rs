use laravel::model::create;
use laravel::prelude::*;
use serde_json::json;

use crate::events::IssueCommented;
use crate::models::{ActivityAction, Comment, Issue, IssueActivity, IssueWatcher, User};
use crate::services::tiptap;

/// Only plain text; no mention expansion, attachment linking or derived user writes.
pub(crate) async fn create_in_tx(issue: &Issue, actor: &User, body: &str) -> laravel::Result<IssueCommented> {
    let body_json = tiptap::plain_text_to_doc(body);
    let comment = create!(Comment {
        issue_id: issue.id,
        author_id: actor.id,
        body_json,
        body_text: body,
    })
    .await?;
    IssueWatcher::watch(issue.id, actor.id).await?;
    let excerpt: String = body.chars().take(180).collect();
    create!(IssueActivity {
        issue_id: issue.id,
        actor_id: Some(actor.id),
        action: ActivityAction::Commented,
        field_name: Some("comment"),
        new_value: Some(json!(comment.id)),
        new_display: Some(excerpt.clone()),
        created_at: laravel::now(),
    })
    .await?;
    Ok(IssueCommented {
        issue_id: issue.id,
        comment_id: comment.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: actor.id,
        excerpt,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
}
