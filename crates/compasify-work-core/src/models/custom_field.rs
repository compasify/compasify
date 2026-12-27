use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Issue, Organization};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CustomFieldType {
    ShortText,
    Paragraph,
    Number,
    Date,
    Datetime,
    SingleSelect,
    MultiSelect,
    Checkbox,
    Radio,
    UserPicker,
    MultiUserPicker,
    Url,
    Labels,
    Formula,
    Rollup,
    Currency,
    IssueRelation,
    CascadingSelect,
    KeyValueList,
    ProgressBar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CustomFieldEntityScope {
    #[default]
    Issue,
    Project,
    Version,
    Worklog,
}

impl From<CustomFieldType> for cql::CustomFieldType {
    fn from(value: CustomFieldType) -> Self {
        match value {
            CustomFieldType::ShortText => Self::ShortText,
            CustomFieldType::Paragraph => Self::Paragraph,
            CustomFieldType::Number => Self::Number,
            CustomFieldType::Date => Self::Date,
            CustomFieldType::Datetime => Self::Datetime,
            CustomFieldType::SingleSelect => Self::SingleSelect,
            CustomFieldType::MultiSelect => Self::MultiSelect,
            CustomFieldType::Checkbox => Self::Checkbox,
            CustomFieldType::Radio => Self::Radio,
            CustomFieldType::UserPicker => Self::UserPicker,
            CustomFieldType::MultiUserPicker => Self::MultiUserPicker,
            CustomFieldType::Url => Self::Url,
            CustomFieldType::Labels => Self::Labels,
            CustomFieldType::Formula => Self::Formula,
            CustomFieldType::Rollup => Self::Rollup,
            CustomFieldType::Currency => Self::Currency,
            CustomFieldType::IssueRelation => Self::IssueRelation,
            CustomFieldType::CascadingSelect => Self::CascadingSelect,
            CustomFieldType::KeyValueList => Self::KeyValueList,
            CustomFieldType::ProgressBar => Self::ProgressBar,
        }
    }
}

#[model]
pub struct CustomField {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub description: Option<String>,
    #[default]
    pub options: Value,
    #[default]
    pub formula_config: Value,
    #[default]
    pub is_computed: bool,
    pub option_bundle_id: Option<u64>,
    #[default]
    pub entity_scope: CustomFieldEntityScope,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub contexts: HasMany<CustomFieldContext>,
}

#[model]
pub struct CustomFieldContext {
    pub id: u64,
    pub custom_field_id: u64,
    pub project_ids: Option<Value>,
    pub issue_type_ids: Option<Value>,
    pub default_value: Option<Value>,
    #[default]
    pub is_required: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub custom_field: BelongsTo<CustomField>,
}

#[model]
pub struct IssueCustomFieldValue {
    pub id: u64,
    pub issue_id: u64,
    pub custom_field_id: u64,
    pub value_json: Option<Value>,
    pub value_text: Option<String>,
    pub value_number: Option<f64>,
    pub value_date: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to]
    pub custom_field: BelongsTo<CustomField>,
}

#[model]
pub struct CustomFieldOptionBundle {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub options: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

#[model]
pub struct EntityCustomFieldValue {
    pub id: u64,
    pub organization_id: u64,
    pub entity_type: String,
    pub entity_id: u64,
    pub custom_field_id: u64,
    pub value_json: Option<Value>,
    pub value_text: Option<String>,
    pub value_number: Option<f64>,
    pub value_date: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub custom_field: BelongsTo<CustomField>,
}

#[model]
pub struct CustomFieldStateMachine {
    pub id: u64,
    pub organization_id: u64,
    pub custom_field_id: u64,
    pub from_value: Option<String>,
    pub to_value: String,
    #[default]
    pub allowed_role_ids: Value,
    pub guard_cql: Option<String>,
    #[default]
    pub require_comment: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub custom_field: BelongsTo<CustomField>,
}

#[model]
pub struct FieldScreen {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub fields_config: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

#[model]
pub struct FieldScreenScheme {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub create_screen_id: Option<u64>,
    pub edit_screen_id: Option<u64>,
    pub view_screen_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "create_screen_id")]
    pub create_screen: BelongsTo<Option<FieldScreen>>,
    #[belongs_to(foreign_key = "edit_screen_id")]
    pub edit_screen: BelongsTo<Option<FieldScreen>>,
    #[belongs_to(foreign_key = "view_screen_id")]
    pub view_screen: BelongsTo<Option<FieldScreen>>,
}

#[factory(CustomField)]
pub struct CustomFieldFactory;

impl CustomFieldFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<CustomField> {
        let slug = fake.unique().alphanumeric(8).to_lowercase();
        create!(CustomField {
            organization: Organization::factory(),
            name: format!("Custom {}", fake.word()),
            field_key: format!("cf_{slug}"),
            field_type: CustomFieldType::ShortText,
            options: json!([]),
        })
    }
}

#[factory(FieldScreen)]
pub struct FieldScreenFactory;

impl FieldScreenFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<FieldScreen> {
        create!(FieldScreen {
            organization: Organization::factory(),
            name: format!("{} Screen", fake.word()),
            fields_config: json!([]),
        })
    }
}
