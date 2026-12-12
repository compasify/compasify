use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Group, PermissionScheme, Project, ProjectRole, SystemSetting, Team, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OrgRole {
    Owner,
    Admin,
    Member,
}

impl OrgRole {
    pub fn is_admin(&self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
        }
    }
}

#[model]
pub struct Organization {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub icon_path: Option<String>,
    #[default]
    pub settings: Value,
    #[default]
    pub require_two_factor: bool,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
    #[has_many]
    pub members: HasMany<OrganizationMember>,
    #[has_many]
    pub invitations: HasMany<OrganizationInvitation>,
    #[has_many]
    pub groups: HasMany<Group>,
    #[has_many]
    pub teams: HasMany<Team>,
    #[has_many]
    pub permission_schemes: HasMany<PermissionScheme>,
    #[has_many]
    pub project_roles: HasMany<ProjectRole>,
    #[has_many]
    pub projects: HasMany<Project>,
}

#[model]
pub struct OrganizationMember {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    #[default]
    pub role: OrgRole,
    #[default]
    pub joined_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct OrganizationInvitation {
    pub id: u64,
    pub organization_id: u64,
    pub email: Option<String>,
    #[default]
    pub role: OrgRole,
    #[serde(skip)]
    pub token_hash: String,
    #[default]
    pub is_link_invite: bool,
    pub max_uses: Option<i32>,
    #[default]
    pub use_count: i32,
    pub invited_by: u64,
    pub expires_at: Timestamp,
    pub accepted_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "invited_by")]
    pub inviter: BelongsTo<User>,
}

pub struct OrganizationPolicy;

#[policy]
impl OrganizationPolicy {
    pub async fn create(user: &User) -> laravel::Result<bool> {
        Ok(user.is_super_admin || SystemSetting::current().await?.allow_self_service_organizations)
    }

    pub async fn view(user: &User, organization: &Organization) -> laravel::Result<Access> {
        let is_member = Self::membership(user, organization).await?.is_some();
        if is_member {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn update(user: &User, organization: &Organization) -> laravel::Result<Access> {
        Self::require_admin(user, organization).await
    }

    pub async fn manage_members(user: &User, organization: &Organization) -> laravel::Result<Access> {
        Self::require_admin(user, organization).await
    }

    pub async fn manage_groups(user: &User, organization: &Organization) -> laravel::Result<Access> {
        Self::require_admin(user, organization).await
    }

    pub async fn manage_schemes(user: &User, organization: &Organization) -> laravel::Result<Access> {
        Self::require_admin(user, organization).await
    }

    pub async fn create_project(user: &User, organization: &Organization) -> laravel::Result<Access> {
        Self::require_admin(user, organization).await
    }
}

impl OrganizationPolicy {
    pub async fn membership(user: &User, organization: &Organization) -> laravel::Result<Option<OrganizationMember>> {
        OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(organization.id) & OrganizationMember::user_id.eq(user.id),
        )
        .await
    }

    async fn require_admin(user: &User, organization: &Organization) -> laravel::Result<Access> {
        let Some(member) = Self::membership(user, organization).await? else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization owners or administrators can perform this action.",
            ))
        }
    }
}

#[factory(Organization)]
pub struct OrganizationFactory;

impl OrganizationFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Organization> {
        create!(Organization {
            name: fake.company(),
            slug: fake.unique().slug(),
            creator: User::factory(),
        })
    }
}

#[factory(OrganizationMember)]
pub struct OrganizationMemberFactory;

impl OrganizationMemberFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<OrganizationMember> {
        create!(OrganizationMember {
            organization: Organization::factory(),
            user: User::factory(),
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
    }
}
