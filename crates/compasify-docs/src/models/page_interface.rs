use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Page, User};

/// A saved state of an interface design, kept as a `.fig` file. The one with the highest version is
/// what the page shows; a page that was never saved has none.
#[model]
pub struct PageInterface {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub version: i32,
    /// Given by a person. States without a name are cleaned up in time.
    pub name: Option<String>,
    /// The last state before a file or an earlier version took the place of the whole design.
    #[default]
    pub is_kept: bool,
    #[serde(skip)]
    pub storage_disk: String,
    #[serde(skip)]
    pub storage_path: String,
    /// The picture the file carries of itself, when it has one.
    #[serde(skip)]
    pub thumbnail_path: Option<String>,
    pub size_bytes: i64,
    pub created_by_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<Option<User>>,
}
