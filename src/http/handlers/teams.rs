use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationMember, Team, TeamMember, TeamPolicy, TeamRole, User};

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

#[laravel::input]
#[validate(authenticated)]
pub struct CreateTeamInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(80))]
    pub handle: Option<String>,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(max_length(24))]
    pub avatar_color: Option<String>,
}

#[laravel::input(fills = Team)]
#[validate(authenticated)]
pub struct UpdateTeamInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(24))]
    pub avatar_color: Sometimes<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddTeamMemberInput {
    #[validate(required, exists(User::id))]
    pub user_id: u64,
    #[serde(default = "default_team_role")]
    pub role: TeamRole,
}

fn default_team_role() -> TeamRole {
    TeamRole::Member
}

fn normalize_team_handle(raw: &str) -> String {
    let slug = raw.slug();
    if slug.starts_with("team-") {
        slug
    } else if slug.is_empty() {
        "team-general".to_owned()
    } else {
        format!("team-{slug}")
    }
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;

    let teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .with(Team::members.with(TeamMember::user))
        .order_by(Team::name)
        .get()
        .await?;

    let team_dtos: Vec<TeamSummaryDto> = teams
        .into_iter()
        .map(|t| {
            let members: Vec<TeamMemberDto> = t
                .members
                .iter()
                .map(|tm| TeamMemberDto {
                    id: tm.id,
                    user_id: tm.user.id,
                    name: tm.user.name.clone(),
                    email: tm.user.email.clone(),
                    avatar_url: tm.user.avatar_url(),
                    job_title: tm.user.job_title.clone(),
                    role: tm.role,
                })
                .collect();
            let member_count = members.len();
            TeamSummaryDto {
                id: t.id,
                organization_id: t.organization_id,
                name: t.name,
                handle: t.handle,
                description: t.description,
                avatar_color: t.avatar_color,
                member_count,
                members,
            }
        })
        .collect();

    Ok(inertia::render(
        "Teams/Index",
        props! {
            "organization" => org,
            "teams" => team_dtos,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<CreateTeamInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;

    let handle = normalize_team_handle(
        input
            .handle
            .as_deref()
            .filter(|h| !h.trim().is_empty())
            .unwrap_or(&input.name),
    );

    let exists = Team::query()
        .filter(Team::organization_id.eq(org.id) & Team::handle.eq(&handle))
        .exists()
        .await?;
    if exists {
        invalid!(handle => "A team with this @handle already exists in this organization.");
    }

    let team = create!(Team {
        organization_id: org.id,
        name: input.name.trim(),
        handle,
        description: input.description.as_deref(),
        avatar_color: input.avatar_color.as_deref().unwrap_or("#0C66E4"),
    })
    .await?;

    create!(TeamMember {
        team_id: team.id,
        user_id: user.id,
        role: TeamRole::Lead,
        created_at: laravel::now(),
    })
    .await?;

    inertia::flash("toast", "Team created.")?;
    Ok(redirect!(show, &team))
}

pub async fn show(Authenticated(user): Authenticated<User>, mut team: Team) -> laravel::Result<Page> {
    user.authorize(TeamPolicy::view, &team).await?;
    team.load(Team::members.with(TeamMember::user)).await?;

    let can_manage = user.can(TeamPolicy::manage_members, &team).await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(team.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let org_users: Vec<_> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let members: Vec<TeamMemberDto> = team
        .members
        .iter()
        .map(|tm| TeamMemberDto {
            id: tm.id,
            user_id: tm.user.id,
            name: tm.user.name.clone(),
            email: tm.user.email.clone(),
            avatar_url: tm.user.avatar_url(),
            job_title: tm.user.job_title.clone(),
            role: tm.role,
        })
        .collect();

    Ok(inertia::render(
        "Teams/Show",
        props! {
            "team" => TeamSummaryDto {
                id: team.id,
                organization_id: team.organization_id,
                name: team.name,
                handle: team.handle,
                description: team.description,
                avatar_color: team.avatar_color,
                member_count: members.len(),
                members,
            },
            "orgUsers" => org_users,
            "canManage" => can_manage,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut team: Team,
    Valid(input): Valid<UpdateTeamInput>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::update, &team).await?;

    update!(team { ..input }).await?;
    inertia::flash("toast", "Team updated.")?;
    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::delete, &team).await?;

    team.delete().await?;
    inertia::flash("toast", "Team deleted.")?;
    Ok(redirect!(index))
}

pub async fn add_member(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Valid(input): Valid<AddTeamMemberInput>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::manage_members, &team).await?;

    let in_org = OrganizationMember::query()
        .filter(
            OrganizationMember::organization_id.eq(team.organization_id)
                & OrganizationMember::user_id.eq(input.user_id),
        )
        .exists()
        .await?;
    if !in_org {
        invalid!(user_id => "User must belong to this organization.");
    }

    if let Some(mut existing) =
        TeamMember::first_where(TeamMember::team_id.eq(team.id) & TeamMember::user_id.eq(input.user_id)).await?
    {
        update!(existing { role: input.role }).await?;
    } else {
        create!(TeamMember {
            team_id: team.id,
            user_id: input.user_id,
            role: input.role,
            created_at: laravel::now(),
        })
        .await?;
    }

    inertia::flash("toast", "Team member updated.")?;
    Ok(Redirect::back())
}

pub async fn remove_member(
    Authenticated(user): Authenticated<User>,
    team: Team,
    Params((_, member_user_id)): Params<(u64, u64)>,
) -> laravel::Result<Redirect> {
    user.authorize(TeamPolicy::manage_members, &team).await?;

    TeamMember::query()
        .filter(TeamMember::team_id.eq(team.id) & TeamMember::user_id.eq(member_user_id))
        .delete()
        .await?;

    inertia::flash("toast", "Member removed from team.")?;
    Ok(Redirect::back())
}
