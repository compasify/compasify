use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use laravel::event::{Event, listener};
use laravel::mail;
use laravel::model::create;
use laravel::time::Timestamp;

use crate::events::{IssueCommented, IssueCreated, IssueUpdated, UserNotificationCreated};
use crate::mail::IssueNotificationMail;
use crate::models::{
    GroupMember, Issue, IssuePolicy, IssueWatcher, Notification, NotificationChannel, NotificationEmailMode,
    NotificationEventType, NotificationMute, NotificationPreference, NotificationRecipientType, NotificationScheme,
    NotificationSchemeRule, OrganizationMember, Project, ProjectEmailAuditLog, ProjectEmailAuditStatus,
    ProjectRoleAssignment, SubjectType, TeamMember, User,
};
use crate::services::dev_mailbox;

#[listener(queued)]
pub async fn handle_issue_created(event: Event<IssueCreated>) -> laravel::Result<()> {
    dispatch_notifications(
        event.issue_id,
        event.actor_id,
        NotificationEventType::IssueCreated,
        format!("{} created", event.issue_key),
        event.summary.clone(),
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
    )
    .await?;

    if !event.mentioned_user_ids.is_empty() || !event.mentioned_team_ids.is_empty() {
        dispatch_notifications(
            event.issue_id,
            event.actor_id,
            NotificationEventType::UserMentioned,
            format!("Mentioned in {}", event.issue_key),
            event.summary.clone(),
            &event.mentioned_user_ids,
            &event.mentioned_team_ids,
        )
        .await?;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_issue_updated(event: Event<IssueUpdated>) -> laravel::Result<()> {
    let is_moved = event.updated_fields.iter().any(|f| f == "key");
    let is_worklog_logged = event.updated_fields.iter().any(|f| f == "worklog");
    let fields = if event.updated_fields.is_empty() {
        "issue".to_owned()
    } else {
        event.updated_fields.join(", ")
    };

    let (event_type, title, body) = if is_moved {
        (
            NotificationEventType::IssueMoved,
            format!("{} moved", event.issue_key),
            format!("Issue {} was moved.", event.issue_key),
        )
    } else if is_worklog_logged {
        (
            NotificationEventType::WorklogLogged,
            format!("Work logged on {}", event.issue_key),
            format!("Work was logged on {}.", event.issue_key),
        )
    } else if event.assignee_changed {
        (
            NotificationEventType::IssueAssigned,
            format!("{} updated ({fields})", event.issue_key),
            format!("Updated {fields} on {}.", event.issue_key),
        )
    } else {
        (
            NotificationEventType::IssueUpdated,
            format!("{} updated ({fields})", event.issue_key),
            format!("Updated {fields} on {}.", event.issue_key),
        )
    };

    dispatch_notifications(
        event.issue_id,
        event.actor_id,
        event_type,
        title,
        body,
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
    )
    .await?;

    if !event.mentioned_user_ids.is_empty() || !event.mentioned_team_ids.is_empty() {
        dispatch_notifications(
            event.issue_id,
            event.actor_id,
            NotificationEventType::UserMentioned,
            format!("Mentioned in {}", event.issue_key),
            format!("You were mentioned in {} description.", event.issue_key),
            &event.mentioned_user_ids,
            &event.mentioned_team_ids,
        )
        .await?;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_issue_commented(event: Event<IssueCommented>) -> laravel::Result<()> {
    dispatch_notifications(
        event.issue_id,
        event.actor_id,
        NotificationEventType::IssueCommented,
        format!("New comment on {}", event.issue_key),
        event.excerpt.clone(),
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
    )
    .await?;

    if !event.mentioned_user_ids.is_empty() || !event.mentioned_team_ids.is_empty() {
        dispatch_notifications(
            event.issue_id,
            event.actor_id,
            NotificationEventType::UserMentioned,
            format!("Mentioned in {} comment", event.issue_key),
            event.excerpt.clone(),
            &event.mentioned_user_ids,
            &event.mentioned_team_ids,
        )
        .await?;
    }

    Ok(())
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
    let Some(issue) = Issue::find(issue_id).await? else {
        return Ok(());
    };
    let Some(project) = Project::find(issue.project_id).await? else {
        return Ok(());
    };
    let actor_name = User::find(actor_id)
        .await?
        .map(|u| u.name)
        .unwrap_or_else(|| "Teammate".to_owned());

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
    let email_subject = IssueNotificationMail::subject_for(&issue.key, &title, reply_to.is_some());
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

    for (uid, (in_app, email)) in recipient_channels {
        if !valid_members.contains(&uid) {
            continue;
        }
        if NotificationMute::is_issue_muted(uid, issue.id).await? {
            continue;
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
            continue;
        }

        let Some(recipient) = User::find(uid).await? else {
            continue;
        };
        if IssuePolicy::view(&recipient, &issue).await? != Access::allow() {
            continue;
        }

        let now_ts: Timestamp = laravel::now().into();
        if let Some(deliver_after) = crate::services::work_hours::deferred_delivery_time(&recipient, now_ts) {
            let _ = crate::services::work_hours::queue_deferred_notification(
                issue.organization_id,
                uid,
                Some(issue.id),
                event_type.as_str(),
                &title,
                Some(&body),
                deliver_after,
            )
            .await;
            if allow_instant_email {
                let _ = create!(ProjectEmailAuditLog {
                    organization_id: issue.organization_id,
                    project_id: issue.project_id,
                    issue_id: Some(issue.id),
                    issue_key: Some(issue.key.as_str()),
                    recipient_user_id: Some(recipient.id),
                    recipient_name: recipient.name.as_str(),
                    recipient_email: recipient.email.as_str(),
                    event_type: event_type.as_str(),
                    status: ProjectEmailAuditStatus::Deferred,
                    details: "Deferred until recipient's configured working hours.",
                    created_at: laravel::now(),
                })
                .await;
            }
            continue;
        }

        if allow_in_app {
            let notif = create!(Notification {
                organization_id: issue.organization_id,
                user_id: uid,
                issue_id: Some(issue.id),
                actor_id: Some(actor_id),
                event_type: event_type.as_str(),
                title: &title,
                body: &body,
                url: &url,
                created_at: laravel::now(),
            })
            .await?;

            let unread_count = Notification::query()
                .filter(Notification::user_id.eq(uid) & Notification::read_at.is_null())
                .count()
                .await?;

            let _ = UserNotificationCreated {
                user_id: uid,
                notification_id: notif.id,
                issue_id: Some(issue.id),
                event_type: event_type.as_str().to_owned(),
                title: title.clone(),
                body: body.clone(),
                url: url.clone(),
                unread_count: unread_count as i64,
            }
            .dispatch()
            .await;
        }

        if allow_instant_email {
            let mail_item = IssueNotificationMail {
                issue_key: issue.key.clone(),
                title: title.clone(),
                actor_name: actor_name.clone(),
                body: body.clone(),
                issue_url: full_url.clone(),
                message_id: outbound_message_id.clone(),
                reply_to: reply_to.clone(),
            };
            let sent = match mail::to(&recipient).send(mail_item).await {
                Ok(sent) => {
                    let _ = create!(ProjectEmailAuditLog {
                        organization_id: issue.organization_id,
                        project_id: issue.project_id,
                        issue_id: Some(issue.id),
                        issue_key: Some(issue.key.as_str()),
                        recipient_user_id: Some(recipient.id),
                        recipient_name: recipient.name.as_str(),
                        recipient_email: recipient.email.as_str(),
                        event_type: event_type.as_str(),
                        status: ProjectEmailAuditStatus::Sent,
                        details: format!("Delivered notification email: {email_subject}"),
                        created_at: laravel::now(),
                    })
                    .await;
                    sent
                }
                Err(err) => {
                    let err_msg = format!("Email delivery failed: {err}");
                    let _ = create!(ProjectEmailAuditLog {
                        organization_id: issue.organization_id,
                        project_id: issue.project_id,
                        issue_id: Some(issue.id),
                        issue_key: Some(issue.key.as_str()),
                        recipient_user_id: Some(recipient.id),
                        recipient_name: recipient.name.as_str(),
                        recipient_email: recipient.email.as_str(),
                        event_type: event_type.as_str(),
                        status: ProjectEmailAuditStatus::Actionable,
                        details: err_msg,
                        created_at: laravel::now(),
                    })
                    .await;
                    return Err(err.into());
                }
            };
            if let Some(provider_mid) = sent.id().map(str::trim).filter(|s| !s.is_empty()) {
                let norm_mid = provider_mid.trim_start_matches('<').trim_end_matches('>').to_owned();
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
                email_subject.clone(),
                "issue_notification",
                Some(full_url.clone()),
                None,
                body.clone(),
            );
        }
    }

    Ok(())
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
