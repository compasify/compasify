use std::collections::HashSet;
use std::future::Future;

use laravel::auth::Access;
use laravel::broadcast;
use laravel::context;
use laravel::mail;
use laravel::model::create;

use crate::events::UserNotificationCreated;
use crate::mail::PageNotificationMail;
use crate::models::{
    Notification, NotificationEmailMode, NotificationPreference, OrganizationMember, Page, PageMute,
    PageNotificationCooldown, PagePolicy, PageWatcher, User,
};
use crate::services::dev_mailbox;
use crate::support::provenance::{self, ActorType};

pub const PAGE_UPDATE_COOLDOWN_SECS: i64 = 300;
const CTX_SKIP_NOTIFICATIONS: &str = "docs.skip_notifications";

pub async fn with_skipped_notifications<F, T>(fut: F) -> T
where
    F: Future<Output = T>,
{
    let prev = context::get::<bool>(CTX_SKIP_NOTIFICATIONS);
    context::add(CTX_SKIP_NOTIFICATIONS, true);
    let out = fut.await;
    match prev {
        Some(v) => context::add(CTX_SKIP_NOTIFICATIONS, v),
        None => context::forget(CTX_SKIP_NOTIFICATIONS),
    }
    out
}

pub fn is_notifications_suppressed() -> bool {
    context::get::<bool>(CTX_SKIP_NOTIFICATIONS) == Some(true)
        || matches!(
            provenance::current_actor_type(),
            ActorType::Automation | ActorType::Sync
        )
}

pub async fn dispatch_page_mentions(
    page: &Page,
    actor: &User,
    recipient_ids: &[u64],
    excerpt: &str,
) -> laravel::Result<Vec<u64>> {
    if is_notifications_suppressed() || page.is_deleted() || recipient_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut seen = HashSet::new();
    let targets: Vec<u64> = recipient_ids
        .iter()
        .copied()
        .filter(|uid| *uid != actor.id && seen.insert(*uid))
        .collect();
    if targets.is_empty() {
        return Ok(Vec::new());
    }

    let valid_members = org_member_set(page.organization_id).await?;
    let project_id = page.project_id().await?;
    let url = page.url_for(project_id);
    let full_url = format!("{}{}", laravel::config().app.url.trim_end_matches('/'), url);
    let title = format!("{} mentioned you in \"{}\"", actor.name, page.title);
    let mut notified = Vec::new();

    for uid in targets {
        if !valid_members.contains(&uid) {
            continue;
        }
        let Some(recipient) = User::find(uid).await? else {
            continue;
        };
        if recipient.suspended_at.is_some() || PagePolicy::view(&recipient, page).await? != Access::allow() {
            continue;
        }
        if PageMute::is_muted(uid, page.id).await? {
            continue;
        }

        let pref = NotificationPreference::for_user_in_org(uid, page.organization_id).await?;
        let allow_in_app = pref.channel_in_app;
        let allow_instant_email = pref.email_mode == NotificationEmailMode::Instant;
        if !allow_in_app && !allow_instant_email {
            continue;
        }

        deliver_notification(
            page,
            Some(actor),
            &recipient,
            "page_mentioned",
            "Mentioned you",
            &title,
            excerpt,
            &url,
            &full_url,
            allow_in_app,
            allow_instant_email,
        )
        .await?;
        notified.push(uid);
    }

    Ok(notified)
}

pub async fn dispatch_page_updated(page: &Page, actor: &User, skip_user_ids: &[u64]) -> laravel::Result<()> {
    if is_notifications_suppressed() || page.is_deleted() {
        return Ok(());
    }

    let skip: HashSet<u64> = skip_user_ids.iter().copied().collect();
    let watcher_ids = PageWatcher::effective_watcher_ids(page).await?;
    let targets: Vec<u64> = watcher_ids
        .into_iter()
        .filter(|uid| *uid != actor.id && !skip.contains(uid))
        .collect();
    if targets.is_empty() {
        return Ok(());
    }

    let valid_members = org_member_set(page.organization_id).await?;
    let project_id = page.project_id().await?;
    let url = page.url_for(project_id);
    let full_url = format!("{}{}", laravel::config().app.url.trim_end_matches('/'), url);
    let title = format!("{} updated \"{}\"", actor.name, page.title);
    let body: String = page
        .content_stripped
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(180).collect())
        .unwrap_or_else(|| format!("{} updated this page.", actor.name));

    for uid in targets {
        if !valid_members.contains(&uid) {
            continue;
        }
        let Some(recipient) = User::find(uid).await? else {
            continue;
        };
        if recipient.suspended_at.is_some() || PagePolicy::view(&recipient, page).await? != Access::allow() {
            continue;
        }
        if PageMute::is_muted(uid, page.id).await? {
            continue;
        }

        let pref = NotificationPreference::for_user_in_org(uid, page.organization_id).await?;
        let allow_in_app = pref.channel_in_app;
        let allow_instant_email = pref.email_mode == NotificationEmailMode::Instant;
        if !allow_in_app && !allow_instant_email {
            continue;
        }

        if !PageNotificationCooldown::claim_update_window(page.id, uid, PAGE_UPDATE_COOLDOWN_SECS).await? {
            continue;
        }

        deliver_notification(
            page,
            Some(actor),
            &recipient,
            "page_updated",
            "Page updated",
            &title,
            &body,
            &url,
            &full_url,
            allow_in_app,
            allow_instant_email,
        )
        .await?;
    }

    Ok(())
}

pub async fn dispatch_page_published(
    page: &Page,
    actor: &User,
    version_name: Option<&str>,
    version_note: Option<&str>,
) -> laravel::Result<usize> {
    if is_notifications_suppressed() || page.is_deleted() {
        return Ok(0);
    }

    let watcher_ids = PageWatcher::effective_watcher_ids(page).await?;
    let targets: Vec<u64> = watcher_ids.into_iter().filter(|uid| *uid != actor.id).collect();
    if targets.is_empty() {
        return Ok(0);
    }

    let valid_members = org_member_set(page.organization_id).await?;
    let project_id = page.project_id().await?;
    let url = page.url_for(project_id);
    let full_url = format!("{}{}", laravel::config().app.url.trim_end_matches('/'), url);
    let title = match version_name.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => format!("{} updated \"{}\" ({})", actor.name, page.title, name),
        None => format!("{} updated \"{}\"", actor.name, page.title),
    };
    let body: String = version_note
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(240).collect())
        .unwrap_or_else(|| format!("{} published an update to \"{}\".", actor.name, page.title));

    let mut notified = 0usize;
    for uid in targets {
        if !valid_members.contains(&uid) {
            continue;
        }
        let Some(recipient) = User::find(uid).await? else {
            continue;
        };
        if recipient.suspended_at.is_some() || PagePolicy::view(&recipient, page).await? != Access::allow() {
            continue;
        }
        if PageMute::is_muted(uid, page.id).await? {
            continue;
        }

        let pref = NotificationPreference::for_user_in_org(uid, page.organization_id).await?;
        let allow_in_app = pref.channel_in_app;
        let allow_instant_email = pref.email_mode == NotificationEmailMode::Instant;
        if !allow_in_app && !allow_instant_email {
            continue;
        }

        deliver_notification(
            page,
            Some(actor),
            &recipient,
            "page_updated",
            "Page updated",
            &title,
            &body,
            &url,
            &full_url,
            allow_in_app,
            allow_instant_email,
        )
        .await?;
        notified += 1;
    }

    Ok(notified)
}

pub async fn dispatch_page_commented(
    page: &Page,
    actor: &User,
    excerpt: &str,
    skip_user_ids: &[u64],
) -> laravel::Result<()> {
    if is_notifications_suppressed() || page.is_deleted() {
        return Ok(());
    }

    let skip: HashSet<u64> = skip_user_ids.iter().copied().collect();
    let watcher_ids = PageWatcher::effective_watcher_ids(page).await?;
    let targets: Vec<u64> = watcher_ids
        .into_iter()
        .filter(|uid| *uid != actor.id && !skip.contains(uid))
        .collect();
    if targets.is_empty() {
        return Ok(());
    }

    let valid_members = org_member_set(page.organization_id).await?;
    let project_id = page.project_id().await?;
    let url = page.url_for(project_id);
    let full_url = format!("{}{}", laravel::config().app.url.trim_end_matches('/'), url);
    let title = format!("{} commented on \"{}\"", actor.name, page.title);

    for uid in targets {
        if !valid_members.contains(&uid) {
            continue;
        }
        let Some(recipient) = User::find(uid).await? else {
            continue;
        };
        if recipient.suspended_at.is_some() || PagePolicy::view(&recipient, page).await? != Access::allow() {
            continue;
        }
        if PageMute::is_muted(uid, page.id).await? {
            continue;
        }

        let pref = NotificationPreference::for_user_in_org(uid, page.organization_id).await?;
        let allow_in_app = pref.channel_in_app;
        let allow_instant_email = pref.email_mode == NotificationEmailMode::Instant;
        if !allow_in_app && !allow_instant_email {
            continue;
        }

        deliver_notification(
            page,
            Some(actor),
            &recipient,
            "page_commented",
            "New comment",
            &title,
            excerpt,
            &url,
            &full_url,
            allow_in_app,
            allow_instant_email,
        )
        .await?;
    }

    Ok(())
}

pub async fn dispatch_page_approval_requested(
    page: &Page,
    actor: &User,
    reviewer_ids: &[u64],
    note: Option<&str>,
) -> laravel::Result<()> {
    let targets: Vec<u64> = reviewer_ids.iter().copied().filter(|uid| *uid != actor.id).collect();
    let title = format!("{} requested your approval on \"{}\"", actor.name, page.title);
    let body = note
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(180).collect::<String>())
        .unwrap_or_else(|| format!("{} requested your review on this page.", actor.name));
    let message = ApprovalMessage {
        event_type: "page_approval_requested",
        label: "Approval requested",
        title: &title,
        body: &body,
    };
    send_approval_message(page, Some(actor), &targets, &message).await
}

/// What happened to an approval, as told to its requester and the page owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalOutcome {
    Approved,
    ChangesRequested,
    ApprovedByAdmin,
    ChangesRequestedByAdmin,
    CompletedByReviewerRemoval,
}

pub async fn dispatch_page_approval_decided(
    page: &Page,
    actor: &User,
    recipient_ids: &[u64],
    outcome: ApprovalOutcome,
    comment: Option<&str>,
) -> laravel::Result<()> {
    let targets: Vec<u64> = recipient_ids.iter().copied().filter(|uid| *uid != actor.id).collect();
    let event_label = match outcome {
        ApprovalOutcome::ChangesRequested | ApprovalOutcome::ChangesRequestedByAdmin => "Changes requested",
        _ => "Page approved",
    };
    let title = match outcome {
        ApprovalOutcome::Approved => format!("{} approved \"{}\"", actor.name, page.title),
        ApprovalOutcome::ChangesRequested => format!("{} requested changes on \"{}\"", actor.name, page.title),
        ApprovalOutcome::ApprovedByAdmin => {
            format!("{} approved \"{}\" as a space administrator", actor.name, page.title)
        }
        ApprovalOutcome::ChangesRequestedByAdmin => format!(
            "{} requested changes on \"{}\" as a space administrator",
            actor.name, page.title
        ),
        ApprovalOutcome::CompletedByReviewerRemoval => format!("\"{}\" is now approved", page.title),
    };
    let body = comment
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(180).collect::<String>())
        .unwrap_or_else(|| title.clone());
    let message = ApprovalMessage {
        event_type: "page_approval_decided",
        label: event_label,
        title: &title,
        body: &body,
    };
    send_approval_message(page, Some(actor), &targets, &message).await
}

/// Tells the new reviewer that a review is now theirs, and whoever sent the page who has it.
pub async fn dispatch_page_approval_handed_over(
    page: &Page,
    actor: &User,
    reviewer_id: u64,
    requester_id: Option<u64>,
    comment: Option<&str>,
    is_current: bool,
) -> laravel::Result<()> {
    let note = comment
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(180).collect::<String>());
    let body = note.clone().unwrap_or_else(|| {
        if is_current {
            format!("{} asked you to review this page instead.", actor.name)
        } else {
            "You will be asked to review this page when its step starts.".to_owned()
        }
    });
    let title = format!("{} handed you their review of \"{}\"", actor.name, page.title);
    let message = ApprovalMessage {
        event_type: "page_approval_requested",
        label: "Approval requested",
        title: &title,
        body: &body,
    };
    send_approval_message(page, Some(actor), &[reviewer_id], &message).await?;

    let Some(requester_id) = requester_id.filter(|id| *id != actor.id) else {
        return Ok(());
    };
    let Some(reviewer) = User::find(reviewer_id).await? else {
        return Ok(());
    };
    let title = format!(
        "{} handed their review of \"{}\" to {}",
        actor.name, page.title, reviewer.name
    );
    let message = ApprovalMessage {
        event_type: "page_approval_handed_over",
        label: "Review handed over",
        title: &title,
        body: note.as_deref().unwrap_or(&title),
    };
    send_approval_message(page, Some(actor), &[requester_id], &message).await
}

/// Reminds reviewers who have not answered that the page's approval is due within a day.
pub async fn dispatch_page_approval_due_soon(page: &Page, reviewer_ids: &[u64]) -> laravel::Result<()> {
    let title = format!("Your review of \"{}\" is due within 24 hours", page.title);
    let message = ApprovalMessage {
        event_type: "page_approval_due_soon",
        label: "Approval due soon",
        title: &title,
        body: "Open the page to approve it, request changes, or hand the review over.",
    };
    send_approval_message(page, None, reviewer_ids, &message).await
}

struct ApprovalMessage<'a> {
    event_type: &'a str,
    label: &'a str,
    title: &'a str,
    body: &'a str,
}

/// Delivers to active members who can view the page, as each one's settings allow. A failed
/// delivery does not keep the others from hearing about it.
async fn send_approval_message(
    page: &Page,
    actor: Option<&User>,
    recipient_ids: &[u64],
    message: &ApprovalMessage<'_>,
) -> laravel::Result<()> {
    if is_notifications_suppressed() || page.is_deleted() || recipient_ids.is_empty() {
        return Ok(());
    }
    let valid_members = org_member_set(page.organization_id).await?;
    let url = page.url_for(page.project_id().await?);
    let full_url = format!("{}{}", laravel::config().app.url.trim_end_matches('/'), url);

    let mut seen = HashSet::new();
    for &uid in recipient_ids {
        if !valid_members.contains(&uid) || !seen.insert(uid) {
            continue;
        }
        if let Err(error) = send_approval_message_to(uid, page, actor, &url, &full_url, message).await {
            tracing::warn!(page_id = page.id, user_id = uid, %error, "Failed to deliver an approval notification");
        }
    }
    Ok(())
}

async fn send_approval_message_to(
    user_id: u64,
    page: &Page,
    actor: Option<&User>,
    url: &str,
    full_url: &str,
    message: &ApprovalMessage<'_>,
) -> laravel::Result<()> {
    let Some(recipient) = User::find(user_id).await? else {
        return Ok(());
    };
    if recipient.suspended_at.is_some()
        || PagePolicy::view(&recipient, page).await? != Access::allow()
        || PageMute::is_muted(user_id, page.id).await?
    {
        return Ok(());
    }
    let pref = NotificationPreference::for_user_in_org(user_id, page.organization_id).await?;
    deliver_notification(
        page,
        actor,
        &recipient,
        message.event_type,
        message.label,
        message.title,
        message.body,
        url,
        full_url,
        pref.channel_in_app,
        pref.email_mode == NotificationEmailMode::Instant,
    )
    .await
}

pub async fn dispatch_page_verification_expired(page: &Page) -> laravel::Result<()> {
    if is_notifications_suppressed() || page.is_deleted() {
        return Ok(());
    }

    let valid_members = org_member_set(page.organization_id).await?;
    if !valid_members.contains(&page.owned_by_id) {
        return Ok(());
    }
    let Some(recipient) = User::find(page.owned_by_id).await? else {
        return Ok(());
    };
    if recipient.suspended_at.is_some() || PageMute::is_muted(recipient.id, page.id).await? {
        return Ok(());
    }

    let pref = NotificationPreference::for_user_in_org(recipient.id, page.organization_id).await?;
    let allow_in_app = pref.channel_in_app;
    let allow_instant_email = pref.email_mode == NotificationEmailMode::Instant;
    if !allow_in_app && !allow_instant_email {
        return Ok(());
    }

    let project_id = page.project_id().await?;
    let url = page.url_for(project_id);
    let full_url = format!("{}{}", laravel::config().app.url.trim_end_matches('/'), url);
    let title = format!("Verification expired for \"{}\"", page.title);
    let body = format!(
        "Verification for \"{}\" has expired and the page now needs review.",
        page.title
    );

    deliver_notification(
        page,
        None,
        &recipient,
        "page_verification_expired",
        "Verification expired",
        &title,
        &body,
        &url,
        &full_url,
        allow_in_app,
        allow_instant_email,
    )
    .await?;

    Ok(())
}

async fn org_member_set(organization_id: u64) -> laravel::Result<HashSet<u64>> {
    Ok(OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id))
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .collect())
}

#[allow(clippy::too_many_arguments)]
async fn deliver_notification(
    page: &Page,
    actor: Option<&User>,
    recipient: &User,
    event_type: &str,
    event_label: &str,
    title: &str,
    body: &str,
    url: &str,
    full_url: &str,
    allow_in_app: bool,
    allow_instant_email: bool,
) -> laravel::Result<()> {
    if allow_in_app {
        let notification = create!(Notification {
            organization_id: page.organization_id,
            user_id: recipient.id,
            issue_id: None::<u64>,
            actor_id: actor.map(|a| a.id),
            event_type,
            title,
            body,
            url,
            created_at: laravel::now(),
        })
        .await?;

        let unread_count = Notification::query()
            .filter(Notification::user_id.eq(recipient.id) & Notification::read_at.is_null())
            .count()
            .await?;

        let _ = broadcast::event(UserNotificationCreated {
            user_id: recipient.id,
            notification_id: notification.id,
            issue_id: None,
            event_type: event_type.to_owned(),
            title: title.to_owned(),
            body: body.to_owned(),
            url: url.to_owned(),
            unread_count: unread_count as i64,
        })
        .await;
    }

    if allow_instant_email {
        let actor_name = actor.map_or_else(|| "System".to_owned(), |a| a.name.clone());
        let mail_item = PageNotificationMail {
            page_title: page.title.clone(),
            actor_name,
            event_label: event_label.to_owned(),
            body: body.to_owned(),
            page_url: full_url.to_owned(),
        };
        mail::to(recipient).send(mail_item).await?;
        dev_mailbox::record(
            &recipient.email,
            format!("[Compasify] {event_label}: {}", page.title),
            "page_notification",
            Some(full_url.to_owned()),
            None,
            body.to_owned(),
        );
    }

    Ok(())
}
