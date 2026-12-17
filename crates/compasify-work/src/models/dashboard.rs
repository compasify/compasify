use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Group, GroupMember, Organization, OrganizationMember, Team, TeamMember, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum DashboardLayout {
    #[serde(rename = "1_col")]
    Col1,
    #[default]
    #[serde(rename = "2_col")]
    Col2,
    #[serde(rename = "2_col_left")]
    Col2Left,
    #[serde(rename = "2_col_right")]
    Col2Right,
    #[serde(rename = "3_col")]
    Col3,
}

impl DashboardLayout {
    pub fn column_count(self) -> i32 {
        match self {
            Self::Col1 => 1,
            Self::Col2 | Self::Col2Left | Self::Col2Right => 2,
            Self::Col3 => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DashboardShareScope {
    #[default]
    Private,
    Team,
    Group,
    Organization,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GadgetType {
    AssignedToMe,
    FilterResults,
    PieChart,
    TwoDimensional,
    CreatedVsResolved,
    SprintHealth,
    SprintBurndown,
    ActivityStream,
}

#[model]
pub struct Dashboard {
    pub id: u64,
    pub organization_id: u64,
    pub owner_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub layout: DashboardLayout,
    #[default]
    pub grid_mode: String,
    #[default]
    pub share_scope: DashboardShareScope,
    pub share_target_id: Option<u64>,
    #[default]
    pub is_favorite: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "owner_id")]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub gadgets: HasMany<DashboardGadget>,
}

#[model]
pub struct DashboardGadget {
    pub id: u64,
    pub dashboard_id: u64,
    #[default]
    pub column_index: i32,
    #[default]
    pub position: i32,
    #[default]
    pub grid_x: i32,
    #[default]
    pub grid_y: i32,
    #[default]
    pub grid_w: i32,
    #[default]
    pub grid_h: i32,
    pub gadget_type: GadgetType,
    pub title: String,
    #[default]
    pub config: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub dashboard: BelongsTo<Dashboard>,
}

pub struct DashboardPolicy;

#[policy]
impl DashboardPolicy {
    pub async fn view(user: &User, dashboard: &Dashboard) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(dashboard.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if dashboard.owner_id == user.id || member.role.is_admin() {
            return Ok(Access::allow());
        }

        match dashboard.share_scope {
            DashboardShareScope::Private => Ok(Access::deny_as_not_found()),
            DashboardShareScope::Organization => Ok(Access::allow()),
            DashboardShareScope::Group => {
                let Some(gid) = dashboard.share_target_id else {
                    return Ok(Access::deny_as_not_found());
                };
                let valid_group = Group::query()
                    .filter(Group::id.eq(gid) & Group::organization_id.eq(dashboard.organization_id))
                    .exists()
                    .await?;
                if !valid_group {
                    return Ok(Access::deny_as_not_found());
                }
                let in_group = GroupMember::query()
                    .filter(GroupMember::group_id.eq(gid) & GroupMember::user_id.eq(user.id))
                    .exists()
                    .await?;
                if in_group {
                    Ok(Access::allow())
                } else {
                    Ok(Access::deny_as_not_found())
                }
            }
            DashboardShareScope::Team => {
                let Some(tid) = dashboard.share_target_id else {
                    return Ok(Access::deny_as_not_found());
                };
                let valid_team = Team::query()
                    .filter(Team::id.eq(tid) & Team::organization_id.eq(dashboard.organization_id))
                    .exists()
                    .await?;
                if !valid_team {
                    return Ok(Access::deny_as_not_found());
                }
                let in_team = TeamMember::query()
                    .filter(TeamMember::team_id.eq(tid) & TeamMember::user_id.eq(user.id))
                    .exists()
                    .await?;
                if in_team {
                    Ok(Access::allow())
                } else {
                    Ok(Access::deny_as_not_found())
                }
            }
        }
    }

    pub async fn update(user: &User, dashboard: &Dashboard) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(dashboard.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        if dashboard.owner_id == user.id || member.role.is_admin() {
            Ok(Access::allow())
        } else if dashboard.share_scope == DashboardShareScope::Private {
            Ok(Access::deny_as_not_found())
        } else {
            Ok(Access::deny(
                "Only the dashboard owner or an admin can edit this dashboard.",
            ))
        }
    }

    pub async fn delete(user: &User, dashboard: &Dashboard) -> laravel::Result<Access> {
        Self::update(user, dashboard).await
    }
}

#[factory(Dashboard)]
pub struct DashboardFactory;

impl DashboardFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Dashboard> {
        create!(Dashboard {
            organization: Organization::factory(),
            owner: User::factory(),
            name: format!("{} Dashboard", fake.word()),
            layout: DashboardLayout::Col2,
            share_scope: DashboardShareScope::Private,
            is_favorite: false,
        })
    }
}

#[factory(DashboardGadget)]
pub struct DashboardGadgetFactory;

impl DashboardGadgetFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<DashboardGadget> {
        create!(DashboardGadget {
            dashboard: Dashboard::factory(),
            column_index: 0,
            position: 0,
            gadget_type: GadgetType::AssignedToMe,
            title: "Assigned to Me",
            config: json!({ "limit": 10 }),
        })
    }
}
