use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, civil::Date};
use serde_json::Value;

use crate::models::{Issue, IssuePolicy, Organization, Project, User};

#[model]
pub struct IssueChecklistItem {
    pub id: u64,
    pub issue_id: u64,
    pub title: String,
    #[default]
    pub is_completed: bool,
    #[default]
    pub position: i32,
    pub assignee_id: Option<u64>,
    pub due_date: Option<Date>,
    pub converted_issue_id: Option<u64>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to(foreign_key = "assignee_id")]
    pub assignee: BelongsTo<Option<User>>,
    #[belongs_to(foreign_key = "converted_issue_id")]
    pub converted_issue: BelongsTo<Option<Issue>>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
}

pub struct IssueChecklistItemPolicy;

#[policy]
impl IssueChecklistItemPolicy {
    pub async fn view(user: &User, item: &IssueChecklistItem) -> laravel::Result<Access> {
        let Some(issue) = Issue::find(item.issue_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        IssuePolicy::view(user, &issue).await
    }

    pub async fn manage(user: &User, item: &IssueChecklistItem) -> laravel::Result<Access> {
        let Some(issue) = Issue::find(item.issue_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        IssuePolicy::update(user, &issue).await
    }
}

#[model]
pub struct ChecklistTemplate {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub issue_type_id: Option<u64>,
    pub name: String,
    #[default]
    pub items: Value,
    #[default]
    pub auto_apply: bool,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "project_id")]
    pub project: BelongsTo<Option<Project>>,
}

#[factory(IssueChecklistItem)]
pub struct IssueChecklistItemFactory;

impl IssueChecklistItemFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<IssueChecklistItem> {
        create!(IssueChecklistItem {
            issue: Issue::factory(),
            title: fake.sentence(),
            is_completed: false,
            position: 0,
        })
    }
}
