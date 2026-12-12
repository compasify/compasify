use std::collections::HashSet;

use laravel::http::Created;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::http::handlers::teams::{TeamMemberDto, TeamSummaryDto};
use crate::models::{Project, ProjectPolicy, ProjectTeam, Team, TeamMember, User};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct LinkProjectTeamInput {
    #[validate(required)]
    pub team_id: u64,
}

fn to_team_summary_dto(team: Team) -> TeamSummaryDto {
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
    let member_count = members.len();
    TeamSummaryDto {
        id: team.id,
        organization_id: team.organization_id,
        name: team.name,
        handle: team.handle,
        description: team.description,
        avatar_color: team.avatar_color,
        member_count,
        members,
    }
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let linked_ids: HashSet<u64> = ProjectTeam::query()
        .filter(ProjectTeam::project_id.eq(project.id) & ProjectTeam::organization_id.eq(project.organization_id))
        .pluck(ProjectTeam::team_id)
        .await?
        .into_iter()
        .collect();

    let org_teams = Team::query()
        .filter(Team::organization_id.eq(project.organization_id))
        .with(Team::members.with(TeamMember::user))
        .order_by(Team::name)
        .get()
        .await?;

    let mut contributing = Vec::new();
    let mut available = Vec::new();
    for team in org_teams {
        let is_linked = linked_ids.contains(&team.id);
        let dto = to_team_summary_dto(team);
        if is_linked {
            contributing.push(dto);
        } else {
            available.push(dto);
        }
    }

    Ok(Json(json!({
        "contributingTeams": contributing,
        "availableTeams": available,
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<LinkProjectTeamInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let Some(team) =
        Team::first_where(Team::id.eq(form.team_id) & Team::organization_id.eq(project.organization_id)).await?
    else {
        invalid!(team_id => "Selected team does not belong to this organization.");
    };

    let exists = ProjectTeam::query()
        .filter(ProjectTeam::project_id.eq(project.id) & ProjectTeam::team_id.eq(team.id))
        .exists()
        .await?;

    if !exists {
        create!(ProjectTeam {
            organization_id: project.organization_id,
            project_id: project.id,
            team_id: team.id,
            created_by: Some(user.id),
        })
        .await?;

        let _ = AuditLogger::record_from_request(
            &request,
            project.organization_id,
            user.id,
            "projects",
            "project.team_linked",
            Some("Project"),
            Some(project.id),
            format!("Linked team {} to project {}", team.name, project.key),
            json!({ "team_id": team.id, "team_name": team.name }),
        )
        .await;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "linked": true,
            "team_id": team.id,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("{} linked to project.", team.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    team: Team,
    request: Request,
) -> laravel::Result<Response> {
    if team.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;

    ProjectTeam::query()
        .filter(ProjectTeam::project_id.eq(project.id) & ProjectTeam::team_id.eq(team.id))
        .delete()
        .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        project.organization_id,
        user.id,
        "projects",
        "project.team_unlinked",
        Some("Project"),
        Some(project.id),
        format!("Unlinked team {} from project {}", team.name, project.key),
        json!({ "team_id": team.id, "team_name": team.name }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "unlinked": true, "team_id": team.id })).into_response());
    }

    inertia::flash("toast", format!("{} unlinked from project.", team.name))?;
    Ok(Redirect::back().into_response())
}
