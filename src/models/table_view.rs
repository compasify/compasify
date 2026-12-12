use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{Organization, Project, ProjectPolicy, User};

#[model]
pub struct TableView {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub created_by: u64,
    pub name: String,
    #[default]
    pub is_default: bool,
    #[default]
    pub is_shared: bool,
    #[default]
    pub columns_config: Value,
    #[default]
    pub formula_columns: Value,
    #[default]
    pub rollup_columns: Value,
    pub group_by: Option<String>,
    #[default]
    pub sort_config: Value,
    #[default]
    pub conditional_rules: Value,
    #[default]
    pub filters_config: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
}

pub struct TableViewPolicy;

#[policy]
impl TableViewPolicy {
    pub async fn view(user: &User, view: &TableView) -> laravel::Result<Access> {
        let Some(project) =
            Project::first_where(Project::id.eq(view.project_id) & Project::organization_id.eq(view.organization_id))
                .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        let browse = ProjectPolicy::browse(user, &project).await?;
        if browse != Access::allow() {
            return Ok(Access::deny_as_not_found());
        }

        if !view.is_shared && view.created_by != user.id {
            return Ok(Access::deny_as_not_found());
        }

        Ok(Access::allow())
    }

    pub async fn update(user: &User, view: &TableView) -> laravel::Result<Access> {
        let Some(project) =
            Project::first_where(Project::id.eq(view.project_id) & Project::organization_id.eq(view.organization_id))
                .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        let browse = ProjectPolicy::browse(user, &project).await?;
        if browse != Access::allow() {
            return Ok(Access::deny_as_not_found());
        }

        if view.created_by == user.id || ProjectPolicy::administer(user, &project).await? == Access::allow() {
            Ok(Access::allow())
        } else if !view.is_shared {
            Ok(Access::deny_as_not_found())
        } else {
            Ok(Access::deny(
                "Only the view creator or a project administrator can modify this table view.",
            ))
        }
    }

    pub async fn delete(user: &User, view: &TableView) -> laravel::Result<Access> {
        Self::update(user, view).await
    }
}

#[factory(TableView)]
pub struct TableViewFactory;

impl TableViewFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<TableView> {
        create!(TableView {
            organization: Organization::factory(),
            project: Project::factory(),
            creator: User::factory(),
            name: format!("{} View", fake.word()),
            is_default: false,
            is_shared: true,
            columns_config: json!([]),
            formula_columns: json!([]),
            rollup_columns: json!([]),
            sort_config: json!([]),
            conditional_rules: json!([]),
            filters_config: json!({}),
        })
    }
}
