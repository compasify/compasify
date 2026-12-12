use laravel::db;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::models::{
    OrganizationMember, PortfolioPlan, PortfolioPlanPolicy, Project, ProjectPolicy, User, Version, VersionStatus,
};

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    let admin = authorize(&user, &project).await?;
    let can_edit = user.can(ProjectPolicy::edit_issues, &project).await?;
    let mut query = PortfolioPlan::query().filter(PortfolioPlan::organization_id.eq(project.organization_id));
    if !admin {
        query = query.filter(PortfolioPlan::owner_id.eq(user.id) | PortfolioPlan::shared.eq(true));
    }
    let candidates = query.order_by(PortfolioPlan::name.asc()).get().await?;
    let mut plans = Vec::new();
    let mut recovery = Vec::new();
    for plan in candidates {
        let ids = project_ids(&plan);
        let included = ids.contains(&project.id);
        let owner = plan.owner_id == user.id;
        if admin && !owner {
            let retained = owner_sources(&plan, false).await?;
            if retained.len() != ids.len() {
                recovery.push(json!({"id":plan.id,"canPrune":!retained.is_empty()}));
                continue;
            }
        }
        if !owner && (!included || !plan.shared) {
            continue;
        }
        let sources = available(&user, &plan, false).await?;
        if !sources.is_empty() && sources.len() == ids.len() {
            let mut can_attach = owner && can_edit && !included && ids.len() < 50;
            if can_attach {
                for source in &sources {
                    if !user.can(ProjectPolicy::edit_issues, source).await? {
                        can_attach = false;
                        break;
                    }
                }
            }
            plans.push(
                json!({"id":plan.id,"name":plan.name,"included":included,"owner":owner,"canAttach":can_attach,
                "projects":sources.iter().map(|p| &p.name).collect::<Vec<_>>()}),
            );
        } else if owner {
            recovery.push(json!({"id":plan.id,"canPrune":!sources.is_empty()}));
        }
    }
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({"plans":plans,"recovery":recovery,"canEdit":can_edit})).into_response());
    }
    Ok(inertia::render(
        "Projects/Plans",
        props! {"project" => project,"plans" => plans,"recovery" => recovery,"canEdit" => can_edit},
    )
    .into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddProject {
    #[validate(max_length(120))]
    pub name: Option<String>,
    pub plan_id: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<AddProject>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let id = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        authorize(&user, &project).await?;
        user.authorize(ProjectPolicy::edit_issues, &project).await?;
        let id = if let Some(id) = form.plan_id {
            let mut plan = lock_plan(&project, id).await?;
            if plan.owner_id != user.id {
                return Err(laravel::abort(404));
            }
            let existing = sources(&user, &plan, true).await?.or_abort(404)?;
            for source in &existing {
                user.authorize(ProjectPolicy::edit_issues, source).await?;
            }
            let mut ids = project_ids(&plan);
            if !ids.contains(&project.id) {
                if ids.len() >= 50 {
                    invalid!(plan_id => "A portfolio can contain up to 50 projects.");
                }
                ids.push(project.id);
                update!(plan {
                    project_ids: json!(ids)
                })
                .await?;
            }
            id
        } else {
            let Some(name) = form.name.as_deref().filter(|n| !n.trim().is_empty()) else {
                invalid!(name => "Enter a plan name.");
            };
            create!(PortfolioPlan {
                organization_id: project.organization_id,
                owner_id: user.id,
                name: name.trim(),
                project_ids: json!([project.id])
            })
            .await?
            .id
        };
        Ok(id)
    })
    .await?;
    Ok(Redirect::to(format!("/projects/{}/plans/{id}", project.id)).into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    plan: PortfolioPlan,
    request: Request,
) -> laravel::Result<Response> {
    let projects = access(&user, &project, &plan, false).await?;
    super::timeline(&user, &project, &projects, Some(&plan), request).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditPlan {
    pub shared: bool,
    pub teams: Option<Vec<u64>>,
    pub releases: Option<Vec<u64>>,
    pub epics: Option<Vec<u64>>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    plan: PortfolioPlan,
    Valid(form): Valid<EditPlan>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let mut plan = lock_plan(&project, plan.id).await?;
        let projects = access(&user, &project, &plan, true).await?;
        user.authorize(PortfolioPlanPolicy::update, &plan).await?;
        for source in &projects {
            user.authorize(ProjectPolicy::edit_issues, source).await?;
        }
        let mut teams = form.teams.unwrap_or_default();
        let mut releases = form.releases.unwrap_or_default();
        let mut epics = form.epics.unwrap_or_default();
        if teams.len() + releases.len() + epics.len() > 500 {
            invalid!(filters => "Choose up to 500 portfolio filters.");
        }
        let filters = json!({"teams":teams,"releases":releases,"epics":epics});
        for source in projects {
            for issue in super::visible(&user, &source).await? {
                teams.retain(|id| Some(*id) != issue.team_id);
                if issue.issue_type.hierarchy_level >= 2 {
                    epics.retain(|id| *id != issue.id);
                }
            }
            for version in Version::query()
                .filter(Version::project_id.eq(source.id) & Version::status.ne(VersionStatus::Archived))
                .get()
                .await?
            {
                releases.retain(|id| *id != version.id);
            }
        }
        if !teams.is_empty() || !releases.is_empty() || !epics.is_empty() {
            invalid!(filters => "The selected items are not available in this plan.");
        }
        update!(plan {
            shared: form.shared,
            filters: filters
        })
        .await?;
        Ok::<(), laravel::Error>(())
    })
    .await?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    plan: PortfolioPlan,
) -> laravel::Result<Response> {
    recover(&user, &project, plan.id, false).await
}

pub mod unavailable_sources {
    use super::*;

    pub async fn destroy(
        Authenticated(user): Authenticated<User>,
        project: Project,
        plan: PortfolioPlan,
    ) -> laravel::Result<Response> {
        recover(&user, &project, plan.id, true).await
    }
}

async fn recover(user: &User, project: &Project, id: u64, prune: bool) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, project).await?;
    db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let admin = authorize(user, &project).await?;
        let mut plan = lock_plan(&project, id).await?;
        if plan.owner_id != user.id && !admin {
            return Err(laravel::abort(404));
        }
        let retained = owner_sources(&plan, true).await?;
        let blocked = retained.len() != project_ids(&plan).len();
        if !blocked && plan.owner_id != user.id {
            return Err(laravel::abort(404));
        }
        if prune {
            if !blocked || retained.is_empty() {
                return Err(laravel::abort(409));
            }
            // Removing filters can broaden a shared view. Require the owner to share it again.
            update!(plan {
                project_ids: json!(retained),
                shared: false,
                filters: json!({})
            })
            .await?;
        } else {
            plan.delete().await?;
        }
        Ok(())
    })
    .await?;
    Ok(Redirect::to(format!("/projects/{}/plans", project.id)).into_response())
}

async fn lock_plan(project: &Project, id: u64) -> laravel::Result<PortfolioPlan> {
    let id = id as i64;
    let org = project.organization_id as i64;
    db::query!("SELECT * FROM portfolio_plans WHERE id = {id} AND organization_id = {org} FOR UPDATE")
        .select_one_as::<PortfolioPlan>()
        .await?
        .or_abort(404)
}

async fn authorize(user: &User, project: &Project) -> laravel::Result<bool> {
    user.authorize(ProjectPolicy::browse, project).await?;
    if project.is_archived() {
        return Err(laravel::abort(404));
    }
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(404)?;
    Ok(member.role.is_admin())
}

async fn access(user: &User, project: &Project, plan: &PortfolioPlan, lock: bool) -> laravel::Result<Vec<Project>> {
    authorize(user, project).await?;
    if plan.organization_id != project.organization_id
        || (!plan.shared && plan.owner_id != user.id)
        || !project_ids(plan).contains(&project.id)
    {
        return Err(laravel::abort(404));
    }
    sources(user, plan, lock).await?.or_abort(404)
}

fn project_ids(plan: &PortfolioPlan) -> Vec<u64> {
    plan.project_ids
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_u64())
        .collect()
}

async fn owner_sources(plan: &PortfolioPlan, lock: bool) -> laravel::Result<Vec<u64>> {
    let owner = User::find_or_fail(plan.owner_id).await?;
    Ok(available(&owner, plan, lock).await?.into_iter().map(|p| p.id).collect())
}

async fn sources(user: &User, plan: &PortfolioPlan, lock: bool) -> laravel::Result<Option<Vec<Project>>> {
    let projects = available(user, plan, lock).await?;
    Ok((!projects.is_empty() && projects.len() == project_ids(plan).len()).then_some(projects))
}

async fn available(user: &User, plan: &PortfolioPlan, lock: bool) -> laravel::Result<Vec<Project>> {
    let ids = project_ids(plan);
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let projects = Project::query()
        .filter(
            Project::organization_id.eq(plan.organization_id)
                & Project::id.is_in(&ids)
                & Project::archived_at.is_null(),
        )
        .order_by(Project::id.asc())
        .get()
        .await?;
    let mut authorized = Vec::new();
    for project in projects {
        let project = if lock {
            project.lock_for_planning().await?
        } else {
            project
        };
        if user.can(ProjectPolicy::browse, &project).await? {
            authorized.push(project);
        }
    }
    Ok(authorized)
}
