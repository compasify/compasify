use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Organization, Page, User};

/// The workbook a spreadsheet page shows. A page that was never saved has none.
#[model]
pub struct PageSpreadsheet {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub workbook: Value,
    #[default]
    pub version: i32,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "updated_by_id")]
    pub updater: BelongsTo<Option<User>>,
}
