//! PMO approval requests: issues, attachments, change requests, phase gates and budgets. Page
//! approvals are handled by Docs, so a page request is not found here.

use compasify_approvals::engine::{self, Approver, Capacity, Rule, StageSpec, Submission};
use compasify_approvals::resolver::{self, Choices, Selection, preview_conflict};
use compasify_approvals::{SubjectRef, Verdict};
use laravel::db;
use laravel::http::{Created, Response, StatusCode};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{ApprovalDecision, ApprovalRequest, ApprovalStage, IssuePolicy, Status, User};
use crate::support::approval_access::{self, ENTITY_TYPES};
use crate::support::approval_adapter::{self, Item};

const LIST_LIMIT: usize = 100;

#[laravel::input]
pub struct StageSpecInput {
    pub name: String,
    #[serde(default = "default_all")]
    pub rule_mode: String, // all | any | quorum
    #[serde(default = "default_one")]
    pub quorum_count: i32,
    pub reviewer_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreApprovalRequestInput {
    pub project_id: Option<u64>,
    #[validate(required, max_length(32))]
    pub entity_type: String, // issue | attachment | change_request | phase_gate | budget
    pub entity_id: u64,
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(max_length(2000))]
    pub description: Option<String>,
    pub auto_transition_status_id: Option<u64>,
    pub due_at: Option<Timestamp>,
    /// Steps the sender adds. The steps of the project's approval flow follow them.
    #[serde(default)]
    pub stages: Vec<StageSpecInput>,
    /// Reviewers picked for steps of the flow, by step number.
    #[serde(default)]
    pub approver_choices: Choices,
    /// From the preview the sender saw; refused with 409 when the flow now finds other people.
    #[validate(max_length(64))]
    pub preview_token: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DecideApprovalStageInput {
    #[validate(required, max_length(32))]
    pub decision: String, // approved | changes_requested | rejected
    #[validate(max_length(2000))]
    pub comment: Option<String>,
    /// A project administrator settles the current step in place of its reviewers.
    #[serde(default, rename = "override")]
    pub override_stage: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangeApprovalReviewersInput {
    pub add: Option<Vec<u64>>,
    pub remove: Option<Vec<u64>>,
    /// Defaults to the current step.
    pub stage_order: Option<i32>,
    /// A new due date, or `null` for none.
    pub due_at: Sometimes<Option<Timestamp>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct HandOverApprovalInput {
    /// Who takes over.
    pub user_id: u64,
    /// Defaults to the current step.
    pub stage_order: Option<i32>,
    #[validate(max_length(2000))]
    pub comment: Option<String>,
}

fn default_all() -> String {
    "all".to_owned()
}

fn default_one() -> i32 {
    1
}

/// Unified Approvals Inbox (multi-stage approvals across issues, proofing, change requests, phase gates, budgets).
pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let requests = approval_access::visible_requests(&user, org.id, None, false, LIST_LIMIT).await?;
    let approvals = approval_access::list_items(&requests).await?;
    Ok(Json(json!({ "approvals": approvals })))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreApprovalRequestInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if !ENTITY_TYPES.contains(&input.entity_type.as_str()) {
        return Err(laravel::abort_with(422, "Unsupported approval entity_type."));
    }
    let subject = SubjectRef::new(input.entity_type.as_str(), input.entity_id);

    let item = Item::find(&subject)
        .await?
        .filter(|item| item.organization_id() == org.id)
        .or_abort(404)?;
    laravel::abort_unless(item.can_view(&user).await?, 404)?;
    laravel::abort_unless(item.can_submit(&user).await?, 403)?;
    if input.project_id.is_some_and(|id| id != item.project_id()) {
        invalid!(project_id => "The project does not match the item being approved.");
    }

    // Only an issue changes status after approval; other items have always ignored the field.
    let auto_transition_status_id = match (&item, input.auto_transition_status_id) {
        (Item::Issue(issue), Some(status_id)) if subject.entity_type == "issue" => {
            let status = Status::find_or_fail(status_id).await?;
            laravel::abort_unless(status.organization_id == org.id, 422)?;
            user.authorize(IssuePolicy::transition, issue.as_ref()).await?;
            Some(status_id)
        }
        _ => None,
    };

    let stages = input
        .stages
        .into_iter()
        .map(|stage| StageSpec {
            name: stage.name,
            rule: match stage.rule_mode.as_str() {
                "any" => Rule::Any,
                "quorum" => Rule::Quorum(stage.quorum_count.max(1)),
                _ => Rule::All,
            },
            approvers: stage.reviewer_ids.into_iter().map(Approver::chosen).collect(),
            required_by_flow: false,
        })
        .collect();
    let sent = resolver::submit(
        &user,
        Submission {
            subject,
            title: Some(input.title),
            description: input.description,
            due_at: input.due_at,
            auto_transition_status_id,
            stages,
        },
        Selection {
            reviewer_ids: Vec::new(),
            choices: input.approver_choices,
            preview_token: input.preview_token,
        },
    )
    .await;
    let request = match sent {
        Ok(sent) => sent.request,
        Err(error) => return preview_conflict(error),
    };

    let stages = approval_access::stages_json(request.id).await?;
    Ok(Created(json!({
        "approval": request,
        "stages": stages,
    }))
    .into_response())
}

/// The request, if it is a PMO request of the user's active organization.
pub(crate) async fn pmo_request(user: &mut User, request: ApprovalRequest) -> laravel::Result<ApprovalRequest> {
    let org = ensure_user_has_organization(user).await?;
    laravel::abort_unless(
        request.organization_id == org.id && ENTITY_TYPES.contains(&request.entity_type.as_str()),
        404,
    )?;
    Ok(request)
}

/// Records a decision on the current step. The last approval moves a linked issue to
/// `auto_transition_status_id` through its workflow, and decides a linked phase gate.
pub async fn decide(
    Authenticated(mut user): Authenticated<User>,
    request: ApprovalRequest,
    Valid(input): Valid<DecideApprovalStageInput>,
) -> laravel::Result<Json<Value>> {
    let request = pmo_request(&mut user, request).await?;
    let verdict = match input.decision.as_str() {
        "approved" => Verdict::Approved,
        "changes_requested" => Verdict::ChangesRequested,
        "rejected" => Verdict::Rejected,
        _ => {
            return Err(laravel::abort_with(
                422,
                "Decision must be approved, changes_requested, or rejected.",
            ));
        }
    };

    let capacity = if input.override_stage {
        Capacity::Administrator
    } else {
        Capacity::Reviewer
    };
    let decided = match engine::decide(request.id, &user, verdict, input.comment.as_deref(), capacity).await {
        Ok(decided) => decided,
        Err(error) if error.status() == StatusCode::CONFLICT => {
            return Err(one_shot_conflict(request.id, &user, error).await?);
        }
        Err(error) => return Err(error),
    };

    let wanted_transition = decided.request.status == "approved"
        && decided.request.entity_type == "issue"
        && decided.request.auto_transition_status_id.is_some();
    let failed = wanted_transition && approval_adapter::auto_transition_failed(request.id).await?;

    Ok(Json(json!({
        "approval": decided.request,
        "stage": decided.stage,
        "decision": decided.decision,
        "auto_transitioned": wanted_transition && !failed,
        "auto_transition_failed": failed,
    })))
}

/// This route answers 422 where the shared module reports a conflict, and 403 to a reviewer whose
/// step has passed.
async fn one_shot_conflict(request_id: u64, user: &User, conflict: laravel::Error) -> laravel::Result<laravel::Error> {
    let request = ApprovalRequest::find_or_fail(request_id).await?;
    if request.status != "pending" {
        return Ok(laravel::abort_with(422, "Approval request is already finalized."));
    }
    let stage = ApprovalStage::first_where(
        ApprovalStage::approval_request_id.eq(request.id) & ApprovalStage::stage_order.eq(request.current_stage),
    )
    .await?
    .or_abort(404)?;
    let asked_now = ApprovalDecision::query()
        .filter(ApprovalDecision::approval_stage_id.eq(stage.id) & ApprovalDecision::reviewer_id.eq(user.id))
        .exists()
        .await?;
    Ok(if asked_now {
        laravel::abort_with(422, "Reviewer has already submitted a decision for this stage.")
    } else {
        laravel::abort_with(403, conflict.to_string())
    })
}

/// Withdraw an open request: its requester or a project administrator.
pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    request: ApprovalRequest,
) -> laravel::Result<Json<Value>> {
    let request = pmo_request(&mut user, request).await?;
    let cancelled = engine::cancel(request.id, &user).await?;
    let stages = approval_access::stages_json(cancelled.id).await?;
    Ok(Json(json!({ "approval": cancelled, "stages": stages })))
}

/// Change when the request is due, and add or remove reviewers of the current or a later step: the
/// requester or a project administrator.
pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    request: ApprovalRequest,
    Valid(input): Valid<ChangeApprovalReviewersInput>,
) -> laravel::Result<Json<Value>> {
    let request = pmo_request(&mut user, request).await?;
    let add = input.add.unwrap_or_default();
    let remove = input.remove.unwrap_or_default();
    let stage_order = input.stage_order.unwrap_or(request.current_stage);
    let changed = Box::pin(db::transaction(async |_| {
        if let Sometimes::Present(due_at) = input.due_at {
            engine::change_due(request.id, &user, due_at).await?;
        }
        engine::change_approvers(request.id, &user, stage_order, &add, &remove).await
    }))
    .await?;
    let stages = approval_access::stages_json(changed.id).await?;
    Ok(Json(json!({ "approval": changed, "stages": stages })))
}

/// Pass your own unanswered review to someone else.
pub async fn hand_over(
    Authenticated(mut user): Authenticated<User>,
    request: ApprovalRequest,
    Valid(input): Valid<HandOverApprovalInput>,
) -> laravel::Result<Json<Value>> {
    let request = pmo_request(&mut user, request).await?;
    let changed = engine::hand_over(
        request.id,
        &user,
        input.stage_order.unwrap_or(request.current_stage),
        input.user_id,
        input.comment.as_deref(),
    )
    .await?;
    let stages = approval_access::stages_json(changed.id).await?;
    Ok(Json(json!({ "approval": changed, "stages": stages })))
}
