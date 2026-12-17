use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{FieldScreen, IssueType, Organization, Status};

#[model]
pub struct Workflow {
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
    pub statuses: HasMany<WorkflowStatus>,
    #[has_many]
    pub transitions: HasMany<WorkflowTransition>,
}

#[model]
pub struct WorkflowStatus {
    pub id: u64,
    pub workflow_id: u64,
    pub status_id: u64,
    #[default]
    pub pos_x: i32,
    #[default]
    pub pos_y: i32,
    #[default]
    pub is_initial: bool,

    #[belongs_to]
    pub workflow: BelongsTo<Workflow>,
    #[belongs_to]
    pub status: BelongsTo<Status>,
}

#[model]
pub struct WorkflowTransition {
    pub id: u64,
    pub workflow_id: u64,
    pub from_status_id: Option<u64>,
    pub to_status_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub transition_fields: Value,
    #[default]
    pub conditions: Value,
    #[default]
    pub validators: Value,
    #[default]
    pub post_functions: Value,
    pub field_screen_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub workflow: BelongsTo<Workflow>,
    #[belongs_to(foreign_key = "from_status_id")]
    pub from_status: BelongsTo<Option<Status>>,
    #[belongs_to(foreign_key = "to_status_id")]
    pub to_status: BelongsTo<Status>,
    #[belongs_to(foreign_key = "field_screen_id")]
    pub field_screen: BelongsTo<Option<FieldScreen>>,
}

#[model]
pub struct WorkflowScheme {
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
    pub entries: HasMany<WorkflowSchemeEntry>,
}

#[model]
pub struct WorkflowSchemeEntry {
    pub id: u64,
    pub workflow_scheme_id: u64,
    pub issue_type_id: Option<u64>,
    pub workflow_id: u64,

    #[belongs_to]
    pub workflow_scheme: BelongsTo<WorkflowScheme>,
    #[belongs_to(foreign_key = "issue_type_id")]
    pub issue_type: BelongsTo<Option<IssueType>>,
    #[belongs_to]
    pub workflow: BelongsTo<Workflow>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FieldRuleMode {
    #[default]
    Default,
    Required,
    ReadOnly,
    Hidden,
}

#[model]
pub struct WorkflowFieldRule {
    pub id: u64,
    pub organization_id: u64,
    pub workflow_id: u64,
    pub project_role_id: Option<u64>,
    pub issue_type_id: Option<u64>,
    pub status_id: u64,
    pub field_key: String,
    #[default]
    pub rule_mode: FieldRuleMode,
    pub author_exception_mode: Option<FieldRuleMode>,
    pub assignee_exception_mode: Option<FieldRuleMode>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub workflow: BelongsTo<Workflow>,
    #[belongs_to(foreign_key = "status_id")]
    pub status: BelongsTo<Status>,
}

#[factory(Workflow)]
pub struct WorkflowFactory;

impl WorkflowFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Workflow> {
        create!(Workflow {
            organization: Organization::factory(),
            name: format!("{} Workflow", fake.word()),
            is_default: false,
        })
    }
}

#[factory(WorkflowTransition)]
pub struct WorkflowTransitionFactory;

impl WorkflowTransitionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<WorkflowTransition> {
        create!(WorkflowTransition {
            workflow: Workflow::factory(),
            to_status: Status::factory(),
            name: fake.word(),
            transition_fields: json!([]),
            conditions: json!([]),
            validators: json!([]),
            post_functions: json!([]),
        })
    }
}

#[factory(WorkflowScheme)]
pub struct WorkflowSchemeFactory;

impl WorkflowSchemeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<WorkflowScheme> {
        create!(WorkflowScheme {
            organization: Organization::factory(),
            name: format!("{} Scheme", fake.word()),
            is_default: false,
        })
    }
}
