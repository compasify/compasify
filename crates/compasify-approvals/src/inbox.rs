//! One person's approvals across every kind of item: what waits for them, what they sent, and what
//! is over. An item they can no longer view is left out, so its title does not outlive their access.

use std::collections::{HashMap, HashSet};

use compasify_core::models::{User, UserSummary};
use laravel::db;
use laravel::time::{Dates, Timestamp};
use serde::Serialize;

use crate::engine::account_may_review;
use crate::models::{ApprovalRequest, ApprovalStage};
use crate::subjects::{SubjectRef, adapter_for};

/// Requests read at a time, before access to their items is checked.
const SCAN_BATCH: u64 = 50;
/// How many batches one call reads, so that a long run of hidden items cannot keep it busy.
const MAX_BATCHES: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    /// The current step asks this person, and they have not answered.
    Waiting,
    /// Open requests this person sent.
    Sent,
    /// Finished requests they sent or were asked about, and open ones they already answered.
    Done,
}

impl Tab {
    pub fn parse(name: Option<&str>) -> Self {
        match name {
            Some("sent") => Self::Sent,
            Some("done") => Self::Done,
            _ => Self::Waiting,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct StepPosition {
    pub name: String,
    pub number: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct InboxItem {
    pub id: u64,
    pub entity_type: String,
    pub entity_id: u64,
    pub title: String,
    pub status: String,
    /// Where the request is shown and answered.
    pub url: String,
    /// The item itself, when that is another page.
    pub item_url: Option<String>,
    pub requested_by: Option<UserSummary>,
    /// The step being decided, or the one that ended the request.
    pub step: Option<StepPosition>,
    pub due_at: Option<Timestamp>,
    pub overdue: bool,
    pub created_at: Timestamp,
    pub decided_at: Option<Timestamp>,
}

#[derive(Clone, Debug, Serialize)]
pub struct InboxPage {
    pub items: Vec<InboxItem>,
    /// Pass it back to read on; `None` at the end.
    pub next_cursor: Option<u64>,
}

/// A page of one tab, newest request first. Reading on from a cursor never repeats or skips a
/// request, whatever is sent or decided meanwhile.
pub async fn page(
    user: &User,
    organization_id: u64,
    tab: Tab,
    cursor: Option<u64>,
    limit: usize,
) -> laravel::Result<InboxPage> {
    let (requests, next_cursor) = visible(user, organization_id, tab, None, cursor, limit).await?;
    Ok(InboxPage {
        items: items(&requests).await?,
        next_cursor,
    })
}

/// How many requests wait for this person, counted up to `limit`.
pub async fn waiting_count(user: &User, organization_id: u64, limit: usize) -> laravel::Result<usize> {
    let (requests, _) = visible(user, organization_id, Tab::Waiting, None, None, limit).await?;
    Ok(requests.len())
}

/// Items of one kind that wait for this person, newest request first.
pub async fn waiting_items(
    user: &User,
    organization_id: u64,
    entity_type: &str,
    limit: usize,
) -> laravel::Result<Vec<u64>> {
    let (requests, _) = visible(user, organization_id, Tab::Waiting, Some(entity_type), None, limit).await?;
    Ok(requests.into_iter().map(|request| request.entity_id).collect())
}

async fn visible(
    user: &User,
    organization_id: u64,
    tab: Tab,
    entity_type: Option<&str>,
    cursor: Option<u64>,
    limit: usize,
) -> laravel::Result<(Vec<ApprovalRequest>, Option<u64>)> {
    if tab == Tab::Waiting && !account_may_review(user, organization_id).await? {
        return Ok((Vec::new(), None));
    }
    let mut before = cursor.map_or(i64::MAX, |id| i64::try_from(id).unwrap_or(i64::MAX));
    let mut found: Vec<ApprovalRequest> = Vec::new();
    for _ in 0..MAX_BATCHES {
        let batch = candidates(user.id, organization_id, tab, entity_type, before).await?;
        let is_last = (batch.len() as u64) < SCAN_BATCH;
        let readable = readable(user, tab, &batch).await?;
        for request in batch {
            before = request.id as i64;
            if !readable.contains(&request.id) {
                continue;
            }
            if found.len() == limit {
                let next = found.last().map(|request| request.id);
                return Ok((found, next));
            }
            found.push(request);
        }
        if is_last {
            return Ok((found, None));
        }
    }
    Ok((found, Some(before as u64)))
}

#[derive(db::FromRow)]
struct RequestId {
    id: i64,
}

/// Requests that belong in the tab, before access to their items is checked.
async fn candidates(
    user_id: u64,
    organization_id: u64,
    tab: Tab,
    entity_type: Option<&str>,
    before: i64,
) -> laravel::Result<Vec<ApprovalRequest>> {
    let (user_id, organization_id, limit) = (user_id as i64, organization_id as i64, SCAN_BATCH as i64);
    let rows = match tab {
        Tab::Waiting => {
            db::query!(
                "SELECT DISTINCT r.id
                 FROM approval_decisions d
                 JOIN approval_stages s ON s.id = d.approval_stage_id
                 JOIN approval_requests r ON r.id = s.approval_request_id AND r.current_stage = s.stage_order
                 WHERE d.reviewer_id = {user_id} AND d.decision = 'pending'
                   AND r.status = 'pending' AND r.organization_id = {organization_id} AND r.id < {before}
                   AND ({entity_type}::text IS NULL OR r.entity_type = {entity_type})
                 ORDER BY r.id DESC
                 LIMIT {limit}"
            )
            .select_as::<RequestId>()
            .await?
        }
        Tab::Sent => {
            db::query!(
                "SELECT r.id
                 FROM approval_requests r
                 WHERE r.organization_id = {organization_id} AND r.status = 'pending'
                   AND r.requester_id = {user_id} AND r.id < {before}
                   AND ({entity_type}::text IS NULL OR r.entity_type = {entity_type})
                 ORDER BY r.id DESC
                 LIMIT {limit}"
            )
            .select_as::<RequestId>()
            .await?
        }
        // A replaced request is left out: the one that replaced it stands for both. So are steps
        // that never started, because nobody was asked anything there.
        Tab::Done => {
            db::query!(
                "SELECT r.id
                 FROM approval_requests r
                 WHERE r.organization_id = {organization_id} AND r.id < {before}
                   AND ({entity_type}::text IS NULL OR r.entity_type = {entity_type})
                   AND (
                     (r.status NOT IN ('pending', 'superseded') AND (
                        r.requester_id = {user_id}
                        OR r.id IN (
                          SELECT s.approval_request_id
                          FROM approval_decisions d
                          JOIN approval_stages s ON s.id = d.approval_stage_id
                          WHERE d.reviewer_id = {user_id} AND d.decision NOT IN ('removed', 'handed_over')
                            AND s.stage_order <= r.current_stage
                        )
                     ))
                     OR (r.status = 'pending' AND r.requester_id IS DISTINCT FROM {user_id}
                        AND r.id IN (
                          SELECT s.approval_request_id
                          FROM approval_decisions d
                          JOIN approval_stages s ON s.id = d.approval_stage_id
                          WHERE d.reviewer_id = {user_id}
                            AND d.decision IN ('approved', 'changes_requested', 'rejected')
                        )
                        AND NOT EXISTS (
                          SELECT 1
                          FROM approval_decisions d
                          JOIN approval_stages s ON s.id = d.approval_stage_id
                          WHERE d.reviewer_id = {user_id} AND d.decision = 'pending'
                            AND s.approval_request_id = r.id AND s.stage_order = r.current_stage
                        )
                     )
                   )
                 ORDER BY r.id DESC
                 LIMIT {limit}"
            )
            .select_as::<RequestId>()
            .await?
        }
    };
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = rows.into_iter().map(|row| row.id as u64).collect();
    let mut requests = ApprovalRequest::find_many(ids).await?;
    requests.sort_by_key(|request| std::cmp::Reverse(request.id));
    Ok(requests)
}

/// The requests whose item this person can view and, in the waiting tab, may still answer.
async fn readable(user: &User, tab: Tab, requests: &[ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
    let mut by_type: HashMap<&str, Vec<&ApprovalRequest>> = HashMap::new();
    for request in requests {
        by_type.entry(&request.entity_type).or_default().push(request);
    }
    let mut readable = HashSet::new();
    for (entity_type, requests) in by_type {
        let Some(adapter) = adapter_for(entity_type) else {
            continue;
        };
        let visible = adapter.viewable_requests(user, &requests).await?;
        if tab == Tab::Waiting {
            let visible: Vec<&ApprovalRequest> = requests
                .into_iter()
                .filter(|request| visible.contains(&request.id))
                .collect();
            readable.extend(adapter.reviewable_requests(user, &visible).await?);
        } else {
            readable.extend(visible);
        }
    }
    Ok(readable)
}

async fn items(requests: &[ApprovalRequest]) -> laravel::Result<Vec<InboxItem>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = requests.iter().map(|request| request.id).collect();
    let stages = ApprovalStage::query()
        .filter(ApprovalStage::approval_request_id.is_in(ids))
        .order_by(ApprovalStage::stage_order.asc())
        .get()
        .await?;
    let requester_ids: HashSet<u64> = requests.iter().filter_map(|request| request.requester_id).collect();
    let people: HashMap<u64, UserSummary> = User::query()
        .filter(User::id.is_in(requester_ids.into_iter().collect::<Vec<_>>()))
        .get()
        .await?
        .iter()
        .map(|user| (user.id, user.to_summary()))
        .collect();

    let mut items = Vec::with_capacity(requests.len());
    for request in requests {
        let Some(adapter) = adapter_for(&request.entity_type) else {
            continue;
        };
        let subject = SubjectRef::new(request.entity_type.clone(), request.entity_id);
        let Some(info) = adapter.describe(&subject).await? else {
            continue;
        };
        let url = adapter.review_url(request, &info);
        let steps: Vec<&ApprovalStage> = stages
            .iter()
            .filter(|stage| stage.approval_request_id == request.id)
            .collect();
        let step = steps
            .iter()
            .position(|stage| stage.stage_order == request.current_stage)
            .map(|index| StepPosition {
                name: steps[index].name.clone(),
                number: index + 1,
                total: steps.len(),
            });
        items.push(InboxItem {
            id: request.id,
            entity_type: request.entity_type.clone(),
            entity_id: request.entity_id,
            title: request.title.clone(),
            status: request.status.clone(),
            item_url: (info.url != url).then_some(info.url),
            url,
            requested_by: request.requester_id.and_then(|id| people.get(&id).cloned()),
            step,
            due_at: request.due_at,
            overdue: request.status == "pending" && request.due_at.is_some_and(|due| due.is_past()),
            created_at: request.created_at,
            decided_at: request.decided_at,
        });
    }
    Ok(items)
}
