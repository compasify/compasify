use compasify_core::models::User;
use compasify_core::services::file_storage::{self, UploadPolicy};
use laravel::db;
use laravel::http::{Created, UploadedFile};
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage::FileResponse;
use laravel::time::ToSpan;
use laravel::validation::invalid;
use serde_json::Value;

use crate::access::Access;
use crate::models::{ChatAttachment, ChatConversation, ChatMessage};
use crate::services::messages;

/// Opened in the browser. Anything else, SVG included, could run scripts here and is only saved.
const SHOWN_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAttachmentInput {
    #[validate(required, file)]
    pub file: UploadedFile,
}

#[laravel::query]
pub struct AttachmentQuery {
    pub download: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    Valid(input): Valid<StoreAttachmentInput>,
) -> laravel::Result<Created<Value>> {
    Access::posting(&user, &conversation).await?;
    let filename: String = input.file.client_name().chars().take(255).collect();
    let bytes = input.file.bytes().await?;
    let stored = match file_storage::store_validated_bytes(
        conversation.organization_id,
        &format!("chat/{}", conversation.id),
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
    let file = create!(ChatAttachment {
        conversation_id: conversation.id,
        message_id: None,
        uploader_id: Some(user.id),
        filename: &filename,
        storage_disk: &stored.storage_disk,
        storage_path: &stored.storage_path,
        mime_type: &stored.mime_type,
        size_bytes: stored.size_bytes,
    })
    .await?;
    Ok(Created(messages::attachment(&file)))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    file: ChatAttachment,
    Query(query): Query<AttachmentQuery>,
) -> laravel::Result<FileResponse> {
    let conversation = ChatConversation::find_or_fail(file.conversation_id).await?;
    Access::of(&user, &conversation).await?;
    let is_visible = match file.message_id {
        Some(id) => ChatMessage::find_or_fail(id).await?.deleted_at.is_none(),
        None => file.uploader_id == Some(user.id),
    };
    if !is_visible {
        return Err(laravel::abort(404));
    }
    let inline = query.download.is_none() && SHOWN_TYPES.contains(&file.mime_type.as_str());
    let name = (!inline).then_some(file.filename.as_str());
    file_storage::response_for_stored(&file.storage_disk, &file.storage_path, name).await
}

/// Removes files that were uploaded a day ago for a message that was never sent.
pub async fn prune_unsent() -> laravel::Result<()> {
    let before = laravel::now().timestamp() - 24.hours();
    let files = ChatAttachment::query()
        .filter(ChatAttachment::message_id.is_null() & ChatAttachment::created_at.lt(before))
        .limit(500)
        .get()
        .await?;
    for file in files {
        let id = file.id as i64;
        // Taken only if it still has no message, which may have been sent just now.
        let removed = db::query!("DELETE FROM chat_attachments WHERE id = {id} AND message_id IS NULL")
            .delete()
            .await?;
        if removed > 0
            && let Err(error) = file_storage::delete_stored(&file.storage_disk, &file.storage_path).await
        {
            tracing::warn!(attachment_id = file.id, %error, "Failed to delete an unsent chat file");
        }
    }
    Ok(())
}
