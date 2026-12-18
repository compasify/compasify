use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Issue, Organization, OrganizationPolicy, Project, ProjectPolicy, SavedFilter, Status, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BoardType {
    Scrum,
    Kanban,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BoardColumnAxis {
    #[default]
    Status,
    Assignee,
    FixVersion,
    Priority,
    Parent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SwimlaneBy {
    None,
    Epic,
    Assignee,
    Stories,
    Priority,
    Query,
    Labels,
    Subtask,
    Team,
    Project,
    IssueType,
}

#[model]
pub struct Board {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub name: String,
    #[default]
    pub board_type: BoardType,
    #[default]
    pub swimlane_by: SwimlaneBy,
    #[default]
    pub swimlane_queries: Value,
    #[default]
    pub card_layout: Value,
    pub saved_filter_id: Option<u64>,
    pub filter_jql: Option<String>,
    #[default]
    pub column_axis: BoardColumnAxis,
    #[default]
    pub is_default: bool,
    #[default]
    pub position: i32,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[belongs_to(foreign_key = "saved_filter_id")]
    pub saved_filter: BelongsTo<Option<SavedFilter>>,
    #[has_many]
    pub columns: HasMany<BoardColumn>,
    #[has_many]
    pub quick_filters: HasMany<BoardQuickFilter>,
}

pub struct BoardPolicy;

#[policy]
impl BoardPolicy {
    pub async fn view(user: &User, board: &Board) -> laravel::Result<Access> {
        if let Some(pid) = board.project_id {
            let Some(project) = Project::find(pid).await? else {
                return Ok(Access::deny_as_not_found());
            };
            return ProjectPolicy::browse(user, &project).await;
        }
        let Some(org) = Organization::find(board.organization_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        OrganizationPolicy::view(user, &org).await
    }

    pub async fn update(user: &User, board: &Board) -> laravel::Result<Access> {
        if let Some(pid) = board.project_id {
            let Some(project) = Project::find(pid).await? else {
                return Ok(Access::deny_as_not_found());
            };
            return ProjectPolicy::administer(user, &project).await;
        }
        if board.created_by == Some(user.id) {
            return Ok(Access::allow());
        }
        let Some(org) = Organization::find(board.organization_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        OrganizationPolicy::manage_schemes(user, &org).await
    }

    pub async fn delete(user: &User, board: &Board) -> laravel::Result<Access> {
        Self::update(user, board).await
    }
}

#[model]
pub struct BoardColumn {
    pub id: u64,
    pub board_id: u64,
    pub name: String,
    #[default]
    pub position: i32,
    pub min_wip: Option<i32>,
    pub max_wip: Option<i32>,
    #[default]
    pub status_ids: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub board: BelongsTo<Board>,
}

#[model]
pub struct BoardQuickFilter {
    pub id: u64,
    pub board_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub filter_spec: Value,
    pub jql: Option<String>,
    #[default]
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub board: BelongsTo<Board>,
}

#[model]
pub struct IssueStatusHistory {
    pub id: u64,
    pub issue_id: u64,
    pub from_status_id: Option<u64>,
    pub to_status_id: u64,
    #[default]
    pub entered_at: Timestamp,
    pub exited_at: Option<Timestamp>,
    pub duration_seconds: Option<i64>,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "from_status_id")]
    pub from_status: BelongsTo<Option<Status>>,
    #[belongs_to(foreign_key = "to_status_id")]
    pub to_status: BelongsTo<Status>,
}

#[factory(Board)]
pub struct BoardFactory;

impl BoardFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Board> {
        create!(Board {
            organization: Organization::factory(),
            project_id: None,
            name: format!("{} Board", fake.word()),
            board_type: BoardType::Scrum,
            swimlane_by: SwimlaneBy::None,
            swimlane_queries: json!([]),
            card_layout: json!({
                "show_key": true,
                "show_assignee": true,
                "show_priority": true,
                "show_story_points": true,
                "show_labels": true,
                "show_epic": true,
                "show_due_date": true,
                "show_flagged": true,
                "show_development": true,
            }),
        })
    }
}
