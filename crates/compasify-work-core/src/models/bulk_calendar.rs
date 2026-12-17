use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Organization, Project, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BulkJobStatus {
    #[default]
    Pending,
    Running,
    Completed,
    Failed,
}

#[model]
pub struct BulkOperationJob {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub operation: String,
    #[default]
    pub status: BulkJobStatus,
    #[default]
    pub total_count: i32,
    #[default]
    pub processed_count: i32,
    #[default]
    pub succeeded_count: i32,
    #[default]
    pub failed_count: i32,
    #[default]
    pub payload: Value,
    #[default]
    pub result_summary: Value,
    pub error_message: Option<String>,
    pub started_at: Option<Timestamp>,
    pub completed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

pub struct BulkOperationJobPolicy;

#[policy]
impl BulkOperationJobPolicy {
    pub async fn view(user: &User, job: &BulkOperationJob) -> laravel::Result<Access> {
        if job.user_id == user.id {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CalendarFeedScope {
    #[default]
    MyTasks,
    Project,
    AssignedAndWatching,
}

#[model]
pub struct CalendarFeedToken {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub project_id: Option<u64>,
    pub name: String,
    #[default]
    pub scope: CalendarFeedScope,
    pub token_hash: String,
    pub token_prefix: String,
    pub last_accessed_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
}

pub struct CalendarFeedTokenPolicy;

#[policy]
impl CalendarFeedTokenPolicy {
    pub async fn manage(user: &User, token: &CalendarFeedToken) -> laravel::Result<Access> {
        if token.user_id == user.id {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CalendarProvider {
    #[default]
    Google,
    Outlook,
    Caldav,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CalendarSyncDirection {
    Outbound,
    Inbound,
    #[default]
    TwoWay,
}

#[model]
pub struct ExternalCalendarConnection {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    #[default]
    pub provider: CalendarProvider,
    pub account_email: String,
    #[default]
    pub calendar_id: String,
    #[default]
    pub sync_direction: CalendarSyncDirection,
    #[default]
    pub enabled: bool,
    pub access_token_encrypted: Option<String>,
    pub refresh_token_encrypted: Option<String>,
    pub sync_cursor: Option<String>,
    pub last_synced_at: Option<Timestamp>,
    pub last_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

pub struct ExternalCalendarConnectionPolicy;

#[policy]
impl ExternalCalendarConnectionPolicy {
    pub async fn manage(user: &User, conn: &ExternalCalendarConnection) -> laravel::Result<Access> {
        if conn.user_id == user.id {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}
