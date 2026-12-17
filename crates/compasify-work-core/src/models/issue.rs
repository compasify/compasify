use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{
    Attachment, Comment, Component, IssueActivity, IssueSecurityLevel, IssueType, Label, Organization, Priority,
    Project, ProjectPermission, Resolution, Sprint, Status, Team, User, Version, Worklog,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::{PermissionContext, PermissionService};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SchedulingMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleConstraintType {
    #[default]
    Asap,
    Alap,
    Mso,
    Mfo,
    Snet,
    Snlt,
    Fnet,
    Fnlt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleTaskType {
    #[default]
    FixedUnits,
    FixedDuration,
    FixedWork,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PercentCompleteMode {
    WorkBased,
    #[default]
    StatusBased,
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DurationUnit {
    Minute,
    Hour,
    #[default]
    Day,
    Week,
    Month,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TimeBasis {
    #[default]
    Working,
    Elapsed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RollupProgressMode {
    #[default]
    Weighted,
    Average,
}

#[model]
pub struct Issue {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_type_id: u64,
    pub status_id: u64,
    pub priority_id: u64,
    pub resolution_id: Option<u64>,
    pub key: String,
    pub issue_number: i64,
    pub summary: String,
    pub description_json: Option<Value>,
    pub description_text: Option<String>,
    #[default]
    pub description_version: i32,
    pub assignee_id: Option<u64>,
    pub team_id: Option<u64>,
    pub reporter_id: u64,
    pub parent_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub sprint_id: Option<u64>,
    #[default]
    pub rank: String,
    pub story_points: Option<f64>,
    pub original_estimate_minutes: Option<i32>,
    pub remaining_estimate_minutes: Option<i32>,
    #[default]
    pub time_spent_minutes: i32,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub resolved_at: Option<Timestamp>,
    #[default]
    pub scheduling_mode: SchedulingMode,
    #[default]
    pub constraint_type: ScheduleConstraintType,
    pub constraint_date: Option<Date>,
    pub deadline_date: Option<Date>,
    #[default]
    pub task_type: ScheduleTaskType,
    #[default]
    pub effort_driven: bool,
    #[default]
    pub is_inactive: bool,
    #[default]
    pub percent_complete_mode: PercentCompleteMode,
    pub manual_percent_complete: Option<i32>,
    pub duration_minutes: Option<i32>,
    #[default]
    pub duration_unit: DurationUnit,
    #[default]
    pub duration_basis: TimeBasis,
    #[default]
    pub is_milestone: bool,
    #[default]
    pub leveling_delay_minutes: i32,
    pub rolled_up_start_date: Option<Date>,
    pub rolled_up_due_date: Option<Date>,
    pub rolled_up_estimate_minutes: Option<i32>,
    pub rolled_up_spent_minutes: Option<i32>,
    pub rolled_up_percent_done: Option<i32>,
    #[default]
    pub rollup_children_total: i32,
    #[default]
    pub rollup_children_done: i32,
    #[default]
    pub rollup_progress_mode: RollupProgressMode,
    #[default]
    pub custom_fields: Value,
    pub security_level_id: Option<u64>,
    #[default]
    pub is_flagged: bool,
    #[default]
    pub is_on_hold: bool,
    pub on_hold_reason: Option<String>,
    pub intake_status: Option<IntakeStatus>,
    pub intake_source: Option<String>,
    pub snoozed_until: Option<Timestamp>,
    pub declined_reason: Option<String>,
    pub merged_into_issue_id: Option<u64>,
    #[default]
    pub intake_metadata: Value,
    #[default]
    pub client_visible: bool,
    pub portal_requester_email: Option<String>,
    pub itsm_kind: Option<String>,
    pub archived_at: Option<Timestamp>,
    pub archived_by: Option<u64>,
    pub deleted_at: Option<Timestamp>,
    pub deleted_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub issue_type: BelongsTo<IssueType>,
    #[belongs_to]
    pub status: BelongsTo<Status>,
    #[belongs_to]
    pub priority: BelongsTo<Priority>,
    #[belongs_to]
    pub resolution: BelongsTo<Option<Resolution>>,
    #[belongs_to(foreign_key = "assignee_id")]
    pub assignee: BelongsTo<Option<User>>,
    #[belongs_to]
    pub team: BelongsTo<Option<Team>>,
    #[belongs_to(foreign_key = "reporter_id")]
    pub reporter: BelongsTo<User>,
    #[belongs_to(foreign_key = "parent_id")]
    pub parent: BelongsTo<Option<Issue>>,
    #[belongs_to(foreign_key = "epic_id")]
    pub epic: BelongsTo<Option<Issue>>,
    #[belongs_to(foreign_key = "sprint_id")]
    pub sprint: BelongsTo<Option<Sprint>>,
    #[belongs_to(foreign_key = "security_level_id")]
    pub security_level: BelongsTo<Option<IssueSecurityLevel>>,
    #[belongs_to_many(table = "issue_labels", foreign_join_key = "issue_id", related_join_key = "label_id")]
    pub labels: BelongsToMany<Label>,
    #[belongs_to_many(
        table = "issue_components",
        foreign_join_key = "issue_id",
        related_join_key = "component_id"
    )]
    pub components: BelongsToMany<Component>,
    #[belongs_to_many(
        table = "issue_fix_versions",
        foreign_join_key = "issue_id",
        related_join_key = "version_id"
    )]
    pub fix_versions: BelongsToMany<Version>,
    #[belongs_to_many(
        table = "issue_affects_versions",
        foreign_join_key = "issue_id",
        related_join_key = "version_id"
    )]
    pub affects_versions: BelongsToMany<Version>,
    #[belongs_to_many(
        table = "issue_watchers",
        foreign_join_key = "issue_id",
        related_join_key = "user_id"
    )]
    pub watchers: BelongsToMany<User>,
    #[belongs_to_many(table = "issue_votes", foreign_join_key = "issue_id", related_join_key = "user_id")]
    pub voters: BelongsToMany<User>,
    #[has_many]
    pub comments: HasMany<Comment>,
    #[has_many]
    pub activities: HasMany<IssueActivity>,
    #[has_many]
    pub attachments: HasMany<Attachment>,
    #[has_many]
    pub worklogs: HasMany<Worklog>,
}

#[model]
pub struct IssueKeyRedirect {
    pub id: u64,
    pub organization_id: u64,
    pub old_key: String,
    pub issue_id: u64,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub issue: BelongsTo<Issue>,
}

#[model]
pub struct IssueProjectPlacement {
    pub id: u64,
    pub issue_id: u64,
    pub project_id: u64,
    pub board_column_override: Option<u64>,
    pub added_by: Option<u64>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum IntakeStatus {
    Pending,
    Snoozed,
    Accepted,
    Declined,
    Merged,
}

impl Issue {
    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn is_active_work_item(&self) -> bool {
        !self.is_deleted()
            && self.archived_at.is_none()
            && matches!(self.intake_status, None | Some(IntakeStatus::Accepted))
    }
}

pub struct IssuePolicy;

#[policy]
impl IssuePolicy {
    pub async fn view(user: &User, issue: &Issue) -> laravel::Result<Access> {
        if issue.is_deleted() {
            return Ok(Access::deny_as_not_found());
        }
        let Some(project) = Project::find(issue.project_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        let access = Self::authorize_issue_project(user, &project, issue, ProjectPermission::BrowseProjects).await?;
        if access != Access::allow() {
            return Ok(access);
        }
        if !IssueSecurityService::can_view(user, issue).await? {
            return Ok(Access::deny_as_not_found());
        }
        Ok(Access::allow())
    }

    pub async fn update(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::EditIssues).await
    }

    pub async fn assign(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::AssignIssues).await
    }

    pub async fn transition(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::TransitionIssues).await
    }

    pub async fn delete(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::DeleteIssues).await
    }

    pub async fn comment(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::AddComments).await
    }

    pub async fn work(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::WorkOnIssues).await
    }

    pub async fn link(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::LinkIssues).await
    }

    pub async fn manage_watchers(user: &User, issue: &Issue) -> laravel::Result<Access> {
        Self::authorize_capability(user, issue, ProjectPermission::ManageWatchers).await
    }
}

impl IssuePolicy {
    async fn authorize_capability(
        user: &User,
        issue: &Issue,
        permission: ProjectPermission,
    ) -> laravel::Result<Access> {
        if issue.is_deleted() {
            return Ok(Access::deny_as_not_found());
        }
        let Some(project) = Project::find(issue.project_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if !IssueSecurityService::can_view(user, issue).await? {
            return Ok(Access::deny_as_not_found());
        }
        Self::authorize_issue_project(user, &project, issue, permission).await
    }

    async fn authorize_issue_project(
        user: &User,
        project: &Project,
        issue: &Issue,
        permission: ProjectPermission,
    ) -> laravel::Result<Access> {
        PermissionService::authorize_project_with_context(
            user,
            project,
            permission,
            PermissionContext {
                reporter_id: Some(issue.reporter_id),
                assignee_id: issue.assignee_id,
            },
        )
        .await
    }
}

#[factory(Issue)]
pub struct IssueFactory;

impl IssueFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Issue> {
        static NEXT_NUM: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);
        let num = NEXT_NUM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let key_suffix = fake.unique().alphanumeric(6).to_uppercase();
        create!(Issue {
            organization: Organization::factory(),
            project: Project::factory(),
            issue_type: IssueType::factory(),
            status: Status::factory(),
            priority: Priority::factory(),
            key: format!("JIR-{key_suffix}"),
            issue_number: num,
            summary: fake.sentence(),
            reporter: User::factory(),
        })
    }
}
