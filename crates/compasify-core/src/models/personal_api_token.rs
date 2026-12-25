use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::Dates;
use laravel::time::Timestamp;

use crate::models::User;

#[model]
pub struct PersonalApiToken {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub token_prefix: String,
    #[serde(skip)]
    pub token_hash: String,
    #[default]
    pub scopes: Json<Vec<String>>,
    pub project_ids: Option<Json<Vec<u64>>>,
    /// The MCP tools the person turned on for this key. Null offers the everyday set.
    pub mcp_tools: Option<Json<Vec<String>>>,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    /// Set while the owner keeps the key locked. The key stays listed and can be unlocked.
    pub disabled_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl PersonalApiToken {
    pub fn is_usable(&self) -> bool {
        self.disabled_at.is_none() && self.expires_at.is_none_or(|expiry| !expiry.is_past())
    }

    pub fn restricted_project_ids(&self) -> Option<&[u64]> {
        self.project_ids
            .as_ref()
            .map(|ids| ids.0.as_slice())
            .filter(|ids| !ids.is_empty())
    }

    pub fn allows_project(&self, project_id: u64) -> bool {
        match self.restricted_project_ids() {
            None => true,
            Some(allowed) => allowed.contains(&project_id),
        }
    }

    pub fn allows_scope(&self, required: &str) -> bool {
        Self::scope_satisfied(&self.scopes.0, required)
    }

    pub fn scope_satisfied(granted: &[String], required: &str) -> bool {
        scope_satisfied(granted, required)
    }
}

pub fn scope_satisfied(granted: &[String], required: &str) -> bool {
    if granted.is_empty() {
        return false;
    }

    for scope in granted {
        if scope == "*" || scope == required {
            return true;
        }
        if scope == "read" && required.starts_with("read:") {
            return true;
        }
        if scope == "write" && required.starts_with("write:") {
            return true;
        }
        if scope == "read:issues" && required == "read:comments" {
            return true;
        }
        if scope == "write:issues" && required == "write:comments" {
            return true;
        }
        if scope == "read:projects" && matches!(required, "read:sprints" | "read:webhooks" | "read:docs" | "read:goals")
        {
            return true;
        }
        if scope == "write:projects"
            && matches!(
                required,
                "write:sprints" | "write:webhooks" | "write:docs" | "write:goals"
            )
        {
            return true;
        }
    }

    false
}

#[factory(PersonalApiToken)]
pub struct PersonalApiTokenFactory;

impl PersonalApiTokenFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PersonalApiToken> {
        create!(PersonalApiToken {
            user: User::factory(),
            name: fake.words(2),
            token_prefix: "jc_test_1234",
            token_hash: fake.unique().alphanumeric(64),
            scopes: Json(vec!["read".to_owned(), "write".to_owned()]),
        })
    }
}
