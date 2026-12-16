use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Organization, OrganizationMember, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TeamRole {
    Lead,
    Member,
}

#[derive(Serialize)]
pub struct TeamMemberDto {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
    pub job_title: Option<String>,
    pub role: TeamRole,
}

#[derive(Serialize)]
pub struct TeamSummaryDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub handle: String,
    pub description: Option<String>,
    pub avatar_color: String,
    pub member_count: usize,
    pub members: Vec<TeamMemberDto>,
}

#[model]
pub struct Team {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub handle: String,
    pub description: Option<String>,
    #[default]
    pub avatar_color: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub members: HasMany<TeamMember>,
}

#[model]
pub struct TeamMember {
    pub id: u64,
    pub team_id: u64,
    pub user_id: u64,
    #[default]
    pub role: TeamRole,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub team: BelongsTo<Team>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

pub struct TeamPolicy;

#[policy]
impl TeamPolicy {
    pub async fn view(user: &User, team: &Team) -> laravel::Result<Access> {
        let is_org_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(team.organization_id) & OrganizationMember::user_id.eq(user.id),
            )
            .exists()
            .await?;

        if is_org_member {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn update(user: &User, team: &Team) -> laravel::Result<Access> {
        Self::require_lead_or_org_admin(user, team).await
    }

    pub async fn manage_members(user: &User, team: &Team) -> laravel::Result<Access> {
        Self::require_lead_or_org_admin(user, team).await
    }

    pub async fn delete(user: &User, team: &Team) -> laravel::Result<Access> {
        Self::require_lead_or_org_admin(user, team).await
    }
}

impl TeamPolicy {
    async fn require_lead_or_org_admin(user: &User, team: &Team) -> laravel::Result<Access> {
        let Some(org_member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(team.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if org_member.role.is_admin() {
            return Ok(Access::allow());
        }

        let is_team_lead = TeamMember::query()
            .filter(
                TeamMember::team_id.eq(team.id) & TeamMember::user_id.eq(user.id) & TeamMember::role.eq(TeamRole::Lead),
            )
            .exists()
            .await?;

        if is_team_lead {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only team leads or organization administrators can manage this team.",
            ))
        }
    }
}

#[factory(Team)]
pub struct TeamFactory;

impl TeamFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Team> {
        create!(Team {
            organization: Organization::factory(),
            name: fake.words(2),
            handle: format!("team-{}", fake.unique().slug()),
            avatar_color: "#0C66E4",
        })
    }
}

#[factory(TeamMember)]
pub struct TeamMemberFactory;

impl TeamMemberFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<TeamMember> {
        create!(TeamMember {
            team: Team::factory(),
            user: User::factory(),
            role: TeamRole::Member,
            created_at: laravel::now(),
        })
    }
}
