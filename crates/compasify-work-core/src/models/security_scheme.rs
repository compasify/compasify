use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Organization;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SecurityMemberType {
    User,
    Group,
    ProjectRole,
    Reporter,
    Assignee,
    ProjectLead,
}

#[model]
pub struct IssueSecurityScheme {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub levels: HasMany<IssueSecurityLevel>,
}

#[model]
pub struct IssueSecurityLevel {
    pub id: u64,
    pub issue_security_scheme_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "issue_security_scheme_id")]
    pub scheme: BelongsTo<IssueSecurityScheme>,
    #[has_many(foreign_key = "issue_security_level_id")]
    pub members: HasMany<IssueSecurityLevelMember>,
}

#[model]
pub struct IssueSecurityLevelMember {
    pub id: u64,
    pub issue_security_level_id: u64,
    pub member_type: SecurityMemberType,
    pub member_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "issue_security_level_id")]
    pub level: BelongsTo<IssueSecurityLevel>,
}

#[factory(IssueSecurityScheme)]
pub struct IssueSecuritySchemeFactory;

impl IssueSecuritySchemeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<IssueSecurityScheme> {
        create!(IssueSecurityScheme {
            organization: Organization::factory(),
            name: format!("{} Security Scheme", fake.word()),
        })
    }
}

#[factory(IssueSecurityLevel)]
pub struct IssueSecurityLevelFactory;

impl IssueSecurityLevelFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<IssueSecurityLevel> {
        create!(IssueSecurityLevel {
            scheme: IssueSecurityScheme::factory(),
            name: format!("Level {}", fake.word()),
            is_default: false,
        })
    }
}
