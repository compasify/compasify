use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    ApprovalDecision, ApprovalRequest, ApprovalStage, Attachment, AttachmentAnnotation, AttachmentVersion, Issue,
    IssuePolicy, IssueType, OrganizationMember, Project, ProjectPolicy, Status, User,
};
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAttachmentVersionInput {
    #[validate(required, max_length(255))]
    pub filename: String,
    #[validate(required, max_length(128))]
    pub mime_type: String,
    #[validate(required, max_length(500))]
    pub storage_path: String,
    #[serde(default)]
    pub size_bytes: i64,
    #[validate(max_length(1000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAnnotationInput {
    pub version_number: Option<i32>,
    pub parent_annotation_id: Option<u64>,
    #[serde(default = "default_mid")]
    pub x_pct: f64,
    #[serde(default = "default_mid")]
    pub y_pct: f64,
    pub page_number: Option<i32>,
    pub timestamp_ms: Option<i64>,
    #[validate(required, max_length(4000))]
    pub body: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PinToSubtaskInput {
    #[validate(max_length(255))]
    pub summary: Option<String>,
    pub assignee_id: Option<u64>,
}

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
    pub stages: Vec<StageSpecInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DecideApprovalStageInput {
    #[validate(required, max_length(32))]
    pub decision: String, // approved | changes_requested | rejected
    #[validate(max_length(2000))]
    pub comment: Option<String>,
}

fn default_mid() -> f64 {
    50.0
}

fn default_all() -> String {
    "all".to_owned()
}

fn default_one() -> i32 {
    1
}

/// Visual Proofing Workspace data for an attachment (versions + `(x, y, page, timestamp)` annotations).
pub async fn show_proofing(
    Authenticated(user): Authenticated<User>,
    attachment: Attachment,
) -> laravel::Result<Json<Value>> {
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::view, &issue).await?;

    let versions = AttachmentVersion::query()
        .filter(AttachmentVersion::attachment_id.eq(attachment.id))
        .order_by(AttachmentVersion::version_number.asc())
        .get()
        .await?;

    let annotations = AttachmentAnnotation::query()
        .filter(AttachmentAnnotation::attachment_id.eq(attachment.id))
        .order_by(AttachmentAnnotation::id.asc())
        .get()
        .await?;

    Ok(Json(json!({
        "attachment": {
            "id": attachment.id,
            "issue_id": attachment.issue_id,
            "filename": attachment.filename,
            "mime_type": attachment.mime_type,
            "url": format!("/attachments/{}", attachment.id),
        },
        "versions": versions,
        "annotations": annotations,
    })))
}

pub async fn store_version(
    Authenticated(user): Authenticated<User>,
    attachment: Attachment,
    Valid(input): Valid<StoreAttachmentVersionInput>,
) -> laravel::Result<Created<Value>> {
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::update, &issue).await?;

    let clean_path = input.storage_path.trim();
    if clean_path.contains("..")
        || clean_path.starts_with('/')
        || clean_path.starts_with('\\')
        || !clean_path.starts_with("attachments/")
    {
        return Err(laravel::abort_with(422, "Invalid attachment storage path."));
    }

    let latest = AttachmentVersion::query()
        .filter(AttachmentVersion::attachment_id.eq(attachment.id))
        .order_by(AttachmentVersion::version_number.desc())
        .first()
        .await?;
    let next_version = latest.map(|v| v.version_number + 1).unwrap_or(2);

    let version = create!(AttachmentVersion {
        attachment_id: attachment.id,
        version_number: next_version,
        storage_disk: &attachment.storage_disk,
        storage_path: input.storage_path.trim(),
        filename: input.filename.trim(),
        mime_type: input.mime_type.trim(),
        size_bytes: input.size_bytes.max(0),
        uploaded_by: Some(user.id),
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        created_at: laravel::now(),
    })
    .await?;

    Ok(Created(json!({ "version": version })))
}

pub async fn store_annotation(
    Authenticated(user): Authenticated<User>,
    attachment: Attachment,
    Valid(input): Valid<StoreAnnotationInput>,
) -> laravel::Result<Created<Value>> {
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::view, &issue).await?;

    let annotation = create!(AttachmentAnnotation {
        attachment_id: attachment.id,
        version_number: input.version_number.unwrap_or(1).max(1),
        author_id: Some(user.id),
        parent_annotation_id: input.parent_annotation_id,
        x_pct: input.x_pct.clamp(0.0, 100.0),
        y_pct: input.y_pct.clamp(0.0, 100.0),
        page_number: input.page_number,
        timestamp_ms: input.timestamp_ms,
        body: input.body.trim(),
        status: "open",
    })
    .await?;

    Ok(Created(json!({ "annotation": annotation })))
}

pub async fn resolve_annotation(
    Authenticated(user): Authenticated<User>,
    mut annotation: AttachmentAnnotation,
) -> laravel::Result<Json<Value>> {
    let attachment = Attachment::find_or_fail(annotation.attachment_id).await?;
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::update, &issue).await?;

    let now: Timestamp = laravel::now().into();
    update!(annotation {
        status: "resolved",
        resolved_by: Some(user.id),
        resolved_at: Some(now),
    })
    .await?;

    Ok(Json(json!({ "annotation": annotation })))
}

/// 1-click Pin-to-Subtask: converts a proofing pin annotation into a Sub-task Issue linked back to the pin!
pub async fn convert_annotation_to_subtask(
    Authenticated(user): Authenticated<User>,
    mut annotation: AttachmentAnnotation,
    Valid(input): Valid<PinToSubtaskInput>,
) -> laravel::Result<Created<Value>> {
    let attachment = Attachment::find_or_fail(annotation.attachment_id).await?;
    let parent_issue = Issue::find_or_fail(attachment.issue_id).await?;
    let project = Project::find_or_fail(parent_issue.project_id).await?;
    user.authorize(IssuePolicy::view, &parent_issue).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;

    if let Some(existing_id) = annotation.converted_issue_id
        && let Some(existing) = Issue::find(existing_id).await?
    {
        return Ok(Created(json!({ "issue": existing, "annotation": annotation })));
    }

    let subtask_type = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(true))
        .order_by(IssueType::id.asc())
        .first()
        .await?;
    let fallback_type = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .order_by(IssueType::id.asc())
        .first()
        .await?
        .or_abort(422)?;
    let issue_type_id = subtask_type.unwrap_or(fallback_type).id;

    let summary = input
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("[Proofing pin v{}] {}", annotation.version_number, annotation.body));

    let desc_text = format!(
        "Created from proofing pin #{} on {} (x={:.1}%, y={:.1}%{}): {}",
        annotation.id,
        attachment.filename,
        annotation.x_pct,
        annotation.y_pct,
        annotation
            .page_number
            .map(|p| format!(", page {p}"))
            .or_else(|| annotation.timestamp_ms.map(|ms| format!(", {ms}ms")))
            .unwrap_or_default(),
        annotation.body
    );

    let subtask = create_issue(CreateIssueParams {
        project,
        reporter: user,
        issue_type_id,
        status_id: None,
        priority_id: None,
        summary,
        description_json: Some(tiptap::plain_text_to_doc(&desc_text)),
        assignee_id: input.assignee_id,
        team_id: None,
        parent_id: Some(parent_issue.id),
        epic_id: parent_issue.epic_id,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    update!(annotation {
        converted_issue_id: Some(subtask.id),
    })
    .await?;

    Ok(Created(json!({
        "issue": subtask,
        "annotation": annotation,
    })))
}

/// Unified Approvals Inbox (multi-stage approvals across issues, proofing, change requests, phase gates, budgets).
pub async fn list_approvals(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let requests = ApprovalRequest::query()
        .filter(ApprovalRequest::organization_id.eq(org.id))
        .order_by(ApprovalRequest::id.desc())
        .limit(100)
        .get()
        .await?;

    let mut out = Vec::new();
    for r in requests {
        let stages = ApprovalStage::query()
            .filter(ApprovalStage::approval_request_id.eq(r.id))
            .order_by(ApprovalStage::stage_order.asc())
            .get()
            .await?;
        let mut stage_dtos = Vec::new();
        for s in stages {
            let decisions = ApprovalDecision::query()
                .filter(ApprovalDecision::approval_stage_id.eq(s.id))
                .order_by(ApprovalDecision::id.asc())
                .get()
                .await?;
            stage_dtos.push(json!({ "stage": s, "decisions": decisions }));
        }
        out.push(json!({ "request": r, "stages": stage_dtos }));
    }

    Ok(Json(json!({ "approvals": out })))
}

pub async fn store_approval(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreApprovalRequestInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(!input.stages.is_empty(), 422)?;
    let entity_type = match input.entity_type.as_str() {
        "issue" => "issue",
        "attachment" => "attachment",
        "change_request" => "change_request",
        "phase_gate" => "phase_gate",
        "budget" => "budget",
        _ => return Err(laravel::abort_with(422, "Unsupported approval entity_type.")),
    };

    // Enforce tenant ownership & permissions on target entity + optional auto-transition status + reviewers.
    if entity_type == "issue" || entity_type == "change_request" {
        let target_issue = Issue::find_or_fail(input.entity_id).await?;
        laravel::abort_unless(target_issue.organization_id == org.id, 404)?;
        user.authorize(IssuePolicy::update, &target_issue).await?;
    } else if let Some(pid) = input.project_id {
        let target_project = Project::find_or_fail(pid).await?;
        laravel::abort_unless(target_project.organization_id == org.id, 404)?;
        user.authorize(ProjectPolicy::edit_issues, &target_project).await?;
    }
    if let Some(status_id) = input.auto_transition_status_id {
        let status = Status::find_or_fail(status_id).await?;
        laravel::abort_unless(status.organization_id == org.id, 422)?;
    }
    for st in &input.stages {
        for &rid in &st.reviewer_ids {
            let is_member = OrganizationMember::first_where(
                OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(rid),
            )
            .await?
            .is_some();
            laravel::abort_unless(is_member, 422)?;
        }
    }

    let req = create!(ApprovalRequest {
        organization_id: org.id,
        project_id: input.project_id,
        entity_type,
        entity_id: input.entity_id,
        title: input.title.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        requester_id: Some(user.id),
        status: "pending",
        current_stage: 1,
        auto_transition_status_id: input.auto_transition_status_id,
    })
    .await?;

    let mut created_stages = Vec::new();
    for (idx, st) in input.stages.iter().enumerate() {
        let mode = match st.rule_mode.as_str() {
            "any" => "any",
            "quorum" => "quorum",
            _ => "all",
        };
        let stage = create!(ApprovalStage {
            approval_request_id: req.id,
            stage_order: (idx + 1) as i32,
            name: st.name.trim(),
            rule_mode: mode,
            quorum_count: st.quorum_count.max(1),
            status: "pending",
            created_at: laravel::now(),
        })
        .await?;

        let mut decisions = Vec::new();
        for &rid in &st.reviewer_ids {
            let dec = create!(ApprovalDecision {
                approval_stage_id: stage.id,
                reviewer_id: rid,
                decision: "pending",
                created_at: laravel::now(),
            })
            .await?;
            decisions.push(dec);
        }
        created_stages.push(json!({ "stage": stage, "decisions": decisions }));
    }

    Ok(Created(json!({
        "approval": req,
        "stages": created_stages,
    })))
}

/// Records a reviewer's decision on the current active stage.
/// Supports `all`, `any`, and `quorum` rules; advances sequential stages; and auto-transitions
/// the linked Issue to `auto_transition_status_id` upon final approval!
pub async fn decide_approval(
    Authenticated(mut user): Authenticated<User>,
    mut req: ApprovalRequest,
    Valid(input): Valid<DecideApprovalStageInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(req.organization_id == org.id, 404)?;
    if req.status != "pending" {
        return Err(laravel::abort_with(422, "Approval request is already finalized."));
    }

    let decision_str = match input.decision.as_str() {
        "approved" => "approved",
        "changes_requested" => "changes_requested",
        "rejected" => "rejected",
        _ => {
            return Err(laravel::abort_with(
                422,
                "Decision must be approved, changes_requested, or rejected.",
            ));
        }
    };

    let mut stage = ApprovalStage::first_where(
        ApprovalStage::approval_request_id.eq(req.id) & ApprovalStage::stage_order.eq(req.current_stage),
    )
    .await?
    .or_abort(404)?;

    let mut my_decision = ApprovalDecision::first_where(
        ApprovalDecision::approval_stage_id.eq(stage.id) & ApprovalDecision::reviewer_id.eq(user.id),
    )
    .await?
    .or_abort(403)?;
    if my_decision.decision != "pending" {
        return Err(laravel::abort_with(
            422,
            "Reviewer has already submitted a decision for this stage.",
        ));
    }

    let now: Timestamp = laravel::now().into();
    update!(my_decision {
        decision: decision_str,
        comment: input.comment.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        decided_at: Some(now),
    })
    .await?;

    let all_decisions = ApprovalDecision::query()
        .filter(ApprovalDecision::approval_stage_id.eq(stage.id))
        .get()
        .await?;
    let total = all_decisions.len() as i32;
    let approved_count = all_decisions.iter().filter(|d| d.decision == "approved").count() as i32;
    let rejected_any = all_decisions.iter().any(|d| d.decision == "rejected");
    let changes_any = all_decisions.iter().any(|d| d.decision == "changes_requested");

    let stage_result = if rejected_any {
        Some("rejected")
    } else if changes_any {
        Some("changes_requested")
    } else {
        match stage.rule_mode.as_str() {
            "any" if approved_count >= 1 => Some("approved"),
            "quorum" if approved_count >= stage.quorum_count => Some("approved"),
            "all" if approved_count >= total && total > 0 => Some("approved"),
            _ => None,
        }
    };

    let mut auto_transitioned = false;

    if let Some(res) = stage_result {
        update!(stage {
            status: res,
            decided_at: Some(now),
        })
        .await?;

        if res == "approved" {
            let next_stage = ApprovalStage::first_where(
                ApprovalStage::approval_request_id.eq(req.id) & ApprovalStage::stage_order.eq(req.current_stage + 1),
            )
            .await?;

            if let Some(next) = next_stage {
                update!(req {
                    current_stage: next.stage_order,
                })
                .await?;
            } else {
                update!(req {
                    status: "approved",
                    decided_at: Some(now),
                })
                .await?;

                // Auto-transition linked Issue if configured and strictly within the same organization!
                if req.entity_type == "issue"
                    && let Some(target_status_id) = req.auto_transition_status_id
                    && let Some(mut issue) = Issue::find(req.entity_id).await?
                    && issue.organization_id == org.id
                    && let Some(status) = Status::find(target_status_id).await?
                    && status.organization_id == org.id
                {
                    update!(issue {
                        status_id: target_status_id,
                    })
                    .await?;
                    auto_transitioned = true;
                }
            }
        } else {
            update!(req {
                status: res,
                decided_at: Some(now),
            })
            .await?;
        }
    }

    Ok(Json(json!({
        "approval": req,
        "stage": stage,
        "decision": my_decision,
        "auto_transitioned": auto_transitioned,
    })))
}
