use std::collections::HashSet;

use laravel::db;
use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::model::update;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::find_user_active_organization;
use crate::http::handlers::notification_preferences::preference_dto;
use crate::models::{Issue, Notification, NotificationEmailMode, NotificationMute, NotificationPreference, User};

#[laravel::query]
pub struct NotificationIndexQuery {
    pub tab: Option<String>,
    pub limit: Option<u64>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<NotificationIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    render_inbox(user, query, request).await
}

pub async fn inbox(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<NotificationIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    render_inbox(user, query, request).await
}

async fn render_inbox(
    user: User,
    query: NotificationIndexQuery,
    request: Request,
) -> laravel::Result<Response> {
    let active_tab = match query.tab.as_deref() {
        Some("unread") => "unread",
        Some("mentions") => "mentions",
        Some("assigned") => "assigned",
        _ => "all",
    };
    let limit = query.limit.unwrap_or(50).clamp(1, 200) as usize;

    let all_items = Notification::query()
        .filter(Notification::user_id.eq(user.id))
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .limit(300)
        .get()
        .await?;

    let issue_ids: Vec<u64> = all_items
        .iter()
        .filter_map(|n| n.issue_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let assigned_issue_ids: HashSet<u64> = if issue_ids.is_empty() {
        HashSet::new()
    } else {
        Issue::query()
            .filter(Issue::id.is_in(&issue_ids) & Issue::assignee_id.eq(user.id) & Issue::deleted_at.is_null())
            .pluck(Issue::id)
            .await?
            .into_iter()
            .collect()
    };

    let muted_issue_ids = NotificationMute::muted_issue_ids(user.id, None).await?;
    let muted_set: HashSet<u64> = muted_issue_ids.iter().copied().collect();

    let mut unread_total: u64 = 0;
    let mut mentions_total: u64 = 0;
    let mut assigned_total: u64 = 0;

    let mut filtered_rows: Vec<Value> = Vec::new();
    for item in &all_items {
        let is_unread = item.read_at.is_none();
        let is_mention = matches!(item.event_type.as_str(), "user_mentioned" | "page_mentioned");
        let is_assigned = item.event_type == "issue_assigned"
            || item.issue_id.is_some_and(|iid| assigned_issue_ids.contains(&iid));

        if is_unread {
            unread_total += 1;
        }
        if is_mention {
            mentions_total += 1;
        }
        if is_assigned {
            assigned_total += 1;
        }

        let matches_tab = match active_tab {
            "unread" => is_unread,
            "mentions" => is_mention,
            "assigned" => is_assigned,
            _ => true,
        };
        if matches_tab && filtered_rows.len() < limit {
            let is_muted = item.issue_id.is_some_and(|iid| muted_set.contains(&iid));
            filtered_rows.push(json!({
                "id": item.id,
                "organization_id": item.organization_id,
                "user_id": item.user_id,
                "issue_id": item.issue_id,
                "actor_id": item.actor_id,
                "event_type": item.event_type,
                "title": item.title,
                "body": item.body,
                "url": item.url,
                "read_at": item.read_at,
                "created_at": item.created_at,
                "is_muted": is_muted,
            }));
        }
    }

    let counts = json!({
        "all": all_items.len(),
        "unread": unread_total,
        "mentions": mentions_total,
        "assigned": assigned_total,
    });

    let preferences = if let Some(org) = find_user_active_organization(&user).await? {
        let pref = NotificationPreference::for_user_in_org(user.id, org.id).await?;
        preference_dto(&pref)
    } else {
        json!({
            "channel_in_app": true,
            "email_mode": NotificationEmailMode::Instant,
            "digest_hour_utc": 9,
        })
    };

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "notifications": filtered_rows,
            "unread_count": unread_total,
            "counts": counts,
            "activeTab": active_tab,
            "mutedIssueIds": muted_issue_ids,
            "preferences": preferences,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Notifications/Inbox",
        props! {
            "notifications" => filtered_rows,
            "unreadCount" => unread_total,
            "counts" => counts,
            "activeTab" => active_tab,
            "mutedIssueIds" => muted_issue_ids,
            "preferences" => preferences,
        },
    )
    .into_response())
}

pub async fn mark_read(
    Authenticated(user): Authenticated<User>,
    mut notification: Notification,
    request: Request,
) -> laravel::Result<Response> {
    if notification.user_id != user.id {
        return Err(laravel::abort(404));
    }

    if notification.read_at.is_none() {
        let now = laravel::now();
        update!(notification { read_at: Some(now) }).await?;
    }

    let unread_count = Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::read_at.is_null())
        .count()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "ok": true,
            "unread_count": unread_count,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn mark_unread(
    Authenticated(user): Authenticated<User>,
    mut notification: Notification,
    request: Request,
) -> laravel::Result<Response> {
    if notification.user_id != user.id {
        return Err(laravel::abort(404));
    }

    if notification.read_at.is_some() {
        update!(notification { read_at: None }).await?;
    }

    let unread_count = Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::read_at.is_null())
        .count()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "ok": true,
            "unread_count": unread_count,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn read_all(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let uid = user.id as i64;
    let now = laravel::now();
    db::query!("UPDATE notifications SET read_at = {now} WHERE user_id = {uid} AND read_at IS NULL")
        .update()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "ok": true,
            "unread_count": 0,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}
