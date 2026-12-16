use laravel::db;
use laravel::time::Timestamp;

pub use compasify_docs_export::asset_text::{
    ExtractionOutcome, MAX_EXTRACTED_CHARS, MAX_PDF_BYTES, MAX_PDF_PAGES, MAX_UNCOMPRESSED_BYTES, MAX_XML_DEPTH,
    MAX_XML_NODES, extract_text_for_bytes, is_supported_asset, truncate_chars,
};

use crate::models::{AssetExtractionStatus, PageAsset};
use crate::services::file_storage::{self, imported};

pub async fn extract_and_store_for_asset(asset: &PageAsset) -> laravel::Result<AssetExtractionStatus> {
    if !is_supported_asset(&asset.filename, &asset.mime_type) {
        upsert_search_text(asset, "", AssetExtractionStatus::Unsupported, None).await?;
        return Ok(AssetExtractionStatus::Unsupported);
    }

    if asset.size_bytes < 0 || asset.size_bytes as usize > MAX_PDF_BYTES {
        let msg = format!("Asset exceeds maximum extraction size of {MAX_PDF_BYTES} bytes.");
        upsert_search_text(asset, "", AssetExtractionStatus::Failed, Some(&msg)).await?;
        return Ok(AssetExtractionStatus::Failed);
    }

    let bytes_result: laravel::Result<Vec<u8>> = if asset.storage_disk == imported::DISK {
        imported::page_bytes(asset).await
    } else {
        let disk = file_storage::disk_for_stored(&asset.storage_disk).await?;
        disk.get_with_limit(&asset.storage_path, MAX_PDF_BYTES as u64)
            .await
            .map(|b| b.to_vec())
    };

    let bytes = match bytes_result {
        Ok(b) => b,
        Err(err) => {
            let msg = format!("Failed to read asset bytes: {err}");
            upsert_search_text(asset, "", AssetExtractionStatus::Failed, Some(&msg)).await?;
            return Ok(AssetExtractionStatus::Failed);
        }
    };

    let outcome = extract_text_for_bytes(&asset.filename, &asset.mime_type, bytes).await;
    match outcome {
        ExtractionOutcome::Completed(text) => {
            upsert_search_text(asset, &text, AssetExtractionStatus::Completed, None).await?;
            Ok(AssetExtractionStatus::Completed)
        }
        ExtractionOutcome::Unsupported => {
            upsert_search_text(asset, "", AssetExtractionStatus::Unsupported, None).await?;
            Ok(AssetExtractionStatus::Unsupported)
        }
        ExtractionOutcome::Failed(err) => {
            upsert_search_text(asset, "", AssetExtractionStatus::Failed, Some(&err)).await?;
            Ok(AssetExtractionStatus::Failed)
        }
    }
}

pub async fn extract_and_store_by_asset_id(page_asset_id: u64) -> laravel::Result<Option<AssetExtractionStatus>> {
    let Some(asset) = PageAsset::find(page_asset_id).await? else {
        return Ok(None);
    };
    let status = extract_and_store_for_asset(&asset).await?;
    Ok(Some(status))
}

async fn upsert_search_text(
    asset: &PageAsset,
    extracted_text: &str,
    status: AssetExtractionStatus,
    error_message: Option<&str>,
) -> laravel::Result<()> {
    let oid = asset.organization_id as i64;
    let pid = asset.page_id as i64;
    let aid = asset.id as i64;
    let status_str = status.as_str();
    let now: Timestamp = laravel::now().into();
    let extracted_at = (status == AssetExtractionStatus::Completed).then_some(now);
    let err_trimmed = error_message.map(|m| truncate_chars(m, 2000));
    let err_opt = err_trimmed.as_deref();

    db::query!(
        "INSERT INTO page_asset_search_texts
            (organization_id, page_id, page_asset_id, extracted_text, extraction_status, error_message, extracted_at, created_at, updated_at)
         VALUES ({oid}, {pid}, {aid}, {extracted_text}, {status_str}, {err_opt}::text, {extracted_at}::timestamptz, {now}, {now})
         ON CONFLICT (page_asset_id) DO UPDATE SET
            organization_id = EXCLUDED.organization_id,
            page_id = EXCLUDED.page_id,
            extracted_text = EXCLUDED.extracted_text,
            extraction_status = EXCLUDED.extraction_status,
            error_message = EXCLUDED.error_message,
            extracted_at = EXCLUDED.extracted_at,
            updated_at = EXCLUDED.updated_at"
    )
    .insert()
    .await?;

    Ok(())
}
