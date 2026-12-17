pub use compasify_work_core::actions::sprints::cadence;
pub mod complete;
pub mod create;
pub mod reorder;
pub mod restore_issue;
pub mod start;

use laravel::db;
use laravel::prelude::*;

pub async fn lock_project(project_id: u64) -> laravel::Result<()> {
    let pid = project_id as i64;
    db::query!("SELECT id FROM projects WHERE id = {pid} FOR NO KEY UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
    Ok(())
}
