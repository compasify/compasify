use laravel::auth::policy;
use laravel::model::model;
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

use crate::models::User;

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
