//! Intake and retries run this bounded, synchronous worker. No unaudited
//! background dispatch, no package execution, and no inherited admin grant.
use crate::actions::apps::packages;
use laravel::queue::{Queueable, job};

#[derive(Clone, Debug, Queueable)]
pub struct ScanPackage {
    pub actor: i64,
    pub app: String,
    pub version: String,
    pub digest: String,
}
#[job(tries=1,timeout=30.seconds())]
impl ScanPackage {
    pub async fn handle(self) -> laravel::Result<()> {
        Box::pin(packages::scan(self)).await
    }
}
