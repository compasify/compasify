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

/// One notification in both languages of the app; each recipient gets the one for their locale.
struct PageMessage {
    event_type: &'static str,
    en: PageText,
    vi: PageText,
}

struct PageText {
    label: &'static str,
    title: String,
    body: String,
}

impl PageMessage {
    fn in_locale(&self, locale: &str) -> &PageText {
        if locale.starts_with("vi") { &self.vi } else { &self.en }
    }
}

fn text(label: &'static str, title: String, body: impl Into<String>) -> PageText {
    PageText {
        label,
        title,
        body: body.into(),
    }
}

/// What someone wrote with the event, shortened; it is never translated.
fn written(raw: Option<&str>, max: usize) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(max).collect())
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
    let (name, page_title) = (&actor.name, &page.title);
    let message = PageMessage {
        event_type: "page_mentioned",
        en: text(
            "Mentioned you",
            format!("{name} mentioned you in \"{page_title}\""),
            excerpt,
        ),
        vi: text(
            "Nhắc đến bạn",
            format!("{name} đã nhắc đến bạn trong \"{page_title}\""),
            excerpt,
        ),
    };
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
            &message,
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
    let (name, page_title) = (&actor.name, &page.title);
    let excerpt = written(page.content_stripped.as_deref(), 180);
    let message = PageMessage {
        event_type: "page_updated",
        en: text(
            "Page updated",
            format!("{name} updated \"{page_title}\""),
            excerpt.clone().unwrap_or_else(|| format!("{name} updated this page.")),
        ),
        vi: text(
            "Trang được cập nhật",
            format!("{name} đã cập nhật \"{page_title}\""),
            excerpt.unwrap_or_else(|| format!("{name} đã cập nhật trang này.")),
        ),
    };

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
            &message,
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
    let (name, page_title) = (&actor.name, &page.title);
    let version = written(version_name, usize::MAX)
        .map(|version| format!(" ({version})"))
        .unwrap_or_default();
    let note = written(version_note, 240);
    let message = PageMessage {
        event_type: "page_updated",
        en: text(
            "Page updated",
            format!("{name} updated \"{page_title}\"{version}"),
            note.clone()
                .unwrap_or_else(|| format!("{name} published an update to \"{page_title}\".")),
        ),
        vi: text(
            "Trang được cập nhật",
            format!("{name} đã cập nhật \"{page_title}\"{version}"),
            note.unwrap_or_else(|| format!("{name} đã phát hành bản cập nhật của \"{page_title}\".")),
        ),
    };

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
            &message,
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
    let (name, page_title) = (&actor.name, &page.title);
    let message = PageMessage {
        event_type: "page_commented",
        en: text("New comment", format!("{name} commented on \"{page_title}\""), excerpt),
        vi: text(
            "Bình luận mới",
            format!("{name} đã bình luận về \"{page_title}\""),
            excerpt,
        ),
    };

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
            &message,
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
    let (name, page_title) = (&actor.name, &page.title);
    let note = written(note, 180);
    let message = PageMessage {
        event_type: "page_approval_requested",
        en: text(
            "Approval requested",
            format!("{name} requested your approval on \"{page_title}\""),
            note.clone()
                .unwrap_or_else(|| format!("{name} requested your review on this page.")),
        ),
        vi: text(
            "Cần bạn duyệt",
            format!("{name} gửi \"{page_title}\" cho bạn duyệt"),
            note.unwrap_or_else(|| format!("{name} nhờ bạn duyệt trang này.")),
        ),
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
    let (name, page_title) = (&actor.name, &page.title);
    let (en_title, vi_title) = match outcome {
        ApprovalOutcome::Approved => (
            format!("{name} approved \"{page_title}\""),
            format!("{name} đã duyệt \"{page_title}\""),
        ),
        ApprovalOutcome::ChangesRequested => (
            format!("{name} requested changes on \"{page_title}\""),
            format!("{name} yêu cầu chỉnh sửa \"{page_title}\""),
        ),
        ApprovalOutcome::ApprovedByAdmin => (
            format!("{name} approved \"{page_title}\" as a space administrator"),
            format!("{name} đã duyệt \"{page_title}\" với quyền quản trị không gian"),
        ),
        ApprovalOutcome::ChangesRequestedByAdmin => (
            format!("{name} requested changes on \"{page_title}\" as a space administrator"),
            format!("{name} yêu cầu chỉnh sửa \"{page_title}\" với quyền quản trị không gian"),
        ),
        ApprovalOutcome::CompletedByReviewerRemoval => (
            format!("\"{page_title}\" is now approved"),
            format!("\"{page_title}\" đã được duyệt"),
        ),
    };
    let (en_label, vi_label) = match outcome {
        ApprovalOutcome::ChangesRequested | ApprovalOutcome::ChangesRequestedByAdmin => {
            ("Changes requested", "Yêu cầu chỉnh sửa")
        }
        _ => ("Page approved", "Trang đã được duyệt"),
    };
    let comment = written(comment, 180);
    let (en_body, vi_body) = (
        comment.clone().unwrap_or_else(|| en_title.clone()),
        comment.unwrap_or_else(|| vi_title.clone()),
    );
    let message = PageMessage {
        event_type: "page_approval_decided",
        en: text(en_label, en_title, en_body),
        vi: text(vi_label, vi_title, vi_body),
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
    let (name, page_title) = (&actor.name, &page.title);
    let note = written(comment, 180);
    let (en_body, vi_body) = if is_current {
        (
            format!("{name} asked you to review this page instead."),
            format!("{name} nhờ bạn duyệt trang này thay."),
        )
    } else {
        (
            "You will be asked to review this page when its step starts.".to_owned(),
            "Bạn sẽ được nhắc duyệt trang này khi đến bước của mình.".to_owned(),
        )
    };
    let message = PageMessage {
        event_type: "page_approval_requested",
        en: text(
            "Approval requested",
            format!("{name} handed you their review of \"{page_title}\""),
            note.clone().unwrap_or(en_body),
        ),
        vi: text(
            "Cần bạn duyệt",
            format!("{name} bàn giao cho bạn việc duyệt \"{page_title}\""),
            note.clone().unwrap_or(vi_body),
        ),
    };
    send_approval_message(page, Some(actor), &[reviewer_id], &message).await?;

    let Some(requester_id) = requester_id.filter(|id| *id != actor.id) else {
        return Ok(());
    };
    let Some(reviewer) = User::find(reviewer_id).await? else {
        return Ok(());
    };
    let reviewer_name = &reviewer.name;
    let en_title = format!("{name} handed their review of \"{page_title}\" to {reviewer_name}");
    let vi_title = format!("{name} đã bàn giao việc duyệt \"{page_title}\" cho {reviewer_name}");
    let (en_body, vi_body) = (
        note.clone().unwrap_or_else(|| en_title.clone()),
        note.unwrap_or_else(|| vi_title.clone()),
    );
    let message = PageMessage {
        event_type: "page_approval_handed_over",
        en: text("Review handed over", en_title, en_body),
        vi: text("Đã bàn giao việc duyệt", vi_title, vi_body),
    };
    send_approval_message(page, Some(actor), &[requester_id], &message).await
}

/// Reminds reviewers who have not answered that the page's approval is due within a day.
pub async fn dispatch_page_approval_due_soon(page: &Page, reviewer_ids: &[u64]) -> laravel::Result<()> {
    let page_title = &page.title;
    let message = PageMessage {
        event_type: "page_approval_due_soon",
        en: text(
            "Approval due soon",
            format!("Your review of \"{page_title}\" is due within 24 hours"),
            "Open the page to approve it, request changes, or hand the review over.",
        ),
        vi: text(
            "Sắp đến hạn duyệt",
            format!("Còn chưa đầy 24 giờ để bạn duyệt \"{page_title}\""),
            "Mở trang để duyệt, yêu cầu chỉnh sửa hoặc bàn giao cho người khác.",
        ),
    };
    send_approval_message(page, None, reviewer_ids, &message).await
}

/// Delivers to active members who can view the page, as each one's settings allow. A failed
/// delivery does not keep the others from hearing about it.
async fn send_approval_message(
    page: &Page,
    actor: Option<&User>,
    recipient_ids: &[u64],
    message: &PageMessage,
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
    message: &PageMessage,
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
        message,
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
    let page_title = &page.title;
    let message = PageMessage {
        event_type: "page_verification_expired",
        en: text(
            "Verification expired",
            format!("Verification expired for \"{page_title}\""),
            format!("Verification for \"{page_title}\" has expired and the page now needs review."),
        ),
        vi: text(
            "Hết hạn xác minh",
            format!("\"{page_title}\" đã hết hạn xác minh"),
            format!("Trang \"{page_title}\" đã hết hạn xác minh và cần được xem lại."),
        ),
    };

    deliver_notification(
        page,
        None,
        &recipient,
        &message,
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
    message: &PageMessage,
    url: &str,
    full_url: &str,
    allow_in_app: bool,
    allow_instant_email: bool,
) -> laravel::Result<()> {
    let is_vietnamese = recipient.locale.starts_with("vi");
    let event_type = message.event_type;
    let PageText {
        label: event_label,
        title,
        body,
    } = message.in_locale(&recipient.locale);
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
        let actor_name = actor.map_or_else(
            || if is_vietnamese { "Hệ thống" } else { "System" }.to_owned(),
            |a| a.name.clone(),
        );
        let mail_item = PageNotificationMail {
            page_title: page.title.clone(),
            actor_name,
            event_label: (*event_label).to_owned(),
            body: body.to_owned(),
            page_url: full_url.to_owned(),
            is_vietnamese,
        };
        mail::to(recipient).queue(mail_item).await?;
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
