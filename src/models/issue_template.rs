use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{IssueType, Organization, OrganizationPolicy, Priority, Project, ProjectPolicy, User};

#[model]
pub struct IssueTemplate {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub issue_type_id: Option<u64>,
    pub name: String,
    pub description: Option<String>,
    pub summary_prefix: Option<String>,
    pub description_json: Option<Value>,
    pub description_html: Option<String>,
    pub default_priority_id: Option<u64>,
    #[default]
    pub default_labels: Value,
    #[default]
    pub is_default: bool,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[belongs_to]
    pub issue_type: BelongsTo<Option<IssueType>>,
    #[belongs_to(foreign_key = "default_priority_id")]
    pub default_priority: BelongsTo<Option<Priority>>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
}

impl IssueTemplate {
    pub fn default_label_names(&self) -> Vec<String> {
        self.default_labels
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
}

pub struct IssueTemplatePolicy;

#[policy]
impl IssueTemplatePolicy {
    pub async fn view(user: &User, template: &IssueTemplate) -> laravel::Result<Access> {
        if let Some(project_id) = template.project_id {
            let Some(project) = Project::find(project_id).await? else {
                return Ok(Access::deny_as_not_found());
            };
            return ProjectPolicy::browse(user, &project).await;
        }
        let Some(org) = Organization::find(template.organization_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        OrganizationPolicy::view(user, &org).await
    }

    pub async fn manage(user: &User, template: &IssueTemplate) -> laravel::Result<Access> {
        if let Some(project_id) = template.project_id {
            let Some(project) = Project::find(project_id).await? else {
                return Ok(Access::deny_as_not_found());
            };
            return ProjectPolicy::administer(user, &project).await;
        }
        let Some(org) = Organization::find(template.organization_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        OrganizationPolicy::update(user, &org).await
    }
}

#[factory(IssueTemplate)]
pub struct IssueTemplateFactory;

impl IssueTemplateFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<IssueTemplate> {
        create!(IssueTemplate {
            organization: Organization::factory(),
            name: format!("{} Template", fake.words(2)),
            default_labels: json!([]),
            is_default: false,
        })
    }
}
