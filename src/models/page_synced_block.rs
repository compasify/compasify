use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{Organization, OrganizationMember, Page, PagePolicy, PageSpace, User};

#[model]
pub struct PageSyncedBlock {
    pub id: u64,
    pub organization_id: u64,
    pub sync_group_id: String,
    pub source_page_id: u64,
    #[default]
    pub content_json: Value,
    #[default]
    pub content_version: i32,
    pub created_by_id: u64,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "source_page_id")]
    pub source_page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
    #[belongs_to(foreign_key = "updated_by_id")]
    pub updater: BelongsTo<Option<User>>,
}

#[model]
pub struct PageSyncedBlockRef {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub sync_group_id: String,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
}

pub fn space_requires_change_requests(space: &PageSpace) -> bool {
    space
        .settings
        .get("require_change_requests")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub struct PageSyncedBlockPolicy;

#[policy]
impl PageSyncedBlockPolicy {
    pub async fn view(user: &User, block: &PageSyncedBlock) -> laravel::Result<Access> {
        let Some(source_page) = Page::find(block.source_page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if source_page.is_deleted() || source_page.organization_id != block.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        if PagePolicy::view(user, &source_page).await? == Access::allow() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn update(user: &User, block: &PageSyncedBlock) -> laravel::Result<Access> {
        let is_org_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(block.organization_id) & OrganizationMember::user_id.eq(user.id),
            )
            .exists()
            .await?;
        if !is_org_member {
            return Ok(Access::deny_as_not_found());
        }

        let Some(source_page) = Page::find(block.source_page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if source_page.is_deleted() || source_page.organization_id != block.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        if source_page.is_locked || source_page.is_archived() {
            return Ok(Access::deny("Source page is locked or archived."));
        }
        if let Some(space) = source_page.resolve_space().await?
            && space_requires_change_requests(&space)
        {
            return Ok(Access::deny("Direct edits are disabled; use a Change Request."));
        }
        if PagePolicy::update(user, &source_page).await? == Access::allow() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to edit this synced block."))
        }
    }
}

#[factory(PageSyncedBlock)]
pub struct PageSyncedBlockFactory;

impl PageSyncedBlockFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PageSyncedBlock> {
        create!(PageSyncedBlock {
            organization: Organization::factory(),
            sync_group_id: format!("sb_{}", fake.unique().alphanumeric(20)),
            source_page: Page::factory(),
            creator: User::factory(),
            content_json: json!([{ "type": "paragraph", "content": [{ "type": "text", "text": "Synced content" }] }]),
            content_version: 1,
        })
    }
}
