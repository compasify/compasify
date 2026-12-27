use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Organization, Page, PagePolicy, PageSpace, User};
use crate::services::{docs_permissions, tiptap};
use crate::support::provenance::ActorType;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageChangeRequestStatus {
    #[default]
    Open,
    Approved,
    Merged,
    Closed,
}

impl PageChangeRequestStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Approved => "approved",
            Self::Merged => "merged",
            Self::Closed => "closed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" => Some(Self::Open),
            "approved" => Some(Self::Approved),
            "merged" => Some(Self::Merged),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }
}

#[model]
pub struct PageChangeRequest {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub page_id: u64,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub status: PageChangeRequestStatus,
    pub base_content_version: i32,
    #[default]
    pub base_content_json: Value,
    pub draft_title: String,
    #[default]
    pub draft_content_json: Value,
    #[default]
    pub draft_version: i32,
    pub author_id: u64,
    pub reviewer_id: Option<u64>,
    pub merged_by_id: Option<u64>,
    pub merged_version_id: Option<u64>,
    pub approved_at: Option<Timestamp>,
    pub merged_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    #[default]
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<PageSpace>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "author_id")]
    pub author: BelongsTo<User>,
    #[belongs_to(foreign_key = "reviewer_id")]
    pub reviewer: BelongsTo<Option<User>>,
    #[belongs_to(foreign_key = "merged_by_id")]
    pub merger: BelongsTo<Option<User>>,
    #[has_many(foreign_key = "change_request_id")]
    pub comments: HasMany<PageChangeRequestComment>,
}

#[model]
pub struct PageChangeRequestComment {
    pub id: u64,
    pub organization_id: u64,
    pub change_request_id: u64,
    pub author_id: u64,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "change_request_id")]
    pub change_request: BelongsTo<PageChangeRequest>,
    #[belongs_to(foreign_key = "author_id")]
    pub author: BelongsTo<User>,
}

pub struct PageChangeRequestPolicy;

#[policy]
impl PageChangeRequestPolicy {
    pub async fn view(user: &User, cr: &PageChangeRequest) -> laravel::Result<Access> {
        let Some(page) = Page::find(cr.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if page.is_deleted() || page.organization_id != cr.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        PagePolicy::view(user, &page).await
    }

    pub async fn create(user: &User, page: &Page) -> laravel::Result<Access> {
        if page.is_deleted() {
            return Ok(Access::deny_as_not_found());
        }
        let access = docs_permissions::effective_access_summary(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if page.is_locked || page.is_archived() {
            return Ok(Access::deny("Page is locked or archived."));
        }
        if access.editable {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "You do not have permission to create a change request for this page.",
            ))
        }
    }

    pub async fn update(user: &User, cr: &PageChangeRequest) -> laravel::Result<Access> {
        let Some(page) = Page::find(cr.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if page.is_deleted() || page.organization_id != cr.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        let access = docs_permissions::effective_access_summary(user, &page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if page.is_locked || page.is_archived() {
            return Ok(Access::deny("Page is locked or archived."));
        }
        if cr.status != PageChangeRequestStatus::Open {
            return Ok(Access::deny("Only open change requests can be edited."));
        }

        let is_guest = PagePolicy::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest());

        if is_guest {
            if cr.author_id == user.id && access.editable {
                return Ok(Access::allow());
            }
            return Ok(Access::deny(
                "External guests can only edit their own open change requests on editable pages.",
            ));
        }

        if cr.author_id == user.id || access.editable || access.can_admin_space {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to edit this change request."))
        }
    }

    pub async fn comment(user: &User, cr: &PageChangeRequest) -> laravel::Result<Access> {
        let Some(page) = Page::find(cr.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if page.is_deleted() || page.organization_id != cr.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        let access = docs_permissions::effective_access_summary(user, &page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if access.commentable || access.editable || access.can_admin_space {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "You do not have permission to comment on this change request.",
            ))
        }
    }

    pub async fn approve(user: &User, cr: &PageChangeRequest) -> laravel::Result<Access> {
        let Some(page) = Page::find(cr.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if page.is_deleted() || page.organization_id != cr.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        let access = docs_permissions::effective_access_summary(user, &page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if PagePolicy::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        {
            return Ok(Access::deny("External guests cannot approve change requests."));
        }
        if page.is_locked || page.is_archived() {
            return Ok(Access::deny("Page is locked or archived."));
        }
        if cr.status != PageChangeRequestStatus::Open {
            return Ok(Access::deny("Only open change requests can be approved."));
        }
        if access.restrictable || access.can_admin_space || page.owned_by_id == user.id {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only the page owner, someone who manages docs here, or a reviewer with restrict permission can approve change requests.",
            ))
        }
    }

    pub async fn merge(user: &User, cr: &PageChangeRequest) -> laravel::Result<Access> {
        let Some(page) = Page::find(cr.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if page.is_deleted() || page.organization_id != cr.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        let access = docs_permissions::effective_access_summary(user, &page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if PagePolicy::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        {
            return Ok(Access::deny("External guests cannot merge change requests."));
        }
        if page.is_locked || page.is_archived() {
            return Ok(Access::deny("Page is locked or archived."));
        }
        if !matches!(
            cr.status,
            PageChangeRequestStatus::Open | PageChangeRequestStatus::Approved
        ) {
            return Ok(Access::deny("Only open or approved change requests can be merged."));
        }

        let is_reviewer = access.restrictable || access.can_admin_space || page.owned_by_id == user.id;
        let is_approved_editor_peer =
            cr.status == PageChangeRequestStatus::Approved && access.editable && cr.author_id != user.id;

        if is_reviewer || is_approved_editor_peer {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to merge this change request."))
        }
    }

    pub async fn close(user: &User, cr: &PageChangeRequest) -> laravel::Result<Access> {
        let Some(page) = Page::find(cr.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if page.is_deleted() || page.organization_id != cr.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        let access = docs_permissions::effective_access_summary(user, &page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if !matches!(
            cr.status,
            PageChangeRequestStatus::Open | PageChangeRequestStatus::Approved
        ) {
            return Ok(Access::deny("This change request is already closed or merged."));
        }

        let is_guest = PagePolicy::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest());
        if is_guest {
            if cr.author_id == user.id && access.editable {
                return Ok(Access::allow());
            }
            return Ok(Access::deny(
                "External guests can only close their own open change requests.",
            ));
        }

        if cr.author_id == user.id || access.restrictable || access.can_admin_space || page.owned_by_id == user.id {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to close this change request."))
        }
    }
}

#[factory(PageChangeRequest)]
pub struct PageChangeRequestFactory;

impl PageChangeRequestFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PageChangeRequest> {
        let doc = tiptap::empty_doc();
        create!(PageChangeRequest {
            organization: Organization::factory(),
            space: PageSpace::factory(),
            page: Page::factory(),
            author: User::factory(),
            title: fake.words(4),
            status: PageChangeRequestStatus::Open,
            base_content_version: 1,
            base_content_json: doc.clone(),
            draft_title: fake.words(3),
            draft_content_json: doc,
            draft_version: 1,
        })
    }
}

#[factory(PageChangeRequestComment)]
pub struct PageChangeRequestCommentFactory;

impl PageChangeRequestCommentFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PageChangeRequestComment> {
        create!(PageChangeRequestComment {
            organization: Organization::factory(),
            change_request: PageChangeRequest::factory(),
            author: User::factory(),
            body: fake.sentence(),
        })
    }
}
