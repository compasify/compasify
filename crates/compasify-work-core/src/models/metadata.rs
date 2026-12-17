use laravel::db;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

use crate::models::{Organization, Project, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum StatusCategory {
    ToDo,
    InProgress,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VersionStatus {
    Unreleased,
    Released,
    Archived,
}

#[model]
pub struct OrganizationHierarchyLevel {
    pub id: u64,
    pub organization_id: u64,
    pub level: i32,
    pub name: String,
    pub slug: String,
    #[default]
    pub is_subtask_level: bool,
    #[default]
    pub color: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

impl OrganizationHierarchyLevel {
    pub async fn ensure_defaults(organization_id: u64) -> laravel::Result<Vec<Self>> {
        let existing = Self::query()
            .filter(Self::organization_id.eq(organization_id))
            .order_by(Self::level.asc())
            .get()
            .await?;
        if !existing.is_empty() {
            return Ok(existing);
        }
        for (level, name, slug, is_subtask, color) in [
            (0, "Sub-task", "sub-task", true, "#4BADE8"),
            (1, "Standard", "standard", false, "#0C66E4"),
            (2, "Epic", "epic", false, "#8F7EE7"),
        ] {
            let org_id = organization_id as i64;
            laravel::db::query!(
                "INSERT INTO organization_hierarchy_levels (organization_id, level, name, slug, is_subtask_level, color)
                 VALUES ({org_id}, {level}, {name}, {slug}, {is_subtask}, {color})
                 ON CONFLICT (organization_id, level) DO NOTHING"
            )
            .statement()
            .await?;
        }
        Self::query()
            .filter(Self::organization_id.eq(organization_id))
            .order_by(Self::level.asc())
            .get()
            .await
    }
}

#[model]
pub struct IssueType {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    #[default]
    pub icon: String,
    #[default]
    pub color: String,
    #[default]
    pub hierarchy_level: i32,
    #[default]
    pub is_subtask: bool,
    #[default]
    pub is_system: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

impl IssueType {
    /// Issue types offered by a project, plus any `keep_ids` still referenced by its existing issues.
    pub async fn for_project(project: &Project, keep_ids: &[u64]) -> laravel::Result<Vec<IssueType>> {
        let types = IssueType::query()
            .filter(IssueType::organization_id.eq(project.organization_id))
            .order_by(IssueType::hierarchy_level.desc())
            .order_by(IssueType::id)
            .get()
            .await?;
        Ok(types
            .into_iter()
            .filter(|t| project.allows_issue_type(t.id) || keep_ids.contains(&t.id))
            .collect())
    }

    /// Picks `preferred_slug` when the project offers it, otherwise its first standard-level type.
    pub async fn default_for_project(project: &Project, preferred_slug: &str) -> laravel::Result<Option<IssueType>> {
        let types = Self::for_project(project, &[]).await?;
        if let Some(found) = types.iter().find(|t| t.slug == preferred_slug) {
            return Ok(Some(found.clone()));
        }
        Ok(types
            .into_iter()
            .filter(|t| t.hierarchy_level == 1 && !t.is_subtask)
            .min_by_key(|t| t.id))
    }

    pub async fn subtask_for_project(project: &Project) -> laravel::Result<Option<IssueType>> {
        Ok(Self::for_project(project, &[])
            .await?
            .into_iter()
            .find(|t| t.is_subtask))
    }
}

#[model]
pub struct Status {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub slug: String,
    #[default]
    pub category: StatusCategory,
    pub description: Option<String>,
    #[default]
    pub is_system: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

impl Status {
    pub async fn insert_if_slug_available(
        organization_id: u64,
        name: &str,
        slug: &str,
        category: StatusCategory,
        description: Option<&str>,
    ) -> laravel::Result<Option<Self>> {
        let organization_id = organization_id as i64;
        let now: Timestamp = laravel::now().into();
        db::query!(
            "INSERT INTO statuses (organization_id, name, slug, category, description, created_at, updated_at)
             VALUES ({organization_id}, {name}, {slug}, {category}, {description}, {now}, {now})
             ON CONFLICT (organization_id, slug) DO NOTHING RETURNING *"
        )
        .select_one_as::<Self>()
        .await
    }
}

#[model]
pub struct Priority {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub slug: String,
    #[default]
    pub rank: i32,
    #[default]
    pub color: String,
    #[default]
    pub icon: String,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

#[model]
pub struct Resolution {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

#[model]
pub struct Label {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub color: Option<String>,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

#[model]
pub struct Component {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub lead_id: Option<u64>,
    #[default]
    pub default_assignee_type: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "lead_id")]
    pub lead: BelongsTo<Option<User>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VersionSharingScope {
    #[default]
    None,
    Descendants,
    Hierarchy,
    Tree,
    System,
}

#[model]
pub struct Version {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub status: VersionStatus,
    #[default]
    pub sharing_scope: VersionSharingScope,
    pub start_date: Option<Date>,
    pub release_date: Option<Date>,
    pub released_at: Option<Timestamp>,
    pub lead_id: Option<u64>,
    pub release_notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "lead_id")]
    pub lead: BelongsTo<Option<User>>,
}

#[factory(IssueType)]
pub struct IssueTypeFactory;

impl IssueTypeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<IssueType> {
        let name = fake.unique().word();
        let slug = name.slug();
        create!(IssueType {
            organization: Organization::factory(),
            name,
            slug,
            icon: "check-square",
            color: "#4BADE8",
            hierarchy_level: 1,
            is_subtask: false,
            is_system: false,
        })
    }
}

#[factory(Status)]
pub struct StatusFactory;

impl StatusFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Status> {
        let name = fake.unique().word();
        let slug = name.slug();
        create!(Status {
            organization: Organization::factory(),
            name,
            slug,
            category: StatusCategory::ToDo,
            is_system: false,
        })
    }
}

#[factory(Priority)]
pub struct PriorityFactory;

impl PriorityFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Priority> {
        let name = fake.unique().word();
        let slug = name.slug();
        create!(Priority {
            organization: Organization::factory(),
            name,
            slug,
            rank: 3,
            color: "#E56910",
            icon: "equal",
            is_default: false,
        })
    }
}

#[factory(Resolution)]
pub struct ResolutionFactory;

impl ResolutionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Resolution> {
        let name = fake.unique().word();
        let slug = name.slug();
        create!(Resolution {
            organization: Organization::factory(),
            name,
            slug,
            is_default: false,
        })
    }
}

#[factory(Label)]
pub struct LabelFactory;

impl LabelFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Label> {
        create!(Label {
            organization: Organization::factory(),
            name: fake.unique().slug(),
            color: Some("#0C66E4"),
        })
    }
}

#[factory(Component)]
pub struct ComponentFactory;

impl ComponentFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Component> {
        create!(Component {
            project: Project::factory(),
            name: fake.unique().word(),
            default_assignee_type: "project_default",
        })
    }
}

#[factory(Version)]
pub struct VersionFactory;

impl VersionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Version> {
        create!(Version {
            project: Project::factory(),
            name: format!("v1.0.{}", fake.unique().alphanumeric(6)),
            status: VersionStatus::Unreleased,
        })
    }
}
