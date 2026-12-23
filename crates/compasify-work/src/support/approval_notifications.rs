//! In-app notifications for PMO approvals.

use std::collections::HashSet;

use compasify_approvals::{Notice, SubjectRef, Verdict};
use laravel::broadcast;
use laravel::model::create;

use crate::events::UserNotificationCreated;
use crate::models::{ApprovalRequest, Notification, NotificationPreference, OrganizationMember, User};
use crate::support::approval_access;
use crate::support::approval_adapter::{Item, auto_transition_failed, review_url};

const EXCERPT_CHARS: usize = 180;

struct Message {
    event_type: &'static str,
    title: String,
    body: String,
}

pub async fn send(request: &ApprovalRequest, notice: &Notice) -> laravel::Result<()> {
    match notice {
        Notice::Requested { actor_id, reviewer_ids } => {
            let Some(actor) = User::find(*actor_id).await? else {
                return Ok(());
            };
            let title = format!("{} requested your approval on \"{}\"", actor.name, request.title);
            let body = excerpt(request.description.as_deref())
                .unwrap_or_else(|| format!("{} asked you to review this request.", actor.name));
            let message = Message {
                event_type: "approval_requested",
                title,
                body,
            };
            let others: Vec<u64> = reviewer_ids.iter().copied().filter(|id| id != actor_id).collect();
            deliver(request, Some(*actor_id), &others, &message).await
        }
        Notice::HandedOver {
            actor_id,
            reviewer_id,
            comment,
            is_current,
        } => {
            let (Some(actor), Some(reviewer)) = (User::find(*actor_id).await?, User::find(*reviewer_id).await?) else {
                return Ok(());
            };
            let note = excerpt(comment.as_deref());
            let message = Message {
                event_type: "approval_requested",
                title: format!("{} handed you their review of \"{}\"", actor.name, request.title),
                body: note.clone().unwrap_or_else(|| {
                    if *is_current {
                        format!("{} asked you to review this request instead.", actor.name)
                    } else {
                        "You will be asked to review this request when its step starts.".to_owned()
                    }
                }),
            };
            deliver(request, Some(*actor_id), &[*reviewer_id], &message).await?;

            let Some(requester_id) = request.requester_id.filter(|id| id != actor_id) else {
                return Ok(());
            };
            let title = format!(
                "{} handed their review of \"{}\" to {}",
                actor.name, request.title, reviewer.name
            );
            let message = Message {
                event_type: "approval_handed_over",
                body: note.unwrap_or_else(|| title.clone()),
                title,
            };
            deliver(request, Some(*actor_id), &[requester_id], &message).await
        }
        Notice::DueSoon { reviewer_ids } => {
            let message = Message {
                event_type: "approval_due_soon",
                title: format!("Your review of \"{}\" is due within 24 hours", request.title),
                body: "Open the request to answer it or hand the review over.".to_owned(),
            };
            deliver(request, None, reviewer_ids, &message).await
        }
        Notice::Decided {
            actor_id,
            verdict,
            comment,
            overridden,
            outcome,
        } => {
            let Some(actor) = User::find(*actor_id).await? else {
                return Ok(());
            };
            let did = match verdict {
                Verdict::Approved => "approved",
                Verdict::ChangesRequested => "requested changes on",
                Verdict::Rejected => "rejected",
            };
            let role = if *overridden { " as a project administrator" } else { "" };
            let title = format!("{} {did} \"{}\"{role}", actor.name, request.title);
            let body = excerpt(comment.as_deref()).unwrap_or_else(|| title.clone());
            tell_requester(request, *actor_id, *outcome, title, body).await
        }
        Notice::Finished { actor_id, outcome } => {
            let title = match outcome {
                Verdict::Approved => format!("\"{}\" is now approved", request.title),
                Verdict::ChangesRequested => format!("Changes were requested on \"{}\"", request.title),
                Verdict::Rejected => format!("\"{}\" was rejected", request.title),
            };
            let body = title.clone();
            tell_requester(request, *actor_id, Some(*outcome), title, body).await
        }
    }
}

/// The requester hears about other people's decisions, and about a status change that was refused
/// even when their own decision approved the request.
async fn tell_requester(
    request: &ApprovalRequest,
    actor_id: u64,
    outcome: Option<Verdict>,
    title: String,
    body: String,
) -> laravel::Result<()> {
    let Some(requester_id) = request.requester_id else {
        return Ok(());
    };
    let refused = outcome == Some(Verdict::Approved) && auto_transition_failed(request.id).await?;
    let message = if refused {
        Message {
            event_type: "approval_decided",
            title: format!(
                "\"{}\" was approved, but the issue status did not change",
                request.title
            ),
            body: "The workflow or the requester's permissions did not allow the automatic status change.".to_owned(),
        }
    } else if requester_id == actor_id {
        return Ok(());
    } else {
        Message {
            event_type: "approval_decided",
            title,
            body,
        }
    };
    deliver(request, Some(actor_id), &[requester_id], &message).await
}

/// Only active members who can still view the request are told about it.
async fn deliver(
    request: &ApprovalRequest,
    actor_id: Option<u64>,
    recipient_ids: &[u64],
    message: &Message,
) -> laravel::Result<()> {
    if recipient_ids.is_empty() {
        return Ok(());
    }
    let members: HashSet<u64> = OrganizationMember::query()
        .filter(
            OrganizationMember::organization_id.eq(request.organization_id)
                & OrganizationMember::user_id.is_in(recipient_ids),
        )
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .collect();
    let subject = SubjectRef::new(request.entity_type.clone(), request.entity_id);
    let item = Item::find(&subject).await?;
    let (issue, project_id) = match item {
        Some(Item::Issue(issue) | Item::Attachment(_, issue)) => {
            let project_id = issue.project_id;
            (Some(issue), Some(project_id))
        }
        _ => (None, request.project_id),
    };
    let url = match (&issue, project_id) {
        // The result is about the issue; everything else is dealt with where approvals are answered.
        (Some(issue), _) if message.event_type == "approval_decided" => format!("/browse/{}", issue.key),
        (_, Some(project_id)) => review_url(project_id, request.id),
        _ => "/".to_owned(),
    };
    let issue_id = issue.map(|issue| issue.id);

    for &recipient_id in recipient_ids.iter().filter(|id| members.contains(id)) {
        if let Err(error) = deliver_to(recipient_id, request, actor_id, issue_id, &url, message).await {
            tracing::warn!(
                approval_request_id = request.id,
                user_id = recipient_id,
                %error,
                "Failed to deliver an approval notification"
            );
        }
    }
    Ok(())
}

async fn deliver_to(
    recipient_id: u64,
    request: &ApprovalRequest,
    actor_id: Option<u64>,
    issue_id: Option<u64>,
    url: &str,
    message: &Message,
) -> laravel::Result<()> {
    let Some(recipient) = User::find(recipient_id).await? else {
        return Ok(());
    };
    if recipient.suspended_at.is_some() || !approval_access::can_view_request(&recipient, request).await? {
        return Ok(());
    }
    if !NotificationPreference::for_user_in_org(recipient_id, request.organization_id)
        .await?
        .channel_in_app
    {
        return Ok(());
    }

    let notification = create!(Notification {
        organization_id: request.organization_id,
        user_id: recipient_id,
        issue_id,
        actor_id,
        event_type: message.event_type,
        title: &message.title,
        body: &message.body,
        url,
        created_at: laravel::now(),
    })
    .await?;
    let unread_count = Notification::query()
        .filter(Notification::user_id.eq(recipient_id) & Notification::read_at.is_null())
        .count()
        .await?;
    broadcast::event(UserNotificationCreated {
        user_id: recipient_id,
        notification_id: notification.id,
        issue_id,
        event_type: message.event_type.to_owned(),
        title: message.title.clone(),
        body: message.body.clone(),
        url: url.to_owned(),
        unread_count: unread_count as i64,
    })
    .await
}

fn excerpt(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(EXCERPT_CHARS).collect())
}
