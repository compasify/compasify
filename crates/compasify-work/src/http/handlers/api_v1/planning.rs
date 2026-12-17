use std::collections::{BTreeMap, HashSet};

use compasify_sched::core::{
    Assignment, AssignmentUid, Link, Moment, ProjectInit, Resource, ResourceUid, ScheduleAnchor, Task, TaskUid,
};
use laravel::db;
use laravel::http::Created;
use laravel::model::{create, row, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Valid, invalid};
use serde_json::{Value, json};

use crate::http::guards::token_allowed_project_ids;
use crate::models::{
    CapacityRate, Issue, OrganizationMember, PortfolioPlan, PortfolioPlanPolicy, Project, ProjectPolicy, ProjectTeam,
    ScheduleBaseline, Sprint, StatusCategory, User, Version, VersionStatus,
};
use crate::services::issue_security::IssueSecurityService;

static API_SCHEDULE_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStorePlanInput {
    #[validate(max_length(120))]
    pub name: Option<String>,
    pub plan_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdatePlanInput {
    pub shared: bool,
    pub teams: Option<Vec<u64>>,
    pub releases: Option<Vec<u64>>,
    pub epics: Option<Vec<u64>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreBaselineInput {
    #[validate(min_value(0), max_value(10))]
    pub slot: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreCapacityRateInput {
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

#[derive(serde::Deserialize)]
pub struct ApiWhatIfInput {
    pub document: Value,
    pub candidate: Value,
}

#[derive(serde::Deserialize)]
pub struct ApiExplainDateInput {
    pub document: Value,
    pub task: u32,
}

#[derive(serde::Deserialize)]
pub struct ApiSchedulePreviewInput {
    pub operation: String,
    pub document: Value,
    pub candidate: Option<Value>,
    pub task: Option<u32>,
}

fn engine_template() -> laravel::Result<Value> {
    let today: Moment = format!("{}T08:00", laravel::now().date())
        .parse()
        .map_err(|_| laravel::abort(500))?;
    let project = compasify_sched::Project::new(ProjectInit {
        name: "Compasify".into(),
        anchor: ScheduleAnchor::FromStart(today),
        current_date: today,
        calendar_names: Default::default(),
    });
    let task = Task::new(TaskUid::new(1), String::new(), &project.options);
    let resource = Resource::new(ResourceUid::new(1), String::new());
    let assignment = Assignment::new(AssignmentUid::new(1), task.uid(), Some(resource.uid()));
    Ok(json!({
        "project": project,
        "task": task,
        "link": Link::finish_to_start(task.uid()),
        "resource": resource,
        "assignment": assignment,
    }))
}

async fn visible_issues(user: &User, project: &Project) -> laravel::Result<Vec<Issue>> {
    let issues = Issue::query()
        .filter(
            Issue::project_id.eq(project.id)
                & Issue::organization_id.eq(project.organization_id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .with((
            Issue::issue_type,
            Issue::priority,
            Issue::fix_versions,
            Issue::team,
            Issue::assignee,
            Issue::status,
        ))
        .order_by(Issue::id.asc())
        .get()
        .await?;
    IssueSecurityService::filter_visible_issues(user, project.organization_id, issues).await
}

fn task_data(i: &Issue, ids: &HashSet<u64>) -> Value {
    json!({
        "id": i.id,
        "key": i.key,
        "summary": i.summary,
        "project": i.project_id,
        "epic": i.issue_type.hierarchy_level >= 2,
        "parent": i.parent_id.filter(|id| ids.contains(id)).or(i.epic_id.filter(|id| ids.contains(id))),
        "start": i.start_date,
        "end": i.due_date,
        "sprint": i.sprint_id,
        "priority": i.priority.rank,
        "minutes": i.remaining_estimate_minutes.or(i.original_estimate_minutes),
        "points": i.story_points,
        "done": i.status.category == StatusCategory::Done,
        "member": i.assignee_id,
        "memberName": i.assignee.as_ref().map(|u| &u.name),
        "team": i.team_id,
        "teamName": i.team.as_ref().map(|t| &t.name),
        "releases": i.fix_versions.iter().filter(|v| v.project_id == i.project_id && v.status != VersionStatus::Archived).map(|v| v.id).collect::<Vec<_>>(),
    })
}

async fn build_timeline_payload(
    user: &User,
    project: &Project,
    projects: &[Project],
    plan: Option<&PortfolioPlan>,
) -> laravel::Result<Value> {
    let editable = plan.is_none_or(|p| p.owner_id == user.id);
    let mut tasks = Vec::new();
    let mut releases = Vec::new();
    let mut baselines = Vec::new();
    let mut ids = Vec::new();
    let mut available_epics = HashSet::new();

    for source in projects {
        let issues = visible_issues(user, source).await?;
        let can_edit = editable && !source.is_archived() && user.can(ProjectPolicy::edit_issues, source).await?;
        let can_link = editable && !source.is_archived() && user.can(ProjectPolicy::link_issues, source).await?;
        let project_ids: HashSet<_> = issues.iter().map(|i| i.id).collect();
        for issue in &issues {
            if issue.issue_type.hierarchy_level >= 2 {
                available_epics.insert(issue.id);
            }
            let mut task = task_data(issue, &project_ids);
            task["edit"] = json!(can_edit);
            task["link"] = json!(can_link);
            tasks.push(task);
            ids.push(issue.id);
        }
        for release in Version::query()
            .filter(Version::project_id.eq(source.id) & Version::status.ne(VersionStatus::Archived))
            .get()
            .await?
        {
            releases.push(json!({
                "id": release.id,
                "name": format!("{} · {}", source.key, release.name),
                "date": release.release_date,
            }));
        }
        for snapshot in ScheduleBaseline::query()
            .filter(ScheduleBaseline::project_id.eq(source.id))
            .get()
            .await?
        {
            for row in snapshot.dates.as_array().into_iter().flatten() {
                if row["id"].as_u64().is_some_and(|id| project_ids.contains(&id)) {
                    baselines.push(json!({
                        "slot": snapshot.slot,
                        "id": row["id"],
                        "start": row["start"],
                        "end": row["end"],
                    }));
                }
            }
        }
    }

    let links = crate::http::handlers::planning::links(&ids).await?;
    let portfolio = plan.map(|p| {
        let mut filters = p.filters.clone();
        if let Some(epics) = filters.get_mut("epics").and_then(Value::as_array_mut) {
            epics.retain(|id| id.as_u64().is_some_and(|v| available_epics.contains(&v)));
        }
        if let Some(teams) = filters.get_mut("teams").and_then(Value::as_array_mut) {
            teams.retain(|id| tasks.iter().any(|task| &task["team"] == id));
        }
        if let Some(versions) = filters.get_mut("releases").and_then(Value::as_array_mut) {
            versions.retain(|id| releases.iter().any(|release| &release["id"] == id));
        }
        json!({
            "id": p.id,
            "name": p.name,
            "owner": editable,
            "shared": p.shared,
            "filters": filters,
            "projects": projects.iter().map(|p| &p.name).collect::<Vec<_>>(),
        })
    });

    let can_administer = user.can(ProjectPolicy::administer, project).await?;
    Ok(json!({
        "engine": engine_template()?,
        "tasks": tasks,
        "links": links,
        "baselines": baselines,
        "releases": releases,
        "plan": portfolio,
        "today": laravel::now().date(),
        "capture": plan.is_none() && !project.is_archived() && can_administer,
        "canAnalyzeCosts": plan.is_none() && can_administer,
    }))
}

pub async fn timeline_show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let payload = build_timeline_payload(&user, &project, std::slice::from_ref(&project), None).await?;
    Ok(Json(payload))
}

fn plan_project_ids(plan: &PortfolioPlan) -> Vec<u64> {
    plan.project_ids
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_u64())
        .collect()
}

fn token_covers_sources(scope: Option<&[u64]>, ids: &[u64]) -> bool {
    scope.is_none_or(|allowed| !ids.is_empty() && ids.iter().all(|id| allowed.contains(id)))
}

async fn authorize_planning_project(user: &User, project: &Project) -> laravel::Result<bool> {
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

async fn available_plan_sources(user: &User, plan: &PortfolioPlan, lock: bool) -> laravel::Result<Vec<Project>> {
    let ids = plan_project_ids(plan);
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

async fn lock_plan(project: &Project, id: u64) -> laravel::Result<PortfolioPlan> {
    let id = id as i64;
    let org = project.organization_id as i64;
    db::query!("SELECT * FROM portfolio_plans WHERE id = {id} AND organization_id = {org} FOR UPDATE")
        .select_one_as::<PortfolioPlan>()
        .await?
        .or_abort(404)
}

async fn plan_access(
    scope: Option<&[u64]>,
    user: &User,
    project: &Project,
    plan: &PortfolioPlan,
    lock: bool,
) -> laravel::Result<Vec<Project>> {
    authorize_planning_project(user, project).await?;
    let ids = plan_project_ids(plan);
    if plan.organization_id != project.organization_id
        || (!plan.shared && plan.owner_id != user.id)
        || !ids.contains(&project.id)
        || !token_covers_sources(scope, &ids)
    {
        return Err(laravel::abort(404));
    }
    let projects = available_plan_sources(user, plan, lock).await?;
    if projects.is_empty() || projects.len() != ids.len() {
        return Err(laravel::abort(404));
    }
    Ok(projects)
}

pub async fn plans_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let admin = authorize_planning_project(&user, &project).await?;
    let can_edit = user.can(ProjectPolicy::edit_issues, &project).await?;
    let mut query = PortfolioPlan::query().filter(PortfolioPlan::organization_id.eq(project.organization_id));
    if !admin {
        query = query.filter(PortfolioPlan::owner_id.eq(user.id) | PortfolioPlan::shared.eq(true));
    }
    let candidates = query.order_by(PortfolioPlan::name.asc()).get().await?;
    let scope = token_allowed_project_ids(&request);
    let mut plans = Vec::new();
    for plan in candidates {
        let ids = plan_project_ids(&plan);
        let included = ids.contains(&project.id);
        let owner = plan.owner_id == user.id;
        if (!owner && (!included || !plan.shared)) || !token_covers_sources(scope, &ids) {
            continue;
        }
        let sources = available_plan_sources(&user, &plan, false).await?;
        if !sources.is_empty() && sources.len() == ids.len() {
            plans.push(json!({
                "id": plan.id,
                "name": plan.name,
                "shared": plan.shared,
                "included": included,
                "owner": owner,
                "project_ids": ids,
                "projects": sources.iter().map(|p| &p.name).collect::<Vec<_>>(),
            }));
        }
    }
    Ok(Json(json!({ "plans": plans, "can_edit": can_edit })))
}

pub async fn plans_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Created<PortfolioPlan>> {
    let form: ApiStorePlanInput = request.validate().await?;
    let scope = token_allowed_project_ids(&request);
    user.authorize(ProjectPolicy::browse, &project).await?;
    if !token_covers_sources(scope, &[project.id]) {
        return Err(laravel::abort(404));
    }
    let plan = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        authorize_planning_project(&user, &project).await?;
        user.authorize(ProjectPolicy::edit_issues, &project).await?;
        if let Some(id) = form.plan_id {
            let mut plan = lock_plan(&project, id).await?;
            let mut ids = plan_project_ids(&plan);
            if plan.owner_id != user.id || !token_covers_sources(scope, &ids) {
                return Err(laravel::abort(404));
            }
            let existing = available_plan_sources(&user, &plan, true).await?;
            if existing.is_empty() || existing.len() != ids.len() {
                return Err(laravel::abort(404));
            }
            for source in &existing {
                user.authorize(ProjectPolicy::edit_issues, source).await?;
            }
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
            Ok(plan)
        } else {
            let Some(name) = form.name.as_deref().filter(|n| !n.trim().is_empty()) else {
                invalid!(name => "Enter a plan name.");
            };
            create!(PortfolioPlan {
                organization_id: project.organization_id,
                owner_id: user.id,
                name: name.trim(),
                project_ids: json!([project.id]),
            })
            .await
        }
    })
    .await?;
    Ok(Created(plan))
}

pub async fn plans_show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    plan: PortfolioPlan,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let projects = plan_access(token_allowed_project_ids(&request), &user, &project, &plan, false).await?;
    let payload = build_timeline_payload(&user, &project, &projects, Some(&plan)).await?;
    Ok(Json(payload))
}

pub async fn plans_update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    plan: PortfolioPlan,
    request: Request,
) -> laravel::Result<Json<PortfolioPlan>> {
    let form: ApiUpdatePlanInput = request.validate().await?;
    let scope = token_allowed_project_ids(&request);
    user.authorize(ProjectPolicy::browse, &project).await?;
    let updated = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let mut plan = lock_plan(&project, plan.id).await?;
        let projects = plan_access(scope, &user, &project, &plan, true).await?;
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
        let filters = json!({ "teams": teams, "releases": releases, "epics": epics });
        for source in projects {
            for issue in visible_issues(&user, &source).await? {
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
            filters: filters,
        })
        .await?;
        Ok(plan)
    })
    .await?;
    Ok(Json(updated))
}

pub async fn plans_destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    plan: PortfolioPlan,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let plan_id = plan.id;
    let scope = token_allowed_project_ids(&request);
    db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let admin = authorize_planning_project(&user, &project).await?;
        let plan = lock_plan(&project, plan_id).await?;
        let ids = plan_project_ids(&plan);
        if (plan.owner_id != user.id && !admin)
            || !token_covers_sources(scope, &ids)
            || (scope.is_some() && !ids.contains(&project.id))
        {
            return Err(laravel::abort(404));
        }
        let owner = User::find_or_fail(plan.owner_id).await?;
        let retained = available_plan_sources(&owner, &plan, true).await?;
        let blocked = retained.len() != ids.len();
        if !blocked && plan.owner_id != user.id {
            return Err(laravel::abort(404));
        }
        plan.delete().await?;
        Ok(())
    })
    .await?;
    Ok(Json(json!({ "deleted": true, "id": plan_id })))
}

pub async fn baselines_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let visible = visible_issues(&user, &project).await?;
    let visible_ids: HashSet<u64> = visible.iter().map(|i| i.id).collect();
    let snapshots = ScheduleBaseline::query()
        .filter(ScheduleBaseline::project_id.eq(project.id))
        .order_by(ScheduleBaseline::slot.asc())
        .get()
        .await?;
    let baselines: Vec<Value> = snapshots
        .into_iter()
        .map(|s| {
            let filtered_dates: Vec<Value> = s
                .dates
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| row["id"].as_u64().is_some_and(|id| visible_ids.contains(&id)))
                .cloned()
                .collect();
            json!({
                "id": s.id,
                "project_id": s.project_id,
                "slot": s.slot,
                "dates": filtered_dates,
                "updated_at": s.updated_at,
            })
        })
        .collect();
    Ok(Json(json!({ "baselines": baselines })))
}

pub async fn baselines_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<ApiStoreBaselineInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let payload = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        user.authorize(ProjectPolicy::administer, &project).await?;
        let issues = visible_issues(&user, &project).await?;
        let dates = json!(
            issues
                .iter()
                .map(|i| json!({ "id": i.id, "start": i.start_date, "end": i.due_date }))
                .collect::<Vec<_>>()
        );
        ScheduleBaseline::upsert(
            row!([ScheduleBaseline {
                project_id: project.id,
                slot: form.slot,
                dates: dates.clone(),
            }]),
            (ScheduleBaseline::project_id, ScheduleBaseline::slot),
            [ScheduleBaseline::dates],
        )
        .await?;
        Ok(json!({
            "project_id": project.id,
            "slot": form.slot,
            "dates": dates,
        }))
    })
    .await?;
    Ok(Created(payload))
}

async fn capacity_roster(project: &Project) -> laravel::Result<BTreeMap<String, String>> {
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

pub async fn capacity_show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let admin = user.can(ProjectPolicy::administer, &project).await?;
    let issues = visible_issues(&user, &project).await?;
    let ids: HashSet<_> = issues.iter().map(|i| i.id).collect();
    let tasks: Vec<_> = issues.iter().map(|i| task_data(i, &ids)).collect();
    let resources = capacity_roster(&project).await?;
    let mut rates = Vec::new();
    for rate in CapacityRate::query()
        .filter(CapacityRate::project_id.eq(project.id))
        .order_by(CapacityRate::effective_from.asc())
        .get()
        .await?
    {
        if resources.contains_key(&rate.resource) {
            rates.push(json!({
                "resource": rate.resource,
                "effective_from": rate.effective_from,
                "minutes": rate.minutes,
                "points": rate.points,
                "hourly_cents": if admin { rate.hourly_cents } else { None },
            }));
        }
    }
    let sprints: Vec<Value> = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.asc())
        .get()
        .await?
        .into_iter()
        .map(|s| {
            json!({
                "id": s.id,
                "name": s.name,
                "start": s.start_date.map(|t| t.format("%Y-%m-%d")),
                "end": s.end_date.map(|t| t.format("%Y-%m-%d")),
            })
        })
        .collect();

    Ok(Json(json!({
        "engine": engine_template()?,
        "tasks": tasks,
        "resources": resources,
        "sprints": sprints,
        "rates": rates,
        "today": laravel::now().date(),
        "admin": admin && !project.is_archived(),
        "links": crate::http::handlers::planning::links(&ids.into_iter().collect::<Vec<_>>()).await?,
    })))
}

pub async fn capacity_rates_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<ApiStoreCapacityRateInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let saved = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        user.authorize(ProjectPolicy::administer, &project).await?;
        let Ok(date) = form.effective_from.parse::<Date>() else {
            invalid!(effective_from => "Choose a valid date.");
        };
        if !capacity_roster(&project).await?.contains_key(&form.resource) {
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
                hourly_cents: form.hourly_cents,
            }]),
            (
                CapacityRate::project_id,
                CapacityRate::resource,
                CapacityRate::effective_from,
            ),
            (CapacityRate::minutes, CapacityRate::points, CapacityRate::hourly_cents),
        )
        .await?;
        Ok(json!({
            "project_id": project.id,
            "resource": form.resource,
            "effective_from": date,
            "minutes": form.minutes,
            "points": form.points,
            "hourly_cents": form.hourly_cents,
        }))
    })
    .await?;
    Ok(Created(saved))
}

fn parse_sched_doc(val: Value) -> Result<compasify_sched::Project, String> {
    let project: compasify_sched::Project = match val {
        Value::String(s) => serde_json::from_str(&s).map_err(|e| e.to_string())?,
        other => serde_json::from_value(other).map_err(|e| e.to_string())?,
    };
    if project.tasks.len() > 2000
        || project.tasks.iter().map(|t| t.predecessors.len()).sum::<usize>() > 8000
        || project.assignments.len() > 2000
        || project.calendars.len() > 64
        || project.resources.len() > 2000
    {
        return Err("Schedule exceeds preview limits.".to_owned());
    }
    Ok(project)
}

fn parse_raw_json_body<T: serde::de::DeserializeOwned>(request: &Request) -> laravel::Result<T> {
    let raw = request.content().or_abort(400)?;
    if raw.len() > 5_000_000 {
        return Err(laravel::abort(413));
    }
    serde_json::from_slice(raw.as_ref()).map_err(|err| {
        let mut errors = laravel::validation::InvalidInput::new();
        errors.add("document", err.to_string());
        errors.into()
    })
}

pub async fn schedule_what_if(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let form: ApiWhatIfInput = parse_raw_json_body(&request)?;
    let slot = API_SCHEDULE_SLOTS.try_acquire().map_err(|_| laravel::abort(429))?;
    let result = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let baseline = parse_sched_doc(form.document)?;
        let candidate = parse_sched_doc(form.candidate)?;
        compasify_sched::what_if(&baseline, &candidate).map(|out| json!(out))
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    match result {
        Ok(output) => Ok(Json(output)),
        Err(message) => invalid!(document => message),
    }
}

pub async fn schedule_explain_date(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let form: ApiExplainDateInput = parse_raw_json_body(&request)?;
    let slot = API_SCHEDULE_SLOTS.try_acquire().map_err(|_| laravel::abort(429))?;
    let result = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let doc = parse_sched_doc(form.document)?;
        compasify_sched::explain_date(&doc, TaskUid::new(form.task)).map(|out| json!(out))
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    match result {
        Ok(output) => Ok(Json(output)),
        Err(message) => invalid!(document => message),
    }
}

pub async fn schedule_preview(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let form: ApiSchedulePreviewInput = parse_raw_json_body(&request)?;
    let slot = API_SCHEDULE_SLOTS.try_acquire().map_err(|_| laravel::abort(429))?;
    let result = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let doc = parse_sched_doc(form.document)?;
        match form.operation.as_str() {
            "schedule" => compasify_sched::schedule(&doc).map(|out| json!(out)),
            "what_if" => {
                let candidate = parse_sched_doc(form.candidate.ok_or("Missing candidate scenario")?)?;
                compasify_sched::what_if(&doc, &candidate).map(|out| json!(out))
            }
            "level_resources" if doc.tasks.len() <= 500 => compasify_sched::level_resources(&doc).map(|out| json!(out)),
            "explain_date" => {
                let task = form.task.ok_or("Missing task")?;
                compasify_sched::explain_date(&doc, TaskUid::new(task)).map(|out| json!(out))
            }
            "explain_finish" => {
                let task = form.task.ok_or("Missing task")?;
                compasify_sched::explain_finish(&doc, TaskUid::new(task)).map(|out| json!(out))
            }
            _ => Err("Unsupported preview operation or leveling limit exceeded.".to_owned()),
        }
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    match result {
        Ok(output) => Ok(Json(output)),
        Err(message) => invalid!(document => message),
    }
}

#[laravel::query]
pub struct ApiScheduleEvmQuery {
    pub baseline_slot: Option<i32>,
    pub status: Option<String>,
}

#[derive(serde::Deserialize, Default)]
pub struct ApiScheduleEvmParams {
    pub baseline_slot: Option<i32>,
    pub status: Option<String>,
}

async fn run_schedule_evm(
    user: &User,
    project: &Project,
    params: ApiScheduleEvmParams,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, project).await?;
    user.authorize(ProjectPolicy::administer, project).await?;
    let slot = params.baseline_slot.unwrap_or(0);
    if !(0..=10).contains(&slot) {
        invalid!(baseline_slot => "Baseline slot must be between 0 and 10.");
    }
    let status_date = match crate::http::handlers::planning::evm::parse_status_date(params.status.as_deref()) {
        Ok(date) => date,
        Err(message) => invalid!(status => message),
    };
    match crate::http::handlers::planning::evm::compute_project_evm(user, project, slot, status_date).await? {
        Ok(report) => Ok(Json(json!(report))),
        Err(message) => invalid!(document => message),
    }
}

pub async fn project_schedule_evm_payload(user: &User, project: &Project) -> laravel::Result<Value> {
    let Json(value) = run_schedule_evm(user, project, ApiScheduleEvmParams::default()).await?;
    Ok(value)
}

pub async fn schedule_evm_show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ApiScheduleEvmQuery>,
) -> laravel::Result<Json<Value>> {
    run_schedule_evm(
        &user,
        &project,
        ApiScheduleEvmParams {
            baseline_slot: query.baseline_slot,
            status: query.status,
        },
    )
    .await
}

pub async fn schedule_evm(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let params: ApiScheduleEvmParams = match request.content().filter(|raw| !raw.is_empty()) {
        Some(_) => parse_raw_json_body(&request)?,
        None => ApiScheduleEvmParams::default(),
    };
    run_schedule_evm(&user, &project, params).await
}
