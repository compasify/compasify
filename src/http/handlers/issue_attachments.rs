use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response, UploadedFile};
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{ActivityAction, Attachment, Issue, IssueActivity, IssuePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAttachmentInput {
    #[validate(required, file, max_kilobytes(16384))]
    pub file: UploadedFile,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreAttachmentInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let (form, request) = input.into_parts();

    let filename = form.file.client_name().to_owned();
    let mime_type = form
        .file
        .content_type()
        .map(str::to_owned)
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let size_bytes = form.file.size() as i64;
    let dir = format!("attachments/{}", issue.id);
    let storage_path = form.file.store(&dir).disk("local").await?;

    let attachment = db::transaction(async |_| {
        let attachment = create!(Attachment {
            issue_id: issue.id,
            uploader_id: user.id,
            filename: &filename,
            storage_disk: "local",
            storage_path: &storage_path,
            mime_type: &mime_type,
            size_bytes,
            created_at: laravel::now(),
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(user.id),
            action: ActivityAction::Attached,
            field_name: Some("attachment"),
            new_value: Some(json!(attachment.id)),
            new_display: Some(filename.clone()),
            created_at: laravel::now(),
        })
        .await?;

        Ok(attachment)
    })
    .await?;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: user.id,
        updated_fields: vec!["attachments".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "id": attachment.id,
            "filename": attachment.filename,
            "mime_type": attachment.mime_type,
            "size_bytes": attachment.size_bytes,
            "url": format!("/attachments/{}", attachment.id),
            "download_url": format!("/attachments/{}?download=1", attachment.id),
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

#[laravel::query]
pub struct AttachmentQuery {
    pub download: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    attachment: Attachment,
    Query(q): Query<AttachmentQuery>,
) -> laravel::Result<FileResponse> {
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::view, &issue).await?;

    let disk = storage::disk(&attachment.storage_disk)?;
    if q.download.as_deref() == Some("1") {
        Ok(disk.download(&attachment.storage_path)?.name(&attachment.filename))
    } else {
        disk.response(&attachment.storage_path)
    }
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    attachment: Attachment,
    request: Request,
) -> laravel::Result<Response> {
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::update, &issue).await?;

    let _ = storage::disk(&attachment.storage_disk)?
        .delete(&attachment.storage_path)
        .await;
    let filename = attachment.filename.clone();
    attachment.delete().await?;

    let _ = create!(IssueActivity {
        issue_id: issue.id,
        actor_id: Some(user.id),
        action: ActivityAction::Attached,
        field_name: Some("attachment"),
        old_display: Some(filename),
        created_at: laravel::now(),
    })
    .await;

    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key,
        actor_id: user.id,
        updated_fields: vec!["attachments".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}
