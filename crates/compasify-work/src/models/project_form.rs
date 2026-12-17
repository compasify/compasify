use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Issue, IssueType, Organization, Project, ProjectPolicy, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FormChannel {
    Internal,
    Public,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FormSubmissionRoute {
    #[default]
    Backlog,
    Inbox,
}

#[model]
pub struct ProjectForm {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub created_by: u64,
    pub default_reporter_id: Option<u64>,
    pub issue_type_id: u64,
    pub title: String,
    pub description: Option<String>,
    pub slug: String,
    pub public_token: String,
    #[default]
    pub fields_config: Value,
    #[default]
    pub allow_attachments: bool,
    #[default]
    pub internal_enabled: bool,
    #[default]
    pub public_enabled: bool,
    #[default]
    pub route_to_inbox: bool,
    pub blueprint_id: Option<u64>,
    pub blueprint_launch_date_field: Option<String>,
    #[default]
    pub allowed_email_domains: Value,
    #[default]
    pub branding_config: Value,
    #[default]
    pub branching_rules: Value,
    #[default]
    pub is_active: bool,
    pub confirmation_message: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
    #[belongs_to(foreign_key = "default_reporter_id")]
    pub default_reporter: BelongsTo<Option<User>>,
    #[belongs_to]
    pub issue_type: BelongsTo<IssueType>,
    #[has_many]
    pub submissions: HasMany<FormSubmission>,
}

#[model]
pub struct FormSubmission {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub project_form_id: u64,
    pub issue_id: Option<u64>,
    pub submitted_by: Option<u64>,
    pub channel: FormChannel,
    pub submitter_name: Option<String>,
    pub submitter_email: Option<String>,
    #[default]
    pub routed_to: FormSubmissionRoute,
    #[default]
    pub payload: Value,
    #[default]
    pub attachment_count: i32,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub project_form: BelongsTo<ProjectForm>,
    #[belongs_to]
    pub issue: BelongsTo<Option<Issue>>,
    #[belongs_to(foreign_key = "submitted_by")]
    pub submitter: BelongsTo<Option<User>>,
}

pub struct ProjectFormPolicy;

#[policy]
impl ProjectFormPolicy {
    pub async fn view(user: &User, form: &ProjectForm) -> laravel::Result<Access> {
        let Some(project) =
            Project::first_where(Project::id.eq(form.project_id) & Project::organization_id.eq(form.organization_id))
                .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        ProjectPolicy::browse(user, &project).await
    }

    pub async fn manage(user: &User, form: &ProjectForm) -> laravel::Result<Access> {
        let Some(project) =
            Project::first_where(Project::id.eq(form.project_id) & Project::organization_id.eq(form.organization_id))
                .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        ProjectPolicy::administer(user, &project).await
    }

    pub async fn update(user: &User, form: &ProjectForm) -> laravel::Result<Access> {
        Self::manage(user, form).await
    }

    pub async fn delete(user: &User, form: &ProjectForm) -> laravel::Result<Access> {
        Self::manage(user, form).await
    }

    pub async fn submit_internal(user: &User, form: &ProjectForm) -> laravel::Result<Access> {
        let Some(project) =
            Project::first_where(Project::id.eq(form.project_id) & Project::organization_id.eq(form.organization_id))
                .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        let browse = ProjectPolicy::browse(user, &project).await?;
        if browse != Access::allow() {
            return Ok(browse);
        }
        ProjectPolicy::create_issues(user, &project).await
    }
}

#[factory(ProjectForm)]
pub struct ProjectFormFactory;

impl ProjectFormFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ProjectForm> {
        let slug = fake.unique().alphanumeric(8).to_lowercase();
        let public_token = fake.unique().alphanumeric(32).to_lowercase();
        create!(ProjectForm {
            organization: Organization::factory(),
            project: Project::factory(),
            creator: User::factory(),
            issue_type: IssueType::factory(),
            title: format!("{} Intake", fake.word()),
            slug,
            public_token,
            fields_config: json!([]),
        })
    }
}

#[factory(FormSubmission)]
pub struct FormSubmissionFactory;

impl FormSubmissionFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<FormSubmission> {
        create!(FormSubmission {
            organization: Organization::factory(),
            project: Project::factory(),
            project_form: ProjectForm::factory(),
            channel: FormChannel::Internal,
            payload: json!({}),
        })
    }
}
