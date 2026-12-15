use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Organization, Page, PagePolicy, Project, User};

#[model(table = "page_import_batches")]
pub struct PageImportBatch {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub parent_page_id: Option<u64>,
    pub started_by: u64,
    #[default]
    pub scope: String,
    pub source_format: String,
    #[default]
    pub conflict_strategy: String,
    #[default]
    pub mirror_remote_images: bool,
    #[default]
    pub status: String,
    #[default]
    pub total_pages: i32,
    #[default]
    pub processed_pages: i32,
    #[default]
    pub created_count: i32,
    #[default]
    pub updated_count: i32,
    #[default]
    pub skipped_count: i32,
    #[default]
    pub assets_count: i32,
    pub staged_storage_disk: Option<String>,
    pub staged_storage_path: Option<String>,
    #[default]
    pub preview_json: Value,
    #[default]
    pub summary_json: Value,
    #[default]
    pub warnings_json: Value,
    pub error_message: Option<String>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[belongs_to(foreign_key = "parent_page_id")]
    pub parent_page: BelongsTo<Option<Page>>,
    #[belongs_to(foreign_key = "started_by")]
    pub starter: BelongsTo<User>,
}

#[model(table = "page_redirects")]
pub struct PageRedirect {
    pub id: u64,
    pub organization_id: u64,
    pub source_page_id: u64,
    pub source_project_id: Option<u64>,
    pub target_page_id: u64,
    pub target_project_id: Option<u64>,
    pub created_by_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "source_page_id")]
    pub source_page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "target_page_id")]
    pub target_page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<Option<User>>,
}

pub struct PageImportBatchPolicy;

#[policy]
impl PageImportBatchPolicy {
    pub async fn view(user: &User, batch: &PageImportBatch) -> laravel::Result<Access> {
        if PagePolicy::membership(user, batch.organization_id).await?.is_none() {
            return Ok(Access::deny_as_not_found());
        }
        if batch.started_by == user.id || PagePolicy::is_org_admin(user, batch.organization_id).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to view this import batch."))
        }
    }
}
