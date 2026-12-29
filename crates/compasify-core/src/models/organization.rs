use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Group, GroupMember, PermissionScheme, Project, ProjectRole, SystemSetting, Team, User};
use crate::services::organization_lifecycle;

fn default_create_project_mode() -> String {
    "admins_only".to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgGlobalPermissions {
    #[serde(default = "default_create_project_mode")]
    pub create_project_mode: String,
    #[serde(default)]
    pub create_project_group_ids: Vec<u64>,
    #[serde(default)]
    pub create_project_user_ids: Vec<u64>,
}

impl Default for OrgGlobalPermissions {
    fn default() -> Self {
        Self {
            create_project_mode: default_create_project_mode(),
            create_project_group_ids: Vec::new(),
            create_project_user_ids: Vec::new(),
        }
    }
}

impl OrgGlobalPermissions {
    pub fn normalized(mut self) -> Self {
        self.create_project_mode = match self.create_project_mode.trim() {
            "all_members" => "all_members".to_owned(),
            "selected" => "selected".to_owned(),
            _ => "admins_only".to_owned(),
        };
        self.create_project_group_ids.sort_unstable();
        self.create_project_group_ids.dedup();
        self.create_project_user_ids.sort_unstable();
        self.create_project_user_ids.dedup();
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OrgRole {
    Owner,
    Admin,
    Member,
    Guest,
}

impl OrgRole {
    pub fn is_admin(&self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }

    pub fn is_guest(&self) -> bool {
        matches!(self, Self::Guest)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
            Self::Guest => "guest",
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
    pub disabled_at: Option<Timestamp>,
    pub deletion_due_at: Option<Timestamp>,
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

impl Organization {
    pub fn global_permissions(&self) -> OrgGlobalPermissions {
        self.settings
            .get("global_permissions")
            .cloned()
            .and_then(|v| serde_json::from_value::<OrgGlobalPermissions>(v).ok())
            .map(OrgGlobalPermissions::normalized)
            .unwrap_or_default()
    }

    pub fn with_global_permissions_settings(&self, perms: &OrgGlobalPermissions) -> Value {
        let mut obj = match &self.settings {
            Value::Object(map) => map.clone(),
            _ => serde_json::Map::new(),
        };
        obj.insert("global_permissions".to_owned(), json!(perms.clone().normalized()));
        Value::Object(obj)
    }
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

    /// Disable, delete and restore. Asked of disabled organizations too, so it reads the stored
    /// membership instead of `organization_members`.
    pub async fn manage_lifecycle(user: &User, organization: &Organization) -> laravel::Result<Access> {
        if user.is_super_admin {
            return Ok(Access::allow());
        }
        match organization_lifecycle::stored_role(user.id, organization.id)
            .await?
            .as_deref()
        {
            Some("owner") => Ok(Access::allow()),
            Some(_) if organization.disabled_at.is_none() => {
                Ok(Access::deny("Only organization owners can perform this action."))
            }
            _ => Ok(Access::deny_as_not_found()),
        }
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
        let Some(member) = Self::membership(user, organization).await? else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_guest() {
            return Ok(Access::deny("External guests cannot create projects."));
        }

        if member.role.is_admin() {
            return Ok(Access::allow());
        }

        let perms = organization.global_permissions();
        if perms.create_project_mode == "all_members" {
            return Ok(Access::allow());
        }

        if perms.create_project_user_ids.contains(&user.id) {
            return Ok(Access::allow());
        }

        if !perms.create_project_group_ids.is_empty() {
            let valid_org_group_ids: Vec<u64> = Group::query()
                .filter(Group::organization_id.eq(organization.id) & Group::id.is_in(perms.create_project_group_ids))
                .pluck(Group::id)
                .await?;
            if !valid_org_group_ids.is_empty()
                && GroupMember::query()
                    .filter(GroupMember::user_id.eq(user.id) & GroupMember::group_id.is_in(valid_org_group_ids))
                    .exists()
                    .await?
            {
                return Ok(Access::allow());
            }
        }

        Ok(Access::deny(
            "Only authorized organization members can create projects.",
        ))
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
