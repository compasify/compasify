use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::events::{PageApprovalRequested, PageApproved};
use crate::http::handlers::pages::wants_json;
use crate::models::{
    OrganizationMember, Page, PageApproval, PageApprovalReviewer, PageApprovalStatus, PagePolicy, PageSpace,
    ProjectPage, ReviewerDecision, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::{docs, docs_governance, docs_notifications};
use crate::support::provenance::{self, ActorType};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreApprovalInput {
    pub reviewer_ids: Vec<u64>,
    pub due_at: Option<Timestamp>,
    #[validate(max_length(2000))]
    pub note: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DecideApprovalInput {
    #[validate(required, max_length(32))]
    pub decision: String,
    #[validate(max_length(2000))]
    pub comment: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct VerifyPageInput {
    pub ttl_days: Option<i64>,
}

#[derive(db::FromRow)]
struct LockedApprovalRow {
    #[allow(dead_code)]
    id: i64,
    status: String,
    #[allow(dead_code)]
    requested_by_id: i64,
}

pub(crate) async fn reject_guest(user: &User, organization_id: u64, message: &str) -> laravel::Result<()> {
    let is_guest = PagePolicy::membership(user, organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    if is_guest {
        return Err(laravel::abort_with(403, message));
    }
    Ok(())
}

pub(crate) async fn approvals_payload(page: &Page) -> laravel::Result<Value> {
    let history = approval_history_dtos(page.id).await?;
    let active = history
        .iter()
        .find(|item| item.get("status").and_then(Value::as_str) == Some("in_review"))
        .cloned()
        .or_else(|| history.first().cloned());
    Ok(json!({
        "approval_status": page.approval_status,
        "edited_after_approval": page.edited_after_approval,
        "active": active,
        "history": history,
    }))
}

pub(crate) async fn latest_approval_dto(page: &Page) -> laravel::Result<Option<Value>> {
    let history = approval_history_dtos(page.id).await?;
    Ok(history
        .iter()
        .find(|item| item.get("status").and_then(Value::as_str) == Some("in_review"))
        .cloned()
        .or_else(|| history.into_iter().next()))
}

async fn approval_history_dtos(page_id: u64) -> laravel::Result<Vec<Value>> {
    let approvals = PageApproval::query()
        .filter(PageApproval::page_id.eq(page_id))
        .with(PageApproval::requester)
        .order_by(PageApproval::created_at.desc())
        .order_by(PageApproval::id.desc())
        .limit(25)
        .get()
        .await?;

    if approvals.is_empty() {
        return Ok(Vec::new());
    }

    let approval_ids: Vec<u64> = approvals.iter().map(|a| a.id).collect();
    let reviewers = PageApprovalReviewer::query()
        .filter(PageApprovalReviewer::page_approval_id.is_in(&approval_ids))
        .with(PageApprovalReviewer::user)
        .order_by(PageApprovalReviewer::id.asc())
        .get()
        .await?;

    let mut reviewers_by_approval: HashMap<u64, Vec<Value>> = HashMap::new();
    for r in reviewers {
        reviewers_by_approval
            .entry(r.page_approval_id)
            .or_default()
            .push(json!({
                "id": r.id,
                "user_id": r.user_id,
                "decision": r.decision,
                "comment": r.comment,
                "decided_at": r.decided_at,
                "user": r.user.to_summary(),
            }));
    }

    Ok(approvals
        .into_iter()
        .map(|a| {
            let revs = reviewers_by_approval.remove(&a.id).unwrap_or_default();
            json!({
                "id": a.id,
                "page_id": a.page_id,
                "status": a.status,
                "requested_by_id": a.requested_by_id,
                "requested_by": a.requester.to_summary(),
                "due_at": a.due_at,
                "content_version_at_request": a.content_version_at_request,
                "content_version_at_decision": a.content_version_at_decision,
                "edited_after_approval": a.edited_after_approval,
                "note": a.note,
                "decided_at": a.decided_at,
                "created_at": a.created_at,
                "reviewers": revs,
            })
        })
        .collect())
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
    Ok(Json(approvals_payload(&page).await?).into_response())
}

pub(crate) async fn store_inner(
    user: &User,
    page: &Page,
    form: StoreApprovalInput,
    request: &Request,
) -> laravel::Result<Value> {
    store_with_optional_request(user, page, form, Some(request)).await
}

pub(crate) async fn store_from_automation(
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
            due_at,
            note,
        },
        None,
    )
    .await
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
    if reviewer_ids.is_empty() {
        invalid!(reviewer_ids => "Select at least one reviewer.");
    }
    if reviewer_ids.len() > 25 {
        invalid!(reviewer_ids => "Select at most 25 reviewers.");
    }

    for &rid in &reviewer_ids {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(page.organization_id) & OrganizationMember::user_id.eq(rid),
        )
        .await?
        else {
            invalid!(reviewer_ids => "All reviewers must belong to this organization.");
        };
        if member.role.is_guest() {
            invalid!(reviewer_ids => "External guests cannot be assigned as page reviewers.");
        }
        let Some(reviewer) = User::find(rid).await? else {
            invalid!(reviewer_ids => "One or more selected reviewers do not exist.");
        };
        if reviewer.suspended_at.is_some() || PagePolicy::view(&reviewer, page).await? != Access::allow() {
            invalid!(reviewer_ids => "All reviewers must have permission to view this page.");
        }
    }

    let note = form
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let due_at = form.due_at;
    let org_id = page.organization_id;
    let page_id = page.id;
    let pid_i64 = page.id as i64;
    let content_version = page.content_version;
    let requester_id = user.id;
    let now: Timestamp = laravel::now().into();

    let approval = db::transaction(async |_| {
        db::query!(
            "UPDATE page_approvals
             SET status = 'draft',
                 decided_at = COALESCE(decided_at, {now}),
                 updated_at = {now}
             WHERE page_id = {pid_i64} AND status = 'in_review'"
        )
        .update()
        .await?;

        let approval = create!(PageApproval {
            organization_id: org_id,
            page_id,
            status: PageApprovalStatus::InReview,
            requested_by_id: requester_id,
            due_at,
            content_version_at_request: content_version,
            edited_after_approval: false,
            note: note.as_deref(),
        })
        .await?;

        for &rid in &reviewer_ids {
            create!(PageApprovalReviewer {
                page_approval_id: approval.id,
                user_id: rid,
                decision: ReviewerDecision::Pending,
            })
            .await?;
        }

        db::query!(
            "UPDATE pages
             SET approval_status = 'in_review',
                 edited_after_approval = FALSE,
                 updated_at = {now}
             WHERE id = {pid_i64}"
        )
        .update()
        .await?;

        Ok(approval)
    })
    .await?;

    let updated_page = Page::find_or_fail(page_id).await?;
    docs_notifications::dispatch_page_approval_requested(&updated_page, user, &reviewer_ids, note.as_deref()).await?;

    let project_id = if let Ok(Some(pp)) = ProjectPage::first_where(ProjectPage::page_id.eq(updated_page.id)).await {
        Some(pp.project_id)
    } else if let Some(space_id) = updated_page.space_id {
        PageSpace::find(space_id)
            .await
            .ok()
            .flatten()
            .and_then(|s| s.project_id)
    } else {
        None
    };
    let prov = provenance::current();
    let depth = laravel::context::get::<u8>("automation.depth")
        .unwrap_or(if prov.actor_type == ActorType::Automation { 1 } else { 0 });
    if let Err(err) = (PageApprovalRequested {
        page_id: updated_page.id,
        approval_id: approval.id,
        organization_id: updated_page.organization_id,
        space_id: updated_page.space_id.unwrap_or(0),
        project_id,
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

    if let Some(req) = request {
        AuditLogger::record_from_request(
            req,
            org_id,
            user.id,
            "docs",
            "page.approval_requested",
            Some("page"),
            Some(page_id),
            format!("Requested approval for page '{}'", updated_page.title),
            json!({
                "approval_id": approval.id,
                "reviewer_ids": reviewer_ids,
                "due_at": due_at,
            }),
        )
        .await?;
    } else {
        AuditLogger::record(
            org_id,
            Some(user.id),
            "docs",
            "page.approval_requested",
            Some("page"),
            Some(page_id),
            format!("Requested approval for page '{}'", updated_page.title),
            json!({
                "approval_id": approval.id,
                "reviewer_ids": reviewer_ids,
                "due_at": due_at,
            }),
            None,
        )
        .await?;
    }

    let mut payload = approvals_payload(&updated_page).await?;
    if let Some(active) = payload.get("active").cloned() {
        payload["approval"] = active;
    }
    Ok(payload)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StoreApprovalInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let payload = store_inner(&user, &page, form, &request).await?;
    if wants_json(&request) {
        return Ok(Created(payload).into_response());
    }
    inertia::flash("toast", "Approval request submitted.")?;
    Ok(Redirect::back().into_response())
}

pub(crate) async fn decide_inner(
    user: &User,
    page: &Page,
    form: DecideApprovalInput,
    request: &Request,
) -> laravel::Result<Value> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, page).await?;

    let (reviewer_decision, target_status) = match form.decision.trim().to_ascii_lowercase().as_str() {
        "approved" | "approve" => (ReviewerDecision::Approved, PageApprovalStatus::Approved),
        "changes_requested" | "reject" => (ReviewerDecision::ChangesRequested, PageApprovalStatus::ChangesRequested),
        _ => invalid!(decision => "Decision must be approved or changes_requested."),
    };

    let Some(approval) = PageApproval::query()
        .filter(PageApproval::page_id.eq(page.id) & PageApproval::status.eq(PageApprovalStatus::InReview))
        .order_by(PageApproval::created_at.desc())
        .order_by(PageApproval::id.desc())
        .first()
        .await?
    else {
        invalid!(decision => "There is no active approval request for this page.");
    };

    let reviewers = PageApprovalReviewer::query()
        .filter(PageApprovalReviewer::page_approval_id.eq(approval.id))
        .get()
        .await?;

    let is_assigned_reviewer = reviewers.iter().any(|r| r.user_id == user.id);
    let is_space_admin = PagePolicy::is_space_admin(user, page).await?;
    if !is_assigned_reviewer && !is_space_admin {
        return Err(laravel::abort_with(
            403,
            "Only an assigned reviewer or space administrator can decide this approval.",
        ));
    }

    let comment = form
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let approval_id = approval.id;
    let approval_id_i64 = approval.id as i64;
    let page_id = page.id;
    let page_id_i64 = page.id as i64;
    let content_version = page.content_version;
    let now: Timestamp = laravel::now().into();
    let is_override = !is_assigned_reviewer && is_space_admin;

    let final_status = db::transaction(async |_| {
        let locked = db::query!(
            "SELECT id, status, requested_by_id
             FROM page_approvals
             WHERE id = {approval_id_i64}
             FOR UPDATE"
        )
        .select_as::<LockedApprovalRow>()
        .await?;
        let Some(locked_approval) = locked.into_iter().next() else {
            return Err(laravel::abort(404));
        };
        if locked_approval.status != PageApprovalStatus::InReview.as_str() {
            return Err(laravel::abort_with(
                409,
                "This approval request has already been decided.",
            ));
        }

        if is_assigned_reviewer {
            if let Some(mut mine) = PageApprovalReviewer::first_where(
                PageApprovalReviewer::page_approval_id.eq(approval_id) & PageApprovalReviewer::user_id.eq(user.id),
            )
            .await?
            {
                update!(mine {
                    decision: reviewer_decision,
                    comment: comment.as_deref(),
                    decided_at: Some(now),
                })
                .await?;
            }

            if reviewer_decision == ReviewerDecision::ChangesRequested {
                db::query!(
                    "UPDATE page_approvals
                     SET status = 'changes_requested',
                         content_version_at_decision = {content_version},
                         decided_at = {now},
                         updated_at = {now}
                     WHERE id = {approval_id_i64}"
                )
                .update()
                .await?;
                db::query!(
                    "UPDATE pages
                     SET approval_status = 'changes_requested',
                         updated_at = {now}
                     WHERE id = {page_id_i64}"
                )
                .update()
                .await?;
                Ok(PageApprovalStatus::ChangesRequested)
            } else {
                let latest_reviewers = PageApprovalReviewer::query()
                    .filter(PageApprovalReviewer::page_approval_id.eq(approval_id))
                    .get()
                    .await?;
                let all_approved = !latest_reviewers.is_empty()
                    && latest_reviewers
                        .iter()
                        .all(|r| r.decision == ReviewerDecision::Approved);

                if all_approved {
                    db::query!(
                        "UPDATE page_approvals
                         SET status = 'approved',
                             content_version_at_decision = {content_version},
                             edited_after_approval = FALSE,
                             decided_at = {now},
                             updated_at = {now}
                         WHERE id = {approval_id_i64}"
                    )
                    .update()
                    .await?;
                    db::query!(
                        "UPDATE pages
                         SET approval_status = 'approved',
                             edited_after_approval = FALSE,
                             updated_at = {now}
                         WHERE id = {page_id_i64}"
                    )
                    .update()
                    .await?;
                    Ok(PageApprovalStatus::Approved)
                } else {
                    Ok(PageApprovalStatus::InReview)
                }
            }
        } else {
            let decision_str = reviewer_decision.as_str();
            let status_str = target_status.as_str();
            let comment_ref = comment.as_deref();
            db::query!(
                "UPDATE page_approval_reviewers
                 SET decision = {decision_str},
                     comment = COALESCE(comment, {comment_ref}::text),
                     decided_at = {now},
                     updated_at = {now}
                 WHERE page_approval_id = {approval_id_i64} AND decision = 'pending'"
            )
            .update()
            .await?;

            db::query!(
                "UPDATE page_approvals
                 SET status = {status_str},
                     content_version_at_decision = {content_version},
                     edited_after_approval = FALSE,
                     decided_at = {now},
                     updated_at = {now}
                 WHERE id = {approval_id_i64}"
            )
            .update()
            .await?;

            let clear_edited = target_status == PageApprovalStatus::Approved;
            db::query!(
                "UPDATE pages
                 SET approval_status = {status_str},
                     edited_after_approval = CASE WHEN {clear_edited} THEN FALSE ELSE edited_after_approval END,
                     updated_at = {now}
                 WHERE id = {page_id_i64}"
            )
            .update()
            .await?;
            Ok(target_status)
        }
    })
    .await?;

    let updated_page = Page::find_or_fail(page_id).await?;
    let recipients = vec![approval.requested_by_id, updated_page.owned_by_id];
    docs_notifications::dispatch_page_approval_decided(
        &updated_page,
        user,
        &recipients,
        reviewer_decision.as_str(),
        comment.as_deref(),
    )
    .await?;

    if final_status == PageApprovalStatus::Approved {
        let project_id = if let Ok(Some(pp)) = ProjectPage::first_where(ProjectPage::page_id.eq(updated_page.id)).await
        {
            Some(pp.project_id)
        } else if let Some(space_id) = updated_page.space_id {
            PageSpace::find(space_id)
                .await
                .ok()
                .flatten()
                .and_then(|s| s.project_id)
        } else {
            None
        };
        let prov = provenance::current();
        let depth = laravel::context::get::<u8>("automation.depth")
            .unwrap_or(if prov.actor_type == ActorType::Automation { 1 } else { 0 });
        if let Err(err) = (PageApproved {
            page_id: updated_page.id,
            approval_id,
            organization_id: updated_page.organization_id,
            space_id: updated_page.space_id.unwrap_or(0),
            project_id,
            title: updated_page.title.clone(),
            slug: updated_page.slug.clone(),
            actor_id: user.id,
            actor_type: prov.actor_type,
            correlation_id: Some(prov.correlation_id),
            origin_rule_id: prov.origin_rule_id,
            automation_depth: depth,
        })
        .dispatch()
        .await
        {
            tracing::warn!(page_id = updated_page.id, error = %err, "Failed to dispatch PageApproved event");
        }
    }

    AuditLogger::record_from_request(
        request,
        updated_page.organization_id,
        user.id,
        "docs",
        "page.approval_decided",
        Some("page"),
        Some(page_id),
        format!(
            "Recorded approval decision '{}' on page '{}'",
            reviewer_decision.as_str(),
            updated_page.title
        ),
        json!({
            "approval_id": approval_id,
            "decision": reviewer_decision,
            "resulting_status": final_status,
            "override": is_override,
            "comment": comment,
        }),
    )
    .await?;

    let mut payload = approvals_payload(&updated_page).await?;
    if let Some(active) = payload.get("active").cloned() {
        payload["approval"] = active;
    }
    Ok(payload)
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
