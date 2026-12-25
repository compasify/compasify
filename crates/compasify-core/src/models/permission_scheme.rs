use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Organization;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectPermission {
    BrowseProjects,
    CreateIssues,
    EditIssues,
    TransitionIssues,
    AssignIssues,
    AssignableUser,
    DeleteIssues,
    ManageSprints,
    AddComments,
    EditOwnComments,
    EditAllComments,
    DeleteOwnComments,
    DeleteAllComments,
    WorkOnIssues,
    ManageWatchers,
    LinkIssues,
    ViewInternalNotes,
    CreateMemories,
    EditMemories,
    DeleteMemories,
    ApproveMemories,
    AdministerProjects,
}

impl ProjectPermission {
    pub const ALL: &'static [ProjectPermission] = &[
        Self::BrowseProjects,
        Self::CreateIssues,
        Self::EditIssues,
        Self::TransitionIssues,
        Self::AssignIssues,
        Self::AssignableUser,
        Self::DeleteIssues,
        Self::ManageSprints,
        Self::AddComments,
        Self::EditOwnComments,
        Self::EditAllComments,
        Self::DeleteOwnComments,
        Self::DeleteAllComments,
        Self::WorkOnIssues,
        Self::ManageWatchers,
        Self::LinkIssues,
        Self::ViewInternalNotes,
        Self::CreateMemories,
        Self::EditMemories,
        Self::DeleteMemories,
        Self::ApproveMemories,
        Self::AdministerProjects,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::BrowseProjects => "browse_projects",
            Self::CreateIssues => "create_issues",
            Self::EditIssues => "edit_issues",
            Self::TransitionIssues => "transition_issues",
            Self::AssignIssues => "assign_issues",
            Self::AssignableUser => "assignable_user",
            Self::DeleteIssues => "delete_issues",
            Self::ManageSprints => "manage_sprints",
            Self::AddComments => "add_comments",
            Self::EditOwnComments => "edit_own_comments",
            Self::EditAllComments => "edit_all_comments",
            Self::DeleteOwnComments => "delete_own_comments",
            Self::DeleteAllComments => "delete_all_comments",
            Self::WorkOnIssues => "work_on_issues",
            Self::ManageWatchers => "manage_watchers",
            Self::LinkIssues => "link_issues",
            Self::ViewInternalNotes => "view_internal_notes",
            Self::CreateMemories => "create_memories",
            Self::EditMemories => "edit_memories",
            Self::DeleteMemories => "delete_memories",
            Self::ApproveMemories => "approve_memories",
            Self::AdministerProjects => "administer_projects",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GranteeType {
    AnyLoggedIn,
    User,
    Group,
    ProjectRole,
    ProjectLead,
    Reporter,
    Assignee,
}

#[model]
pub struct PermissionScheme {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub grants: HasMany<PermissionSchemeGrant>,
}

#[model]
pub struct PermissionSchemeGrant {
    pub id: u64,
    pub permission_scheme_id: u64,
    pub permission: ProjectPermission,
    pub grantee_type: GranteeType,
    pub grantee_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub permission_scheme: BelongsTo<PermissionScheme>,
}

#[model]
pub struct ProjectRole {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub is_system: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

#[factory(PermissionScheme)]
pub struct PermissionSchemeFactory;

impl PermissionSchemeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PermissionScheme> {
        create!(PermissionScheme {
            organization: Organization::factory(),
            name: format!("{} Scheme", fake.words(2)),
            is_default: false,
        })
    }
}

#[factory(PermissionSchemeGrant)]
pub struct PermissionSchemeGrantFactory;

impl PermissionSchemeGrantFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<PermissionSchemeGrant> {
        create!(PermissionSchemeGrant {
            permission_scheme: PermissionScheme::factory(),
            permission: ProjectPermission::BrowseProjects,
            grantee_type: GranteeType::AnyLoggedIn,
        })
    }
}

#[factory(ProjectRole)]
pub struct ProjectRoleFactory;

impl ProjectRoleFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ProjectRole> {
        create!(ProjectRole {
            organization: Organization::factory(),
            name: fake.unique().word(),
            is_system: false,
        })
    }
}
