use std::collections::{BTreeMap, HashSet};

use laravel::db;
use laravel::inertia::{self, props};
use laravel::model::row;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{CapacityRate, OrganizationMember, Project, ProjectPolicy, ProjectTeam, Sprint, User};

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let admin = user.can(ProjectPolicy::administer, &project).await?;
    let issues = super::visible(&user, &project).await?;
    let ids: HashSet<_> = issues.iter().map(|i| i.id).collect();
    let tasks: Vec<_> = issues.iter().map(|i| super::task_data(i, &ids)).collect();
    let resources = roster(&project).await?;
    let mut rates = Vec::new();
    for rate in CapacityRate::query()
        .filter(CapacityRate::project_id.eq(project.id))
        .order_by(CapacityRate::effective_from.asc())
        .get()
        .await?
    {
        if resources.contains_key(&rate.resource) {
            rates.push(
                json!({"resource":rate.resource,"from":rate.effective_from,"minutes":rate.minutes,"points":rate.points,
                "cents":if admin {rate.hourly_cents} else {None}}),
            );
        }
    }
    let mut sprints = Vec::<Value>::new();
    for sprint in Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.asc())
        .get()
        .await?
    {
        sprints.push(
            json!({"id":sprint.id,"name":sprint.name,"start":sprint.start_date.map(|t| t.format("%Y-%m-%d")),
            "end":sprint.end_date.map(|t| t.format("%Y-%m-%d"))}),
        );
    }
    let data = json!({"engine":super::preview::template()?,"tasks":tasks,"resources":resources,"sprints":sprints,"rates":rates,"today":laravel::now().date(),
        "admin":admin && !project.is_archived(),"links":super::links(&ids.into_iter().collect::<Vec<_>>()).await?});
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(data).into_response());
    }
    Ok(inertia::render("Projects/Capacity", props! {"project" => project,"capacity" => data}).into_response())
}

async fn roster(project: &Project) -> laravel::Result<BTreeMap<String, String>> {
    let mut resources = BTreeMap::new();
    for member in OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?
    {
        if member.user.suspended_at.is_none() && member.user.can(ProjectPolicy::assignable_user, project).await? {
            resources.insert(format!("member:{}", member.user_id), member.user.name.clone());
        }
    }
    for team in ProjectTeam::query()
        .filter(ProjectTeam::project_id.eq(project.id) & ProjectTeam::organization_id.eq(project.organization_id))
        .with(ProjectTeam::team)
        .get()
        .await?
    {
        if team.team.organization_id == project.organization_id {
            resources.insert(format!("team:{}", team.team_id), team.team.name.clone());
        }
    }
    Ok(resources)
}

#[laravel::input]
#[validate(authenticated)]
pub struct Rate {
    #[validate(max_length(32))]
    pub resource: String,
    #[validate(max_length(10))]
    pub effective_from: String,
    #[validate(min_value(0), max_value(144000))]
    pub minutes: i32,
    #[validate(min_value(0), max_value(100000))]
    pub points: i32,
    #[validate(min_value(0), max_value(100000000))]
    pub hourly_cents: Option<i32>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<Rate>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        user.authorize(ProjectPolicy::administer, &project).await?;
        let Ok(date) = form.effective_from.parse::<Date>() else {
            invalid!(effective_from => "Choose a valid date.");
        };
        if !roster(&project).await?.contains_key(&form.resource) {
            invalid!(resource => "Choose an assignable member or project team.");
        }
        if form.resource.starts_with("member:") && form.minutes > 1440 {
            invalid!(minutes => "A member cannot have more than 24 hours per day.");
        }
        CapacityRate::upsert(
            row!([CapacityRate {
                project_id: project.id,
                resource: &form.resource,
                effective_from: date,
                minutes: form.minutes,
                points: form.points,
                hourly_cents: form.hourly_cents
            }]),
            (
                CapacityRate::project_id,
                CapacityRate::resource,
                CapacityRate::effective_from,
            ),
            (CapacityRate::minutes, CapacityRate::points, CapacityRate::hourly_cents),
        )
        .await?;
        Ok::<(), laravel::Error>(())
    })
    .await?;
    Ok(Redirect::back().into_response())
}
