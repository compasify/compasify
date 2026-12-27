use std::collections::HashSet;

use compasify_approvals::engine::{self, Capacity, Submission};
use compasify_approvals::resolver::{self, Choices, Selection, Sent, preview_conflict};
use compasify_approvals::views::{self, ReviewerView, Timelines};
use compasify_approvals::{ApprovalRequest, Verdict};
use laravel::auth::Access;
use laravel::db;
use laravel::http::{Created, Response, StatusCode};
use laravel::inertia;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, ValidRequest, Validate, invalid};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::events::PageApprovalRequested;
use crate::http::handlers::page_versions::{normalize_version_name, normalize_version_note};
use crate::http::handlers::pages::{broadcast_metadata, wants_json};
use crate::models::{Page, PageApprovalStatus, PagePolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs_publishing::{self, PublishIntent};
use crate::services::{docs, docs_approvals, docs_governance};
use crate::support::provenance::{self, ActorType};

const NO_ACTIVE_REQUEST: &str = "There is no active approval request for this page.";

fn not_the_open_request() -> laravel::Error {
    laravel::abort_with(
        409,
        "This approval request is no longer open. Reload the page to see the current one.",
    )
}

/// How to publish the version once it is approved.
#[derive(Clone, Debug, Default, Deserialize, Validate)]
pub struct PublishInput {
    pub version_name: Option<String>,
    pub version_note: Option<String>,
    pub notify_watchers: Option<bool>,
}

impl PublishInput {
    fn into_intent(self) -> laravel::Result<PublishIntent> {
        Ok(PublishIntent {
            version_name: normalize_version_name(self.version_name)?,
            version_note: normalize_version_note(self.version_note)?,
            notify_watchers: self.notify_watchers.unwrap_or(true),
        })
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreApprovalInput {
    /// Reviewers picked without naming a step of the space's approval flow.
    #[serde(default)]
    pub reviewer_ids: Vec<u64>,
    /// Reviewers picked for steps of the flow, by step number.
    #[serde(default)]
    pub approver_choices: Choices,
    /// From the preview the sender saw; refused with 409 when the flow now finds other people.
    #[validate(max_length(64))]
    pub preview_token: Option<String>,
    pub due_at: Option<Timestamp>,
    #[validate(max_length(2000))]
    pub note: Option<String>,
    /// Publishes the sent version when it is approved, in a space that requires approval first.
    pub publish: Option<PublishInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DecideApprovalInput {
    #[validate(required, max_length(32))]
    pub decision: String,
    #[validate(max_length(2000))]
    pub comment: Option<String>,
    /// The request the reviewer is looking at; a different open request is refused.
    pub approval_id: Option<u64>,
    /// `true` settles the step as a space administrator in place of its reviewers; `false` answers
    /// as a reviewer and is refused otherwise. Left out, it follows whether you are a reviewer.
    #[serde(rename = "override")]
    pub override_stage: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangeApproversInput {
    pub add: Option<Vec<u64>>,
    pub remove: Option<Vec<u64>>,
    /// Defaults to the current step.
    pub stage_order: Option<i32>,
    /// A new due date, or `null` for none.
    pub due_at: Sometimes<Option<Timestamp>>,
    /// The request being looked at; a different open request is refused.
    pub approval_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct HandOverApprovalInput {
    /// The request being looked at; a different open request is refused.
    pub approval_id: u64,
    /// Who takes over.
    pub user_id: u64,
    /// Defaults to the current step.
    pub stage_order: Option<i32>,
    #[validate(max_length(2000))]
    pub comment: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CancelApprovalInput {
    /// The request being looked at; a different open request is refused.
    pub approval_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct VerifyPageInput {
    pub ttl_days: Option<i64>,
}

pub async fn reject_guest(user: &User, organization_id: u64, message: &str) -> laravel::Result<()> {
    let is_guest = PagePolicy::membership(user, organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    if is_guest {
        return Err(laravel::abort_with(403, message));
    }
    Ok(())
}

pub async fn approvals_payload(page: &Page, viewer: &User) -> laravel::Result<Value> {
    let history = approval_history_dtos(page, viewer).await?;
    let can_submit = !page.is_deleted()
        && !PagePolicy::membership(viewer, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        && PagePolicy::update(viewer, page).await? == Access::allow();
    Ok(json!({
        "approval_status": page.approval_status,
        "edited_after_approval": page.edited_after_approval,
        "active": active_item(&history),
        "history": history,
        "can_submit": can_submit,
    }))
}

pub async fn latest_approval_dto(page: &Page, viewer: &User) -> laravel::Result<Option<Value>> {
    Ok(active_item(&approval_history_dtos(page, viewer).await?))
}

/// The open request, else the latest one that was not withdrawn or replaced.
fn active_item(history: &[Value]) -> Option<Value> {
    let outcome = |item: &Value, outcomes: &[&str]| item["outcome"].as_str().is_some_and(|o| outcomes.contains(&o));
    history
        .iter()
        .find(|item| outcome(item, &["pending"]))
        .or_else(|| history.iter().find(|item| !outcome(item, &["cancelled", "superseded"])))
        .cloned()
}

/// The status in the page's own vocabulary; `outcome` says what really happened to the request.
fn page_status(request: &ApprovalRequest) -> PageApprovalStatus {
    match request.status.as_str() {
        "pending" => PageApprovalStatus::InReview,
        "approved" if request.invalidated_at.is_none() => PageApprovalStatus::Approved,
        "changes_requested" | "rejected" => PageApprovalStatus::ChangesRequested,
        _ => PageApprovalStatus::Draft,
    }
}

async fn approval_history_dtos(page: &Page, viewer: &User) -> laravel::Result<Vec<Value>> {
    let requests = ApprovalRequest::query()
        .filter(ApprovalRequest::entity_type.eq(docs_approvals::ENTITY_TYPE) & ApprovalRequest::entity_id.eq(page.id))
        .order_by(ApprovalRequest::id.desc())
        .limit(25)
        .get()
        .await?;
    if requests.is_empty() {
        return Ok(Vec::new());
    }

    let Timelines { mut by_request, people } = views::timelines(&requests).await?;
    let guest = PagePolicy::membership(viewer, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    let admin = PagePolicy::is_space_admin(viewer, page).await?;
    let may_decide = !guest && !viewer.is_agent() && viewer.suspended_at.is_none();
    let sender_excluded = docs_publishing::requires_approval(page).await?;
    let current_hash = docs_approvals::current_hash(page).await?;

    let mut items = Vec::with_capacity(requests.len());
    for request in &requests {
        let mut timeline = by_request.remove(&request.id).unwrap_or_default();
        let pending = request.status == "pending";
        let manages = pending && !guest && (admin || request.requester_id == Some(viewer.id));
        if manages {
            timeline.allow_changes(admin);
        }
        let may_review = may_decide && (!sender_excluded || request.requester_id != Some(viewer.id));
        let reviews = may_review && timeline.current_reviewer(viewer.id).is_some();
        let reviewers: Vec<&ReviewerView> = timeline
            .steps
            .iter()
            .flat_map(|step| &step.reviewers)
            .filter(|reviewer| reviewer.counts())
            .collect();

        let meta = &request.subject_meta;
        let edited_after_approval = meta["edited_after_approval"].as_bool().unwrap_or(false);
        let has_newer_changes = match docs_approvals::submitted_hash(request).await? {
            Some(hash) => hash != current_hash,
            None => edited_after_approval,
        };
        let hand_over_steps = if may_review {
            timeline.steps_to_hand_over(viewer.id)
        } else {
            Vec::new()
        };

        items.push(json!({
            "id": request.id,
            "page_id": request.entity_id,
            "space_id": meta["space_id"],
            "status": page_status(request),
            "outcome": request.status,
            "invalidated_at": request.invalidated_at,
            "requested_by_id": request.requester_id,
            "requested_by": request.requester_id.and_then(|id| people.get(&id)),
            "due_at": request.due_at,
            "content_version_at_request": meta["content_version"],
            "content_version_at_decision": meta["content_version_at_decision"],
            "edited_after_approval": edited_after_approval,
            "note": request.description,
            "decided_at": request.decided_at,
            "created_at": request.created_at,
            "reviewers": reviewers,
            "submitted_version_id": docs_approvals::submitted_version_id(request),
            "submitted_version_number": meta["version_number"],
            "has_newer_changes": has_newer_changes,
            "publish": docs_publishing::publish_dto(request),
            "steps": timeline.steps,
            "events": timeline.events,
            "can_decide": pending && reviews,
            "can_override": pending && may_decide && admin && !reviews,
            "can_cancel": manages,
            "can_change_approvers": manages,
            "hand_over_steps": hand_over_steps,
        }));
    }
    Ok(items)
}

/// The payload returned after a change, with the current request repeated as `approval`. Everyone else
/// with the page open is told to load the new state.
async fn changed_payload(page_id: u64, viewer: &User) -> laravel::Result<Value> {
    let page = Page::find_or_fail(page_id).await?;
    broadcast_metadata(&page, viewer, "approval").await;
    let mut payload = approvals_payload(&page, viewer).await?;
    if let Some(active) = payload.get("active").cloned() {
        payload["approval"] = active;
    }
    Ok(payload)
}

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    reject_guest(
        &user,
        page.organization_id,
        "External guests cannot view page approvals.",
    )
    .await?;
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(approvals_payload(&page, &user).await?).into_response())
}

pub async fn store_inner(
    user: &User,
    page: &Page,
    form: StoreApprovalInput,
    request: &Request,
) -> laravel::Result<Value> {
    store_with_optional_request(user, page, form, Some(request)).await
}

pub async fn store_from_automation(
    user: &User,
    page: &Page,
    reviewer_ids: Vec<u64>,
    due_at: Option<Timestamp>,
    note: Option<String>,
) -> laravel::Result<Value> {
    store_with_optional_request(
        user,
        page,
        StoreApprovalInput {
            reviewer_ids,
            approver_choices: Choices::new(),
            preview_token: None,
            due_at,
            note,
            publish: None,
        },
        None,
    )
    .await
}

async fn audit(
    request: Option<&Request>,
    page: &Page,
    user: &User,
    action: &str,
    description: String,
    details: Value,
) -> laravel::Result<()> {
    if let Some(request) = request {
        AuditLogger::record_from_request(
            request,
            page.organization_id,
            user.id,
            "docs",
            action,
            Some("page"),
            Some(page.id),
            description,
            details,
        )
        .await?;
    } else {
        AuditLogger::record(
            page.organization_id,
            Some(user.id),
            "docs",
            action,
            Some("page"),
            Some(page.id),
            description,
            details,
            None,
        )
        .await?;
    }
    Ok(())
}

async fn store_with_optional_request(
    user: &User,
    page: &Page,
    form: StoreApprovalInput,
    request: Option<&Request>,
) -> laravel::Result<Value> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    reject_guest(
        user,
        page.organization_id,
        "External guests cannot request page approvals.",
    )
    .await?;
    user.authorize(PagePolicy::update, page).await?;

    let mut seen = HashSet::new();
    let reviewer_ids: Vec<u64> = form
        .reviewer_ids
        .into_iter()
        .filter(|id| *id > 0 && seen.insert(*id))
        .collect();
    let due_at = form.due_at;
    let intent = form.publish.map(PublishInput::into_intent).transpose()?;
    if intent.is_some() && !docs_publishing::requires_approval(page).await? {
        invalid!(publish => "This project does not require approval before publishing.");
    }
    let submission = Submission {
        subject: docs_approvals::subject(page.id),
        title: None,
        description: form.note.clone(),
        due_at,
        auto_transition_status_id: None,
        stages: Vec::new(),
    };
    let selection = Selection {
        reviewer_ids,
        choices: form.approver_choices,
        preview_token: form.preview_token,
    };

    // One transaction, so nobody can approve the request before it says that it publishes.
    let Sent {
        request: approval,
        reviewer_ids,
    } = Box::pin(db::transaction(async |_| {
        let sent = resolver::submit(user, submission.clone(), selection.clone()).await?;
        if let Some(intent) = &intent {
            docs_approvals::merge_meta(sent.request.id, json!({ "publish": intent })).await?;
        }
        Ok(sent)
    }))
    .await?;

    let updated_page = Page::find_or_fail(page.id).await?;
    let prov = provenance::current();
    let depth = laravel::context::get::<u8>("automation.depth")
        .unwrap_or(if prov.actor_type == ActorType::Automation { 1 } else { 0 });
    if let Err(err) = (PageApprovalRequested {
        page_id: updated_page.id,
        approval_id: approval.id,
        organization_id: updated_page.organization_id,
        space_id: updated_page.space_id.unwrap_or(0),
        project_id: docs_approvals::event_project_id(&updated_page).await,
        title: updated_page.title.clone(),
        slug: updated_page.slug.clone(),
        reviewer_ids: reviewer_ids.clone(),
        actor_id: user.id,
        actor_type: prov.actor_type,
        correlation_id: Some(prov.correlation_id),
        origin_rule_id: prov.origin_rule_id,
        automation_depth: depth,
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_id = updated_page.id, error = %err, "Failed to dispatch PageApprovalRequested event");
    }

    audit(
        request,
        &updated_page,
        user,
        "page.approval_requested",
        format!("Requested approval for page '{}'", updated_page.title),
        json!({
            "approval_id": approval.id,
            "reviewer_ids": reviewer_ids,
            "due_at": due_at,
        }),
    )
    .await?;

    changed_payload(updated_page.id, user).await
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StoreApprovalInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let payload = match store_inner(&user, &page, form, &request).await {
        Ok(payload) => payload,
        Err(error) => return preview_conflict(error),
    };
    if wants_json(&request) {
        return Ok(Created(payload).into_response());
    }
    inertia::flash("toast", "Approval request submitted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn decide_inner(
    user: &User,
    page: &Page,
    form: DecideApprovalInput,
    request: &Request,
) -> laravel::Result<Value> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, page).await?;
    reject_guest(
        user,
        page.organization_id,
        "External guests cannot decide page approvals.",
    )
    .await?;
    if user.is_agent() {
        return Err(laravel::abort_with(403, "Agent accounts cannot decide approvals."));
    }

    let verdict = match form.decision.trim().to_ascii_lowercase().as_str() {
        "approved" | "approve" => Verdict::Approved,
        "changes_requested" | "reject" => Verdict::ChangesRequested,
        _ => invalid!(decision => "Decision must be approved or changes_requested."),
    };

    let approval_id = match (docs_approvals::open_request(page.id).await?, form.approval_id) {
        (Some(open), None) => open.id,
        (Some(open), Some(seen)) if open.id == seen => open.id,
        (None, None) => invalid!(decision => NO_ACTIVE_REQUEST),
        _ => return Err(not_the_open_request()),
    };

    let comment = form
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|comment| !comment.is_empty());
    let capacity = match form.override_stage {
        Some(true) => Capacity::Administrator,
        Some(false) => Capacity::Reviewer,
        None => Capacity::Either,
    };
    let decided = engine::decide(approval_id, user, verdict, comment, capacity)
        .await
        .map_err(|error| {
            // Someone who answers as a reviewer but no longer is one is looking at a stale page.
            if capacity == Capacity::Reviewer && error.status() == StatusCode::FORBIDDEN {
                laravel::abort_with(
                    409,
                    "You are no longer a reviewer of this request. Reload the page to see it as it is now.",
                )
            } else {
                error
            }
        })?;
    let is_override = decided.decision.origin == "override";

    let updated_page = Page::find_or_fail(page.id).await?;
    audit(
        Some(request),
        &updated_page,
        user,
        "page.approval_decided",
        format!(
            "Recorded approval decision '{}' on page '{}'",
            verdict.as_str(),
            updated_page.title
        ),
        json!({
            "approval_id": approval_id,
            "decision": verdict,
            "resulting_status": updated_page.approval_status,
            "override": is_override,
            "comment": comment,
        }),
    )
    .await?;

    changed_payload(updated_page.id, user).await
}

pub async fn decide(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<DecideApprovalInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let payload = decide_inner(&user, &page, form, &request).await?;
    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    inertia::flash("toast", "Approval decision recorded.")?;
    Ok(Redirect::back().into_response())
}

/// The open request someone wants to withdraw or adjust, which is the one they name if they name
/// one. The engine decides whether they may.
async fn manageable_request(user: &User, page: &Page, seen: Option<u64>) -> laravel::Result<ApprovalRequest> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    reject_guest(
        user,
        page.organization_id,
        "External guests cannot manage page approvals.",
    )
    .await?;
    user.authorize(PagePolicy::view, page).await?;
    let Some(open) = docs_approvals::open_request(page.id).await? else {
        invalid!(approval => NO_ACTIVE_REQUEST);
    };
    if seen.is_some_and(|seen| seen != open.id) {
        return Err(not_the_open_request());
    }
    Ok(open)
}

pub async fn destroy_inner(
    user: &User,
    page: &Page,
    form: CancelApprovalInput,
    request: &Request,
) -> laravel::Result<Value> {
    let open = manageable_request(user, page, form.approval_id).await?;
    engine::cancel(open.id, user).await?;
    audit(
        Some(request),
        page,
        user,
        "page.approval_cancelled",
        format!("Cancelled the approval request for page '{}'", page.title),
        json!({ "approval_id": open.id }),
    )
    .await?;
    changed_payload(page.id, user).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<CancelApprovalInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let payload = destroy_inner(&user, &page, form, &request).await?;
    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    inertia::flash("toast", "Approval request cancelled.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update_inner(
    user: &User,
    page: &Page,
    form: ChangeApproversInput,
    request: &Request,
) -> laravel::Result<Value> {
    let open = manageable_request(user, page, form.approval_id).await?;
    let add = form.add.unwrap_or_default();
    let remove = form.remove.unwrap_or_default();
    let stage_order = form.stage_order.unwrap_or(open.current_stage);
    Box::pin(db::transaction(async |_| {
        if let Sometimes::Present(due_at) = form.due_at {
            engine::change_due(open.id, user, due_at).await?;
        }
        engine::change_approvers(open.id, user, stage_order, &add, &remove).await
    }))
    .await?;
    if !add.is_empty() || !remove.is_empty() {
        audit(
            Some(request),
            page,
            user,
            "page.approval_reviewers_changed",
            format!("Changed the reviewers of page '{}'", page.title),
            json!({ "approval_id": open.id, "added": add, "removed": remove }),
        )
        .await?;
    }
    if let Sometimes::Present(due_at) = form.due_at {
        audit(
            Some(request),
            page,
            user,
            "page.approval_due_changed",
            format!("Changed the due date of the approval for page '{}'", page.title),
            json!({ "approval_id": open.id, "due_at": due_at }),
        )
        .await?;
    }
    changed_payload(page.id, user).await
}

pub async fn hand_over_inner(
    user: &User,
    page: &Page,
    form: HandOverApprovalInput,
    request: &Request,
) -> laravel::Result<Value> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    reject_guest(
        user,
        page.organization_id,
        "External guests cannot decide page approvals.",
    )
    .await?;
    user.authorize(PagePolicy::view, page).await?;
    let open = docs_approvals::open_request(page.id)
        .await?
        .filter(|open| open.id == form.approval_id)
        .ok_or_else(not_the_open_request)?;
    let stage_order = form.stage_order.unwrap_or(open.current_stage);
    engine::hand_over(open.id, user, stage_order, form.user_id, form.comment.as_deref()).await?;
    audit(
        Some(request),
        page,
        user,
        "page.approval_handed_over",
        format!("Handed over a review of page '{}'", page.title),
        json!({ "approval_id": open.id, "to": form.user_id, "stage_order": stage_order }),
    )
    .await?;
    changed_payload(page.id, user).await
}

/// Pass your own unanswered review to someone else.
pub async fn hand_over(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<HandOverApprovalInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let payload = hand_over_inner(&user, &page, form, &request).await?;
    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    inertia::flash("toast", "Review handed over.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<ChangeApproversInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let payload = update_inner(&user, &page, form, &request).await?;
    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    inertia::flash("toast", "Reviewers updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn verify(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    input: ValidRequest<VerifyPageInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    reject_guest(&user, page.organization_id, "External guests cannot verify pages.").await?;
    user.authorize(PagePolicy::manage_access, &page).await?;
    let (form, request) = input.into_parts();

    let updated = docs_governance::verify_page(&user, &mut page, form.ttl_days, Some(&request)).await?;
    let project = updated.project().await?;

    if wants_json(&request) {
        return Ok(Json(docs::page_dto(&updated, &user, project.as_ref()).await?).into_response());
    }
    inertia::flash("toast", "Page marked as verified.")?;
    Ok(Redirect::back().into_response())
}

pub async fn unverify(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    reject_guest(&user, page.organization_id, "External guests cannot unverify pages.").await?;
    user.authorize(PagePolicy::manage_access, &page).await?;

    let updated = docs_governance::unverify_page(&user, &mut page, Some(&request)).await?;
    let project = updated.project().await?;

    if wants_json(&request) {
        return Ok(Json(docs::page_dto(&updated, &user, project.as_ref()).await?).into_response());
    }
    inertia::flash("toast", "Page verification removed.")?;
    Ok(Redirect::back().into_response())
}
