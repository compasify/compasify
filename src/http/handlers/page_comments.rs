use std::collections::HashSet;

use laravel::broadcast;
use laravel::http::{Created, Response};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::resolve_mentioned_targets;
use crate::events::{PageCommentChanged, PageCommented};
use crate::http::handlers::pages::{comment_dto, comments_for, wants_json};
use crate::models::{
    AgentDelivery, Page, PageComment, PageCommentPolicy, PageCommentReaction, PagePolicy, PageSpace, ProjectPage,
    SignalEvent, User,
};
use crate::services::{docs_notifications, tiptap};
use crate::support::provenance::{self, ActorType};

#[laravel::input]
#[validate(authenticated)]
pub struct StorePageCommentInput {
    pub body_json: Option<Value>,
    pub body_text: Option<String>,
    pub parent_comment_id: Option<u64>,
    #[validate(max_length(120))]
    pub anchor_id: Option<String>,
    #[validate(max_length(1000))]
    pub anchor_quote: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePageCommentInput {
    pub body_json: Option<Value>,
    pub body_text: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ToggleReactionInput {
    #[validate(required, max_length(32))]
    pub emoji: String,
}

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "comments": comments_for(&page, &user).await? })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StorePageCommentInput>,
) -> laravel::Result<Response> {
    user.authorize(PageCommentPolicy::create, &page).await?;
    let (form, request) = input.into_parts();
    let (body_json, body_text) = normalize_body(form.body_json, form.body_text)?;

    let mut anchor_id = form.anchor_id.filter(|a| !a.trim().is_empty());
    let mut anchor_quote = form.anchor_quote.filter(|q| !q.trim().is_empty());
    if let Some(parent_id) = form.parent_comment_id {
        let parent = PageComment::first_where(PageComment::id.eq(parent_id) & PageComment::page_id.eq(page.id)).await?;
        let Some(parent) = parent else {
            invalid!(parent_comment_id => "The selected parent comment does not exist.");
        };
        anchor_id = parent.anchor_id.clone();
        anchor_quote = None;
    }

    let comment = create!(PageComment {
        organization_id: page.organization_id,
        page_id: page.id,
        author_id: user.id,
        parent_comment_id: form.parent_comment_id,
        anchor_id: anchor_id.as_deref(),
        anchor_quote: anchor_quote.as_deref(),
        body_json: body_json.clone(),
        body_text: &body_text,
    })
    .await?;

    let mentions = tiptap::extract_mentions(&body_json);
    let (mentioned_user_ids, _) = resolve_mentioned_targets(page.organization_id, &mentions).await?;
    let excerpt: String = body_text.chars().take(180).collect();
    docs_notifications::dispatch_page_mentions(&page, &user, &mentioned_user_ids, &excerpt).await?;
    docs_notifications::dispatch_page_commented(&page, &user, &excerpt, &mentioned_user_ids).await?;
    enqueue_page_comment_agent_mentions(&page, comment.id, user.id, &mentioned_user_ids, &excerpt).await;

    let project_id = if let Ok(Some(pp)) = ProjectPage::first_where(ProjectPage::page_id.eq(page.id)).await {
        Some(pp.project_id)
    } else if let Some(space_id) = page.space_id {
        PageSpace::find(space_id)
            .await
            .ok()
            .flatten()
            .and_then(|s| s.project_id)
    } else {
        None
    };
    let prov = provenance::current();
    let depth = laravel::context::get::<u8>("automation.depth")
        .unwrap_or(if prov.actor_type == ActorType::Automation { 1 } else { 0 });
    if let Err(err) = (PageCommented {
        page_id: page.id,
        comment_id: comment.id,
        organization_id: page.organization_id,
        space_id: page.space_id.unwrap_or(0),
        project_id,
        title: page.title.clone(),
        slug: page.slug.clone(),
        actor_id: user.id,
        actor_type: prov.actor_type,
        correlation_id: Some(prov.correlation_id),
        origin_rule_id: prov.origin_rule_id,
        automation_depth: depth,
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_id = page.id, comment_id = comment.id, error = %err, "Failed to dispatch PageCommented event");
    }

    broadcast_change(&page, &comment, &user, "created").await;
    respond_comment(comment, &user, &request, true).await
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_comment: PageComment,
    input: ValidRequest<UpdatePageCommentInput>,
) -> laravel::Result<Response> {
    ensure_belongs(&page, &page_comment)?;
    user.authorize(PageCommentPolicy::update, &page_comment).await?;
    let prev_body_json = page_comment.body_json.clone();
    let (form, request) = input.into_parts();
    let (body_json, body_text) = normalize_body(form.body_json, form.body_text)?;
    update!(page_comment {
        body_json: body_json.clone(),
        body_text: &body_text,
        edited_at: Some(laravel::now()),
    })
    .await?;

    let prev_mentions = tiptap::extract_mentions(&prev_body_json);
    let new_mentions = tiptap::extract_mentions(&body_json);
    let (prev_user_ids, _) = resolve_mentioned_targets(page.organization_id, &prev_mentions).await?;
    let (new_user_ids, _) = resolve_mentioned_targets(page.organization_id, &new_mentions).await?;
    let prev_set: HashSet<u64> = prev_user_ids.into_iter().collect();
    let delta_user_ids: Vec<u64> = new_user_ids.into_iter().filter(|uid| !prev_set.contains(uid)).collect();
    if !delta_user_ids.is_empty() {
        let excerpt: String = body_text.chars().take(180).collect();
        docs_notifications::dispatch_page_mentions(&page, &user, &delta_user_ids, &excerpt).await?;
        enqueue_page_comment_agent_mentions(&page, page_comment.id, user.id, &delta_user_ids, &excerpt).await;
    }

    broadcast_change(&page, &page_comment, &user, "updated").await;
    respond_comment(page_comment, &user, &request, false).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_comment: PageComment,
    request: Request,
) -> laravel::Result<Response> {
    ensure_belongs(&page, &page_comment)?;
    user.authorize(PageCommentPolicy::delete, &page_comment).await?;
    broadcast_change(&page, &page_comment, &user, "deleted").await;
    page_comment.delete().await?;
    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn resolve(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_comment: PageComment,
    request: Request,
) -> laravel::Result<Response> {
    set_resolved(user, page, page_comment, true, &request).await
}

pub async fn reopen(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_comment: PageComment,
    request: Request,
) -> laravel::Result<Response> {
    set_resolved(user, page, page_comment, false, &request).await
}

async fn set_resolved(
    user: User,
    page: Page,
    mut comment: PageComment,
    resolved: bool,
    request: &Request,
) -> laravel::Result<Response> {
    ensure_belongs(&page, &comment)?;
    user.authorize(PageCommentPolicy::resolve, &comment).await?;
    if resolved {
        update!(comment {
            resolved_at: Some(laravel::now()),
            resolved_by_id: Some(user.id),
        })
        .await?;
    } else {
        update!(comment {
            resolved_at: None::<laravel::time::Timestamp>,
            resolved_by_id: None::<u64>,
        })
        .await?;
    }
    broadcast_change(&page, &comment, &user, if resolved { "resolved" } else { "reopened" }).await;
    respond_comment(comment, &user, request, false).await
}

pub async fn toggle_reaction(
    Authenticated(user): Authenticated<User>,
    page_comment: PageComment,
    input: ValidRequest<ToggleReactionInput>,
) -> laravel::Result<Response> {
    user.authorize(PageCommentPolicy::view, &page_comment).await?;
    let page = Page::find(page_comment.page_id).await?.or_abort(404)?;
    user.authorize(PageCommentPolicy::create, &page).await?;
    let (form, request) = input.into_parts();
    let emoji = form.emoji.trim().to_owned();
    if emoji.is_empty() {
        invalid!(emoji => "Choose a reaction.");
    }

    let existing = PageCommentReaction::first_where(
        PageCommentReaction::page_comment_id.eq(page_comment.id)
            & PageCommentReaction::user_id.eq(user.id)
            & PageCommentReaction::emoji.eq(&emoji),
    )
    .await?;
    let reacted = match existing {
        Some(reaction) => {
            reaction.delete().await?;
            false
        }
        None => {
            create!(PageCommentReaction {
                page_comment_id: page_comment.id,
                user_id: user.id,
                emoji: &emoji,
                created_at: laravel::now(),
            })
            .await?;
            true
        }
    };

    broadcast_change(&page, &page_comment, &user, "reaction").await;
    if wants_json(&request) {
        let mut payload = comment_payload(page_comment, &user).await?;
        payload["reacted"] = json!(reacted);
        return Ok(Json(payload).into_response());
    }
    Ok(Redirect::back().into_response())
}

fn ensure_belongs(page: &Page, comment: &PageComment) -> laravel::Result<()> {
    if comment.page_id != page.id {
        return Err(laravel::abort(404));
    }
    Ok(())
}

fn normalize_body(body_json: Option<Value>, body_text: Option<String>) -> laravel::Result<(Value, String)> {
    match (body_json, body_text) {
        (Some(doc), _) => {
            let doc = tiptap::sanitize_doc_for_page(&doc);
            let text = tiptap::extract_text(&doc);
            if text.trim().is_empty() {
                invalid!(body_json => "Comment cannot be empty.");
            }
            Ok((doc, text))
        }
        (None, Some(text)) if !text.trim().is_empty() => {
            let trimmed = text.trim().to_owned();
            Ok((tiptap::plain_text_to_doc(&trimmed), trimmed))
        }
        _ => invalid!(body_json => "Comment cannot be empty."),
    }
}

async fn comment_payload(mut comment: PageComment, viewer: &User) -> laravel::Result<Value> {
    comment.load(PageComment::author).await?;
    let reactions = PageCommentReaction::query()
        .filter(PageCommentReaction::page_comment_id.eq(comment.id))
        .get()
        .await?;
    Ok(comment_dto(&comment, &reactions, viewer.id))
}

async fn respond_comment(
    comment: PageComment,
    viewer: &User,
    request: &Request,
    created: bool,
) -> laravel::Result<Response> {
    if wants_json(request) {
        let payload = comment_payload(comment, viewer).await?;
        return Ok(if created {
            Created(payload).into_response()
        } else {
            Json(payload).into_response()
        });
    }
    Ok(Redirect::back().into_response())
}

async fn broadcast_change(page: &Page, comment: &PageComment, actor: &User, action: &str) {
    let _ = broadcast::event(PageCommentChanged {
        page_id: page.id,
        comment_id: comment.id,
        actor_id: actor.id,
        action: action.to_owned(),
        anchor_id: comment.anchor_id.clone(),
    })
    .to_others()
    .await;
}

async fn enqueue_page_comment_agent_mentions(
    page: &Page,
    comment_id: u64,
    actor_id: u64,
    mentioned_user_ids: &[u64],
    excerpt: &str,
) {
    if mentioned_user_ids.is_empty() {
        return;
    }
    let Ok(links) = ProjectPage::query()
        .filter(ProjectPage::page_id.eq(page.id))
        .get()
        .await
    else {
        return;
    };
    for link in links {
        let _ = AgentDelivery::enqueue_signal(SignalEvent {
            organization_id: page.organization_id,
            project_id: link.project_id,
            event_kind: AgentDelivery::COMMENT_MENTIONED,
            event_key: format!("page_comment:{comment_id}:mention"),
            target_agent_user_ids: Some(mentioned_user_ids.to_vec()),
            issue_id: None,
            page_id: Some(page.id),
            payload_json: json!({
                "source": "page_comment",
                "comment_id": comment_id,
                "page_id": page.id,
                "page_title": page.title,
                "actor_id": actor_id,
                "excerpt": excerpt,
            }),
        })
        .await;
    }
}
