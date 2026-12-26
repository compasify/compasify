use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{DocsPermission, Organization, Page, PagePolicy, PageSpace, PageSpacePolicy, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageDatabaseColumnType {
    #[default]
    Text,
    Number,
    Select,
    Status,
    Date,
    Person,
    IssueLink,
    Checkbox,
    Relation,
    Rollup,
    Formula,
}

impl PageDatabaseColumnType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Select => "select",
            Self::Status => "status",
            Self::Date => "date",
            Self::Person => "person",
            Self::IssueLink => "issue_link",
            Self::Checkbox => "checkbox",
            Self::Relation => "relation",
            Self::Rollup => "rollup",
            Self::Formula => "formula",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "text" => Some(Self::Text),
            "number" => Some(Self::Number),
            "select" => Some(Self::Select),
            "status" => Some(Self::Status),
            "date" => Some(Self::Date),
            "person" => Some(Self::Person),
            "issue_link" => Some(Self::IssueLink),
            "checkbox" => Some(Self::Checkbox),
            "relation" => Some(Self::Relation),
            "rollup" => Some(Self::Rollup),
            "formula" => Some(Self::Formula),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageDatabaseViewLayout {
    #[default]
    Table,
    Board,
    Calendar,
    Gallery,
    Timeline,
}

impl PageDatabaseViewLayout {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Board => "board",
            Self::Calendar => "calendar",
            Self::Gallery => "gallery",
            Self::Timeline => "timeline",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "table" => Some(Self::Table),
            "board" => Some(Self::Board),
            "calendar" => Some(Self::Calendar),
            "gallery" => Some(Self::Gallery),
            "timeline" => Some(Self::Timeline),
            _ => None,
        }
    }
}

#[model]
pub struct PageDatabase {
    pub id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub source_page_id: Option<u64>,
    #[default]
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub columns_schema: Value,
    pub created_by_id: u64,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "space_id")]
    pub space: BelongsTo<PageSpace>,
    #[belongs_to(foreign_key = "source_page_id")]
    pub source_page: BelongsTo<Option<Page>>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
    #[has_many(foreign_key = "database_id")]
    pub views: HasMany<PageDatabaseView>,
    #[has_many(foreign_key = "database_id")]
    pub rows: HasMany<PageDatabaseEntry>,
}

#[model]
pub struct PageDatabaseView {
    pub id: u64,
    pub organization_id: u64,
    pub database_id: u64,
    pub page_id: Option<u64>,
    #[default]
    pub name: String,
    #[default]
    pub layout: PageDatabaseViewLayout,
    pub group_by_column_id: Option<String>,
    #[default]
    pub filters: Value,
    #[default]
    pub sorts: Value,
    #[default]
    pub visible_column_ids: Value,
    /// What the footer shows under each column, as `{ column_id: calculation }`.
    #[default]
    pub calculations: Value,
    /// This column and those before it stay put when the table scrolls sideways.
    pub frozen_column_id: Option<String>,
    pub created_by_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "database_id")]
    pub database: BelongsTo<PageDatabase>,
    #[belongs_to(foreign_key = "page_id")]
    pub page: BelongsTo<Option<Page>>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
}

#[model(table = "page_database_rows")]
pub struct PageDatabaseEntry {
    pub id: u64,
    pub organization_id: u64,
    pub database_id: u64,
    #[default]
    pub sort_order: String,
    #[default]
    pub cells: Value,
    pub linked_page_id: Option<u64>,
    pub created_by_id: u64,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "database_id")]
    pub database: BelongsTo<PageDatabase>,
    #[belongs_to(foreign_key = "linked_page_id")]
    pub linked_page: BelongsTo<Option<Page>>,
    #[belongs_to(foreign_key = "created_by_id")]
    pub creator: BelongsTo<User>,
}

pub struct PageDatabasePolicy;

#[policy]
impl PageDatabasePolicy {
    pub async fn view(user: &User, db: &PageDatabase) -> laravel::Result<Access> {
        let Some(space) = PageSpace::find(db.space_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if space.organization_id != db.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        if !PageSpacePolicy::has_permission(user, &space, DocsPermission::ViewSpace).await? {
            return Ok(Access::deny_as_not_found());
        }
        if let Some(source_page_id) = db.source_page_id
            && let Some(source_page) = Page::find(source_page_id).await?
            && PagePolicy::view(user, &source_page).await? != Access::allow()
        {
            return Ok(Access::deny_as_not_found());
        }
        Ok(Access::allow())
    }

    pub async fn create_in_space(user: &User, space: &PageSpace) -> laravel::Result<Access> {
        if !PageSpacePolicy::has_permission(user, space, DocsPermission::ViewSpace).await? {
            return Ok(Access::deny_as_not_found());
        }
        if PageSpacePolicy::has_permission(user, space, DocsPermission::CreateEditPages).await?
            || PageSpacePolicy::has_permission(user, space, DocsPermission::AdminSpace).await?
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "You do not have permission to create databases in this space.",
            ))
        }
    }

    pub async fn update(user: &User, db: &PageDatabase) -> laravel::Result<Access> {
        let Some(space) = PageSpace::find(db.space_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if space.organization_id != db.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        if !PageSpacePolicy::has_permission(user, &space, DocsPermission::ViewSpace).await? {
            return Ok(Access::deny_as_not_found());
        }
        if let Some(source_page_id) = db.source_page_id
            && let Some(source_page) = Page::find(source_page_id).await?
        {
            if PagePolicy::view(user, &source_page).await? != Access::allow() {
                return Ok(Access::deny_as_not_found());
            }
            let page_update = PagePolicy::update(user, &source_page).await?;
            if page_update != Access::allow() {
                return Ok(page_update);
            }
        }
        if PageSpacePolicy::has_permission(user, &space, DocsPermission::CreateEditPages).await?
            || PageSpacePolicy::has_permission(user, &space, DocsPermission::AdminSpace).await?
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to update this database."))
        }
    }

    pub async fn delete(user: &User, db: &PageDatabase) -> laravel::Result<Access> {
        let Some(space) = PageSpace::find(db.space_id).await? else {
            return Ok(Access::deny_as_not_found());
        };
        if space.organization_id != db.organization_id {
            return Ok(Access::deny_as_not_found());
        }
        if !PageSpacePolicy::has_permission(user, &space, DocsPermission::ViewSpace).await? {
            return Ok(Access::deny_as_not_found());
        }
        if let Some(source_page_id) = db.source_page_id
            && let Some(source_page) = Page::find(source_page_id).await?
            && PagePolicy::view(user, &source_page).await? != Access::allow()
        {
            return Ok(Access::deny_as_not_found());
        }
        let is_guest = PagePolicy::membership(user, db.organization_id)
            .await?
            .is_some_and(|m| m.role.is_guest());
        if is_guest {
            return Ok(Access::deny("External guests cannot delete databases."));
        }
        if db.created_by_id == user.id
            || PageSpacePolicy::has_permission(user, &space, DocsPermission::DeletePages).await?
            || PageSpacePolicy::has_permission(user, &space, DocsPermission::AdminSpace).await?
        {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to delete this database."))
        }
    }
}

#[factory(PageDatabase)]
pub struct PageDatabaseFactory;

impl PageDatabaseFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PageDatabase> {
        create!(PageDatabase {
            organization: Organization::factory(),
            space: PageSpace::factory(),
            creator: User::factory(),
            title: fake.words(2),
            columns_schema: json!([
                { "id": "title", "name": "Title", "type": "text" },
                { "id": "status", "name": "Status", "type": "status", "options": ["Todo", "In Progress", "Done"] }
            ]),
        })
    }
}

#[factory(PageDatabaseView)]
pub struct PageDatabaseViewFactory;

impl PageDatabaseViewFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<PageDatabaseView> {
        create!(PageDatabaseView {
            organization: Organization::factory(),
            database: PageDatabase::factory(),
            creator: User::factory(),
            name: "Default view",
            layout: PageDatabaseViewLayout::Table,
            filters: json!([]),
            sorts: json!([]),
            visible_column_ids: json!([]),
            calculations: json!({}),
        })
    }
}

#[factory(PageDatabaseEntry)]
pub struct PageDatabaseRowFactory;

impl PageDatabaseRowFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<PageDatabaseEntry> {
        create!(PageDatabaseEntry {
            organization: Organization::factory(),
            database: PageDatabase::factory(),
            creator: User::factory(),
            sort_order: "0|hzzzzz:",
            cells: json!({}),
        })
    }
}
