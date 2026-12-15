use laravel::queue::{Queueable, job};

/// The queue never receives credentials, source URLs, project payloads or user input.
#[derive(Clone, Debug, Queueable)]
pub struct ScanRedmine {
    pub connection_id: i64,
    pub generation: i64,
    pub app_epoch: i64,
}

#[job(tries = 1, timeout = 240.seconds())]
impl ScanRedmine {
    pub async fn handle(self) -> laravel::Result<()> {
        Box::pin(crate::actions::sync::redmine::execute_pinned(
            self.connection_id,
            self.generation,
            Some(self.app_epoch),
        ))
        .await
    }
}
