//! The life of an approval request.
//!
//! Every operation runs in one transaction and locks in one order: the item, then the request,
//! then its steps and decisions. When a caller already has a transaction open, the operation joins
//! it, and notices and events wait for the caller's commit.

use std::collections::HashSet;
use std::sync::Arc;

use compasify_core::models::{OrganizationMember, User};
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::events::{ApprovalFinished, ApprovalRequested};
use crate::models::{ApprovalDecision, ApprovalEvent, ApprovalRequest, ApprovalStage, Verdict};
use crate::subjects::{ApprovalAdapter, Change, Notice, SubjectInfo, SubjectRef, adapter_for};

pub const MAX_REVIEWERS: usize = 25;

/// How many of a step's reviewers must approve. Any request for changes or rejection ends the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    All,
    Any,
    Quorum(i32),
}

impl Rule {
    const fn mode(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Any => "any",
            Self::Quorum(_) => "quorum",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickedBy {
    Submitter,
    /// Required by the item's approval flow, so only an administrator can remove them.
    Flow,
}

impl PickedBy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Submitter => "submitter",
            Self::Flow => "flow",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Approver {
    pub user_id: u64,
    pub picked_by: PickedBy,
}

impl Approver {
    pub const fn chosen(user_id: u64) -> Self {
        Self {
            user_id,
            picked_by: PickedBy::Submitter,
        }
    }

    pub const fn required(user_id: u64) -> Self {
        Self {
            user_id,
            picked_by: PickedBy::Flow,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StageSpec {
    pub name: String,
    pub rule: Rule,
    pub approvers: Vec<Approver>,
    /// See [`ApprovalStage::required_by_flow`].
    pub required_by_flow: bool,
}

#[derive(Clone, Debug)]
pub struct Submission {
    pub subject: SubjectRef,
    /// Falls back to the item's title.
    pub title: Option<String>,
    pub description: Option<String>,
    pub due_at: Option<Timestamp>,
    pub auto_transition_status_id: Option<u64>,
    pub stages: Vec<StageSpec>,
}

/// In what capacity someone decides the current step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capacity {
    /// As one of the step's reviewers, with their own answer.
    Reviewer,
    /// As an administrator of the item, settling the step in place of its reviewers.
    Administrator,
    /// As a reviewer when asked, otherwise as an administrator. For callers that don't say which.
    Either,
}

/// The state after a decision. `stage` is the step that was decided, even when the request moved on.
#[derive(Clone, Debug)]
pub struct Decided {
    pub request: ApprovalRequest,
    pub stage: ApprovalStage,
    pub decision: ApprovalDecision,
}

enum Progress {
    Waiting,
    Advanced(Vec<u64>),
    Finished(Verdict),
}

// The operations below box their transaction: the futures are large, and callers that move them
// by value would otherwise run out of stack in unoptimized builds.

/// Open a request on an item. The actor needs `can_submit`; every reviewer must be an active,
/// non-guest, human member of the item's organization who can view it.
pub async fn submit(actor: &User, submission: Submission) -> laravel::Result<ApprovalRequest> {
    let Submission {
        subject,
        title,
        description,
        due_at,
        auto_transition_status_id,
        stages,
    } = submission;
    let Some(adapter) = adapter_for(&subject.entity_type) else {
        return Err(laravel::abort_with(422, "This item does not support approvals."));
    };
    refuse_past(due_at)?;

    Box::pin(db::transaction(async |_| {
        adapter.lock(&subject).await?;
        let info = authorize_submission(adapter.as_ref(), &subject, actor).await?;
        let stages = validate_stages(adapter.as_ref(), &subject, actor, info.organization_id, stages).await?;

        let revision = adapter.capture(&subject, actor).await?;
        let superseded = if adapter.exclusive() {
            supersede_open(&subject).await?
        } else {
            Vec::new()
        };

        let title = non_blank(title.as_deref()).unwrap_or(&info.title);
        let meta = if revision.meta.is_null() {
            json!({})
        } else {
            revision.meta
        };
        let request = create!(ApprovalRequest {
            organization_id: info.organization_id,
            project_id: info.project_id,
            entity_type: &subject.entity_type,
            entity_id: subject.entity_id,
            title,
            description: non_blank(description.as_deref()),
            requester_id: Some(actor.id),
            status: "pending",
            current_stage: 1,
            auto_transition_status_id,
            due_at,
            subject_revision: revision.revision,
            subject_hash: revision.hash,
            subject_meta: meta,
            exclusive: adapter.exclusive(),
        })
        .await?;

        for (index, spec) in stages.iter().enumerate() {
            let quorum_count = match spec.rule {
                Rule::Quorum(count) => count,
                Rule::All | Rule::Any => 1,
            };
            let name = non_blank(Some(&spec.name)).map_or_else(|| format!("Step {}", index + 1), str::to_owned);
            let stage = create!(ApprovalStage {
                approval_request_id: request.id,
                stage_order: index as i32 + 1,
                name,
                rule_mode: spec.rule.mode(),
                quorum_count,
                status: "pending",
                required_by_flow: spec.required_by_flow,
            })
            .await?;
            for approver in &spec.approvers {
                add_reviewer(stage.id, *approver).await?;
            }
        }

        let steps: Vec<Value> = stages
            .iter()
            .map(|spec| json!({ "name": spec.name, "reviewer_ids": user_ids(&spec.approvers) }))
            .collect();
        record(request.id, None, Some(actor.id), "submitted", json!({ "steps": steps })).await?;
        for old in &superseded {
            record(
                *old,
                None,
                Some(actor.id),
                "superseded",
                json!({ "superseded_by": request.id }),
            )
            .await?;
        }
        adapter.apply(&request, &Change::Submitted).await?;

        announce_requested(&request).await?;
        let notice = Notice::Requested {
            actor_id: actor.id,
            reviewer_ids: user_ids(&stages[0].approvers),
        };
        notify_after_commit(&adapter, &request, notice).await?;

        Ok(request)
    }))
    .await
}

/// Decide the current step. An administrator of the item who decides in that capacity settles the
/// step with their own row and leaves the other reviewers' rows untouched; the returned decision's
/// `origin` then reads `override`.
pub async fn decide(
    request_id: u64,
    actor: &User,
    verdict: Verdict,
    comment: Option<&str>,
    capacity: Capacity,
) -> laravel::Result<Decided> {
    let comment = non_blank(comment);

    Box::pin(db::transaction(async |_| {
        let (adapter, mut request) = lock_request(request_id).await?;
        let member = require_member(request.organization_id, actor).await?;
        laravel::abort_unless(adapter.can_view_request(actor, &request).await?, 404)?;
        require_pending(&request)?;
        if account_ineligibility(&member, actor).is_some() {
            return Err(laravel::abort_with(403, "This account cannot decide approvals."));
        }

        let mut stage = ApprovalStage::first_where(
            ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.eq(request.current_stage),
        )
        .await?
        .or_abort(404)?;
        if stage.action != "approve" {
            return Err(laravel::abort_with(422, "This kind of step cannot be decided yet."));
        }
        let mine = ApprovalDecision::first_where(
            ApprovalDecision::approval_stage_id.eq(stage.id) & ApprovalDecision::reviewer_id.eq(actor.id),
        )
        .await?;

        let overriding = match capacity {
            Capacity::Reviewer => false,
            Capacity::Administrator => true,
            Capacity::Either => !mine.as_ref().is_some_and(counts),
        };
        let now: Timestamp = laravel::now().into();
        let decision = if overriding {
            if !adapter.administers_request(actor, &request).await? {
                return Err(laravel::abort_with(
                    403,
                    "Only an assigned reviewer or an administrator can decide this approval.",
                ));
            }
            let mut row = match mine {
                Some(row) => row,
                None => add_reviewer(stage.id, Approver::chosen(actor.id)).await?,
            };
            update!(row {
                decision: verdict.as_str(),
                comment,
                decided_at: Some(now),
                origin: "override",
            })
            .await?;
            row
        } else {
            let mut row = match mine {
                Some(row) if row.decision == "pending" => row,
                Some(row) if counts(&row) && adapter.allows_revision() => row,
                Some(row) if counts(&row) => {
                    return Err(laravel::abort_with(409, "You have already decided this step."));
                }
                _ => return Err(not_your_turn(&request, actor).await?),
            };
            if let Some(reason) = adapter.reviewer_refusal(actor, Target::Request(&request)).await? {
                return Err(laravel::abort_with(403, reason));
            }
            update!(row {
                decision: verdict.as_str(),
                comment,
                decided_at: Some(now),
            })
            .await?;
            row
        };

        record(
            request.id,
            Some(stage.id),
            Some(actor.id),
            if overriding { "overridden" } else { "decided" },
            json!({ "verdict": verdict, "comment": comment }),
        )
        .await?;
        let forced = overriding.then_some(verdict);
        let progress = settle(&adapter, &mut request, &mut stage, forced, actor.id).await?;

        let notice = Notice::Decided {
            actor_id: actor.id,
            verdict,
            comment: comment.map(str::to_owned),
            overridden: overriding,
            outcome: match progress {
                Progress::Finished(outcome) => Some(outcome),
                Progress::Waiting | Progress::Advanced(_) => None,
            },
        };
        notify_after_commit(&adapter, &request, notice).await?;
        if let Progress::Advanced(reviewer_ids) = progress {
            let notice = Notice::Requested {
                actor_id: actor.id,
                reviewer_ids,
            };
            notify_after_commit(&adapter, &request, notice).await?;
        }

        Ok(Decided {
            request,
            stage,
            decision,
        })
    }))
    .await
}

/// Withdraw an open request. Allowed for its requester and the item's administrators.
pub async fn cancel(request_id: u64, actor: &User) -> laravel::Result<ApprovalRequest> {
    Box::pin(db::transaction(async |_| {
        let (adapter, mut request) = lock_request(request_id).await?;
        require_manager(adapter.as_ref(), &request, actor).await?;
        require_pending(&request)?;

        let now: Timestamp = laravel::now().into();
        update!(request {
            status: "cancelled",
            decided_at: Some(now),
        })
        .await?;
        record(request.id, None, Some(actor.id), "cancelled", json!({})).await?;
        adapter.apply(&request, &Change::Cancelled).await?;

        Ok(request)
    }))
    .await
}

/// Add or remove reviewers of the current or a later step. Allowed for the requester and the
/// item's administrators; only an administrator removes reviewers the flow requires, or adds
/// someone who could then approve a required step instead of them.
pub async fn change_approvers(
    request_id: u64,
    actor: &User,
    stage_order: i32,
    add: &[u64],
    remove: &[u64],
) -> laravel::Result<ApprovalRequest> {
    Box::pin(db::transaction(async |_| {
        let (adapter, mut request) = lock_request(request_id).await?;
        let is_admin = require_manager(adapter.as_ref(), &request, actor).await?;
        require_pending(&request)?;
        if add.is_empty() && remove.is_empty() {
            return Ok(request);
        }
        if stage_order < request.current_stage {
            return Err(laravel::abort_with(422, "This step has already been completed."));
        }
        let mut stage = ApprovalStage::first_where(
            ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.eq(stage_order),
        )
        .await?
        .or_abort(404)?;
        let mut rows = stage_decisions(stage.id).await?;

        let mut removed = Vec::new();
        for &user_id in remove {
            if removed.contains(&user_id) {
                continue;
            }
            let Some(row) = rows
                .iter_mut()
                .find(|row| row.reviewer_id == user_id && row.decision == "pending")
            else {
                invalid!(remove => "Only reviewers who have not decided can be removed.");
            };
            if row.picked_by == PickedBy::Flow.as_str() && !is_admin {
                return Err(laravel::abort_with(
                    403,
                    "Only an administrator can remove a reviewer required by the approval flow.",
                ));
            }
            update!(row { decision: "removed" }).await?;
            removed.push(user_id);
        }

        let mut added = Vec::new();
        for &user_id in add {
            let existing = rows.iter().position(|row| row.reviewer_id == user_id);
            if existing.is_some_and(|index| counts(&rows[index])) {
                continue;
            }
            if stage.required_by_flow && request.requester_id == Some(user_id) {
                invalid!(add => "Someone other than the sender must approve this step.");
            }
            let found_by_flow = rows
                .iter()
                .any(|row| counts(row) && row.picked_by == PickedBy::Flow.as_str());
            if !is_admin && adding_weakens(stage.required_by_flow, &stage.rule_mode, found_by_flow) {
                return Err(laravel::abort_with(
                    403,
                    "Only an administrator can add reviewers to a step required by the approval flow.",
                ));
            }
            let target = Target::Request(&request);
            if let Some(reason) = ineligibility(adapter.as_ref(), target, request.organization_id, user_id).await? {
                invalid!(add => reason);
            }
            match existing {
                Some(index) => {
                    // The flow's requirement went to whoever took the review over. A reviewer an
                    // administrator removed has passed it to nobody, so they get it back.
                    let picked_by = if rows[index].decision == "handed_over" {
                        PickedBy::Submitter.as_str().to_owned()
                    } else {
                        rows[index].picked_by.clone()
                    };
                    update!(rows[index] {
                        decision: "pending",
                        comment: None::<String>,
                        decided_at: None::<Timestamp>,
                        picked_by,
                        handed_over_from_id: None::<u64>,
                    })
                    .await?;
                }
                None => rows.push(add_reviewer(stage.id, Approver::chosen(user_id)).await?),
            }
            added.push(user_id);
        }

        if added.is_empty() && removed.is_empty() {
            return Ok(request);
        }
        let reviewers = rows.iter().filter(|row| counts(row)).count();
        if reviewers < fewest_reviewers(&stage.rule_mode, stage.quorum_count) {
            invalid!(remove => "The step needs at least as many reviewers as required approvals.");
        }
        if reviewers > MAX_REVIEWERS {
            invalid!(add => "Select at most 25 reviewers.");
        }

        record(
            request.id,
            Some(stage.id),
            Some(actor.id),
            "approvers_changed",
            json!({ "added": added, "removed": removed }),
        )
        .await?;
        if stage_order != request.current_stage {
            return Ok(request);
        }
        // Agents cannot decide, so they cannot complete a step by leaving nobody left to ask either.
        if actor.is_agent() && stage_result(&stage, &rows).is_some() {
            return Err(laravel::abort_with(
                403,
                "Agent accounts cannot complete an approval step.",
            ));
        }

        match settle(&adapter, &mut request, &mut stage, None, actor.id).await? {
            Progress::Waiting if added.is_empty() => {}
            Progress::Waiting => {
                let notice = Notice::Requested {
                    actor_id: actor.id,
                    reviewer_ids: added,
                };
                notify_after_commit(&adapter, &request, notice).await?;
            }
            Progress::Advanced(reviewer_ids) => {
                let notice = Notice::Requested {
                    actor_id: actor.id,
                    reviewer_ids,
                };
                notify_after_commit(&adapter, &request, notice).await?;
            }
            Progress::Finished(outcome) => {
                let notice = Notice::Finished {
                    actor_id: actor.id,
                    outcome,
                };
                notify_after_commit(&adapter, &request, notice).await?;
            }
        }

        Ok(request)
    }))
    .await
}

/// Whether someone added to the step could approve it in place of the people the flow found.
pub(crate) fn adding_weakens(required_by_flow: bool, rule_mode: &str, found_by_flow: bool) -> bool {
    required_by_flow && found_by_flow && rule_mode != "all"
}

/// How many reviewers a step must keep to be able to finish.
pub(crate) fn fewest_reviewers(rule_mode: &str, quorum_count: i32) -> usize {
    if rule_mode == "quorum" {
        quorum_count.max(1) as usize
    } else {
        1
    }
}

/// Pass the actor's own unanswered part of the current or a later step to someone else, who must be
/// eligible and not be the sender. The step keeps its number of reviewers, and the new reviewer
/// stays required by the flow when the actor was.
pub async fn hand_over(
    request_id: u64,
    actor: &User,
    stage_order: i32,
    to_user_id: u64,
    comment: Option<&str>,
) -> laravel::Result<ApprovalRequest> {
    let comment = non_blank(comment);

    Box::pin(db::transaction(async |_| {
        let (adapter, request) = lock_request(request_id).await?;
        let member = require_member(request.organization_id, actor).await?;
        laravel::abort_unless(adapter.can_view_request(actor, &request).await?, 404)?;
        require_pending(&request)?;
        if account_ineligibility(&member, actor).is_some() {
            return Err(laravel::abort_with(403, "This account cannot decide approvals."));
        }
        if stage_order < request.current_stage {
            return Err(laravel::abort_with(409, "This step has already been completed."));
        }
        let stage = ApprovalStage::first_where(
            ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.eq(stage_order),
        )
        .await?
        .or_abort(404)?;
        let mut rows = stage_decisions(stage.id).await?;
        let mine = match rows.iter().position(|row| row.reviewer_id == actor.id) {
            Some(index) if rows[index].decision == "pending" => index,
            Some(index) if counts(&rows[index]) => {
                return Err(laravel::abort_with(409, "You have already decided this step."));
            }
            _ => return Err(laravel::abort_with(403, "You are not a reviewer of this step.")),
        };
        let target = Target::Request(&request);
        if let Some(reason) = adapter.reviewer_refusal(actor, target).await? {
            return Err(laravel::abort_with(403, reason));
        }

        let existing = rows.iter().position(|row| row.reviewer_id == to_user_id);
        if existing.is_some_and(|index| counts(&rows[index])) {
            invalid!(user_id => "This person already reviews this step.");
        }
        if request.requester_id == Some(to_user_id) {
            invalid!(user_id => "The person who sent the request cannot take over a review of it.");
        }
        if let Some(reason) = ineligibility(adapter.as_ref(), target, request.organization_id, to_user_id).await? {
            invalid!(user_id => reason);
        }

        let given_id = rows[mine].id;
        let picked_by = rows[mine].picked_by.clone();
        update!(rows[mine] { decision: "handed_over" }).await?;
        match existing {
            Some(index) => {
                update!(rows[index] {
                    decision: "pending",
                    comment: None::<String>,
                    decided_at: None::<Timestamp>,
                    picked_by,
                    handed_over_from_id: Some(given_id),
                })
                .await?;
            }
            None => {
                create!(ApprovalDecision {
                    approval_stage_id: stage.id,
                    reviewer_id: to_user_id,
                    decision: "pending",
                    picked_by,
                    handed_over_from_id: Some(given_id),
                })
                .await?;
            }
        }
        record(
            request.id,
            Some(stage.id),
            Some(actor.id),
            "handed_over",
            json!({ "to": to_user_id, "comment": comment }),
        )
        .await?;

        let notice = Notice::HandedOver {
            actor_id: actor.id,
            reviewer_id: to_user_id,
            comment: comment.map(str::to_owned),
            is_current: stage_order == request.current_stage,
        };
        notify_after_commit(&adapter, &request, notice).await?;
        Ok(request)
    }))
    .await
}

/// Whether the person has an unanswered part, now or in a later step, that they could pass on.
pub async fn can_hand_over(user: &User, request: &ApprovalRequest) -> laravel::Result<bool> {
    if request.status != "pending" || !account_may_review(user, request.organization_id).await? {
        return Ok(false);
    }
    let open: Vec<u64> = ApprovalStage::query()
        .filter(
            ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.ge(request.current_stage),
        )
        .pluck(ApprovalStage::id)
        .await?;
    let waits = ApprovalDecision::query()
        .filter(
            ApprovalDecision::approval_stage_id.is_in(open)
                & ApprovalDecision::reviewer_id.eq(user.id)
                & ApprovalDecision::decision.eq("pending"),
        )
        .exists()
        .await?;
    let adapter = require_adapter(&request.entity_type)?;
    Ok(waits
        && target_refusal(adapter.as_ref(), Target::Request(request), user)
            .await?
            .is_none())
}

/// Set or clear when an open request is due. Allowed for the requester and the item's
/// administrators. A new date gets a reminder of its own.
pub async fn change_due(request_id: u64, actor: &User, due_at: Option<Timestamp>) -> laravel::Result<ApprovalRequest> {
    Box::pin(db::transaction(async |_| {
        let (adapter, mut request) = lock_request(request_id).await?;
        require_manager(adapter.as_ref(), &request, actor).await?;
        require_pending(&request)?;
        if request.due_at == due_at {
            return Ok(request);
        }
        refuse_past(due_at)?;
        update!(request {
            due_at,
            due_reminder_sent_at: None::<Timestamp>,
        })
        .await?;
        record(
            request.id,
            None,
            Some(actor.id),
            "due_changed",
            json!({ "due_at": due_at }),
        )
        .await?;
        Ok(request)
    }))
    .await
}

/// Close the open requests on an item that moved to where other people decide. The caller has
/// already authorized the move.
pub async fn withdraw(subject: &SubjectRef, actor_id: Option<u64>) -> laravel::Result<()> {
    let adapter = require_adapter(&subject.entity_type)?;

    db::transaction(async |_| {
        adapter.lock(subject).await?;
        let open = ApprovalRequest::query()
            .filter(
                ApprovalRequest::entity_type.eq(subject.entity_type.as_str())
                    & ApprovalRequest::entity_id.eq(subject.entity_id)
                    & ApprovalRequest::status.eq("pending"),
            )
            .order_by(ApprovalRequest::id.asc())
            .lock_for_update()
            .get()
            .await?;
        let now: Timestamp = laravel::now().into();
        for mut request in open {
            update!(request {
                status: "cancelled",
                decided_at: Some(now),
            })
            .await?;
            record(request.id, None, actor_id, "cancelled", json!({ "reason": "moved" })).await?;
            adapter.apply(&request, &Change::Cancelled).await?;
        }
        Ok(())
    })
    .await
}

/// Mark the item's latest approval as no longer covering it. The recorded result stays `approved`.
/// Returns `None` when the latest settled request is not a current approval. The caller decides
/// that the item changed and has already authorized that change.
pub async fn invalidate(subject: &SubjectRef, actor_id: Option<u64>) -> laravel::Result<Option<ApprovalRequest>> {
    let adapter = require_adapter(&subject.entity_type)?;

    db::transaction(async |_| {
        adapter.lock(subject).await?;
        let latest = ApprovalRequest::query()
            .filter(
                ApprovalRequest::entity_type.eq(subject.entity_type.as_str())
                    & ApprovalRequest::entity_id.eq(subject.entity_id)
                    & ApprovalRequest::status.is_in(["approved", "changes_requested", "rejected"]),
            )
            .order_by(ApprovalRequest::id.desc())
            .lock_for_update()
            .first()
            .await?;
        let Some(mut request) =
            latest.filter(|request| request.status == "approved" && request.invalidated_at.is_none())
        else {
            return Ok(None);
        };

        let now: Timestamp = laravel::now().into();
        update!(request {
            invalidated_at: Some(now),
        })
        .await?;
        record(request.id, None, actor_id, "invalidated", json!({})).await?;
        adapter.apply(&request, &Change::Invalidated).await?;

        Ok(Some(request))
    })
    .await
}

/// Delete every request on items that are being permanently deleted.
pub async fn delete_for_subjects(entity_type: &str, entity_ids: &[u64]) -> laravel::Result<()> {
    if entity_ids.is_empty() {
        return Ok(());
    }
    ApprovalRequest::query()
        .filter(ApprovalRequest::entity_type.eq(entity_type) & ApprovalRequest::entity_id.is_in(entity_ids))
        .delete()
        .await?;
    Ok(())
}

/// Append to a request's history. Adapters use it for what happens inside `apply`.
pub async fn record(
    approval_request_id: u64,
    approval_stage_id: Option<u64>,
    actor_id: Option<u64>,
    kind: &str,
    payload: Value,
) -> laravel::Result<()> {
    create!(ApprovalEvent {
        approval_request_id,
        approval_stage_id,
        actor_id,
        kind,
        payload,
    })
    .await?;
    Ok(())
}

pub(crate) fn require_adapter(entity_type: &str) -> laravel::Result<Arc<dyn ApprovalAdapter>> {
    adapter_for(entity_type).ok_or_else(|| laravel::abort_with(503, "Approvals are not available for this item."))
}

async fn lock_request(request_id: u64) -> laravel::Result<(Arc<dyn ApprovalAdapter>, ApprovalRequest)> {
    let found = ApprovalRequest::find(request_id).await?.or_abort(404)?;
    let subject = SubjectRef::new(found.entity_type, found.entity_id);
    let adapter = require_adapter(&subject.entity_type)?;
    adapter.lock(&subject).await?;

    let request = ApprovalRequest::query()
        .filter(ApprovalRequest::id.eq(request_id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)?;
    Ok((adapter, request))
}

/// The item, for someone who may send it for approval.
pub(crate) async fn authorize_submission(
    adapter: &dyn ApprovalAdapter,
    subject: &SubjectRef,
    actor: &User,
) -> laravel::Result<SubjectInfo> {
    let info = adapter.describe(subject).await?.or_abort(404)?;
    require_member(info.organization_id, actor).await?;
    laravel::abort_unless(adapter.can_view(actor, subject).await?, 404)?;
    laravel::abort_unless(adapter.can_submit(actor, subject).await?, 403)?;
    Ok(info)
}

async fn membership(organization_id: u64, user_id: u64) -> laravel::Result<Option<OrganizationMember>> {
    OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user_id),
    )
    .await
}

async fn require_member(organization_id: u64, user: &User) -> laravel::Result<OrganizationMember> {
    membership(organization_id, user.id).await?.or_abort(404)
}

/// Whether the person's account may answer or pass on reviews in the organization at all.
pub async fn account_may_review(user: &User, organization_id: u64) -> laravel::Result<bool> {
    Ok(membership(organization_id, user.id)
        .await?
        .is_some_and(|member| account_ineligibility(&member, user).is_none()))
}

fn refuse_past(due_at: Option<Timestamp>) -> laravel::Result<()> {
    if due_at.is_some_and(|due| due < laravel::now().into()) {
        invalid!(due_at => "The due date has already passed. Choose a later date.");
    }
    Ok(())
}

/// Returns whether the actor is an administrator of the item.
async fn require_manager(
    adapter: &dyn ApprovalAdapter,
    request: &ApprovalRequest,
    actor: &User,
) -> laravel::Result<bool> {
    require_member(request.organization_id, actor).await?;
    let is_admin = adapter.administers_request(actor, request).await?;
    if !is_admin && request.requester_id != Some(actor.id) {
        // Someone who cannot see the item learns nothing about its requests...
        laravel::abort_unless(adapter.can_view_request(actor, request).await?, 404)?;
        return Err(laravel::abort(403));
    }
    Ok(is_admin)
}

fn require_pending(request: &ApprovalRequest) -> laravel::Result<()> {
    if request.status != "pending" {
        return Err(laravel::abort_with(409, "This approval request is already closed."));
    }
    Ok(())
}

/// Tells apart someone who lost a race on an earlier step from someone who was never asked.
async fn not_your_turn(request: &ApprovalRequest, actor: &User) -> laravel::Result<laravel::Error> {
    let passed: Vec<u64> = ApprovalStage::query()
        .filter(
            ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.lt(request.current_stage),
        )
        .pluck(ApprovalStage::id)
        .await?;
    let missed_a_step = ApprovalDecision::query()
        .filter(
            ApprovalDecision::approval_stage_id.is_in(passed)
                & ApprovalDecision::reviewer_id.eq(actor.id)
                & ApprovalDecision::decision.eq("pending"),
        )
        .exists()
        .await?;

    Ok(if missed_a_step {
        laravel::abort_with(409, "This step has already been completed.")
    } else {
        laravel::abort_with(403, "You are not a reviewer of the current step.")
    })
}

async fn validate_stages(
    adapter: &dyn ApprovalAdapter,
    subject: &SubjectRef,
    sender: &User,
    organization_id: u64,
    mut stages: Vec<StageSpec>,
) -> laravel::Result<Vec<StageSpec>> {
    if stages.is_empty() {
        invalid!(stages => "Add at least one approval step.");
    }

    for stage in &mut stages {
        let mut unique: Vec<Approver> = Vec::with_capacity(stage.approvers.len());
        for approver in stage.approvers.drain(..) {
            match unique.iter_mut().find(|seen| seen.user_id == approver.user_id) {
                Some(seen) if approver.picked_by == PickedBy::Flow => seen.picked_by = PickedBy::Flow,
                Some(_) => {}
                None => unique.push(approver),
            }
        }
        stage.approvers = unique;

        if stage.approvers.is_empty() {
            invalid!(reviewer_ids => "Select at least one reviewer.");
        }
        if stage.approvers.len() > MAX_REVIEWERS {
            invalid!(reviewer_ids => "Select at most 25 reviewers.");
        }
        if let Rule::Quorum(count) = stage.rule
            && !(1..=stage.approvers.len() as i32).contains(&count)
        {
            invalid!(quorum_count => "Required approvals must be between 1 and the number of reviewers.");
        }
        for approver in &stage.approvers {
            let target = Target::Item(subject, sender);
            if let Some(reason) = ineligibility(adapter, target, organization_id, approver.user_id).await? {
                invalid!(reviewer_ids => reason);
            }
        }
    }

    Ok(stages)
}

/// What someone is asked to review: an item its sender is about to submit, or an existing request.
#[derive(Clone, Copy)]
pub enum Target<'a> {
    Item(&'a SubjectRef, &'a User),
    Request(&'a ApprovalRequest),
}

/// Someone who can be picked as a reviewer, with no more than it takes to recognize them.
#[derive(Clone, Debug, Serialize)]
pub struct ReviewerOption {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
}

/// Up to `limit` members of the organization who may be asked to review, in name order, whose name
/// or email contains `term`. The rules are those `submit` and `change_approvers` apply. `exclude`
/// lists the ids, separated by commas, of people who are already picked or taken.
pub async fn eligible_reviewers(
    target: Target<'_>,
    organization_id: u64,
    term: &str,
    exclude: &str,
    limit: usize,
) -> laravel::Result<Vec<ReviewerOption>> {
    let entity_type = match target {
        Target::Item(subject, _) => &subject.entity_type,
        Target::Request(request) => &request.entity_type,
    };
    let adapter = require_adapter(entity_type)?;
    let term = term.trim().to_lowercase();
    let excluded: HashSet<u64> = exclude.split(',').filter_map(|id| id.trim().parse().ok()).collect();
    let mut accounts = reviewer_accounts(organization_id, None).await?;
    accounts.retain(|user| {
        !excluded.contains(&user.id)
            && (user.name.to_lowercase().contains(&term) || user.email.to_lowercase().contains(&term))
    });

    let mut eligible = Vec::new();
    for user in accounts {
        if eligible.len() == limit {
            break;
        }
        if target_refusal(adapter.as_ref(), target, &user).await?.is_none() {
            eligible.push(ReviewerOption {
                id: user.id,
                avatar_url: user.avatar_url(),
                name: user.name,
                email: user.email,
            });
        }
    }
    Ok(eligible)
}

/// The organization's members, or those of them named in `ids`, whose accounts may review at all,
/// in name order.
pub(crate) async fn reviewer_accounts(organization_id: u64, ids: Option<&[u64]>) -> laravel::Result<Vec<User>> {
    if ids.is_some_and(<[u64]>::is_empty) {
        return Ok(Vec::new());
    }
    let mut query = OrganizationMember::query().filter(OrganizationMember::organization_id.eq(organization_id));
    if let Some(ids) = ids {
        query = query.filter(OrganizationMember::user_id.is_in(ids));
    }
    let mut users: Vec<User> = query
        .with(OrganizationMember::user)
        .get()
        .await?
        .iter()
        .filter(|member| account_ineligibility(member, &member.user).is_none())
        .map(|member| User::clone(&member.user))
        .collect();
    users.sort_by_cached_key(|user| (user.name.to_lowercase(), user.id));
    Ok(users)
}

/// Why this account can review nothing in the organization, if it cannot.
fn account_ineligibility(member: &OrganizationMember, user: &User) -> Option<&'static str> {
    if member.role.is_guest() {
        return Some("External guests cannot be assigned as reviewers.");
    }
    if user.suspended_at.is_some() || user.is_agent() {
        return Some("Suspended and agent accounts cannot be assigned as reviewers.");
    }
    None
}

/// Why someone whose account may review cannot review this item, if they cannot.
pub(crate) async fn target_refusal(
    adapter: &dyn ApprovalAdapter,
    target: Target<'_>,
    user: &User,
) -> laravel::Result<Option<&'static str>> {
    let can_view = match target {
        Target::Item(subject, _) => adapter.can_view(user, subject).await?,
        Target::Request(request) => adapter.can_view_request(user, request).await?,
    };
    if !can_view {
        return Ok(Some("All reviewers must have permission to view this item."));
    }
    adapter.reviewer_refusal(user, target).await
}

/// Why this person cannot review the item, if they cannot.
pub(crate) async fn ineligibility(
    adapter: &dyn ApprovalAdapter,
    target: Target<'_>,
    organization_id: u64,
    user_id: u64,
) -> laravel::Result<Option<&'static str>> {
    let Some(member) = membership(organization_id, user_id).await? else {
        return Ok(Some("All reviewers must belong to this organization."));
    };
    let Some(user) = User::find(user_id).await? else {
        return Ok(Some("One or more selected reviewers do not exist."));
    };
    if let Some(reason) = account_ineligibility(&member, &user) {
        return Ok(Some(reason));
    }
    target_refusal(adapter, target, &user).await
}

async fn supersede_open(subject: &SubjectRef) -> laravel::Result<Vec<u64>> {
    let open = ApprovalRequest::query()
        .filter(
            ApprovalRequest::entity_type.eq(subject.entity_type.as_str())
                & ApprovalRequest::entity_id.eq(subject.entity_id)
                & ApprovalRequest::status.eq("pending"),
        )
        .order_by(ApprovalRequest::id.asc())
        .lock_for_update()
        .get()
        .await?;

    let now: Timestamp = laravel::now().into();
    let mut superseded = Vec::new();
    for mut request in open {
        update!(request {
            status: "superseded",
            decided_at: Some(now),
        })
        .await?;
        superseded.push(request.id);
    }
    Ok(superseded)
}

async fn add_reviewer(approval_stage_id: u64, approver: Approver) -> laravel::Result<ApprovalDecision> {
    create!(ApprovalDecision {
        approval_stage_id,
        reviewer_id: approver.user_id,
        decision: "pending",
        picked_by: approver.picked_by.as_str(),
    })
    .await
}

async fn stage_decisions(stage_id: u64) -> laravel::Result<Vec<ApprovalDecision>> {
    ApprovalDecision::query()
        .filter(ApprovalDecision::approval_stage_id.eq(stage_id))
        .order_by(ApprovalDecision::id.asc())
        .get()
        .await
}

fn counts(row: &ApprovalDecision) -> bool {
    !matches!(row.decision.as_str(), "removed" | "handed_over")
}

fn user_ids(approvers: &[Approver]) -> Vec<u64> {
    approvers.iter().map(|approver| approver.user_id).collect()
}

fn non_blank(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

fn stage_result(stage: &ApprovalStage, rows: &[ApprovalDecision]) -> Option<Verdict> {
    let rows: Vec<&ApprovalDecision> = rows.iter().filter(|row| counts(row)).collect();
    let answered = |verdict: Verdict| rows.iter().filter(|row| row.decision == verdict.as_str()).count();
    if answered(Verdict::Rejected) > 0 {
        return Some(Verdict::Rejected);
    }
    if answered(Verdict::ChangesRequested) > 0 {
        return Some(Verdict::ChangesRequested);
    }

    let approved = answered(Verdict::Approved);
    let required = match stage.rule_mode.as_str() {
        "any" => 1,
        "quorum" => stage.quorum_count.max(1) as usize,
        _ => rows.len().max(1),
    };
    (approved >= required).then_some(Verdict::Approved)
}

/// Close the current step when it has a result, then move to the next one or finish the request.
async fn settle(
    adapter: &Arc<dyn ApprovalAdapter>,
    request: &mut ApprovalRequest,
    stage: &mut ApprovalStage,
    forced: Option<Verdict>,
    actor_id: u64,
) -> laravel::Result<Progress> {
    let result = match forced {
        Some(verdict) => Some(verdict),
        None => stage_result(stage, &stage_decisions(stage.id).await?),
    };
    let Some(result) = result else {
        return Ok(Progress::Waiting);
    };

    let now: Timestamp = laravel::now().into();
    update!(stage {
        status: result.as_str(),
        decided_at: Some(now),
    })
    .await?;

    if result == Verdict::Approved {
        let next = ApprovalStage::query()
            .filter(
                ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.gt(stage.stage_order),
            )
            .order_by(ApprovalStage::stage_order.asc())
            .first()
            .await?;
        if let Some(next) = next {
            update!(request {
                current_stage: next.stage_order,
            })
            .await?;
            record(
                request.id,
                Some(next.id),
                Some(actor_id),
                "stage_advanced",
                json!({ "stage_order": next.stage_order }),
            )
            .await?;
            let reviewers = stage_decisions(next.id)
                .await?
                .iter()
                .filter(|row| row.decision == "pending")
                .map(|row| row.reviewer_id)
                .collect();
            return Ok(Progress::Advanced(reviewers));
        }
    }

    update!(request {
        status: result.as_str(),
        decided_at: Some(now),
    })
    .await?;
    record(
        request.id,
        None,
        Some(actor_id),
        "finished",
        json!({ "outcome": result }),
    )
    .await?;
    adapter.apply(request, &Change::Finished(result)).await?;
    announce_finished(request, result).await?;
    Ok(Progress::Finished(result))
}

pub(crate) async fn notify_after_commit(
    adapter: &Arc<dyn ApprovalAdapter>,
    request: &ApprovalRequest,
    notice: Notice,
) -> laravel::Result<()> {
    let adapter = Arc::clone(adapter);
    let request = request.clone();
    db::after_commit(move || async move {
        if let Err(error) = adapter.notify(&request, &notice).await {
            tracing::warn!(approval_request_id = request.id, %error, "Failed to send an approval notification");
        }
        Ok(())
    })
    .await
}

// A failing listener is logged, never reported as a failure of an operation that already committed...
async fn announce_requested(request: &ApprovalRequest) -> laravel::Result<()> {
    let event = ApprovalRequested {
        request_id: request.id,
        entity_type: request.entity_type.clone(),
        entity_id: request.entity_id,
        requester_id: request.requester_id.unwrap_or_default(),
    };
    db::after_commit(move || async move {
        let request_id = event.request_id;
        if let Err(error) = event.dispatch().await {
            tracing::warn!(approval_request_id = request_id, %error, "Failed to dispatch ApprovalRequested");
        }
        Ok(())
    })
    .await
}

async fn announce_finished(request: &ApprovalRequest, outcome: Verdict) -> laravel::Result<()> {
    let event = ApprovalFinished {
        request_id: request.id,
        entity_type: request.entity_type.clone(),
        entity_id: request.entity_id,
        outcome,
        revision: request.subject_revision.clone(),
        hash: request.subject_hash.clone(),
    };
    db::after_commit(move || async move {
        let request_id = event.request_id;
        if let Err(error) = event.dispatch().await {
            tracing::warn!(approval_request_id = request_id, %error, "Failed to dispatch ApprovalFinished");
        }
        Ok(())
    })
    .await
}
