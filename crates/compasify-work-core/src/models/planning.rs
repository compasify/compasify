use laravel::auth::policy;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::User;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AutoShiftMode {
    Strict,
    ShiftOnOverlap,
    #[default]
    ManualWarning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleCommitSource {
    WhatIf,
    LevelResources,
    AutoShift,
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
    pub name: Option<String>,
    pub captured_by: Option<u64>,
    #[default]
    pub summary_json: Value,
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
    pub cost_rate_cents: Option<i32>,
    pub bill_rate_cents: Option<i32>,
    #[default]
    pub currency_code: String,
    pub job_role_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ProjectSchedulingConfig {
    pub id: u64,
    pub project_id: u64,
    #[default]
    pub auto_shift_mode: AutoShiftMode,
    #[default]
    pub working_days: Value,
    #[default]
    pub hours_per_day: i32,
    #[default]
    pub holidays: Value,
    #[default]
    pub advanced_controls_enabled: bool,
    pub updated_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ScheduleCommitBatch {
    pub id: u64,
    pub project_id: u64,
    pub actor_id: u64,
    pub source_kind: ScheduleCommitSource,
    pub undo_token: String,
    #[default]
    pub changes_json: Value,
    pub summary: Option<String>,
    pub undone_at: Option<Timestamp>,
    pub undone_by: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct ScheduleImportRun {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub actor_id: u64,
    pub source_format: String,
    pub filename: String,
    pub mode: String,
    #[default]
    pub status: String,
    #[default]
    pub report_json: Value,
    #[default]
    pub created_at: Timestamp,
    pub completed_at: Option<Timestamp>,
}
