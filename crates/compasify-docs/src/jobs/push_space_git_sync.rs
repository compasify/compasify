use laravel::queue::{Queueable, job};

use crate::services::docs_git_sync;

#[derive(Clone, Debug, Queueable)]
pub struct PushSpaceGitSyncJob {
    pub space_id: u64,
}

#[job(tries = 2, timeout = 120.seconds())]
impl PushSpaceGitSyncJob {
    pub async fn handle(self) -> laravel::Result<()> {
        if let Err(err) = docs_git_sync::run_auto_push_job(self.space_id).await {
            tracing::warn!(space_id = self.space_id, error = %err, "Space Git sync auto-push job failed");
            return Err(err);
        }
        Ok(())
    }
}
