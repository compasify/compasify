use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

use crate::models::{Organization, OrganizationMember, Project, ProjectPolicy, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GoalLevel {
    Organization,
    Portfolio,
    Quarterly,
    #[default]
    Project,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    #[default]
    OnTrack,
    AtRisk,
    Behind,
    Completed,
    Paused,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum KeyResultMetricType {
    #[default]
    Percentage,
    Number,
    Currency,
    Boolean,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GoalEntityType {
    Project,
    Epic,
    Issue,
}

#[model]
pub struct Goal {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub parent_goal_id: Option<u64>,
    pub owner_id: u64,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub timeframe: String,
    #[default]
    pub level: GoalLevel,
    #[default]
    pub status: GoalStatus,
    #[default]
    pub target_value: f64,
    #[default]
    pub current_value: f64,
    #[default]
    pub progress_percent: f64,
    #[default]
    pub auto_calculate: bool,
    pub due_date: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[belongs_to(foreign_key = "parent_goal_id")]
    pub parent_goal: BelongsTo<Option<Goal>>,
    #[belongs_to(foreign_key = "owner_id")]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub key_results: HasMany<KeyResult>,
    #[has_many]
    pub links: HasMany<GoalLink>,
    #[has_many(foreign_key = "parent_goal_id")]
    pub child_goals: HasMany<Goal>,
}

#[model]
pub struct KeyResult {
    pub id: u64,
    pub organization_id: u64,
    pub goal_id: u64,
    pub owner_id: u64,
    pub title: String,
    #[default]
    pub metric_type: KeyResultMetricType,
    #[default]
    pub start_value: f64,
    #[default]
    pub target_value: f64,
    #[default]
    pub current_value: f64,
    #[default]
    pub weight: f64,
    #[default]
    pub progress_percent: f64,
    #[default]
    pub auto_calculate: bool,
    #[default]
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub goal: BelongsTo<Goal>,
    #[belongs_to(foreign_key = "owner_id")]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub links: HasMany<GoalLink>,
}

#[model]
pub struct GoalLink {
    pub id: u64,
    pub organization_id: u64,
    pub goal_id: u64,
    pub key_result_id: Option<u64>,
    pub entity_type: GoalEntityType,
    pub entity_id: u64,
    pub created_by: u64,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub goal: BelongsTo<Goal>,
    #[belongs_to(foreign_key = "key_result_id")]
    pub key_result: BelongsTo<Option<KeyResult>>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
}

pub struct GoalPolicy;

#[policy]
impl GoalPolicy {
    pub async fn view(user: &User, goal: &Goal) -> laravel::Result<Access> {
        let Some(_member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(goal.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if let Some(pid) = goal.project_id {
            let Some(project) =
                Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(goal.organization_id)).await?
            else {
                return Ok(Access::deny_as_not_found());
            };
            if ProjectPolicy::browse(user, &project).await? != Access::allow() {
                return Ok(Access::deny_as_not_found());
            }
        }

        Ok(Access::allow())
    }

    pub async fn update(user: &User, goal: &Goal) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(goal.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if let Some(pid) = goal.project_id {
            let Some(project) =
                Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(goal.organization_id)).await?
            else {
                return Ok(Access::deny_as_not_found());
            };
            if ProjectPolicy::browse(user, &project).await? != Access::allow() {
                return Ok(Access::deny_as_not_found());
            }
            if goal.owner_id == user.id
                || member.role.is_admin()
                || ProjectPolicy::administer(user, &project).await? == Access::allow()
                || ProjectPolicy::edit_issues(user, &project).await? == Access::allow()
            {
                return Ok(Access::allow());
            }
            return Ok(Access::deny(
                "Only the goal owner, an administrator, or a project editor can modify this goal.",
            ));
        }

        if goal.owner_id == user.id || member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only the goal owner or an organization administrator can modify this goal.",
            ))
        }
    }

    pub async fn delete(user: &User, goal: &Goal) -> laravel::Result<Access> {
        Self::update(user, goal).await
    }

    pub async fn create_for_project(user: &User, project: &Project) -> laravel::Result<Access> {
        let browse = ProjectPolicy::browse(user, project).await?;
        if browse != Access::allow() {
            return Ok(browse);
        }
        if ProjectPolicy::administer(user, project).await? == Access::allow()
            || ProjectPolicy::edit_issues(user, project).await? == Access::allow()
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Project edit or administer permission is required to create project goals.",
            ))
        }
    }
}

#[factory(Goal)]
pub struct GoalFactory;

impl GoalFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Goal> {
        create!(Goal {
            organization: Organization::factory(),
            owner: User::factory(),
            title: fake.sentence(),
            level: GoalLevel::Organization,
            status: GoalStatus::OnTrack,
        })
    }
}

#[factory(KeyResult)]
pub struct KeyResultFactory;

impl KeyResultFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<KeyResult> {
        create!(KeyResult {
            organization: Organization::factory(),
            goal: Goal::factory(),
            owner: User::factory(),
            title: fake.sentence(),
        })
    }
}

#[factory(GoalLink)]
pub struct GoalLinkFactory;

impl GoalLinkFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<GoalLink> {
        create!(GoalLink {
            organization: Organization::factory(),
            goal: Goal::factory(),
            entity_type: GoalEntityType::Issue,
            entity_id: 1_u64,
            creator: User::factory(),
        })
    }
}
