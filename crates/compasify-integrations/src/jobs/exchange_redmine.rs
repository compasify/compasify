use laravel::queue::{Queueable, job};

/// Periodic redispatch never bypasses operation-level readback or mode fencing.
#[derive(Clone, Debug, Queueable)]
pub struct ExchangeRedmine {
    pub connection_id: i64,
    pub generation: i64,
}

#[job(tries = 1, timeout = 120.seconds())]
impl ExchangeRedmine {
    pub async fn handle(self) -> laravel::Result<()> {
        Box::pin(crate::actions::sync::exchange::execute(
            self.connection_id,
            self.generation,
        ))
        .await
    }
}
