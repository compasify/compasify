use laravel::queue::{Queueable, job};

use crate::models::MailIngestConfig;
use crate::services::enterprise_integrations::MailIngestService;

#[derive(Clone, Debug, Queueable)]
pub struct PollMailIngestJob {
    pub mail_ingest_config_id: u64,
    pub max_messages: usize,
}

#[job(tries = 1, timeout = 120.seconds())]
impl PollMailIngestJob {
    pub async fn handle(self) -> laravel::Result<()> {
        let Some(mut cfg) = MailIngestConfig::find(self.mail_ingest_config_id).await? else {
            return Ok(());
        };
        if !cfg.is_active || !matches!(cfg.mode.as_str(), "imap" | "both") {
            return Ok(());
        }
        let max_msgs = if self.max_messages == 0 { 25 } else { self.max_messages };
        let _ = MailIngestService::poll_config(&mut cfg, max_msgs).await?;
        Ok(())
    }
}
