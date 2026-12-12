use laravel::auth::policy;
use laravel::db;
use laravel::model::model;
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

use crate::models::{Project, User};

impl Project {
    // In a write transaction the shared lock prevents archival or deletion until commit.
    pub(crate) async fn lock_for_planning(&self) -> laravel::Result<Project> {
        let id = self.id as i64;
        let org = self.organization_id as i64;
        let project: Project =
            db::query!("SELECT * FROM projects WHERE id = {id} AND organization_id = {org} FOR SHARE")
                .select_one_as()
                .await?
                .ok_or_else(|| laravel::abort(404))?;
        if project.is_archived() {
            return Err(laravel::abort(403));
        }
        Ok(project)
    }
}

#[model]
pub struct PortfolioPlan {
    pub id: u64,
    pub organization_id: u64,
    pub owner_id: u64,
    pub name: String,
    #[default]
    pub shared: bool,
    pub project_ids: Value,
    #[default]
    pub filters: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct PortfolioPlanPolicy;

#[policy]
impl PortfolioPlanPolicy {
    pub fn update(user: &User, plan: &PortfolioPlan) -> bool {
        plan.owner_id == user.id
    }
}

#[model]
pub struct ScheduleBaseline {
    pub id: u64,
    pub project_id: u64,
    pub slot: i32,
    pub dates: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CapacityRate {
    pub id: u64,
    pub project_id: u64,
    pub resource: String,
    pub effective_from: Date,
    pub minutes: i32,
    pub points: i32,
    pub hourly_cents: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
