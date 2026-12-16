use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{Organization, OrganizationMember, Project, ProjectPermission, ProjectTemplate, User};
use crate::services::permissions::PermissionService;

#[model(table = "project_templates")]
pub struct OrganizationProjectTemplate {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub slug: String,
    #[default]
    pub category: String,
    pub description: Option<String>,
    #[default]
    pub icon: String,
    #[default]
    pub color: String,
    #[default]
    pub base_template: ProjectTemplate,
    #[default]
    pub blueprint_json: Value,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
}

pub struct OrganizationProjectTemplatePolicy;

#[policy]
impl OrganizationProjectTemplatePolicy {
    pub async fn view(user: &User, template: &OrganizationProjectTemplate) -> laravel::Result<Access> {
        let is_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(template.organization_id)
                    & OrganizationMember::user_id.eq(user.id),
            )
            .exists()
            .await?;

        if is_member {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn create(user: &User, project: &Project) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            return Ok(Access::allow());
        }

        PermissionService::authorize_project(user, project, ProjectPermission::AdministerProjects).await
    }

    pub async fn delete(user: &User, template: &OrganizationProjectTemplate) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(template.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() || template.created_by == Some(user.id) {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization administrators or the template creator can delete this template.",
            ))
        }
    }
}

#[factory(OrganizationProjectTemplate)]
pub struct OrganizationProjectTemplateFactory;

impl OrganizationProjectTemplateFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<OrganizationProjectTemplate> {
        let name = fake.words(2);
        let slug = format!("{}-{}", name.slug(), fake.unique().alphanumeric(4).to_lowercase());
        create!(OrganizationProjectTemplate {
            organization: Organization::factory(),
            name,
            slug,
            category: "custom",
            icon: "folder-kanban",
            color: "#0C66E4",
            base_template: ProjectTemplate::Scrum,
            blueprint_json: json!({}),
        })
    }
}
