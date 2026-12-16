use laravel::queue::{Queueable, job};

use crate::actions::sync::wizard::{self, Actor};

/// One bounded step; only IDs and an expected ordinal cross the job boundary.
#[derive(Clone, Debug, Queueable)]
pub struct AdvanceSyncWizard {
    pub organization_id: i64,
    pub actor_id: i64,
    pub wizard_id: i64,
    pub active_run_id: i64,
    pub index: i32,
}

#[job(tries = 1, timeout = 60.seconds())]
impl AdvanceSyncWizard {
    pub async fn handle(self) -> laravel::Result<()> {
        let actor = Actor {
            user: self.actor_id,
            org: self.organization_id,
        };
        Box::pin(wizard::step(actor, self.wizard_id, self.active_run_id, self.index)).await
    }
}
