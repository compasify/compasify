//! Tells the people a step still waits for that its due date is near. A date that passes changes
//! nothing about the request.

use std::sync::Arc;

use compasify_core::models::SystemSetting;
use laravel::db;
use laravel::model::update;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use serde_json::json;

use crate::engine::{self, Target, ineligibility, notify_after_commit};
use crate::models::{ApprovalDecision, ApprovalRequest, ApprovalStage};
use crate::subjects::{ApprovalAdapter, Notice, SubjectRef, adapter_for};

/// Reminders wait for this hour of the morning.
const FIRST_HOUR: i8 = 8;

#[derive(db::FromRow)]
struct DueRequest {
    id: i64,
    timezone: Option<String>,
}

/// Remind reviewers once about each open request due within a day, from the morning on in the time
/// zone of whoever sent it. A request sent less than a day before its due date is left out,
/// because its reviewers have only just been asked. Returns how many requests were reminded about.
pub async fn send_due() -> laravel::Result<usize> {
    let now: Timestamp = laravel::now().into();
    let due = db::query!(
        "SELECT r.id, u.timezone
         FROM approval_requests r
         LEFT JOIN users u ON u.id = r.requester_id
         WHERE r.status = 'pending' AND r.due_reminder_sent_at IS NULL
           AND EXISTS (SELECT 1 FROM organizations o WHERE o.id = r.organization_id AND o.disabled_at IS NULL)
           AND r.due_at > {now} AND r.due_at <= {now}::timestamptz + interval '24 hours'
           AND r.created_at <= r.due_at - interval '24 hours'
         ORDER BY r.due_at, r.id"
    )
    .select_as::<DueRequest>()
    .await?;
    if due.is_empty() {
        return Ok(0);
    }
    let settings = SystemSetting::find(1).await?;
    let fallback = settings
        .as_ref()
        .map_or("UTC", SystemSetting::normalized_default_timezone);

    let mut reminded = 0;
    for DueRequest { id, timezone } in due {
        let zone = [timezone.as_deref().unwrap_or(fallback), fallback]
            .into_iter()
            .find_map(|name| TimeZone::get(name).ok())
            .unwrap_or(TimeZone::UTC);
        if now.to_zoned_datetime(zone).hour() < FIRST_HOUR {
            continue;
        }
        match Box::pin(remind(id, now)).await {
            Ok(true) => reminded += 1,
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(approval_request_id = id, %error, "Failed to send an approval reminder");
            }
        }
    }
    Ok(reminded)
}

/// Claims the reminder and sends it after commit. The update both keeps a second scheduler out and
/// holds the request, so the step and its reviewers stay as they are until the claim is saved.
async fn remind(id: i64, now: Timestamp) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let claimed = db::query!(
            "UPDATE approval_requests SET due_reminder_sent_at = {now}
             WHERE id = {id} AND status = 'pending' AND due_reminder_sent_at IS NULL
               AND due_at > {now} AND due_at <= {now}::timestamptz + interval '24 hours'
               AND created_at <= due_at - interval '24 hours'"
        )
        .update()
        .await?;
        if claimed == 0 {
            return Ok(false);
        }
        let mut request = ApprovalRequest::find_or_fail(id as u64).await?;
        let Some((adapter, stage_id, reviewer_ids)) = waiting_reviewers(&request).await? else {
            // Nobody can be told now. The item may still come back, or a reviewer regain access,
            // before it is due.
            update!(request {
                due_reminder_sent_at: None::<Timestamp>,
            })
            .await?;
            return Ok(false);
        };

        engine::record(
            request.id,
            Some(stage_id),
            None,
            "reminded",
            json!({ "reviewer_ids": reviewer_ids }),
        )
        .await?;
        notify_after_commit(&adapter, &request, Notice::DueSoon { reviewer_ids }).await?;
        Ok(true)
    })
    .await
}

/// The current step and those of its reviewers who have not answered and still may, if there are
/// any and the item still exists.
async fn waiting_reviewers(
    request: &ApprovalRequest,
) -> laravel::Result<Option<(Arc<dyn ApprovalAdapter>, u64, Vec<u64>)>> {
    let Some(adapter) = adapter_for(&request.entity_type) else {
        return Ok(None);
    };
    let subject = SubjectRef::new(request.entity_type.clone(), request.entity_id);
    if adapter.describe(&subject).await?.is_none() {
        return Ok(None);
    }
    let stage = ApprovalStage::first_where(
        ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.eq(request.current_stage),
    )
    .await?;
    let Some(stage) = stage else {
        return Ok(None);
    };
    let asked = ApprovalDecision::query()
        .filter(ApprovalDecision::approval_stage_id.eq(stage.id) & ApprovalDecision::decision.eq("pending"))
        .order_by(ApprovalDecision::id.asc())
        .pluck(ApprovalDecision::reviewer_id)
        .await?;

    let mut reviewer_ids = Vec::new();
    for user_id in asked {
        let target = Target::Request(request);
        if ineligibility(adapter.as_ref(), target, request.organization_id, user_id)
            .await?
            .is_none()
        {
            reviewer_ids.push(user_id);
        }
    }
    Ok((!reviewer_ids.is_empty()).then_some((adapter, stage.id, reviewer_ids)))
}
