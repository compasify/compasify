use laravel::queue::{Queueable, job};

use crate::actions::directory::sync::run_directory_sync;
use crate::models::DirectoryConfig;

#[derive(Clone, Debug, Queueable)]
pub struct SyncDirectoryJob {
    pub directory_config_id: u64,
    pub trigger_mode: String,
}

#[job(tries = 1, timeout = 120.seconds())]
impl SyncDirectoryJob {
    pub async fn handle(self) -> laravel::Result<()> {
        let Some(mut config) = DirectoryConfig::find(self.directory_config_id).await? else {
            return Ok(());
        };
        if !config.is_active {
            return Ok(());
        }

        let mode = if self.trigger_mode.trim().is_empty() {
            "scheduled"
        } else {
            self.trigger_mode.as_str()
        };
        let _ = run_directory_sync(&mut config, mode).await?;
        Ok(())
    }
}
