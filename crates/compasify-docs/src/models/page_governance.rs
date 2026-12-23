use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

use crate::models::{Organization, Page, PageAsset, PageSpace, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageApprovalStatus {
    #[default]
    Draft,
    InReview,
    Approved,
    ChangesRequested,
}

impl PageApprovalStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in_review",
            Self::Approved => "approved",
            Self::ChangesRequested => "changes_requested",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageVerificationStatus {
    #[default]
    Unverified,
    Verified,
    NeedsReview,
}

impl PageVerificationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unverified => "unverified",
            Self::Verified => "verified",
            Self::NeedsReview => "needs_review",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssetExtractionStatus {
    #[default]
    Pending,
    Completed,
    Failed,
    Unsupported,
}

impl AssetExtractionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageViewSource {
    #[default]
    Web,
    Public,
    Api,
}

impl PageViewSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Public => "public",
            Self::Api => "api",
        }
    }
}

#[model]
pub struct PageAssetSearchText {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub page_asset_id: u64,
    #[default]
    pub extracted_text: String,
    #[default]
    pub extraction_status: AssetExtractionStatus,
    pub error_message: Option<String>,
    pub extracted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "page_asset_id")]
    pub asset: BelongsTo<PageAsset>,
}

#[model]
pub struct PageViewEvent {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: Option<u64>,
    pub page_id: u64,
    pub viewer_key: String,
    pub user_id: Option<u64>,
    #[default]
    pub source: PageViewSource,
    #[default]
    pub viewed_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<Option<PageSpace>>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

#[model(table = "page_analytics_daily")]
pub struct PageAnalyticsDaily {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: Option<u64>,
    pub page_id: u64,
    pub day: Date,
    #[default]
    pub view_count: i32,
    #[default]
    pub unique_viewers: i32,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<Option<PageSpace>>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
}

#[model]
pub struct SearchZeroResult {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: Option<u64>,
    pub user_id: Option<u64>,
    pub query_text: String,
    pub normalized_query: String,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<Option<PageSpace>>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

#[model]
pub struct SpaceRetentionPolicy {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    #[default]
    pub is_enabled: bool,
    pub trash_retention_days: Option<i32>,
    pub draft_retention_days: Option<i32>,
    pub archive_stale_days: Option<i32>,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<PageSpace>,
    #[belongs_to(foreign_key = "updated_by_id")]
    pub updater: BelongsTo<Option<User>>,
}

#[factory(SpaceRetentionPolicy)]
pub struct SpaceRetentionPolicyFactory;

impl SpaceRetentionPolicyFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<SpaceRetentionPolicy> {
        create!(SpaceRetentionPolicy {
            organization: Organization::factory(),
            space: PageSpace::factory(),
            is_enabled: false,
        })
    }
}
