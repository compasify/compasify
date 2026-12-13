use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response, UploadedFile};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{ActivityAction, Attachment, Issue, IssueActivity, IssuePolicy, User};
use crate::services::file_storage::{self, UploadPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAttachmentInput {
    #[validate(required, file)]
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
    let bytes = form.file.bytes().await?;
    let dir = format!("attachments/{}", issue.id);
    let attachment = db::transaction(async |_| {
        crate::actions::sync::snapshot::fence::issue_file(&issue).await?;
        let stored = match file_storage::store_validated_bytes(
            issue.organization_id,
            &dir,
            None,
            &filename,
            &bytes,
            UploadPolicy::Attachment,
        )
        .await?
        {
            Ok(stored) => stored,
            Err(rejection) => invalid!(file => rejection.message),
        };

        let attachment = create!(Attachment {
            issue_id: issue.id,
            uploader_id: user.id,
            filename: &filename,
            storage_disk: &stored.storage_disk,
            storage_path: &stored.storage_path,
            mime_type: &stored.mime_type,
            size_bytes: stored.size_bytes,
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
            "storage_disk": attachment.storage_disk,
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
) -> laravel::Result<Response> {
    if attachment.is_deleted() {
        return Err(laravel::abort(404));
    }
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::view, &issue).await?;

    let download_name = (q.download.as_deref() == Some("1")).then_some(attachment.filename.as_str());
    file_storage::imported::issue_response(&attachment, download_name).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    mut attachment: Attachment,
    request: Request,
) -> laravel::Result<Response> {
    if attachment.is_deleted() {
        return Err(laravel::abort(404));
    }
    let issue = Issue::find_or_fail(attachment.issue_id).await?;
    user.authorize(IssuePolicy::update, &issue).await?;

    let filename = attachment.filename.clone();
    let now = laravel::now();
    update!(attachment {
        deleted_at: Some(now),
        deleted_by: Some(user.id),
    })
    .await?;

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
        return Ok(Json(json!({ "deleted": true, "trashed": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}
