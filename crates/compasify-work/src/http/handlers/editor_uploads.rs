use laravel::http::{Created, UploadedFile};
use laravel::prelude::*;
use laravel::storage::FileResponse;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationMember, User};
use crate::services::file_storage::{self, UploadPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreEditorImageInput {
    #[validate(required, file)]
    pub image: UploadedFile,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreEditorImageInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let client_name = input.image.client_name().to_owned();
    let bytes = input.image.bytes().await?;

    let validated = match file_storage::inspect_magic_bytes(&bytes, &client_name, UploadPolicy::EditorImage) {
        Ok(v) => v,
        Err(msg) => invalid!(image => msg),
    };

    let filename = format!("{}_{}.{}", org.id, laravel::str::random(16), validated.extension);
    let stored = match file_storage::store_validated_bytes(
        org.id,
        "editor-images",
        Some(&filename),
        &client_name,
        &bytes,
        UploadPolicy::EditorImage,
    )
    .await?
    {
        Ok(stored) => stored,
        Err(rejection) => invalid!(image => rejection.message),
    };

    Ok(Created(json!({
        "url": format!("/uploads/editor-images/{filename}"),
        "filename": filename,
        "mime_type": stored.mime_type,
        "size_bytes": stored.size_bytes,
        "storage_disk": stored.storage_disk,
    })))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(file): Params<String>,
) -> laravel::Result<FileResponse> {
    if file.is_empty()
        || file.contains('/')
        || file.contains('\\')
        || file.contains("..")
        || !file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    {
        return Err(laravel::abort(404));
    }

    let org_id: u64 = file.split('_').next().and_then(|s| s.parse().ok()).or_abort(404)?;

    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;
    if !is_member {
        return Err(laravel::abort(404));
    }

    let path = format!("editor-images/{file}");
    let settings = file_storage::resolve_settings().await?;
    let (active_name, active_disk) = file_storage::active_disk(&settings)?;
    if active_disk.exists(&path).await? {
        return active_disk.response(&path);
    }

    if active_name != "local" {
        let local = file_storage::disk_for_stored("local").await?;
        if local.exists(&path).await? {
            return local.response(&path);
        }
    }

    Err(laravel::abort(404))
}
