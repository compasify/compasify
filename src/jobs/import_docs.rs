use laravel::queue::{Queueable, job};

use crate::services::docs_import;

#[derive(Clone, Debug, Queueable)]
pub struct ImportDocsJob {
    pub batch_id: u64,
    pub actor_id: u64,
}

#[job(tries = 1, timeout = 300.seconds())]
impl ImportDocsJob {
    pub async fn handle(self) -> laravel::Result<()> {
        if let Err(err) = docs_import::run_staged_batch_job(self.batch_id, self.actor_id).await {
            tracing::warn!(batch_id = self.batch_id, error = %err, "Docs import job failed");
        }
        Ok(())
    }
}
