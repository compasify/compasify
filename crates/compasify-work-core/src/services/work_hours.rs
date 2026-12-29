use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan, tz::TimeZone};
use serde_json::Value;

use crate::models::{DeferredNotification, Notification, User};

/// Evaluates a user's "Work Can Wait" schedule (`user.work_hours_config`) and
/// `user.ooo_until`. Returns `Some(deliver_after)` when the user is currently
/// outside working hours or Out of Office, or `None` if notifications should
/// deliver immediately.
pub fn deferred_delivery_time(user: &User, now: Timestamp) -> Option<Timestamp> {
    if let Some(ooo_until) = user.ooo_until
        && ooo_until > now
    {
        return Some(ooo_until);
    }

    let cfg = user.work_hours_config.as_object()?;
    let enabled = cfg.get("enabled").and_then(Value::as_bool).unwrap_or(false);
    if !enabled {
        return None;
    }

    let tz_name = cfg
        .get("timezone")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(user.timezone.as_str());
    let tz = TimeZone::get(tz_name).unwrap_or(TimeZone::UTC);

    let local = now.to_zoned_datetime(tz.clone());
    let start_hour = cfg.get("start_hour").and_then(Value::as_i64).unwrap_or(9).clamp(0, 23) as i8;
    let end_hour = cfg.get("end_hour").and_then(Value::as_i64).unwrap_or(18).clamp(1, 24) as i8;
    let allowed_days: Vec<i8> = cfg
        .get("days")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(|v| v.as_i64().map(|d| d as i8)).collect())
        .filter(|d: &Vec<i8>| !d.is_empty())
        .unwrap_or_else(|| vec![1, 2, 3, 4, 5]); // Mon..Fri

    let wd = local.weekday().to_monday_one_offset();
    let hour = local.hour();

    if allowed_days.contains(&wd) && hour >= start_hour && hour < end_hour {
        return None;
    }

    // Find next working day start_hour:00 in user's timezone
    let mut candidate_date = local.date();
    if !allowed_days.contains(&wd) || hour >= end_hour {
        candidate_date = candidate_date.checked_add(1.days()).ok()?;
    }
    for _ in 0..8 {
        if allowed_days.contains(&candidate_date.weekday().to_monday_one_offset()) {
            let dt = candidate_date.at(start_hour, 0, 0, 0);
            if let Ok(z) = dt.to_zoned_datetime(tz.clone()) {
                return Some(z.timestamp());
            }
        }
        candidate_date = candidate_date.checked_add(1.days()).ok()?;
    }

    None
}

/// Queues a deferred notification for delivery at `deliver_after` (used when
/// "Work Can Wait" or Out of Office is active).
pub async fn queue_deferred_notification(
    organization_id: u64,
    user_id: u64,
    issue_id: Option<u64>,
    event_type: &str,
    title: &str,
    body: Option<&str>,
    deliver_after: Timestamp,
) -> laravel::Result<DeferredNotification> {
    create!(DeferredNotification {
        organization_id,
        user_id,
        issue_id,
        event_type,
        title,
        body,
        deliver_after,
    })
    .await
}

/// Flushes due deferred notifications into consolidated in-app summary
/// notifications once the user's working hours resume.
pub async fn flush_due_deferred_notifications() -> laravel::Result<usize> {
    let now: Timestamp = laravel::now().into();
    let due = DeferredNotification::query()
        .filter(
            DeferredNotification::delivered_at.is_null()
                & DeferredNotification::deliver_after.le(now)
                & DeferredNotification::organization_id
                    .is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?),
        )
        .order_by(DeferredNotification::created_at.asc())
        .get()
        .await?;

    if due.is_empty() {
        return Ok(0);
    }

    let mut delivered_count = 0_usize;
    let mut by_user_org: std::collections::HashMap<(u64, u64), Vec<DeferredNotification>> =
        std::collections::HashMap::new();
    for item in due {
        by_user_org
            .entry((item.user_id, item.organization_id))
            .or_default()
            .push(item);
    }

    for ((user_id, org_id), items) in by_user_org {
        let count = items.len();
        let summary_lines: Vec<String> = items.iter().take(5).map(|i| format!("• {}", i.title)).collect();
        let body = if count > 5 {
            format!("{}\n…and {} more updates.", summary_lines.join("\n"), count - 5)
        } else {
            summary_lines.join("\n")
        };

        let first_issue = items.first().and_then(|i| i.issue_id);
        create!(Notification {
            organization_id: org_id,
            user_id,
            issue_id: first_issue,
            actor_id: None::<u64>,
            event_type: "work_can_wait_digest",
            title: format!("While you were away ({count} updates)"),
            body: &body,
            url: "/notifications",
        })
        .await?;

        for mut item in items {
            update!(item {
                delivered_at: Some(now),
            })
            .await?;
            delivered_count += 1;
        }
    }

    Ok(delivered_count)
}
