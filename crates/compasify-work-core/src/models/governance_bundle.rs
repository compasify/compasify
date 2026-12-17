use laravel::model::model;
use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceSyncStatus {
    #[default]
    Previewed,
    Applied,
    RolledBack,
}

#[model]
pub struct GovernanceBundle {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub version: i32,
    pub bundle_config: Value,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[model]
pub struct GovernanceBundleProject {
    pub id: u64,
    pub bundle_id: u64,
    pub project_id: u64,
    pub last_synced_version: Option<i32>,
    pub last_synced_at: Option<laravel::time::Timestamp>,
    pub created_at: laravel::time::Timestamp,
}

#[model]
pub struct GovernanceBundleSyncRun {
    pub id: u64,
    pub bundle_id: u64,
    pub organization_id: u64,
    pub actor_id: Option<u64>,
    pub bundle_version: i32,
    pub is_dry_run: bool,
    pub status: GovernanceSyncStatus,
    pub affected_projects_count: i32,
    pub impact_report: Value,
    pub rollback_snapshot: Value,
    pub created_at: laravel::time::Timestamp,
    pub rolled_back_at: Option<laravel::time::Timestamp>,
}
