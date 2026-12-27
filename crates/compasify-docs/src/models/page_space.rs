use std::collections::HashSet;

use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    Group, GroupMember, Organization, OrganizationMember, Page, Project, ProjectPermission, ProjectRoleAssignment,
    SubjectType, User,
};
use crate::services::permissions::{PermissionService, agent_scope_for_user};
use compasify_core::services::permission_holders::{self, Candidates};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageSpaceKind {
    #[default]
    Workspace,
    Project,
    Team,
    Personal,
}

impl PageSpaceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Project => "project",
            Self::Team => "team",
            Self::Personal => "personal",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageContentType {
    #[default]
    Page,
    BlogPost,
    Folder,
    Database,
    SmartLink,
    Whiteboard,
    Spreadsheet,
    Design,
    Presentation,
}

impl PageContentType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::BlogPost => "blog_post",
            Self::Folder => "folder",
            Self::Database => "database",
            Self::SmartLink => "smart_link",
            Self::Whiteboard => "whiteboard",
            Self::Spreadsheet => "spreadsheet",
            Self::Design => "design",
            Self::Presentation => "presentation",
        }
    }

    /// Kept, edited and drawn as a design. The slides of a presentation are the pages of one.
    pub fn is_design(self) -> bool {
        matches!(self, Self::Design | Self::Presentation)
    }

    pub fn can_have_children(self) -> bool {
        matches!(self, Self::Page | Self::Folder)
    }

    pub fn is_tree_item(self) -> bool {
        !matches!(self, Self::BlogPost)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DocsPermission {
    ViewSpace,
    CreateEditPages,
    DeletePages,
    ExportPages,
    CommentPages,
    RestrictPages,
    AdminSpace,
}

impl DocsPermission {
    pub const ALL: &'static [DocsPermission] = &[
        Self::ViewSpace,
        Self::CreateEditPages,
        Self::DeletePages,
        Self::ExportPages,
        Self::CommentPages,
        Self::RestrictPages,
        Self::AdminSpace,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ViewSpace => "view_space",
            Self::CreateEditPages => "create_edit_pages",
            Self::DeletePages => "delete_pages",
            Self::ExportPages => "export_pages",
            Self::CommentPages => "comment_pages",
            Self::RestrictPages => "restrict_pages",
            Self::AdminSpace => "admin_space",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SpacePermissionSubjectType {
    User,
    Group,
    ProjectRole,
    OrgMembers,
}

impl SpacePermissionSubjectType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Group => "group",
            Self::ProjectRole => "project_role",
            Self::OrgMembers => "org_members",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SpaceGuestRole {
    #[default]
    Viewer,
    Commenter,
    Editor,
}

impl SpaceGuestRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Commenter => "commenter",
            Self::Editor => "editor",
        }
    }

    pub fn grants(self, permission: DocsPermission) -> bool {
        match permission {
            DocsPermission::ViewSpace => true,
            DocsPermission::CommentPages => self >= Self::Commenter,
            DocsPermission::CreateEditPages => self >= Self::Editor,
            DocsPermission::DeletePages
            | DocsPermission::ExportPages
            | DocsPermission::RestrictPages
            | DocsPermission::AdminSpace => false,
        }
    }
}

#[model]
pub struct PageSpace {
    pub id: u64,
    pub organization_id: u64,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub kind: PageSpaceKind,
    pub project_id: Option<u64>,
    pub home_page_id: Option<u64>,
    pub icon_emoji: Option<String>,
    pub cover_color: Option<String>,
    #[default]
    pub is_default: bool,
    #[default]
    pub sidebar_links: Value,
    #[default]
    pub settings: Value,
    pub created_by_id: u64,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
    #[has_many(foreign_key = "space_id")]
    pub permissions: HasMany<SpacePermission>,
}

impl PageSpace {
    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }

    pub fn approval_edit_behavior(&self) -> &str {
        match self
            .settings
            .get("approval_edit_behavior")
            .and_then(Value::as_str)
            .unwrap_or("mark_edited")
        {
            "reset_status" => "reset_status",
            _ => "mark_edited",
        }
    }

    pub fn default_verify_days(&self) -> i64 {
        self.settings
            .get("default_verify_days")
            .and_then(Value::as_i64)
            .unwrap_or(90)
            .clamp(1, 365)
    }

    pub fn allow_public_links(&self) -> bool {
        self.settings
            .get("allow_public_links")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    /// Whether a page must be approved before it is published or shared outside.
    pub fn require_approval_to_publish(&self) -> bool {
        self.settings
            .get("require_approval_to_publish")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn allow_guest_access(&self) -> bool {
        self.settings
            .get("allow_guest_access")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }
}

#[model]
pub struct SpacePermission {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub subject_type: SpacePermissionSubjectType,
    #[default]
    pub subject_id: u64,
    pub permission: DocsPermission,
    pub created_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<PageSpace>,
}

#[model]
pub struct PagePublicLink {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub token: String,
    pub label: Option<String>,
    #[default]
    pub include_subpages: bool,
    #[serde(skip)]
    pub password_hash: Option<String>,
    pub expires_at: Option<Timestamp>,
    #[default]
    pub allow_search_index: bool,
    pub revoked_at: Option<Timestamp>,
    pub last_accessed_at: Option<Timestamp>,
    pub created_by_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
}

impl PagePublicLink {
    pub fn is_revoked(&self) -> bool {
        self.revoked_at.is_some()
    }

    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|expires| expires <= laravel::now().into())
    }

    pub fn is_active(&self) -> bool {
        !self.is_revoked() && !self.is_expired()
    }

    pub fn has_password(&self) -> bool {
        self.password_hash.is_some()
    }
}

#[model]
pub struct SpaceGuestMembership {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub user_id: u64,
    pub page_id: Option<u64>,
    #[default]
    pub role: SpaceGuestRole,
    pub expires_at: Option<Timestamp>,
    pub invited_by_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<PageSpace>,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub page: BelongsTo<Option<Page>>,
    #[belongs_to(foreign_key = "invited_by_id")]
    pub inviter: BelongsTo<User>,
}

impl SpaceGuestMembership {
    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|expires| expires <= laravel::now().into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, laravel::db::FromRow)]
pub struct PublicLinkRateLimit {
    pub key_hash: String,
    pub attempts: i32,
    pub window_expires_at: Timestamp,
}

pub struct PageSpacePolicy;

#[policy]
impl PageSpacePolicy {
    pub async fn view(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        if Self::has_permission(user, space, DocsPermission::ViewSpace).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn create(user: &User, organization: &Organization) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(organization.id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_guest() || user.is_agent() {
            return Ok(Access::deny("External guests and agent accounts cannot create spaces."));
        }

        Ok(Access::allow())
    }

    pub async fn update(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        Self::require_admin(user, space).await
    }

    pub async fn delete(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        Self::require_admin(user, space).await
    }

    pub async fn manage_permissions(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        Self::require_admin(user, space).await
    }

    pub async fn manage_guests(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        Self::require_admin(user, space).await
    }

    pub async fn manage_retention(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        Self::require_admin(user, space).await
    }
}

impl PageSpacePolicy {
    async fn require_admin(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        if !Self::has_permission(user, space, DocsPermission::ViewSpace).await? {
            return Ok(Access::deny_as_not_found());
        }
        if Self::has_permission(user, space, DocsPermission::AdminSpace).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("Space administrator permission is required."))
        }
    }

    pub async fn has_permission(user: &User, space: &PageSpace, permission: DocsPermission) -> laravel::Result<bool> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(space.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(false);
        };

        if member.role.is_guest() {
            if !space.allow_guest_access() {
                return Ok(false);
            }
            let now: Timestamp = laravel::now().into();
            let memberships = SpaceGuestMembership::query()
                .filter(
                    SpaceGuestMembership::space_id.eq(space.id)
                        & SpaceGuestMembership::user_id.eq(user.id)
                        & (SpaceGuestMembership::expires_at.is_null() | SpaceGuestMembership::expires_at.gt(now)),
                )
                .get()
                .await?;
            return Ok(memberships.into_iter().any(|gm| gm.role.grants(permission)));
        }

        if user.is_agent() {
            let Some(agent) = agent_scope_for_user(user).await? else {
                return Ok(false);
            };
            if space.project_id != Some(agent.project_id_u64()) {
                return Ok(false);
            }
        }

        if member.role.is_admin() || Self::is_site_admin(user.id, space.organization_id).await? {
            return Ok(true);
        }

        let space_grants = SpacePermission::query()
            .filter(SpacePermission::space_id.eq(space.id))
            .get()
            .await?;

        if space_grants.is_empty() {
            return Self::fallback_permission(user, space, permission).await;
        }

        let matching: Vec<&SpacePermission> = space_grants.iter().filter(|g| g.permission == permission).collect();
        if matching.is_empty() {
            return Ok(false);
        }

        if matching
            .iter()
            .any(|g| g.subject_type == SpacePermissionSubjectType::OrgMembers)
        {
            return Ok(true);
        }

        if matching
            .iter()
            .any(|g| g.subject_type == SpacePermissionSubjectType::User && g.subject_id == user.id)
        {
            return Ok(true);
        }

        let group_ids: HashSet<u64> = if matching
            .iter()
            .any(|g| g.subject_type == SpacePermissionSubjectType::Group)
        {
            GroupMember::query()
                .filter(GroupMember::user_id.eq(user.id))
                .pluck(GroupMember::group_id)
                .await?
                .into_iter()
                .collect()
        } else {
            HashSet::new()
        };

        if matching
            .iter()
            .any(|g| g.subject_type == SpacePermissionSubjectType::Group && group_ids.contains(&g.subject_id))
        {
            return Ok(true);
        }

        if let Some(project_id) = space.project_id
            && matching
                .iter()
                .any(|g| g.subject_type == SpacePermissionSubjectType::ProjectRole)
        {
            let role_ids = Self::project_role_ids(user.id, project_id).await?;
            if matching
                .iter()
                .any(|g| g.subject_type == SpacePermissionSubjectType::ProjectRole && role_ids.contains(&g.subject_id))
            {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// People who might administer the space. Ask `has_permission` about each of them.
    pub async fn admin_candidates(space: &PageSpace) -> laravel::Result<Candidates> {
        let organization_id = space.organization_id;
        let mut ids = permission_holders::organization_admin_ids(organization_id).await?;
        let grants = SpacePermission::query()
            .filter(SpacePermission::space_id.eq(space.id))
            .get()
            .await?;
        if grants.is_empty() {
            let project = match space.project_id {
                Some(project_id) => Project::find(project_id).await?,
                None => None,
            };
            return match project {
                Some(project) => {
                    permission_holders::project_candidates(&project, ProjectPermission::AdministerProjects).await
                }
                None => Ok(Candidates::Users(ids)),
            };
        }

        let mut group_ids = Vec::new();
        let mut role_ids = Vec::new();
        for grant in grants
            .iter()
            .filter(|grant| grant.permission == DocsPermission::AdminSpace)
        {
            match grant.subject_type {
                SpacePermissionSubjectType::OrgMembers => return Ok(Candidates::Everyone),
                SpacePermissionSubjectType::User => {
                    ids.insert(grant.subject_id);
                }
                SpacePermissionSubjectType::Group => group_ids.push(grant.subject_id),
                SpacePermissionSubjectType::ProjectRole => role_ids.push(grant.subject_id),
            }
        }
        ids.extend(permission_holders::group_member_ids(organization_id, &group_ids).await?);
        if let Some(project_id) = space.project_id {
            ids.extend(permission_holders::role_holder_ids(organization_id, &[project_id], &role_ids).await?);
        }
        Ok(Candidates::Users(ids))
    }

    async fn fallback_permission(user: &User, space: &PageSpace, permission: DocsPermission) -> laravel::Result<bool> {
        let Some(project_id) = space.project_id else {
            return Ok(matches!(
                permission,
                DocsPermission::ViewSpace
                    | DocsPermission::CreateEditPages
                    | DocsPermission::ExportPages
                    | DocsPermission::CommentPages
            ));
        };

        let Some(project) = Project::find(project_id).await? else {
            return Ok(false);
        };

        if !PermissionService::can_project(user, &project, ProjectPermission::BrowseProjects).await? {
            return Ok(false);
        }

        match permission {
            DocsPermission::ViewSpace | DocsPermission::ExportPages | DocsPermission::CommentPages => Ok(true),
            DocsPermission::CreateEditPages => {
                Ok(
                    PermissionService::can_project(user, &project, ProjectPermission::CreateIssues).await?
                        || PermissionService::can_project(user, &project, ProjectPermission::EditIssues).await?
                        || PermissionService::can_project(user, &project, ProjectPermission::AdministerProjects)
                            .await?,
                )
            }
            DocsPermission::DeletePages | DocsPermission::RestrictPages | DocsPermission::AdminSpace => {
                PermissionService::can_project(user, &project, ProjectPermission::AdministerProjects).await
            }
        }
    }

    async fn is_site_admin(user_id: u64, organization_id: u64) -> laravel::Result<bool> {
        let Some(admins) =
            Group::first_where(Group::organization_id.eq(organization_id) & Group::slug.eq("site-admins")).await?
        else {
            return Ok(false);
        };
        GroupMember::query()
            .filter(GroupMember::group_id.eq(admins.id) & GroupMember::user_id.eq(user_id))
            .exists()
            .await
    }

    async fn project_role_ids(user_id: u64, project_id: u64) -> laravel::Result<HashSet<u64>> {
        let mut role_ids: HashSet<u64> = ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project_id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                    & ProjectRoleAssignment::subject_id.eq(user_id),
            )
            .pluck(ProjectRoleAssignment::project_role_id)
            .await?
            .into_iter()
            .collect();

        let group_ids: Vec<u64> = GroupMember::query()
            .filter(GroupMember::user_id.eq(user_id))
            .pluck(GroupMember::group_id)
            .await?;
        if !group_ids.is_empty() {
            role_ids.extend(
                ProjectRoleAssignment::query()
                    .filter(
                        ProjectRoleAssignment::project_id.eq(project_id)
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

#[factory(PageSpace)]
pub struct PageSpaceFactory;

impl PageSpaceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PageSpace> {
        let key = fake.unique().alphanumeric(6).to_uppercase();
        create!(PageSpace {
            organization: Organization::factory(),
            creator: User::factory(),
            key,
            name: fake.words(2),
            kind: PageSpaceKind::Workspace,
            sidebar_links: json!([]),
            settings: json!({}),
        })
    }
}

#[factory(SpacePermission)]
pub struct SpacePermissionFactory;

impl SpacePermissionFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<SpacePermission> {
        create!(SpacePermission {
            organization: Organization::factory(),
            space: PageSpace::factory(),
            subject_type: SpacePermissionSubjectType::OrgMembers,
            subject_id: 0_u64,
            permission: DocsPermission::ViewSpace,
        })
    }
}

#[factory(PagePublicLink)]
pub struct PagePublicLinkFactory;

impl PagePublicLinkFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PagePublicLink> {
        create!(PagePublicLink {
            organization: Organization::factory(),
            page: Page::factory(),
            creator: User::factory(),
            token: fake.unique().alphanumeric(44),
        })
    }
}

#[factory(SpaceGuestMembership)]
pub struct SpaceGuestMembershipFactory;

impl SpaceGuestMembershipFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<SpaceGuestMembership> {
        create!(SpaceGuestMembership {
            organization: Organization::factory(),
            space: PageSpace::factory(),
            user: User::factory(),
            inviter: User::factory(),
            role: SpaceGuestRole::Viewer,
        })
    }
}
