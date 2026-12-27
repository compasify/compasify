use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Organization, PermissionScheme, ProjectPermission, ProjectRole, User};
use crate::services::permissions::PermissionService;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectTemplate {
    Scrum,
    Kanban,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectAccessLevel {
    #[default]
    Open,
    Limited,
    Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DefaultAssignee {
    Unassigned,
    ProjectLead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SubjectType {
    User,
    Group,
}

#[derive(Serialize)]
pub struct RoleAssignmentDto {
    pub id: u64,
    pub project_role_id: u64,
    pub role_name: String,
    pub subject_type: SubjectType,
    pub subject_id: u64,
    pub subject_label: String,
}

#[model]
pub struct ProjectCategory {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many(foreign_key = "category_id")]
    pub projects: HasMany<Project>,
}

#[model]
pub struct Project {
    pub id: u64,
    pub organization_id: u64,
    pub parent_project_id: Option<u64>,
    #[default]
    pub inherit_members: bool,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub template: ProjectTemplate,
    pub blueprint_key: Option<String>,
    #[default]
    pub access_level: ProjectAccessLevel,
    #[default]
    pub enabled_views: Value,
    pub background: Option<String>,
    #[default]
    pub view_config: Value,
    #[default]
    pub feature_flags: Value,
    #[default]
    pub work_type_settings: Value,
    pub lead_id: Option<u64>,
    #[default]
    pub default_assignee: DefaultAssignee,
    #[default]
    pub avatar_color: String,
    pub avatar_path: Option<String>,
    pub permission_scheme_id: u64,
    pub category_id: Option<u64>,
    pub notification_scheme_id: Option<u64>,
    pub workflow_scheme_id: Option<u64>,
    pub field_screen_scheme_id: Option<u64>,
    pub issue_security_scheme_id: Option<u64>,
    pub issue_type_ids: Option<Value>,
    #[default]
    pub issue_counter: i64,
    pub archived_at: Option<Timestamp>,
    pub archived_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "lead_id")]
    pub lead: BelongsTo<Option<User>>,
    #[belongs_to]
    pub permission_scheme: BelongsTo<PermissionScheme>,
    #[belongs_to(foreign_key = "category_id")]
    pub category: BelongsTo<Option<ProjectCategory>>,
    #[has_many]
    pub role_assignments: HasMany<ProjectRoleAssignment>,
}

impl Project {
    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }

    /// The tab a project made only for docs or designs opens on. Others open on their board.
    pub fn home_without_board(&self) -> Option<&str> {
        let views: Vec<&str> = self
            .enabled_views
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if views.iter().any(|view| ["board", "backlog", "issues"].contains(view)) {
            return None;
        }
        views.into_iter().find(|view| ["docs", "designs"].contains(view))
    }

    pub fn avatar_url(&self) -> Option<String> {
        self.avatar_path.as_ref().map(|path| {
            let version = path.rsplit('/').next().unwrap_or(path.as_str());
            format!("/projects/{}/avatar?v={version}", self.id)
        })
    }

    /// `None` means the project accepts every issue type of its organization.
    pub fn scoped_issue_type_ids(&self) -> Option<Vec<u64>> {
        self.issue_type_ids
            .as_ref()
            .and_then(Value::as_array)
            .map(|ids| ids.iter().filter_map(Value::as_u64).collect::<Vec<_>>())
            .filter(|ids| !ids.is_empty())
    }

    pub fn allows_issue_type(&self, issue_type_id: u64) -> bool {
        self.scoped_issue_type_ids()
            .is_none_or(|ids| ids.contains(&issue_type_id))
    }

    // In a write transaction the shared lock prevents archival or deletion until commit.
    pub async fn lock_for_planning(&self) -> laravel::Result<Project> {
        let id = self.id as i64;
        let org = self.organization_id as i64;
        let project: Project =
            laravel::db::query!("SELECT * FROM projects WHERE id = {id} AND organization_id = {org} FOR SHARE")
                .select_one_as()
                .await?
                .ok_or_else(|| laravel::abort(404))?;
        if project.is_archived() {
            return Err(laravel::abort(403));
        }
        Ok(project)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectAccessRequestStatus {
    #[default]
    Pending,
    Approved,
    Denied,
}

#[model]
pub struct ProjectAccessRequest {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub user_id: u64,
    pub requested_role_id: Option<u64>,
    pub message: Option<String>,
    #[default]
    pub status: ProjectAccessRequestStatus,
    pub reviewed_by: Option<u64>,
    pub reviewed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProjectEmailAuditStatus {
    Sent,
    Actionable,
    Blocked,
    NonActionable,
    Bounced,
    Deferred,
}

#[model]
pub struct ProjectEmailAuditLog {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_id: Option<u64>,
    pub issue_key: Option<String>,
    pub recipient_user_id: Option<u64>,
    pub recipient_name: String,
    pub recipient_email: String,
    pub event_type: String,
    pub status: ProjectEmailAuditStatus,
    pub details: String,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
}

#[model]
pub struct ProjectRoleAssignment {
    pub id: u64,
    pub project_id: u64,
    pub project_role_id: u64,
    pub subject_type: SubjectType,
    pub subject_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub project_role: BelongsTo<ProjectRole>,
}

pub struct ProjectPolicy;

#[policy]
impl ProjectPolicy {
    pub async fn view(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::BrowseProjects).await
    }

    pub async fn update(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::AdministerProjects).await
    }

    pub async fn browse(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::BrowseProjects).await
    }

    pub async fn create_issues(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::CreateIssues).await
    }

    pub async fn edit_issues(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::EditIssues).await
    }

    pub async fn transition_issues(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::TransitionIssues).await
    }

    pub async fn assign_issues(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::AssignIssues).await
    }

    pub async fn assignable_user(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::AssignableUser).await
    }

    pub async fn delete_issues(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::DeleteIssues).await
    }

    pub async fn manage_sprints(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::ManageSprints).await
    }

    pub async fn add_comments(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::AddComments).await
    }

    pub async fn edit_own_comments(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::EditOwnComments).await
    }

    pub async fn edit_all_comments(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::EditAllComments).await
    }

    pub async fn delete_own_comments(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::DeleteOwnComments).await
    }

    pub async fn delete_all_comments(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::DeleteAllComments).await
    }

    pub async fn work_on_issues(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::WorkOnIssues).await
    }

    pub async fn manage_watchers(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::ManageWatchers).await
    }

    pub async fn link_issues(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::LinkIssues).await
    }

    pub async fn view_internal_notes(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::ViewInternalNotes).await
    }

    pub async fn create_memories(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::CreateMemories).await
    }

    pub async fn edit_memories(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::EditMemories).await
    }

    pub async fn delete_memories(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::DeleteMemories).await
    }

    pub async fn approve_memories(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::ApproveMemories).await
    }

    pub async fn administer(user: &User, project: &Project) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, ProjectPermission::AdministerProjects).await
    }
}

impl ProjectPolicy {
    pub async fn has_permission(
        user: &User,
        project: &Project,
        permission: ProjectPermission,
    ) -> laravel::Result<Access> {
        PermissionService::authorize_project(user, project, permission).await
    }
}

#[factory(ProjectCategory)]
pub struct ProjectCategoryFactory;

impl ProjectCategoryFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ProjectCategory> {
        create!(ProjectCategory {
            organization: Organization::factory(),
            name: fake.unique().word(),
        })
    }
}

#[factory(Project)]
pub struct ProjectFactory;

impl ProjectFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Project> {
        let key: String = fake.unique().alphanumeric(5).to_uppercase();
        create!(Project {
            organization: Organization::factory(),
            key,
            name: fake.words(2),
            template: ProjectTemplate::Scrum,
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: "#0C66E4",
            permission_scheme: PermissionScheme::factory(),
        })
    }
}

#[factory(ProjectRoleAssignment)]
pub struct ProjectRoleAssignmentFactory;

impl ProjectRoleAssignmentFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<ProjectRoleAssignment> {
        create!(ProjectRoleAssignment {
            project: Project::factory(),
            project_role: ProjectRole::factory(),
            subject_type: SubjectType::User,
            subject_id: 1_u64,
        })
    }
}
