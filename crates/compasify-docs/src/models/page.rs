use std::collections::HashSet;

use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    DocsPermission, Group, GroupMember, Organization, OrganizationMember, PageApprovalStatus, PageContentType,
    PageSpace, PageSpaceKind, PageSpacePolicy, PageVerificationStatus, Project, ProjectPermission,
    ProjectRoleAssignment, SubjectType, User,
};
use crate::services::docs_permissions;
use crate::services::permissions::PermissionService;
use crate::support::provenance::ActorType;
use compasify_core::services::permission_holders::{self, Candidates};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageAccess {
    #[default]
    Public,
    Private,
}

impl PageAccess {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageScope {
    #[default]
    Project,
    Workspace,
}

impl PageScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Workspace => "workspace",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageShareSubjectType {
    User,
    Group,
    ProjectRole,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageShareRole {
    #[default]
    Viewer,
    Editor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageVersionReason {
    #[default]
    Auto,
    Manual,
    PreRestore,
    PreMajorEdit,
    /// The exact version that was submitted for approval.
    Approval,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageLogEntityType {
    Issue,
    Page,
    Asset,
    Comment,
    UserMention,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageAssetKind {
    Image,
    Video,
    File,
}

impl PageAssetKind {
    pub fn from_mime(mime: &str) -> Self {
        if mime.starts_with("image/") {
            Self::Image
        } else if mime.starts_with("video/") {
            Self::Video
        } else {
            Self::File
        }
    }
}

#[model]
pub struct Page {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: Option<u64>,
    pub owned_by_id: u64,
    pub parent_id: Option<u64>,
    #[default]
    pub sort_order: String,
    #[default]
    pub title: String,
    pub slug: String,
    pub icon_emoji: Option<String>,
    #[default]
    pub logo_props: Value,
    pub cover_color: Option<String>,
    #[default]
    pub access: PageAccess,
    #[default]
    pub is_locked: bool,
    #[default]
    pub is_global: bool,
    #[default]
    pub scope: PageScope,
    #[default]
    pub content_type: PageContentType,
    pub published_at: Option<Timestamp>,
    #[default]
    pub view_props: Value,
    #[default]
    pub properties: Value,
    #[default]
    pub content_json: Value,
    #[default]
    pub content_html: String,
    pub content_stripped: Option<String>,
    #[default]
    pub content_version: i32,
    #[default]
    pub approval_status: PageApprovalStatus,
    #[default]
    pub edited_after_approval: bool,
    pub verified_at: Option<Timestamp>,
    pub verified_by_id: Option<u64>,
    pub verified_until: Option<Timestamp>,
    #[default]
    pub verification_status: PageVerificationStatus,
    pub moved_to_page_id: Option<u64>,
    pub moved_to_project_id: Option<u64>,
    pub external_id: Option<String>,
    pub external_source: Option<String>,
    pub archived_at: Option<Timestamp>,
    pub created_by_id: u64,
    pub updated_by_id: Option<u64>,
    #[default]
    pub last_actor_type: ActorType,
    pub last_correlation_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    pub deleted_by: Option<u64>,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<Option<PageSpace>>,
    #[belongs_to(foreign_key = "owned_by_id")]
    pub owner: BelongsTo<User>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
    #[belongs_to(foreign_key = "verified_by_id")]
    pub verifier: BelongsTo<Option<User>>,
}

impl Page {
    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }

    /// A blog post nobody has published yet. Only people who can edit it may see it.
    pub fn is_draft_post(&self) -> bool {
        self.content_type == PageContentType::BlogPost && self.published_at.is_none()
    }

    pub async fn project_id(&self) -> laravel::Result<Option<u64>> {
        if self.scope == PageScope::Workspace {
            return Ok(None);
        }
        Ok(ProjectPage::first_where(ProjectPage::page_id.eq(self.id))
            .await?
            .map(|pp| pp.project_id))
    }

    pub async fn project(&self) -> laravel::Result<Option<Project>> {
        match self.project_id().await? {
            Some(pid) => Project::find(pid).await,
            None => Ok(None),
        }
    }

    pub fn url_for(&self, project_id: Option<u64>) -> String {
        let section = if self.content_type == PageContentType::Design {
            "designs"
        } else {
            "docs"
        };
        match project_id {
            Some(pid) if self.scope == PageScope::Project => format!("/projects/{pid}/{section}/{}", self.id),
            _ => format!("/{section}/{}", self.id),
        }
    }

    pub async fn resolve_space(&self) -> laravel::Result<Option<PageSpace>> {
        if let Some(space_id) = self.space_id {
            return PageSpace::find(space_id).await;
        }
        if let Some(pid) = self.project_id().await? {
            return PageSpace::first_where(PageSpace::project_id.eq(pid)).await;
        }
        PageSpace::first_where(PageSpace::organization_id.eq(self.organization_id) & PageSpace::is_default.eq(true))
            .await
    }
}

#[model]
pub struct ProjectPage {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub page_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PageVersion {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub version_number: i32,
    pub title: String,
    pub content_json: Value,
    pub content_html: String,
    pub content_stripped: Option<String>,
    #[default]
    pub snapshot_reason: PageVersionReason,
    pub version_name: Option<String>,
    pub version_note: Option<String>,
    pub created_by_id: u64,
    #[default]
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to(foreign_key = "created_by_id")]
    pub author: BelongsTo<User>,
}

#[model]
pub struct PageLog {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub entity_type: PageLogEntityType,
    pub entity_identifier: Option<String>,
    pub entity_id: Option<u64>,
    pub target_issue_id: Option<u64>,
    pub target_page_id: Option<u64>,
    pub created_by_id: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct PageLabel {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    #[default]
    pub color: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PageLabelAssignment {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub page_label_id: u64,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct PageFavorite {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub user_id: u64,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct PageShare {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub subject_type: PageShareSubjectType,
    pub subject_id: u64,
    #[default]
    pub role: PageShareRole,
    pub created_by_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PageComment {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub author_id: u64,
    pub parent_comment_id: Option<u64>,
    pub anchor_id: Option<String>,
    pub anchor_quote: Option<String>,
    pub body_json: Value,
    pub body_text: String,
    pub resolved_at: Option<Timestamp>,
    pub resolved_by_id: Option<u64>,
    pub edited_at: Option<Timestamp>,
    #[default]
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "author_id")]
    pub author: BelongsTo<User>,
}

#[model]
pub struct PageCommentReaction {
    pub id: u64,
    pub page_comment_id: u64,
    pub user_id: u64,
    pub emoji: String,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct PageAsset {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub uploader_id: u64,
    pub filename: String,
    #[default]
    pub storage_disk: String,
    #[serde(skip)]
    pub storage_path: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub kind: PageAssetKind,
    #[default]
    pub created_at: Timestamp,
}

impl PageAsset {
    pub fn url(&self) -> String {
        format!("/docs/{}/assets/{}", self.page_id, self.id)
    }
}

#[model]
pub struct PageTemplate {
    pub id: u64,
    pub organization_id: Option<u64>,
    pub space_id: Option<u64>,
    pub project_id: Option<u64>,
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub category: String,
    pub icon_emoji: Option<String>,
    pub cover_color: Option<String>,
    pub content_json: Value,
    #[default]
    pub variables_schema: Value,
    #[default]
    pub is_system: bool,
    pub created_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<Option<PageSpace>>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
}

#[model]
pub struct PageWatcher {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub user_id: u64,
    #[default]
    pub include_subpages: bool,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl PageWatcher {
    pub async fn watch(
        organization_id: u64,
        page_id: u64,
        user_id: u64,
        include_subpages: bool,
    ) -> laravel::Result<()> {
        let oid = organization_id as i64;
        let pid = page_id as i64;
        let uid = user_id as i64;
        let now = laravel::now();
        laravel::db::query!(
            "INSERT INTO page_watchers (organization_id, page_id, user_id, include_subpages, created_at)
             VALUES ({oid}, {pid}, {uid}, {include_subpages}, {now})
             ON CONFLICT (page_id, user_id) DO UPDATE SET include_subpages = EXCLUDED.include_subpages"
        )
        .insert()
        .await?;
        Ok(())
    }

    pub async fn unwatch(page_id: u64, user_id: u64) -> laravel::Result<()> {
        let pid = page_id as i64;
        let uid = user_id as i64;
        laravel::db::query!("DELETE FROM page_watchers WHERE page_id = {pid} AND user_id = {uid}")
            .delete()
            .await?;
        Ok(())
    }

    pub async fn is_watching(page_id: u64, user_id: u64) -> laravel::Result<bool> {
        Self::query()
            .filter(Self::page_id.eq(page_id) & Self::user_id.eq(user_id))
            .exists()
            .await
    }

    pub async fn effective_watcher_ids(page: &Page) -> laravel::Result<Vec<u64>> {
        let pid = page.id as i64;
        let rows = laravel::db::query!(
            "WITH RECURSIVE ancestors AS (
                 SELECT id, parent_id, 0 AS depth FROM pages WHERE id = {pid} AND deleted_at IS NULL
                 UNION ALL
                 SELECT p.id, p.parent_id, a.depth + 1
                 FROM pages p
                 INNER JOIN ancestors a ON p.id = a.parent_id
                 WHERE p.deleted_at IS NULL AND a.depth < 64
             )
             SELECT DISTINCT pw.user_id
             FROM page_watchers pw
             INNER JOIN ancestors a ON a.id = pw.page_id
             WHERE a.depth = 0 OR pw.include_subpages = TRUE
             ORDER BY pw.user_id ASC"
        )
        .select()
        .await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            let uid: i64 = row.try_get("user_id")?;
            ids.push(uid as u64);
        }
        Ok(ids)
    }
}

#[model]
pub struct PageMute {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub user_id: u64,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl PageMute {
    pub async fn mute(organization_id: u64, page_id: u64, user_id: u64) -> laravel::Result<()> {
        let oid = organization_id as i64;
        let pid = page_id as i64;
        let uid = user_id as i64;
        let now = laravel::now();
        laravel::db::query!(
            "INSERT INTO page_mutes (organization_id, page_id, user_id, created_at)
             VALUES ({oid}, {pid}, {uid}, {now})
             ON CONFLICT (page_id, user_id) DO NOTHING"
        )
        .insert()
        .await?;
        Ok(())
    }

    pub async fn unmute(page_id: u64, user_id: u64) -> laravel::Result<()> {
        let pid = page_id as i64;
        let uid = user_id as i64;
        laravel::db::query!("DELETE FROM page_mutes WHERE page_id = {pid} AND user_id = {uid}")
            .delete()
            .await?;
        Ok(())
    }

    pub async fn is_muted(user_id: u64, page_id: u64) -> laravel::Result<bool> {
        Self::query()
            .filter(Self::user_id.eq(user_id) & Self::page_id.eq(page_id))
            .exists()
            .await
    }

    pub async fn muted_page_ids(user_id: u64, organization_id: u64) -> laravel::Result<Vec<u64>> {
        Self::query()
            .filter(Self::user_id.eq(user_id) & Self::organization_id.eq(organization_id))
            .order_by(Self::id.asc())
            .pluck(Self::page_id)
            .await
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, laravel::db::FromRow)]
pub struct PageNotificationCooldown {
    pub page_id: u64,
    pub user_id: u64,
    pub last_updated_notified_at: Timestamp,
}

impl PageNotificationCooldown {
    pub async fn claim_update_window(page_id: u64, user_id: u64, cooldown_secs: i64) -> laravel::Result<bool> {
        let pid = page_id as i64;
        let uid = user_id as i64;
        let now: Timestamp = laravel::now().into();
        let cutoff = Timestamp::from_second(now.as_second() - cooldown_secs).unwrap_or(now);
        let rows = laravel::db::query!(
            "INSERT INTO page_notification_cooldowns (page_id, user_id, last_updated_notified_at)
             VALUES ({pid}, {uid}, {now})
             ON CONFLICT (page_id, user_id) DO UPDATE
             SET last_updated_notified_at = EXCLUDED.last_updated_notified_at
             WHERE page_notification_cooldowns.last_updated_notified_at <= {cutoff}
             RETURNING page_id"
        )
        .select()
        .await?;
        Ok(!rows.is_empty())
    }
}

#[model]
pub struct PageInlineTask {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub task_key: String,
    pub body_text: String,
    #[default]
    pub checked: bool,
    pub assignee_id: Option<u64>,
    pub due_date: Option<String>,
    #[default]
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "assignee_id")]
    pub assignee: BelongsTo<Option<User>>,
}

pub struct PagePolicy;

#[policy]
impl PagePolicy {
    pub async fn view(user: &User, page: &Page) -> laravel::Result<Access> {
        if docs_permissions::evaluate_page_access(user, page).await?.viewable {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn update(user: &User, page: &Page) -> laravel::Result<Access> {
        let access = docs_permissions::evaluate_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if page.is_locked || page.is_archived() {
            return Ok(Access::deny("Page is locked or archived."));
        }
        if access.editable {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to edit this page."))
        }
    }

    pub async fn lock(user: &User, page: &Page) -> laravel::Result<Access> {
        Self::manage_access(user, page).await
    }

    pub async fn manage_access(user: &User, page: &Page) -> laravel::Result<Access> {
        let access = docs_permissions::evaluate_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if Self::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        {
            return Ok(Access::deny("External guests cannot perform this action."));
        }
        if access.restrictable {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only the page owner or an administrator can manage this page.",
            ))
        }
    }

    pub async fn archive(user: &User, page: &Page) -> laravel::Result<Access> {
        Self::manage_access(user, page).await
    }

    pub async fn delete(user: &User, page: &Page) -> laravel::Result<Access> {
        let access = docs_permissions::evaluate_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if Self::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        {
            return Ok(Access::deny("External guests cannot perform this action."));
        }
        if access.deletable {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to delete this page."))
        }
    }

    pub async fn move_page(user: &User, page: &Page) -> laravel::Result<Access> {
        Self::manage_access(user, page).await
    }

    pub async fn export(user: &User, page: &Page) -> laravel::Result<Access> {
        let access = docs_permissions::evaluate_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if access.exportable {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to export pages here."))
        }
    }

    pub async fn create_in_space(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        if !PageSpacePolicy::has_permission(user, space, DocsPermission::ViewSpace).await? {
            return Ok(Access::deny_as_not_found());
        }
        if docs_permissions::can_create_in_space(user, space, None).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to create pages here."))
        }
    }

    pub async fn create_in_org(user: &User, organization: &Organization) -> laravel::Result<Access> {
        let Some(member) = Self::membership(user, organization.id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if let Some(space) = PageSpace::first_where(
            PageSpace::organization_id.eq(organization.id)
                & PageSpace::kind.eq(PageSpaceKind::Workspace)
                & PageSpace::is_default.eq(true),
        )
        .await?
        {
            return Self::create_in_space(user, &space).await;
        }
        if member.role.is_guest() {
            return Ok(Access::deny("External guests cannot create pages in the workspace."));
        }
        Ok(Access::allow())
    }

    pub async fn create_in_project(user: &User, project: &Project) -> laravel::Result<Access> {
        if let Some(space) = PageSpace::first_where(PageSpace::project_id.eq(project.id)).await? {
            return Self::create_in_space(user, &space).await;
        }
        if !PermissionService::can_project(user, project, ProjectPermission::BrowseProjects).await? {
            return Ok(Access::deny_as_not_found());
        }
        for permission in [
            ProjectPermission::CreateIssues,
            ProjectPermission::EditIssues,
            ProjectPermission::AdministerProjects,
        ] {
            if PermissionService::can_project(user, project, permission).await? {
                return Ok(Access::allow());
            }
        }
        Ok(Access::deny(
            "You do not have permission to create docs in this project.",
        ))
    }

    pub async fn view_trashed(user: &User, page: &Page) -> laravel::Result<Access> {
        if docs_permissions::evaluate_trashed_page_access(user, page)
            .await?
            .viewable
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn restore_trashed(user: &User, page: &Page) -> laravel::Result<Access> {
        if Self::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        {
            return Ok(Access::deny("External guests cannot perform this action."));
        }
        let access = docs_permissions::evaluate_trashed_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if access.ancestor_cap == Some(PageShareRole::Viewer) {
            return Ok(Access::deny("You do not have permission to restore this page."));
        }
        if page.owned_by_id == user.id
            || (page.access == PageAccess::Public && Self::is_space_admin(user, page).await?)
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to restore this page."))
        }
    }

    pub async fn purge_trashed(user: &User, page: &Page) -> laravel::Result<Access> {
        if Self::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        {
            return Ok(Access::deny("External guests cannot perform this action."));
        }
        let access = docs_permissions::evaluate_trashed_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if access.ancestor_cap == Some(PageShareRole::Viewer) {
            return Ok(Access::deny(
                "You do not have permission to permanently delete this page.",
            ));
        }
        if !Self::is_space_admin(user, page).await? {
            return Ok(Access::deny(
                "Only administrators can permanently delete pages from trash.",
            ));
        }
        if page.access == PageAccess::Public || page.owned_by_id == user.id {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only the owner of a private page can permanently delete it.",
            ))
        }
    }
}

impl PagePolicy {
    pub async fn is_space_admin(user: &User, page: &Page) -> laravel::Result<bool> {
        if let Some(space) = page.resolve_space().await? {
            return PageSpacePolicy::has_permission(user, &space, DocsPermission::AdminSpace).await;
        }
        match page.project().await? {
            Some(project) => {
                if PermissionService::can_project(user, &project, ProjectPermission::AdministerProjects).await? {
                    return Ok(true);
                }
                Self::is_org_admin(user, page.organization_id).await
            }
            None => Self::is_org_admin(user, page.organization_id).await,
        }
    }

    /// Everyone for whom `is_space_admin` answers yes.
    pub async fn space_admin_ids(page: &Page) -> laravel::Result<Vec<u64>> {
        let candidates = match (page.resolve_space().await?, page.project().await?) {
            (Some(space), _) => PageSpacePolicy::admin_candidates(&space).await?,
            (None, Some(project)) => {
                permission_holders::project_candidates(&project, ProjectPermission::AdministerProjects).await?
            }
            (None, None) => Candidates::Users(permission_holders::organization_admin_ids(page.organization_id).await?),
        };
        let mut admins = Vec::new();
        for user in candidates.resolve(page.organization_id).await? {
            if Self::is_space_admin(&user, page).await? {
                admins.push(user.id);
            }
        }
        Ok(admins)
    }

    pub async fn membership(user: &User, organization_id: u64) -> laravel::Result<Option<OrganizationMember>> {
        OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await
    }

    pub async fn is_org_admin(user: &User, organization_id: u64) -> laravel::Result<bool> {
        let Some(member) = Self::membership(user, organization_id).await? else {
            return Ok(false);
        };
        if member.role.is_admin() {
            return Ok(true);
        }
        let Some(admins) =
            Group::first_where(Group::organization_id.eq(organization_id) & Group::slug.eq("site-admins")).await?
        else {
            return Ok(false);
        };
        GroupMember::query()
            .filter(GroupMember::group_id.eq(admins.id) & GroupMember::user_id.eq(user.id))
            .exists()
            .await
    }

    pub async fn share_role(
        user: &User,
        page: &Page,
        project: Option<&Project>,
    ) -> laravel::Result<Option<PageShareRole>> {
        let shares = PageShare::query().filter(PageShare::page_id.eq(page.id)).get().await?;
        if shares.is_empty() {
            return Ok(None);
        }

        let mut best = shares
            .iter()
            .filter(|s| s.subject_type == PageShareSubjectType::User && s.subject_id == user.id)
            .map(|s| s.role)
            .max();

        if shares.iter().any(|s| s.subject_type == PageShareSubjectType::Group) {
            let group_ids: HashSet<u64> = GroupMember::query()
                .filter(GroupMember::user_id.eq(user.id))
                .pluck(GroupMember::group_id)
                .await?
                .into_iter()
                .collect();
            let group_best = shares
                .iter()
                .filter(|s| s.subject_type == PageShareSubjectType::Group && group_ids.contains(&s.subject_id))
                .map(|s| s.role)
                .max();
            best = best.max(group_best);
        }

        if let Some(project) = project
            && shares
                .iter()
                .any(|s| s.subject_type == PageShareSubjectType::ProjectRole)
        {
            let role_ids = Self::project_role_ids(user, project).await?;
            let role_best = shares
                .iter()
                .filter(|s| s.subject_type == PageShareSubjectType::ProjectRole && role_ids.contains(&s.subject_id))
                .map(|s| s.role)
                .max();
            best = best.max(role_best);
        }

        Ok(best)
    }

    pub async fn project_role_ids(user: &User, project: &Project) -> laravel::Result<HashSet<u64>> {
        let mut role_ids: HashSet<u64> = ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project.id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                    & ProjectRoleAssignment::subject_id.eq(user.id),
            )
            .pluck(ProjectRoleAssignment::project_role_id)
            .await?
            .into_iter()
            .collect();

        let group_ids: Vec<u64> = GroupMember::query()
            .filter(GroupMember::user_id.eq(user.id))
            .pluck(GroupMember::group_id)
            .await?;
        if !group_ids.is_empty() {
            role_ids.extend(
                ProjectRoleAssignment::query()
                    .filter(
                        ProjectRoleAssignment::project_id.eq(project.id)
                            & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                            & ProjectRoleAssignment::subject_id.is_in(group_ids),
                    )
                    .pluck(ProjectRoleAssignment::project_role_id)
                    .await?,
            );
        }

        Ok(role_ids)
    }
}

pub struct PageCommentPolicy;

#[policy]
impl PageCommentPolicy {
    pub async fn view(user: &User, comment: &PageComment) -> laravel::Result<Access> {
        let Some(page) = Page::find(comment.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        PagePolicy::view(user, &page).await
    }

    pub async fn create(user: &User, page: &Page) -> laravel::Result<Access> {
        let access = docs_permissions::evaluate_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if page.is_archived() {
            return Ok(Access::deny("Archived pages cannot receive comments."));
        }
        if access.commentable {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to comment on pages here."))
        }
    }

    pub async fn resolve(user: &User, comment: &PageComment) -> laravel::Result<Access> {
        let Some(page) = Page::find(comment.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        let view = PagePolicy::view(user, &page).await?;
        if view != Access::allow() {
            return Ok(view);
        }
        if comment.author_id == user.id || PagePolicy::update(user, &page).await? == Access::allow() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You cannot resolve this comment."))
        }
    }

    pub async fn update(user: &User, comment: &PageComment) -> laravel::Result<Access> {
        Self::author_or_manager(user, comment).await
    }

    pub async fn delete(user: &User, comment: &PageComment) -> laravel::Result<Access> {
        Self::author_or_manager(user, comment).await
    }
}

impl PageCommentPolicy {
    async fn author_or_manager(user: &User, comment: &PageComment) -> laravel::Result<Access> {
        let Some(page) = Page::find(comment.page_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        let view = PagePolicy::view(user, &page).await?;
        if view != Access::allow() {
            return Ok(view);
        }
        if comment.author_id == user.id || PagePolicy::manage_access(user, &page).await? == Access::allow() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You cannot modify this comment."))
        }
    }
}

pub struct PageTemplatePolicy;

#[policy]
impl PageTemplatePolicy {
    pub async fn view(user: &User, template: &PageTemplate) -> laravel::Result<Access> {
        match template.organization_id {
            None if template.is_system => Ok(Access::allow()),
            Some(org_id)
                if PagePolicy::membership(user, org_id)
                    .await?
                    .is_some_and(|m| !m.role.is_guest()) =>
            {
                Ok(Access::allow())
            }
            _ => Ok(Access::deny_as_not_found()),
        }
    }

    pub async fn create_from_page(user: &User, page: &Page) -> laravel::Result<Access> {
        let access = docs_permissions::evaluate_page_access(user, page).await?;
        if !access.viewable {
            return Ok(Access::deny_as_not_found());
        }
        if PagePolicy::membership(user, page.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest())
        {
            return Ok(Access::deny("External guests cannot create templates."));
        }
        if (page.access == PageAccess::Public && access.ancestor_cap != Some(PageShareRole::Viewer))
            || page.owned_by_id == user.id
            || PagePolicy::update(user, page).await? == Access::allow()
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("Viewers cannot copy a private page into a template."))
        }
    }

    pub async fn delete(user: &User, template: &PageTemplate) -> laravel::Result<Access> {
        if template.is_system {
            return Ok(Access::deny("System templates cannot be deleted."));
        }
        let Some(org_id) = template.organization_id else {
            return Ok(Access::deny_as_not_found());
        };
        if PagePolicy::membership(user, org_id).await?.is_none() {
            return Ok(Access::deny_as_not_found());
        }
        if template.created_by_id == Some(user.id) || PagePolicy::is_org_admin(user, org_id).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization administrators or the template creator can delete this template.",
            ))
        }
    }
}

#[factory(Page)]
pub struct PageFactory;

impl PageFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Page> {
        let title = fake.words(3);
        let slug = title.slug();
        create!(Page {
            organization: Organization::factory(),
            owner: User::factory(),
            creator: User::factory(),
            title,
            slug,
            scope: PageScope::Workspace,
            is_global: true,
            logo_props: json!({}),
        })
    }
}
