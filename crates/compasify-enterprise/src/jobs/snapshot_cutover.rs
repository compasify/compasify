use laravel::queue::{Queueable, job};

/// Only an approved database operation ID crosses the queue boundary.
#[derive(Clone, Debug, Queueable)]
pub struct SnapshotCutover {
    pub operation_id: i64,
}

#[job(tries = 1, timeout = 600.seconds())]
impl SnapshotCutover {
    pub async fn handle(self) -> laravel::Result<()> {
        Box::pin(crate::actions::sync::snapshot::execute(self.operation_id)).await
    }
}
