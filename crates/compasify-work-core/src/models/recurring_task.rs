use laravel::model::model;
use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceScheduleMode {
    Daily,
    Weekly,
    Monthly,
    Cron,
    AfterCompletion,
}

impl RecurrenceScheduleMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Cron => "cron",
            Self::AfterCompletion => "after_completion",
        }
    }
}

#[model]
pub struct RecurringTaskRule {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub source_issue_id: Option<u64>,
    pub issue_type_id: u64,
    pub summary: String,
    pub description_json: Option<Value>,
    pub priority_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub schedule_mode: RecurrenceScheduleMode,
    pub cron_expression: Option<String>,
    pub interval_days: Option<i32>,
    pub reset_subtasks: bool,
    pub reset_checklists: bool,
    pub auto_assign_active_sprint: bool,
    pub enabled: bool,
    pub next_run_at: Option<laravel::time::Timestamp>,
    pub last_run_at: Option<laravel::time::Timestamp>,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}
