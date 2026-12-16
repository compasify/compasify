use laravel::queue::{Queueable, job};

#[derive(Clone, Debug, Queueable)]
pub struct ApplyApps {
    pub policy_id: i64,
    pub revision: i64,
}

#[job(tries=1,timeout=120.seconds())]
impl ApplyApps {
    pub async fn handle(self) -> laravel::Result<()> {
        if Box::pin(crate::actions::apps::catalog::run_batch(self.policy_id, self.revision)).await? {
            self.dispatch().await?;
        }
        Ok(())
    }
}
