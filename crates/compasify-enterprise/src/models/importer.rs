use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Organization, OrganizationMember, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ImportSourceType {
    #[default]
    JiraJson,
    JiraCsv,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ImportJobStatus {
    #[default]
    Pending,
    Running,
    Completed,
    Failed,
}

#[model]
pub struct ImportJob {
    pub id: u64,
    pub organization_id: u64,
    pub started_by: u64,
    #[default]
    pub source_type: ImportSourceType,
    #[default]
    pub status: ImportJobStatus,
    #[default]
    pub progress_percent: i32,
    pub file_path: String,
    #[default]
    pub mapping_config: Value,
    #[default]
    pub summary: Value,
    #[default]
    pub error_log: Value,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "started_by")]
    pub starter: BelongsTo<User>,
}

pub struct ImportJobPolicy;

#[policy]
impl ImportJobPolicy {
    pub async fn view(user: &User, job: &ImportJob) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(job.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("Only organization administrators can view import jobs."))
        }
    }
}
