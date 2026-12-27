use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Organization, Page, User};

/// What a design page shows. A page that was never edited has none.
#[model]
pub struct PageDesign {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub document: Value,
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

/// An earlier state of a design.
#[model]
pub struct PageDesignVersion {
    pub id: u64,
    pub page_id: u64,
    pub document: Value,
    pub version: i32,
    /// Given by a person. States kept by the app have none and are cleaned up in time.
    pub name: Option<String>,
    pub created_by_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<Option<User>>,
}

/// Shows a design on an issue.
#[model]
pub struct IssuePage {
    pub id: u64,
    pub organization_id: u64,
    pub issue_id: u64,
    pub page_id: u64,
    pub created_by_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}

/// The colors, fonts and tone an organization uses in its designs.
#[model]
pub struct DesignBrand {
    pub id: u64,
    pub organization_id: u64,
    pub kit: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BrandFileKind {
    Font,
    Logo,
}

#[model]
pub struct DesignBrandFile {
    pub id: u64,
    pub organization_id: u64,
    pub kind: BrandFileKind,
    /// The family of a font, or what a logo is called.
    pub name: String,
    #[default]
    pub weight: i32,
    #[default]
    pub italic: bool,
    #[serde(skip)]
    pub storage_disk: String,
    #[serde(skip)]
    pub storage_path: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub uploaded_by_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}
