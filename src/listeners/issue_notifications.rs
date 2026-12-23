use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use laravel::event::{Event, listener};
use laravel::mail;
use laravel::model::create;
use laravel::queue::Attempt;
use laravel::time::{Timestamp, ToSpan};

use super::notification_text::NotificationText;
use crate::events::{IssueCommented, IssueCreated, IssueUpdated, UserNotificationCreated};
use crate::jobs::RetryIssueNotificationEmail;
use crate::mail::IssueNotificationMail;
use crate::models::{
    GroupMember, Issue, IssuePolicy, IssueWatcher, Notification, NotificationChannel, NotificationEmailMode,
    NotificationEventType, NotificationMute, NotificationPreference, NotificationRecipientType, NotificationScheme,
    NotificationSchemeRule, OrganizationMember, Project, ProjectEmailAuditLog, ProjectEmailAuditStatus,
    ProjectRoleAssignment, SubjectType, TeamMember, User,
};
use crate::services::dev_mailbox;

#[listener(queued)]
pub async fn handle_issue_created(event: Event<IssueCreated>, attempt: &Attempt) -> laravel::Result<()> {
    let job_id = attempt.id().to_string();
    let announced = notify_recipients(
        &job_id,
        event.issue_id,
        event.actor_id,
        NotificationEventType::IssueCreated,
        &NotificationText::created(&event.issue_key, &event.summary),
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
    )
    .await;

    if !event.mentioned_user_ids.is_empty() || !event.mentioned_team_ids.is_empty() {
        notify_recipients(
            &job_id,
            event.issue_id,
            event.actor_id,
            NotificationEventType::UserMentioned,
            &NotificationText::mentioned(&event.issue_key, &event.summary),
            &event.mentioned_user_ids,
            &event.mentioned_team_ids,
        )
        .await?;
    }

    announced?;
    forget_deliveries(&job_id).await
}

#[listener(queued)]
pub async fn handle_issue_updated(event: Event<IssueUpdated>, attempt: &Attempt) -> laravel::Result<()> {
    let job_id = attempt.id().to_string();
    let is_moved = event.updated_fields.iter().any(|f| f == "key");
    let is_worklog_logged = event.updated_fields.iter().any(|f| f == "worklog");
    let (event_type, text) = if is_moved {
        (
            NotificationEventType::IssueMoved,
            NotificationText::moved(&event.issue_key),
        )
    } else if is_worklog_logged {
        (
            NotificationEventType::WorklogLogged,
            NotificationText::work_logged(&event.issue_key),
        )
    } else {
        let event_type = if event.assignee_changed {
            NotificationEventType::IssueAssigned
        } else {
            NotificationEventType::IssueUpdated
        };
        (
            event_type,
            NotificationText::updated(&event.issue_key, &event.updated_fields),
        )
    };

    let announced = notify_recipients(
        &job_id,
        event.issue_id,
        event.actor_id,
        event_type,
        &text,
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
    )
    .await;

    if !event.mentioned_user_ids.is_empty() || !event.mentioned_team_ids.is_empty() {
        let is_comment = event.updated_fields.iter().any(|f| f == "comment");
        notify_recipients(
            &job_id,
            event.issue_id,
            event.actor_id,
            NotificationEventType::UserMentioned,
            &NotificationText::mentioned_in_edit(&event.issue_key, is_comment),
            &event.mentioned_user_ids,
            &event.mentioned_team_ids,
        )
        .await?;
    }

    announced?;
    forget_deliveries(&job_id).await
}

#[listener(queued)]
pub async fn handle_issue_commented(event: Event<IssueCommented>, attempt: &Attempt) -> laravel::Result<()> {
    let job_id = attempt.id().to_string();
    let announced = notify_recipients(
        &job_id,
        event.issue_id,
        event.actor_id,
        NotificationEventType::IssueCommented,
        &NotificationText::commented(&event.issue_key, &event.excerpt),
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
    )
    .await;

    if !event.mentioned_user_ids.is_empty() || !event.mentioned_team_ids.is_empty() {
        notify_recipients(
            &job_id,
            event.issue_id,
            event.actor_id,
            NotificationEventType::UserMentioned,
            &NotificationText::mentioned_in_comment(&event.issue_key, &event.excerpt),
            &event.mentioned_user_ids,
            &event.mentioned_team_ids,
        )
        .await?;
    }

    announced?;
    forget_deliveries(&job_id).await
}

pub async fn dispatch_notifications(
    issue_id: u64,
    actor_id: u64,
    event_type: NotificationEventType,
    title: String,
    body: String,
    mentioned_user_ids: &[u64],
    mentioned_team_ids: &[u64],
) -> laravel::Result<()> {
    let job_id = laravel::str::random(32);
    notify_recipients(
        &job_id,
        issue_id,
        actor_id,
        event_type,
        &NotificationText::verbatim(title, body),
        mentioned_user_ids,
        mentioned_team_ids,
    )
    .await?;
    forget_deliveries(&job_id).await
}

/// Tells everyone the notification scheme names. One recipient's failure never stops the others, and
/// running the same job again skips everyone it already reached.
#[allow(clippy::too_many_arguments)]
async fn notify_recipients(
    job_id: &str,
    issue_id: u64,
    actor_id: u64,
    event_type: NotificationEventType,
    text: &NotificationText,
    mentioned_user_ids: &[u64],
    mentioned_team_ids: &[u64],
) -> laravel::Result<()> {
    let Some(issue) = Issue::find(issue_id).await? else {
        return Ok(());
    };
    let Some(project) = Project::find(issue.project_id).await? else {
        return Ok(());
    };
    let actor_name = User::find(actor_id).await?.map(|u| u.name);

    let scheme_id = if let Some(sid) = project.notification_scheme_id {
        Some(sid)
    } else {
        NotificationScheme::first_where(
            NotificationScheme::organization_id.eq(issue.organization_id) & NotificationScheme::is_default.eq(true),
        )
        .await?
        .map(|s| s.id)
    };

    let Some(scheme_id) = scheme_id else {
        return Ok(());
    };

    let rules = NotificationSchemeRule::query()
        .filter(
            NotificationSchemeRule::notification_scheme_id.eq(scheme_id)
                & NotificationSchemeRule::event_type.eq(event_type),
        )
        .get()
        .await?;

    if rules.is_empty() {
        return Ok(());
    }

    let mut recipient_channels: HashMap<u64, (bool, bool)> = HashMap::new();

    for rule in rules {
        let wants_in_app = matches!(rule.channel, NotificationChannel::InApp | NotificationChannel::Both);
        let wants_email = matches!(rule.channel, NotificationChannel::Email | NotificationChannel::Both);

        let user_ids = resolve_rule_recipients(&issue, &project, &rule, mentioned_user_ids, mentioned_team_ids).await?;
        for uid in user_ids {
            if uid == actor_id {
                continue;
            }
            let entry = recipient_channels.entry(uid).or_insert((false, false));
            entry.0 |= wants_in_app;
            entry.1 |= wants_email;
        }
    }

    if recipient_channels.is_empty() {
        return Ok(());
    }

    let valid_members: HashSet<u64> = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(issue.organization_id))
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .collect();

    let url = format!("/browse/{}", issue.key);
    let full_url = format!("{}{}", laravel::config().app.url.trim_end_matches('/'), url);
    let has_email_recipient = recipient_channels.values().any(|(_, email)| *email);
    let mut reply_to = None;
    if has_email_recipient {
        use crate::models::MailIngestConfig;
        use laravel::validation::Validate;

        #[derive(Validate)]
        struct ReplyAddress {
            #[validate(required, email)]
            address: String,
        }

        let addresses = MailIngestConfig::query()
            .filter(
                MailIngestConfig::organization_id.eq(issue.organization_id)
                    & MailIngestConfig::project_id.eq(issue.project_id)
                    & MailIngestConfig::is_active.eq(true),
            )
            .order_by(MailIngestConfig::id.asc())
            .pluck(MailIngestConfig::ingest_address)
            .await?;
        for address in addresses {
            let candidate = ReplyAddress {
                address: address.trim().to_owned(),
            };
            if candidate.validate().await.is_ok() {
                reply_to = Some(candidate.address);
                break;
            }
        }
    }
    let email_subject = IssueNotificationMail::subject_for(&issue.key, text.in_locale("en").0, reply_to.is_some());
    let thread_subject: String = email_subject.chars().take(480).collect();
    let thread_subject = thread_subject.as_str();
    let outbound_message_id = if has_email_recipient {
        let mid_raw = format!(
            "compasify-issue-{}-{}@compasify.local",
            issue.id,
            laravel::str::random(16)
        );
        let oid = issue.organization_id as i64;
        let iid = issue.id as i64;
        let now: Timestamp = laravel::now().into();
        let _ = db::query!(
            "INSERT INTO email_message_threads (organization_id, issue_id, message_id, subject, sender_email, created_at)
             VALUES ({oid}, {iid}, {mid_raw}, {thread_subject}, NULL, {now})
             ON CONFLICT (organization_id, message_id) DO NOTHING"
        )
        .insert()
        .await;
        Some(mid_raw)
    } else {
        None
    };

    let announcement = Announcement {
        job_id,
        issue: &issue,
        actor_id,
        event_type,
        url: &url,
        text,
        actor_name,
        full_url,
        message_id: outbound_message_id,
        reply_to,
    };

    let mut first_error = None;
    for (uid, (in_app, email)) in recipient_channels {
        if !valid_members.contains(&uid) {
            continue;
        }
        if let Err(err) = announcement.deliver(uid, in_app, email).await {
            tracing::warn!(issue_id, recipient_id = uid, error = %err, "Issue notification was not delivered");
            first_error.get_or_insert(err);
        }
    }

    first_error.map_or(Ok(()), Err)
}

struct Announcement<'a> {
    job_id: &'a str,
    issue: &'a Issue,
    actor_id: u64,
    event_type: NotificationEventType,
    url: &'a str,
    text: &'a NotificationText,
    actor_name: Option<String>,
    full_url: String,
    message_id: Option<String>,
    reply_to: Option<String>,
}

impl Announcement<'_> {
    fn mail_for(&self, recipient: &User) -> IssueNotificationMail {
        let is_vietnamese = recipient.locale.starts_with("vi");
        let (title, body) = self.text.in_locale(&recipient.locale);
        let someone = if is_vietnamese { "Đồng nghiệp" } else { "Teammate" };
        IssueNotificationMail {
            issue_key: self.issue.key.clone(),
            title: title.to_owned(),
            actor_name: self.actor_name.clone().unwrap_or_else(|| someone.to_owned()),
            body: body.to_owned(),
            issue_url: self.full_url.clone(),
            message_id: self.message_id.clone(),
            reply_to: self.reply_to.clone(),
            is_vietnamese,
        }
    }

    async fn deliver(&self, uid: u64, in_app: bool, email: bool) -> laravel::Result<()> {
        let issue = self.issue;
        if NotificationMute::is_issue_muted(uid, issue.id).await? {
            return Ok(());
        }
        let pref = NotificationPreference::first_where(
            NotificationPreference::user_id.eq(uid) & NotificationPreference::organization_id.eq(issue.organization_id),
        )
        .await?;
        let allow_in_app = in_app && pref.as_ref().is_none_or(|p| p.channel_in_app);
        let allow_instant_email = email
            && pref
                .as_ref()
                .is_none_or(|p| p.email_mode == NotificationEmailMode::Instant);
        if !allow_in_app && !allow_instant_email {
            return Ok(());
        }

        let Some(recipient) = User::find(uid).await? else {
            return Ok(());
        };
        if IssuePolicy::view(&recipient, issue).await? != Access::allow() {
            return Ok(());
        }

        let reached = self.reached_channels(uid).await?;
        if reached.contains("deferred") {
            return Ok(());
        }
        let now_ts: Timestamp = laravel::now().into();
        if reached.is_empty()
            && let Some(deliver_after) = crate::services::work_hours::deferred_delivery_time(&recipient, now_ts)
        {
            return self.defer(&recipient, deliver_after, allow_instant_email).await;
        }

        if allow_in_app && !reached.contains("in_app") {
            self.notify_in_app(&recipient).await?;
        }
        if allow_instant_email && !reached.contains("email") {
            self.send_email(&recipient).await?;
        }
        Ok(())
    }

    async fn defer(&self, recipient: &User, deliver_after: Timestamp, skipped_email: bool) -> laravel::Result<()> {
        let issue = self.issue;
        let (title, body) = self.text.in_locale(&recipient.locale);
        db::transaction(async |_| {
            crate::services::work_hours::queue_deferred_notification(
                issue.organization_id,
                recipient.id,
                Some(issue.id),
                self.event_type.as_str(),
                title,
                Some(body),
                deliver_after,
            )
            .await?;
            self.remember(recipient.id, "deferred").await
        })
        .await?;
        if skipped_email {
            record_email_audit(
                issue,
                recipient,
                self.event_type.as_str(),
                ProjectEmailAuditStatus::Deferred,
                "Deferred until recipient's configured working hours.".to_owned(),
            )
            .await;
        }
        Ok(())
    }

    async fn notify_in_app(&self, recipient: &User) -> laravel::Result<()> {
        let uid = recipient.id;
        let (title, body) = self.text.in_locale(&recipient.locale);
        let notif = db::transaction(async |_| {
            let notif = create!(Notification {
                organization_id: self.issue.organization_id,
                user_id: uid,
                issue_id: Some(self.issue.id),
                actor_id: Some(self.actor_id),
                event_type: self.event_type.as_str(),
                title,
                body,
                url: self.url,
                created_at: laravel::now(),
            })
            .await?;
            self.remember(uid, "in_app").await?;
            Ok(notif)
        })
        .await?;

        let unread_count = Notification::query()
            .filter(Notification::user_id.eq(uid) & Notification::read_at.is_null())
            .count()
            .await?;

        let _ = UserNotificationCreated {
            user_id: uid,
            notification_id: notif.id,
            issue_id: Some(self.issue.id),
            event_type: self.event_type.as_str().to_owned(),
            title: title.to_owned(),
            body: body.to_owned(),
            url: self.url.to_owned(),
            unread_count: unread_count as i64,
        }
        .dispatch()
        .await;
        Ok(())
    }

    /// Hands a failed email to its own job, so retrying it never repeats what others already received.
    async fn send_email(&self, recipient: &User) -> laravel::Result<()> {
        let event_type = self.event_type.as_str();
        let mail = self.mail_for(recipient);
        if let Err(err) = send_issue_email(self.issue, recipient, event_type, mail.clone()).await {
            tracing::warn!(
                issue_id = self.issue.id,
                recipient_id = recipient.id,
                error = %err,
                "Issue notification email failed and will be retried"
            );
            RetryIssueNotificationEmail::new(self.issue.id, recipient.id, event_type, &mail)
                .dispatch()
                .delay(1.minutes())
                .await?;
        }
        self.remember(recipient.id, "email").await
    }

    async fn reached_channels(&self, uid: u64) -> laravel::Result<HashSet<String>> {
        let (job_id, event_type, uid) = (self.job_id, self.event_type.as_str(), uid as i64);
        let rows = db::query!(
            "SELECT channel FROM issue_notification_deliveries
             WHERE job_id = {job_id} AND event_type = {event_type} AND user_id = {uid}"
        )
        .select_as::<DeliveredChannelRow>()
        .await?;
        Ok(rows.into_iter().map(|row| row.channel).collect())
    }

    async fn remember(&self, uid: u64, channel: &str) -> laravel::Result<()> {
        let (job_id, event_type, uid) = (self.job_id, self.event_type.as_str(), uid as i64);
        db::query!(
            "INSERT INTO issue_notification_deliveries (job_id, event_type, user_id, channel)
             VALUES ({job_id}, {event_type}, {uid}, {channel})
             ON CONFLICT DO NOTHING"
        )
        .statement()
        .await?;
        Ok(())
    }
}

#[derive(db::FromRow)]
struct DeliveredChannelRow {
    channel: String,
}

/// A finished job never runs again, so its delivery records can go, along with any an abandoned job left.
async fn forget_deliveries(job_id: &str) -> laravel::Result<()> {
    db::query!(
        "DELETE FROM issue_notification_deliveries
         WHERE job_id = {job_id} OR created_at < clock_timestamp() - interval '30 days'"
    )
    .statement()
    .await?;
    Ok(())
}

/// Sends one notification email and records the outcome in the project's email log.
pub async fn send_issue_email(
    issue: &Issue,
    recipient: &User,
    event_type: &str,
    mail_item: IssueNotificationMail,
) -> laravel::Result<()> {
    let email_subject =
        IssueNotificationMail::subject_for(&mail_item.issue_key, &mail_item.title, mail_item.reply_to.is_some());
    let (issue_url, body) = (mail_item.issue_url.clone(), mail_item.body.clone());

    let sent = match mail::to(recipient).send(mail_item).await {
        Ok(sent) => sent,
        Err(err) => {
            record_email_audit(
                issue,
                recipient,
                event_type,
                ProjectEmailAuditStatus::Actionable,
                format!("Email delivery failed: {err}"),
            )
            .await;
            return Err(err);
        }
    };
    record_email_audit(
        issue,
        recipient,
        event_type,
        ProjectEmailAuditStatus::Sent,
        format!("Delivered notification email: {email_subject}"),
    )
    .await;

    if let Some(provider_mid) = sent.id().map(str::trim).filter(|s| !s.is_empty()) {
        let norm_mid = provider_mid.trim_start_matches('<').trim_end_matches('>').to_owned();
        let thread_subject: String = email_subject.chars().take(480).collect();
        let oid = issue.organization_id as i64;
        let iid = issue.id as i64;
        let now: Timestamp = laravel::now().into();
        let _ = db::query!(
            "INSERT INTO email_message_threads (organization_id, issue_id, message_id, subject, sender_email, created_at)
             VALUES ({oid}, {iid}, {norm_mid}, {thread_subject}, NULL, {now})
             ON CONFLICT (organization_id, message_id) DO NOTHING"
        )
        .insert()
        .await;
    }
    dev_mailbox::record(
        &recipient.email,
        email_subject,
        "issue_notification",
        Some(issue_url),
        None,
        body,
    );
    Ok(())
}

async fn record_email_audit(
    issue: &Issue,
    recipient: &User,
    event_type: &str,
    status: ProjectEmailAuditStatus,
    details: String,
) {
    let _ = create!(ProjectEmailAuditLog {
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_id: Some(issue.id),
        issue_key: Some(issue.key.as_str()),
        recipient_user_id: Some(recipient.id),
        recipient_name: recipient.name.as_str(),
        recipient_email: recipient.email.as_str(),
        event_type,
        status,
        details,
        created_at: laravel::now(),
    })
    .await;
}

async fn resolve_rule_recipients(
    issue: &Issue,
    project: &Project,
    rule: &NotificationSchemeRule,
    mentioned_user_ids: &[u64],
    mentioned_team_ids: &[u64],
) -> laravel::Result<Vec<u64>> {
    match rule.recipient_type {
        NotificationRecipientType::CurrentAssignee => {
            let mut ids = Vec::new();
            if let Some(aid) = issue.assignee_id {
                ids.push(aid);
            }
            if let Some(tid) = issue.team_id {
                let members = TeamMember::query()
                    .filter(TeamMember::team_id.eq(tid))
                    .pluck(TeamMember::user_id)
                    .await?;
                ids.extend(members);
            }
            Ok(ids)
        }
        NotificationRecipientType::Reporter => Ok(vec![issue.reporter_id]),
        NotificationRecipientType::Watchers => IssueWatcher::watcher_ids(issue.id).await,
        NotificationRecipientType::ProjectLead => Ok(project.lead_id.into_iter().collect()),
        NotificationRecipientType::User => Ok(rule.recipient_id.into_iter().collect()),
        NotificationRecipientType::Group => {
            let Some(gid) = rule.recipient_id else {
                return Ok(Vec::new());
            };
            GroupMember::query()
                .filter(GroupMember::group_id.eq(gid))
                .pluck(GroupMember::user_id)
                .await
        }
        NotificationRecipientType::ProjectRole => {
            let Some(rid) = rule.recipient_id else {
                return Ok(Vec::new());
            };
            let mut ids = ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.eq(project.id)
                        & ProjectRoleAssignment::project_role_id.eq(rid)
                        & ProjectRoleAssignment::subject_type.eq(SubjectType::User),
                )
                .pluck(ProjectRoleAssignment::subject_id)
                .await?;
            let gids = ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.eq(project.id)
                        & ProjectRoleAssignment::project_role_id.eq(rid)
                        & ProjectRoleAssignment::subject_type.eq(SubjectType::Group),
                )
                .pluck(ProjectRoleAssignment::subject_id)
                .await?;
            if !gids.is_empty() {
                let group_users = GroupMember::query()
                    .filter(GroupMember::group_id.is_in(gids))
                    .pluck(GroupMember::user_id)
                    .await?;
                ids.extend(group_users);
            }
            Ok(ids)
        }
        NotificationRecipientType::Mentioned => {
            let mut ids: Vec<u64> = mentioned_user_ids.to_vec();
            if !mentioned_team_ids.is_empty() {
                let team_users = TeamMember::query()
                    .filter(TeamMember::team_id.is_in(mentioned_team_ids))
                    .pluck(TeamMember::user_id)
                    .await?;
                ids.extend(team_users);
            }
            Ok(ids)
        }
    }
}
