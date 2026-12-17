use laravel::model::model;
use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectHealthStatus {
    #[default]
    OnTrack,
    AtRisk,
    OffTrack,
    Paused,
}

#[model]
pub struct ProjectHealthUpdate {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub author_id: Option<u64>,
    #[default]
    pub status: ProjectHealthStatus,
    pub summary: String,
    pub highlights: Option<String>,
    pub risks: Option<String>,
    #[default]
    pub metrics_snapshot: Value,
    #[default]
    pub update_cadence_days: i32,
    pub created_at: laravel::time::Timestamp,
}

#[model]
pub struct HillChartScope {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    #[default]
    pub color: String,
    #[default]
    pub position: i32,
    pub linked_issue_id: Option<u64>,
    pub updated_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[model]
pub struct HillChartSnapshot {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub label: String,
    #[default]
    pub scopes_snapshot: Value,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
}

#[model]
pub struct AsyncCheckin {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub title: String,
    pub prompt: String,
    pub cadence: String,
    #[default]
    pub is_active: bool,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[model]
pub struct AsyncCheckinResponse {
    pub id: u64,
    pub checkin_id: u64,
    pub user_id: u64,
    pub body: String,
    pub mood: String,
    pub created_at: laravel::time::Timestamp,
}
