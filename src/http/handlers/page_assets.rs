use laravel::http::{Created, Response, UploadedFile};
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::http::handlers::pages::{asset_dto, assets_for, wants_json};
use crate::models::{Page, PageAsset, PageAssetKind, PagePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StorePageAssetInput {
    #[validate(required, file, max_kilobytes(16384))]
    pub file: UploadedFile,
}

#[laravel::query]
pub struct PageAssetQuery {
    pub download: Option<String>,
}

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "assets": assets_for(&page).await? })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StorePageAssetInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    let (form, request) = input.into_parts();

    let filename = form.file.client_name().to_owned();
    let mime_type = form
        .file
        .content_type()
        .map(str::to_owned)
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let size_bytes = form.file.size() as i64;
    let storage_path = form.file.store(format!("pages/{}", page.id)).disk("local").await?;

    let asset = create!(PageAsset {
        organization_id: page.organization_id,
        page_id: page.id,
        uploader_id: user.id,
        filename: &filename,
        storage_disk: "local",
        storage_path: &storage_path,
        mime_type: &mime_type,
        size_bytes,
        kind: PageAssetKind::from_mime(&mime_type),
        created_at: laravel::now(),
    })
    .await?;

    if wants_json(&request) {
        return Ok(Created(asset_dto(&asset)).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_asset: PageAsset,
    Query(query): Query<PageAssetQuery>,
) -> laravel::Result<FileResponse> {
    if page_asset.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let disk = storage::disk(&page_asset.storage_disk)?;
    let wants_download = matches!(query.download.as_deref(), Some("1" | "true"));
    // Only images and videos render inline; anything else (HTML, SVG scripts, archives) is forced to download.
    if wants_download || page_asset.kind == PageAssetKind::File || page_asset.mime_type.contains("svg") {
        Ok(disk.download(&page_asset.storage_path)?.name(&page_asset.filename))
    } else {
        disk.response(&page_asset.storage_path)
    }
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_asset: PageAsset,
    request: Request,
) -> laravel::Result<Response> {
    if page_asset.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let _ = storage::disk(&page_asset.storage_disk)?
        .delete(&page_asset.storage_path)
        .await;
    page_asset.delete().await?;

    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}
