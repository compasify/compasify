use laravel::http::{Created, UploadedFile};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationMember, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreEditorImageInput {
    #[validate(required, image, max_kilobytes(5120))]
    pub image: UploadedFile,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreEditorImageInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let ext = input.image.extension().unwrap_or("png");
    let filename = format!("{}_{}.{ext}", org.id, laravel::str::random(16));
    let _path = input.image.store_as("editor-images", &filename).disk("local").await?;

    Ok(Created(json!({
        "url": format!("/uploads/editor-images/{filename}"),
        "filename": filename,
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
    if !storage::disk("local")?.exists(&path).await? {
        return Err(laravel::abort(404));
    }

    storage::disk("local")?.response(&path)
}
