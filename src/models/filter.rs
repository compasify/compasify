use laravel::auth::{Access, policy};
use laravel::db;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    Group, GroupMember, Organization, OrganizationMember, Project, ProjectPolicy, Team, TeamMember, User,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum FilterShareScope {
    #[default]
    Private,
    Project,
    Group,
    Team,
    Organization,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionFrequency {
    Hourly,
    #[default]
    Daily,
    Weekly,
    Cron,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionRecipientType {
    #[default]
    SelfOnly,
    Group,
    Users,
}

impl SubscriptionRecipientType {
    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "self" | "self_only" => Some(Self::SelfOnly),
            "group" => Some(Self::Group),
            "users" => Some(Self::Users),
            _ => None,
        }
    }

    pub fn as_wire(self) -> &'static str {
        match self {
            Self::SelfOnly => "self",
            Self::Group => "group",
            Self::Users => "users",
        }
    }
}

#[model]
pub struct SavedFilter {
    pub id: u64,
    pub organization_id: u64,
    pub owner_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub jql: String,
    #[default]
    pub columns: Value,
    #[default]
    pub share_scope: FilterShareScope,
    pub share_target_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "owner_id")]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub subscriptions: HasMany<FilterSubscription>,
}

#[derive(Clone, Debug, Serialize, Deserialize, db::FromRow)]
pub struct FilterFavorite {
    pub saved_filter_id: u64,
    pub user_id: u64,
    pub created_at: Timestamp,
}

impl FilterFavorite {
    pub async fn favorite(filter_id: u64, user_id: u64) -> laravel::Result<()> {
        let fid = filter_id as i64;
        let uid = user_id as i64;
        let now = laravel::now();
        db::query!(
            "INSERT INTO filter_favorites (saved_filter_id, user_id, created_at)
             VALUES ({fid}, {uid}, {now})
             ON CONFLICT (saved_filter_id, user_id) DO NOTHING"
        )
        .insert()
        .await?;
        Ok(())
    }

    pub async fn unfavorite(filter_id: u64, user_id: u64) -> laravel::Result<()> {
        let fid = filter_id as i64;
        let uid = user_id as i64;
        db::query!("DELETE FROM filter_favorites WHERE saved_filter_id = {fid} AND user_id = {uid}")
            .delete()
            .await?;
        Ok(())
    }

    pub async fn user_favorite_ids(user_id: u64) -> laravel::Result<Vec<u64>> {
        let uid = user_id as i64;
        let rows = db::query!("SELECT saved_filter_id FROM filter_favorites WHERE user_id = {uid}")
            .select()
            .await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            let fid: i64 = row.try_get("saved_filter_id")?;
            ids.push(fid as u64);
        }
        Ok(ids)
    }
}

#[model]
pub struct FilterSubscription {
    pub id: u64,
    pub saved_filter_id: u64,
    pub created_by: u64,
    #[default]
    pub frequency: SubscriptionFrequency,
    pub cron_expr: Option<String>,
    #[default]
    pub recipient_type: String,
    #[default]
    pub recipient_ids: Value,
    #[default]
    pub email_when_empty: bool,
    pub last_run_at: Option<Timestamp>,
    pub next_run_at: Option<Timestamp>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub saved_filter: BelongsTo<SavedFilter>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
}

pub struct SavedFilterPolicy;

#[policy]
impl SavedFilterPolicy {
    pub async fn view(user: &User, filter: &SavedFilter) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(filter.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if filter.owner_id == user.id || member.role.is_admin() {
            return Ok(Access::allow());
        }

        match filter.share_scope {
            FilterShareScope::Private => Ok(Access::deny_as_not_found()),
            FilterShareScope::Organization => Ok(Access::allow()),
            FilterShareScope::Project => {
                let Some(pid) = filter.share_target_id else {
                    return Ok(Access::deny_as_not_found());
                };
                let Some(project) =
                    Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(filter.organization_id))
                        .await?
                else {
                    return Ok(Access::deny_as_not_found());
                };
                if user.can(ProjectPolicy::browse, &project).await? {
                    Ok(Access::allow())
                } else {
                    Ok(Access::deny_as_not_found())
                }
            }
            FilterShareScope::Group => {
                let Some(gid) = filter.share_target_id else {
                    return Ok(Access::deny_as_not_found());
                };
                let valid_group = Group::query()
                    .filter(Group::id.eq(gid) & Group::organization_id.eq(filter.organization_id))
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
            FilterShareScope::Team => {
                let Some(tid) = filter.share_target_id else {
                    return Ok(Access::deny_as_not_found());
                };
                let valid_team = Team::query()
                    .filter(Team::id.eq(tid) & Team::organization_id.eq(filter.organization_id))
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

    pub async fn update(user: &User, filter: &SavedFilter) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(filter.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };
        if filter.owner_id == user.id || member.role.is_admin() {
            Ok(Access::allow())
        } else if filter.share_scope == FilterShareScope::Private {
            Ok(Access::deny_as_not_found())
        } else {
            Ok(Access::deny(
                "Only the filter owner or an admin can modify this filter.",
            ))
        }
    }

    pub async fn delete(user: &User, filter: &SavedFilter) -> laravel::Result<Access> {
        Self::update(user, filter).await
    }
}

#[factory(SavedFilter)]
pub struct SavedFilterFactory;

impl SavedFilterFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<SavedFilter> {
        create!(SavedFilter {
            organization: Organization::factory(),
            owner: User::factory(),
            name: format!("{} Filter", fake.word()),
            jql: "ORDER BY updated DESC",
            columns: json!(["key", "summary", "status", "priority", "assignee", "updated"]),
            share_scope: FilterShareScope::Private,
        })
    }
}
