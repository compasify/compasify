use laravel::queue::{Queueable, job};

use crate::services::page_ai;

#[derive(Clone, Debug, Queueable)]
pub struct IndexPageEmbeddingsJob {
    pub page_id: u64,
}

#[job(tries = 2, backoff = [10.seconds()], timeout = 120.seconds())]
impl IndexPageEmbeddingsJob {
    pub async fn handle(self) -> laravel::Result<()> {
        if let Err(err) = page_ai::index_page(self.page_id).await {
            tracing::warn!(
                page_id = self.page_id,
                error = %err,
                "Page embedding indexing job failed"
            );
        }
        Ok(())
    }
}
