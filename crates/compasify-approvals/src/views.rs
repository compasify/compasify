//! What a review screen shows of requests: their steps, who was asked and what happened.

use std::collections::{HashMap, HashSet};

use compasify_core::models::{User, UserSummary};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::Value;

use crate::engine::{MAX_REVIEWERS, PickedBy, adding_weakens, fewest_reviewers};
use crate::models::{ApprovalDecision, ApprovalEvent, ApprovalRequest, ApprovalStage};

#[derive(Clone, Debug, Serialize)]
pub struct ReviewerView {
    pub id: u64,
    pub user_id: u64,
    pub decision: String,
    pub comment: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub user: Option<UserSummary>,
    pub origin: String,
    pub picked_by: String,
    /// Who passed this part to them.
    pub handed_over_from: Option<UserSummary>,
    /// Whether the viewer may take them off the step. See [`Timeline::allow_changes`].
    pub can_remove: bool,
}

impl ReviewerView {
    /// Removed and handed-over reviewers stay in the history but no longer count in their step.
    pub fn counts(&self) -> bool {
        !matches!(self.decision.as_str(), "removed" | "handed_over")
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct StepView {
    pub id: u64,
    pub stage_order: i32,
    pub name: String,
    pub rule_mode: String,
    pub quorum_count: i32,
    pub required_by_flow: bool,
    pub status: String,
    pub decided_at: Option<Timestamp>,
    pub is_current: bool,
    pub reviewers: Vec<ReviewerView>,
    /// Whether the viewer may add reviewers to the step. See [`Timeline::allow_changes`].
    pub can_add: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct EventView {
    pub id: u64,
    pub kind: String,
    pub stage_id: Option<u64>,
    pub actor_id: Option<u64>,
    pub actor: Option<UserSummary>,
    pub payload: Value,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub steps: Vec<StepView>,
    pub events: Vec<EventView>,
}

impl Timeline {
    /// The reviewer's row in the step now being decided, if they have one that counts.
    pub fn current_reviewer(&self, user_id: u64) -> Option<&ReviewerView> {
        self.steps
            .iter()
            .filter(|step| step.is_current)
            .flat_map(|step| &step.reviewers)
            .find(|reviewer| reviewer.user_id == user_id && reviewer.counts())
    }

    /// The steps, from the current one on, where the reviewer still has an unanswered part they
    /// could pass to someone else. Empty once the request is closed.
    pub fn steps_to_hand_over(&self, user_id: u64) -> Vec<i32> {
        self.steps
            .iter()
            .skip_while(|step| !step.is_current)
            .filter(|step| {
                step.reviewers
                    .iter()
                    .any(|reviewer| reviewer.user_id == user_id && reviewer.decision == "pending")
            })
            .map(|step| step.stage_order)
            .collect()
    }
}

impl Timeline {
    /// Marks the changes of reviewers that `change_approvers` accepts from the sender, or from an
    /// administrator. Nothing is marked on a closed request.
    pub fn allow_changes(&mut self, is_admin: bool) {
        for step in self.steps.iter_mut().skip_while(|step| !step.is_current) {
            let counting = step.reviewers.iter().filter(|reviewer| reviewer.counts()).count();
            let by_flow = |reviewer: &ReviewerView| reviewer.picked_by == PickedBy::Flow.as_str();
            let found_by_flow = step.reviewers.iter().any(|row| row.counts() && by_flow(row));
            step.can_add = counting < MAX_REVIEWERS
                && (is_admin || !adding_weakens(step.required_by_flow, &step.rule_mode, found_by_flow));
            let spare = counting > fewest_reviewers(&step.rule_mode, step.quorum_count);
            for reviewer in &mut step.reviewers {
                reviewer.can_remove = spare && reviewer.decision == "pending" && (is_admin || !by_flow(reviewer));
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Timelines {
    pub by_request: HashMap<u64, Timeline>,
    /// Everyone named in the requests, including their requesters.
    pub people: HashMap<u64, UserSummary>,
}

/// The steps and history of several requests, in a fixed number of queries.
pub async fn timelines(requests: &[ApprovalRequest]) -> laravel::Result<Timelines> {
    if requests.is_empty() {
        return Ok(Timelines::default());
    }
    let request_ids: Vec<u64> = requests.iter().map(|request| request.id).collect();
    let stages = ApprovalStage::query()
        .filter(ApprovalStage::approval_request_id.is_in(&request_ids))
        .order_by(ApprovalStage::stage_order.asc())
        .get()
        .await?;
    let stage_ids: Vec<u64> = stages.iter().map(|stage| stage.id).collect();
    let decisions = ApprovalDecision::query()
        .filter(ApprovalDecision::approval_stage_id.is_in(&stage_ids))
        .order_by(ApprovalDecision::id.asc())
        .get()
        .await?;
    let events = ApprovalEvent::query()
        .filter(ApprovalEvent::approval_request_id.is_in(&request_ids))
        .order_by(ApprovalEvent::id.asc())
        .get()
        .await?;

    let user_ids: HashSet<u64> = requests
        .iter()
        .filter_map(|request| request.requester_id)
        .chain(decisions.iter().map(|decision| decision.reviewer_id))
        .chain(events.iter().filter_map(|event| event.actor_id))
        .collect();
    let people: HashMap<u64, UserSummary> = User::query()
        .filter(User::id.is_in(user_ids.into_iter().collect::<Vec<_>>()))
        .get()
        .await?
        .iter()
        .map(|user| (user.id, user.to_summary()))
        .collect();

    let mut by_request: HashMap<u64, Timeline> = HashMap::new();
    for stage in stages {
        let Some(request) = requests.iter().find(|request| request.id == stage.approval_request_id) else {
            continue;
        };
        let reviewers = decisions
            .iter()
            .filter(|decision| decision.approval_stage_id == stage.id)
            .map(|decision| ReviewerView {
                id: decision.id,
                user_id: decision.reviewer_id,
                decision: decision.decision.clone(),
                comment: decision.comment.clone(),
                decided_at: decision.decided_at,
                user: people.get(&decision.reviewer_id).cloned(),
                origin: decision.origin.clone(),
                picked_by: decision.picked_by.clone(),
                handed_over_from: decision
                    .handed_over_from_id
                    .and_then(|id| decisions.iter().find(|giver| giver.id == id))
                    .and_then(|giver| people.get(&giver.reviewer_id).cloned()),
                can_remove: false,
            })
            .collect();
        by_request.entry(request.id).or_default().steps.push(StepView {
            id: stage.id,
            stage_order: stage.stage_order,
            name: stage.name,
            rule_mode: stage.rule_mode,
            quorum_count: stage.quorum_count,
            required_by_flow: stage.required_by_flow,
            status: stage.status,
            decided_at: stage.decided_at,
            is_current: request.status == "pending" && stage.stage_order == request.current_stage,
            reviewers,
            can_add: false,
        });
    }
    for event in events {
        by_request
            .entry(event.approval_request_id)
            .or_default()
            .events
            .push(EventView {
                id: event.id,
                kind: event.kind,
                stage_id: event.approval_stage_id,
                actor_id: event.actor_id,
                actor: event.actor_id.and_then(|id| people.get(&id).cloned()),
                payload: event.payload,
                created_at: event.created_at,
            });
    }

    Ok(Timelines { by_request, people })
}
