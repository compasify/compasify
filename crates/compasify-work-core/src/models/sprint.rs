use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

use crate::models::{Issue, Project, ProjectPermission, User};
use crate::services::permissions::PermissionService;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SprintState {
    Future,
    Active,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SprintEventType {
    Added,
    Removed,
    PointsChanged,
    Completed,
}

#[model]
pub struct Sprint {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub goal: Option<String>,
    #[default]
    pub state: SprintState,
    #[default]
    pub position: i32,
    #[default]
    pub is_cooldown: bool,
    pub cycle_number: Option<i32>,
    pub start_date: Option<Timestamp>,
    pub end_date: Option<Timestamp>,
    pub started_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    pub completed_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "completed_by")]
    pub completed_by_user: BelongsTo<Option<User>>,
    #[has_many]
    pub issues: HasMany<Issue>,
    #[has_many]
    pub events: HasMany<SprintEvent>,
}

#[model]
pub struct SprintEvent {
    pub id: u64,
    pub sprint_id: u64,
    pub issue_id: u64,
    pub event_type: SprintEventType,
    pub story_points: Option<f64>,
    #[default]
    pub occurred_at: Timestamp,

    #[belongs_to]
    pub sprint: BelongsTo<Sprint>,
    #[belongs_to]
    pub issue: BelongsTo<Issue>,
}

pub struct SprintPolicy;

#[policy]
impl SprintPolicy {
    pub async fn view(user: &User, sprint: &Sprint) -> laravel::Result<Access> {
        let Some(project) = Project::find(sprint.project_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        PermissionService::authorize_project(user, &project, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, sprint: &Sprint) -> laravel::Result<Access> {
        let Some(project) = Project::find(sprint.project_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        PermissionService::authorize_project(user, &project, ProjectPermission::ManageSprints).await
    }
}

#[model]
pub struct ProjectCycleCadence {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    #[default]
    pub enabled: bool,
    #[default]
    pub duration_days: i32,
    #[default]
    pub cooldown_days: i32,
    #[default]
    pub upcoming_count: i32,
    #[default]
    pub auto_rollover: bool,
    #[default]
    pub name_prefix: String,
    #[default]
    pub next_cycle_number: i32,
    pub anchor_start_date: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
}

#[factory(Sprint)]
pub struct SprintFactory;

impl SprintFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Sprint> {
        create!(Sprint {
            project: Project::factory(),
            name: format!("Sprint {}", fake.unique().alphanumeric(4)),
            state: SprintState::Future,
            position: 0,
        })
    }
}
