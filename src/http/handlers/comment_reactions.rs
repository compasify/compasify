use laravel::broadcast;
use laravel::http::Response;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{Comment, CommentReaction, Issue, IssuePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct ToggleReactionInput {
    #[validate(required, max_length(32))]
    pub emoji: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    comment: Comment,
    input: ValidRequest<ToggleReactionInput>,
) -> laravel::Result<Response> {
    let issue = Issue::find_or_fail(comment.issue_id).await?;
    user.authorize(IssuePolicy::comment, &issue).await?;

    let (form, request) = input.into_parts();
    let emoji = form.emoji.trim().to_owned();

    let existing = CommentReaction::first_where(
        CommentReaction::comment_id.eq(comment.id)
            & CommentReaction::user_id.eq(user.id)
            & CommentReaction::emoji.eq(&emoji),
    )
    .await?;

    let active = if let Some(reaction) = existing {
        reaction.delete().await?;
        false
    } else {
        create!(CommentReaction {
            comment_id: comment.id,
            user_id: user.id,
            emoji: &emoji,
            created_at: laravel::now(),
        })
        .await?;
        true
    };

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key,
        actor_id: user.id,
        updated_fields: vec!["comment_reaction".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "active": active, "emoji": emoji })).into_response());
    }

    Ok(Redirect::back().into_response())
}
