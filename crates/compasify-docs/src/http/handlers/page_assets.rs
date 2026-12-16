use laravel::http::{Created, Response, UploadedFile};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::http::handlers::pages::{asset_dto, assets_for, wants_json};
use crate::models::{Page, PageAsset, PageAssetKind, PagePolicy, User};
use crate::services::file_storage::{self, UploadPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct StorePageAssetInput {
    #[validate(required, file)]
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
    let bytes = form.file.bytes().await?;
    let dir = format!("pages/{}", page.id);
    let asset = laravel::db::transaction(async |_| {
        crate::host::current().guard_page_snapshot_fence(&page).await?;
        let stored = match file_storage::store_validated_bytes(
            page.organization_id,
            &dir,
            None,
            &filename,
            &bytes,
            UploadPolicy::PageAsset,
        )
        .await?
        {
            Ok(stored) => stored,
            Err(rejection) => invalid!(file => rejection.message),
        };

        create!(PageAsset {
            organization_id: page.organization_id,
            page_id: page.id,
            uploader_id: user.id,
            filename: &filename,
            storage_disk: &stored.storage_disk,
            storage_path: &stored.storage_path,
            mime_type: &stored.mime_type,
            size_bytes: stored.size_bytes,
            kind: PageAssetKind::from_mime(&stored.mime_type),
            created_at: laravel::now(),
        })
        .await
    })
    .await?;

    if let Err(err) = (crate::jobs::ExtractPageAssetTextJob {
        page_asset_id: asset.id,
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_asset_id = asset.id, error = %err, "Failed to dispatch asset text extraction job");
    }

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
) -> laravel::Result<Response> {
    if page_asset.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let wants_download = matches!(query.download.as_deref(), Some("1" | "true"));
    let download_name =
        (wants_download || page_asset.kind == PageAssetKind::File || page_asset.mime_type.contains("svg"))
            .then_some(page_asset.filename.as_str());
    file_storage::imported::page_response(&page_asset, download_name).await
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
    laravel::db::transaction(async |_| {
        crate::host::current().guard_page_snapshot_fence(&page).await?;
        let disk = page_asset.storage_disk.clone();
        let path = page_asset.storage_path.clone();
        page_asset.delete().await?;
        let _ = file_storage::delete_stored(&disk, &path).await;
        Ok(())
    })
    .await?;

    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}
