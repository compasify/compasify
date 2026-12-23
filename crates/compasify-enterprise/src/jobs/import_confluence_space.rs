use laravel::queue::{Queueable, job};

/// Continues one Confluence import; the batch row holds everything else, including who started it.
#[derive(Clone, Debug, Queueable)]
pub struct ImportConfluenceSpace {
    pub batch_id: u64,
}

#[job(tries = 1, timeout = 900.seconds())]
impl ImportConfluenceSpace {
    pub async fn handle(self) -> laravel::Result<()> {
        if let Err(err) = Box::pin(crate::bridges::confluence_import::run(self.batch_id)).await {
            tracing::warn!(batch_id = self.batch_id, error = %err, "Confluence import stopped");
        }
        Ok(())
    }
}
