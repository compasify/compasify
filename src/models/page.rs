use std::collections::HashSet;

use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    Group, GroupMember, Organization, OrganizationMember, Project, ProjectPermission, ProjectRoleAssignment,
    SubjectType, User,
};
use crate::services::permissions::PermissionService;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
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
    pub view_props: Value,
    #[default]
    pub content_json: Value,
    #[default]
    pub content_html: String,
    pub content_stripped: Option<String>,
    #[default]
    pub content_version: i32,
    pub moved_to_page_id: Option<u64>,
    pub moved_to_project_id: Option<u64>,
    pub external_id: Option<String>,
    pub external_source: Option<String>,
    pub archived_at: Option<Timestamp>,
    pub created_by_id: u64,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    pub deleted_by: Option<u64>,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "owned_by_id")]
    pub owner: BelongsTo<User>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
}

impl Page {
    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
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
        match project_id {
            Some(pid) if self.scope == PageScope::Project => format!("/projects/{pid}/docs/{}", self.id),
            _ => format!("/docs/{}", self.id),
        }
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
    pub created_by_id: u64,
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
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub category: String,
    pub icon_emoji: Option<String>,
    pub cover_color: Option<String>,
    pub content_json: Value,
    #[default]
    pub is_system: bool,
    pub created_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct PagePolicy;

#[policy]
impl PagePolicy {
    pub async fn view(user: &User, page: &Page) -> laravel::Result<Access> {
        if page.is_deleted() || Self::membership(user, page.organization_id).await?.is_none() {
            return Ok(Access::deny_as_not_found());
        }

        let project = match page.scope {
            PageScope::Workspace => None,
            PageScope::Project => {
                let Some(project) = page.project().await? else {
                    return Ok(Access::deny_as_not_found());
                };
                if !PermissionService::can_project(user, &project, ProjectPermission::BrowseProjects).await? {
                    return Ok(Access::deny_as_not_found());
                }
                Some(project)
            }
        };

        if page.access == PageAccess::Public
            || page.owned_by_id == user.id
            || Self::share_role(user, page, project.as_ref()).await?.is_some()
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn update(user: &User, page: &Page) -> laravel::Result<Access> {
        let view = Self::view(user, page).await?;
        if view != Access::allow() {
            return Ok(view);
        }
        if page.is_locked || page.is_archived() {
            return Ok(Access::deny("Page is locked or archived."));
        }
        if page.owned_by_id == user.id {
            return Ok(Access::allow());
        }

        let project = page.project().await?;
        let allowed = match (page.access, project.as_ref()) {
            (PageAccess::Private, project) => {
                Self::share_role(user, page, project).await? == Some(PageShareRole::Editor)
            }
            (PageAccess::Public, None) => true,
            (PageAccess::Public, Some(project)) => {
                PermissionService::can_project(user, project, ProjectPermission::EditIssues).await?
                    || PermissionService::can_project(user, project, ProjectPermission::AdministerProjects).await?
                    || Self::share_role(user, page, Some(project)).await? == Some(PageShareRole::Editor)
            }
        };

        if allowed {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to edit this page."))
        }
    }

    pub async fn lock(user: &User, page: &Page) -> laravel::Result<Access> {
        Self::manage_access(user, page).await
    }

    pub async fn manage_access(user: &User, page: &Page) -> laravel::Result<Access> {
        let view = Self::view(user, page).await?;
        if view != Access::allow() {
            return Ok(view);
        }
        if page.owned_by_id == user.id {
            return Ok(Access::allow());
        }
        if page.access == PageAccess::Private {
            return Ok(Access::deny("Only the page owner can manage this private page."));
        }

        let allowed = match page.project().await? {
            Some(project) => {
                PermissionService::can_project(user, &project, ProjectPermission::AdministerProjects).await?
            }
            None => Self::is_org_admin(user, page.organization_id).await?,
        };

        if allowed {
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
        Self::manage_access(user, page).await
    }

    pub async fn move_page(user: &User, page: &Page) -> laravel::Result<Access> {
        Self::manage_access(user, page).await
    }

    pub async fn create_in_org(user: &User, organization: &Organization) -> laravel::Result<Access> {
        if Self::membership(user, organization.id).await?.is_some() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn create_in_project(user: &User, project: &Project) -> laravel::Result<Access> {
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
}

impl PagePolicy {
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
        let view = PagePolicy::view(user, page).await?;
        if view != Access::allow() {
            return Ok(view);
        }
        if page.is_archived() {
            return Ok(Access::deny("Archived pages cannot receive comments."));
        }
        Ok(Access::allow())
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
            Some(org_id) if PagePolicy::membership(user, org_id).await?.is_some() => Ok(Access::allow()),
            _ => Ok(Access::deny_as_not_found()),
        }
    }

    pub async fn create_from_page(user: &User, page: &Page) -> laravel::Result<Access> {
        let view = PagePolicy::view(user, page).await?;
        if view != Access::allow() {
            return Ok(view);
        }
        if page.access == PageAccess::Public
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
