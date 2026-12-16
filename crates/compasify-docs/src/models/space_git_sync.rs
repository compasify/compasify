use laravel::auth::{Access, policy};
use laravel::db::Json as DbJson;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Organization, PageSpace, PageSpacePolicy, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GitSyncProvider {
    #[default]
    Github,
    Gitlab,
}

impl GitSyncProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Gitlab => "gitlab",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "github" => Some(Self::Github),
            "gitlab" => Some(Self::Gitlab),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GitSyncStatus {
    #[default]
    Idle,
    Success,
    Partial,
    Failed,
}

impl GitSyncStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Success => "success",
            Self::Partial => "partial",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GitSyncDirection {
    #[default]
    Inbound,
    Outbound,
}

impl GitSyncDirection {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Inbound => "inbound",
            Self::Outbound => "outbound",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GitSyncRunStatus {
    #[default]
    Success,
    Partial,
    Failed,
    Skipped,
}

impl GitSyncRunStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

#[model]
pub struct SpaceGitSyncConfig {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    #[default]
    pub provider: GitSyncProvider,
    pub repo_url: String,
    #[default]
    pub branch: String,
    #[default]
    pub docs_root: String,
    #[default]
    pub is_enabled: bool,
    #[default]
    pub auto_push: bool,
    #[default]
    pub auto_pull: bool,
    #[serde(skip)]
    pub access_token_ciphertext: Option<String>,
    #[serde(skip)]
    pub webhook_secret_ciphertext: Option<String>,
    #[default]
    pub ssrf_allowlist: DbJson<Vec<String>>,
    pub last_synced_commit_sha: Option<String>,
    pub last_sync_status: Option<GitSyncStatus>,
    pub last_sync_error: Option<String>,
    pub last_synced_at: Option<Timestamp>,
    pub created_by_id: u64,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<PageSpace>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
    #[belongs_to(foreign_key = "updated_by_id")]
    pub updater: BelongsTo<Option<User>>,
    #[has_many(foreign_key = "config_id")]
    pub runs: HasMany<SpaceGitSyncRun>,
}

#[model]
pub struct SpaceGitSyncRun {
    pub id: u64,
    pub organization_id: u64,
    pub config_id: u64,
    pub space_id: u64,
    #[default]
    pub direction: GitSyncDirection,
    #[default]
    pub status: GitSyncRunStatus,
    pub commit_sha: Option<String>,
    #[default]
    pub pages_created: i32,
    #[default]
    pub pages_updated: i32,
    #[default]
    pub assets_imported: i32,
    #[default]
    pub warnings: Value,
    pub error_message: Option<String>,
    pub triggered_by_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "config_id")]
    pub config: BelongsTo<SpaceGitSyncConfig>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<PageSpace>,
    #[belongs_to(foreign_key = "triggered_by_id")]
    pub triggered_by: BelongsTo<Option<User>>,
}

pub struct SpaceGitSyncPolicy;

#[policy]
impl SpaceGitSyncPolicy {
    pub async fn view(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        PageSpacePolicy::update(user, space).await
    }

    pub async fn manage(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        PageSpacePolicy::update(user, space).await
    }
}

#[factory(SpaceGitSyncConfig)]
pub struct SpaceGitSyncConfigFactory;

impl SpaceGitSyncConfigFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<SpaceGitSyncConfig> {
        create!(SpaceGitSyncConfig {
            organization: Organization::factory(),
            space: PageSpace::factory(),
            creator: User::factory(),
            provider: GitSyncProvider::Github,
            repo_url: format!(
                "https://github.com/acme/{}",
                fake.unique().alphanumeric(8).to_lowercase()
            ),
            branch: "main",
            docs_root: "docs",
            is_enabled: true,
            auto_push: true,
            auto_pull: true,
            ssrf_allowlist: DbJson(vec![]),
        })
    }
}
