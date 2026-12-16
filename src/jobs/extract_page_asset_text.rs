use laravel::queue::{Queueable, job};

use crate::services::docs_asset_text;

#[derive(Clone, Debug, Queueable)]
pub struct ExtractPageAssetTextJob {
    pub page_asset_id: u64,
}

#[job(tries = 2, backoff = [10.seconds()], timeout = 120.seconds())]
impl ExtractPageAssetTextJob {
    pub async fn handle(self) -> laravel::Result<()> {
        if let Err(err) = docs_asset_text::extract_and_store_by_asset_id(self.page_asset_id).await {
            tracing::warn!(
                page_asset_id = self.page_asset_id,
                error = %err,
                "Page asset text extraction job failed"
            );
        }
        Ok(())
    }
}
