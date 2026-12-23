use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::models::{
    Attachment, AttachmentAnnotation, AttachmentVersion, Issue, IssuePolicy, IssueType, Project, ProjectPolicy, User,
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

fn default_mid() -> f64 {
    50.0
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
