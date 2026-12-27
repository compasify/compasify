use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    Dashboard, DashboardGadget, DashboardLayout, DashboardPolicy, DashboardShareScope, GadgetType, Group, Issue,
    IssueActivity, IssueStatusHistory, Project, SavedFilter, SavedFilterPolicy, Sprint, SprintEvent, SprintEventType,
    SprintState, Status, StatusCategory, Team, User,
};
use crate::services::agile_reports::{BurndownPoint, BurndownReport, ScopeCreepItem};
use crate::services::cql_executor::{CqlExecutor, NavigatorIssueDto};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

#[derive(Serialize)]
pub struct DashboardSummaryDto {
    pub id: u64,
    pub organization_id: u64,
    pub owner_id: u64,
    pub owner_name: String,
    pub name: String,
    pub description: Option<String>,
    pub layout: DashboardLayout,
    pub share_scope: DashboardShareScope,
    pub share_target_id: Option<u64>,
    pub is_favorite: bool,
    pub gadget_count: usize,
    pub can_edit: bool,
    pub updated_at: laravel::time::Timestamp,
}

#[derive(Serialize)]
pub struct DashboardGadgetWithDataDto {
    pub id: u64,
    pub dashboard_id: u64,
    pub column_index: i32,
    pub position: i32,
    pub gadget_type: GadgetType,
    pub title: String,
    pub config: Value,
    pub data: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDashboardInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[serde(default)]
    pub layout: DashboardLayout,
    #[serde(default)]
    pub share_scope: DashboardShareScope,
    pub share_target_id: Option<u64>,
    #[serde(default)]
    pub is_favorite: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDashboardInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub layout: Sometimes<DashboardLayout>,
    pub share_scope: Sometimes<DashboardShareScope>,
    pub share_target_id: Sometimes<Option<u64>>,
    pub is_favorite: Sometimes<bool>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    let all = Dashboard::query()
        .filter(Dashboard::organization_id.eq(org.id))
        .with((Dashboard::owner, Dashboard::gadgets))
        .order_by(Dashboard::is_favorite.desc())
        .order_by(Dashboard::name)
        .get()
        .await?;

    let mut visible = Vec::new();
    for d in all {
        if user.can(DashboardPolicy::view, &d).await? {
            let can_edit = user.can(DashboardPolicy::update, &d).await?;
            visible.push(DashboardSummaryDto {
                id: d.id,
                organization_id: d.organization_id,
                owner_id: d.owner_id,
                owner_name: d.owner.name.clone(),
                name: d.name,
                description: d.description,
                layout: d.layout,
                share_scope: d.share_scope,
                share_target_id: d.share_target_id,
                is_favorite: d.is_favorite,
                gadget_count: d.gadgets.len(),
                can_edit,
                updated_at: d.updated_at,
            });
        }
    }

    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;
    let teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .get()
        .await?;

    Ok(inertia::render(
        "Dashboards/Index",
        props! {
            "organization" => org,
            "dashboards" => visible,
            "groups" => groups,
            "teams" => teams,
        },
    ))
}

async fn validate_dashboard_share_target(
    org_id: u64,
    scope: DashboardShareScope,
    target_id: Option<u64>,
) -> laravel::Result<Option<u64>> {
    match scope {
        DashboardShareScope::Private | DashboardShareScope::Organization => Ok(None),
        DashboardShareScope::Group => {
            let Some(gid) = target_id else {
                invalid!(share_target_id => "A group ID is required when sharing with a group.");
            };
            let ok = Group::query()
                .filter(Group::id.eq(gid) & Group::organization_id.eq(org_id))
                .exists()
                .await?;
            if !ok {
                invalid!(share_target_id => "Selected group does not belong to this organization.");
            }
            Ok(Some(gid))
        }
        DashboardShareScope::Team => {
            let Some(tid) = target_id else {
                invalid!(share_target_id => "A team ID is required when sharing with a team.");
            };
            let ok = Team::query()
                .filter(Team::id.eq(tid) & Team::organization_id.eq(org_id))
                .exists()
                .await?;
            if !ok {
                invalid!(share_target_id => "Selected team does not belong to this organization.");
            }
            Ok(Some(tid))
        }
    }
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreDashboardInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    let validated_target_id = validate_dashboard_share_target(org.id, form.share_scope, form.share_target_id).await?;

    let dash = create!(Dashboard {
        organization_id: org.id,
        owner_id: user.id,
        name: form.name.trim(),
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        layout: form.layout,
        share_scope: form.share_scope,
        share_target_id: validated_target_id,
        is_favorite: form.is_favorite,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dash).into_response());
    }

    inertia::flash("toast", format!("Dashboard '{}' created.", dash.name))?;
    Ok(Redirect::to(format!("/dashboards/{}", dash.id)).into_response())
}

pub async fn show(
    Authenticated(mut user): Authenticated<User>,
    mut dashboard: Dashboard,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if dashboard.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(DashboardPolicy::view, &dashboard).await?;
    let can_edit = user.can(DashboardPolicy::update, &dashboard).await?;

    dashboard.load(Dashboard::owner).await?;

    let gadgets = DashboardGadget::query()
        .filter(DashboardGadget::dashboard_id.eq(dashboard.id))
        .order_by(DashboardGadget::column_index.asc())
        .order_by(DashboardGadget::position.asc())
        .order_by(DashboardGadget::id.asc())
        .get()
        .await?;

    let mut gadget_dtos = Vec::with_capacity(gadgets.len());
    for g in gadgets {
        let data = compute_gadget_data(&user, org.id, &g).await?;
        gadget_dtos.push(DashboardGadgetWithDataDto {
            id: g.id,
            dashboard_id: g.dashboard_id,
            column_index: g.column_index,
            position: g.position,
            gadget_type: g.gadget_type,
            title: g.title,
            config: g.config,
            data,
        });
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "dashboard": dashboard,
            "gadgets": gadget_dtos,
            "canEdit": can_edit,
        }))
        .into_response());
    }

    let all_filters = SavedFilter::query()
        .filter(SavedFilter::organization_id.eq(org.id))
        .order_by(SavedFilter::name)
        .get()
        .await?;
    let mut saved_filters = Vec::new();
    for f in all_filters {
        if user.can(SavedFilterPolicy::view, &f).await? {
            saved_filters.push(f);
        }
    }

    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let project_ids: Vec<u64> = projects.iter().map(|p| p.id).collect();
    let sprints = if project_ids.is_empty() {
        Vec::new()
    } else {
        Sprint::query()
            .filter(Sprint::project_id.is_in(project_ids))
            .order_by(Sprint::id.desc())
            .get()
            .await?
    };
    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;
    let teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .get()
        .await?;

    let page: Page = inertia::render(
        "Dashboards/Show",
        props! {
            "organization" => org,
            "dashboard" => dashboard,
            "gadgets" => gadget_dtos,
            "canEdit" => can_edit,
            "savedFilters" => saved_filters,
            "projects" => projects,
            "sprints" => sprints,
            "groups" => groups,
            "teams" => teams,
        },
    );

    Ok(page.into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut dashboard: Dashboard,
    input: ValidRequest<UpdateDashboardInput>,
) -> laravel::Result<Response> {
    user.authorize(DashboardPolicy::update, &dashboard).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(ref name) = form.name {
        update!(dashboard { name: name.trim() }).await?;
    }
    if let Sometimes::Present(ref desc) = form.description {
        update!(dashboard {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(layout) = form.layout {
        update!(dashboard { layout }).await?;
    }
    let next_scope = match form.share_scope {
        Sometimes::Present(s) => s,
        Sometimes::Missing => dashboard.share_scope,
    };
    let next_target = match form.share_target_id {
        Sometimes::Present(t) => t,
        Sometimes::Missing => dashboard.share_target_id,
    };
    if form.share_scope.present().is_some() || form.share_target_id.present().is_some() {
        let validated_target =
            validate_dashboard_share_target(dashboard.organization_id, next_scope, next_target).await?;
        update!(dashboard {
            share_scope: next_scope,
            share_target_id: validated_target,
        })
        .await?;
    }
    if let Sometimes::Present(fav) = form.is_favorite {
        update!(dashboard { is_favorite: fav }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dashboard).into_response());
    }

    inertia::flash("toast", "Dashboard updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    dashboard: Dashboard,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DashboardPolicy::delete, &dashboard).await?;
    dashboard.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Dashboard deleted.")?;
    Ok(Redirect::to("/dashboards").into_response())
}

async fn resolve_gadget_cql(user: &User, org_id: u64, config: &Value, default_cql: &str) -> laravel::Result<String> {
    if let Some(fid) = config.get("saved_filter_id").and_then(Value::as_u64)
        && let Some(filter) =
            SavedFilter::first_where(SavedFilter::id.eq(fid) & SavedFilter::organization_id.eq(org_id)).await?
        && user.can(SavedFilterPolicy::view, &filter).await?
    {
        return Ok(filter.cql);
    }
    if let Some(cql) = config
        .get("cql")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(cql.to_owned());
    }
    Ok(default_cql.to_owned())
}

pub async fn compute_gadget_data(user: &User, org_id: u64, gadget: &DashboardGadget) -> laravel::Result<Value> {
    Box::pin(async move {
        let limit = gadget
            .config
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(10)
            .clamp(1, 50);

        match gadget.gadget_type {
            GadgetType::AssignedToMe => {
                let cql = resolve_gadget_cql(
                    user,
                    org_id,
                    &gadget.config,
                    "assignee = currentUser() AND resolution = Unresolved ORDER BY updated DESC",
                )
                .await?;
                match CqlExecutor::search_paginated(user, org_id, &cql, 1, limit).await {
                    Ok(page) => Ok(json!({ "items": page.items(), "total": page.total() })),
                    Err(_) => Ok(json!({ "items": [], "total": 0 })),
                }
            }
            GadgetType::FilterResults => {
                let cql = resolve_gadget_cql(user, org_id, &gadget.config, "ORDER BY updated DESC").await?;
                match CqlExecutor::search_paginated(user, org_id, &cql, 1, limit).await {
                    Ok(page) => Ok(json!({ "cql": cql, "items": page.items(), "total": page.total() })),
                    Err(e) => Ok(json!({
                        "cql": cql,
                        "items": [],
                        "total": 0,
                        "error": format!("{e:?}"),
                    })),
                }
            }
            GadgetType::PieChart => {
                let cql = resolve_gadget_cql(user, org_id, &gadget.config, "").await?;
                let group_by = gadget
                    .config
                    .get("group_by")
                    .and_then(Value::as_str)
                    .unwrap_or("status");
                let items = CqlExecutor::export_issues(user, org_id, &cql, 2000)
                    .await
                    .unwrap_or_default();
                let total = items.len();
                let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                for item in &items {
                    let label = extract_group_label(item, group_by);
                    *counts.entry(label).or_insert(0) += 1;
                }
                let slices: Vec<Value> = counts
                    .into_iter()
                    .map(|(name, value)| json!({ "name": name, "value": value }))
                    .collect();
                Ok(json!({ "group_by": group_by, "total": total, "slices": slices }))
            }
            GadgetType::TwoDimensional => {
                let cql = resolve_gadget_cql(user, org_id, &gadget.config, "").await?;
                let x_field = gadget.config.get("x_field").and_then(Value::as_str).unwrap_or("status");
                let y_field = gadget
                    .config
                    .get("y_field")
                    .and_then(Value::as_str)
                    .unwrap_or("priority");
                let items = CqlExecutor::export_issues(user, org_id, &cql, 2000)
                    .await
                    .unwrap_or_default();
                let mut x_set = std::collections::BTreeSet::new();
                let mut y_set = std::collections::BTreeSet::new();
                let mut counts: HashMap<(String, String), usize> = HashMap::new();
                for item in &items {
                    let x = extract_group_label(item, x_field);
                    let y = extract_group_label(item, y_field);
                    x_set.insert(x.clone());
                    y_set.insert(y.clone());
                    *counts.entry((y, x)).or_insert(0) += 1;
                }
                let x_labels: Vec<String> = x_set.into_iter().collect();
                let y_labels: Vec<String> = y_set.into_iter().collect();
                let matrix: Vec<Vec<usize>> = y_labels
                    .iter()
                    .map(|yl| {
                        x_labels
                            .iter()
                            .map(|xl| counts.get(&(yl.clone(), xl.clone())).copied().unwrap_or(0))
                            .collect()
                    })
                    .collect();
                Ok(json!({
                    "x_field": x_field,
                    "y_field": y_field,
                    "x_labels": x_labels,
                    "y_labels": y_labels,
                    "matrix": matrix,
                    "total": items.len(),
                }))
            }
            GadgetType::CreatedVsResolved => {
                let days = gadget
                    .config
                    .get("days")
                    .and_then(Value::as_i64)
                    .unwrap_or(14)
                    .clamp(7, 90);
                let cql = if let Some(pid) = gadget.config.get("project_id").and_then(Value::as_u64) {
                    if let Some(p) =
                        Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(org_id)).await?
                    {
                        format!("project = {}", p.key)
                    } else {
                        String::new()
                    }
                } else {
                    resolve_gadget_cql(user, org_id, &gadget.config, "").await?
                };
                let items = CqlExecutor::export_issues(user, org_id, &cql, 5000)
                    .await
                    .unwrap_or_default();
                let today = laravel::now().date();
                let mut dates = Vec::with_capacity(days as usize);
                let mut created_map: HashMap<String, i64> = HashMap::new();
                let mut resolved_map: HashMap<String, i64> = HashMap::new();
                for item in &items {
                    let c_day = item
                        .created_at
                        .to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
                        .date()
                        .to_string();
                    *created_map.entry(c_day).or_insert(0) += 1;
                    if let Some(res_at) = item.resolved_at {
                        let r_day = res_at
                            .to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
                            .date()
                            .to_string();
                        *resolved_map.entry(r_day).or_insert(0) += 1;
                    }
                }
                let mut created = Vec::with_capacity(days as usize);
                let mut resolved = Vec::with_capacity(days as usize);
                for offset in (0..days).rev() {
                    let d = today.checked_sub(offset.days()).unwrap_or(today).to_string();
                    created.push(created_map.get(&d).copied().unwrap_or(0));
                    resolved.push(resolved_map.get(&d).copied().unwrap_or(0));
                    dates.push(d);
                }
                Ok(json!({ "dates": dates, "created": created, "resolved": resolved }))
            }
            GadgetType::SprintHealth => {
                let browsable = PermissionService::browsable_projects(user, org_id).await?;
                let target_project = if let Some(pid) = gadget.config.get("project_id").and_then(Value::as_u64) {
                    browsable.into_iter().find(|p| p.id == pid)
                } else {
                    browsable.into_iter().next()
                };
                let Some(project) = target_project else {
                    return Ok(json!({ "sprint": null }));
                };

                let sprint = if let Some(sid) = gadget.config.get("sprint_id").and_then(Value::as_u64) {
                    Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(project.id)).await?
                } else {
                    Sprint::first_where(Sprint::project_id.eq(project.id) & Sprint::state.eq(SprintState::Active))
                        .await?
                };
                let Some(sprint) = sprint else {
                    return Ok(json!({ "sprint": null, "project_key": project.key }));
                };

                let raw_issues = Issue::query()
                    .filter(Issue::sprint_id.eq(sprint.id) & Issue::archived_at.is_null())
                    .with(Issue::status)
                    .get()
                    .await?;
                let issues = IssueSecurityService::filter_visible_issues(user, org_id, raw_issues).await?;
                let mut todo_count = 0_usize;
                let mut in_progress_count = 0_usize;
                let mut done_count = 0_usize;
                let mut total_points = 0.0_f64;
                let mut completed_points = 0.0_f64;
                for i in &issues {
                    let pts = i.story_points.unwrap_or(0.0);
                    total_points += pts;
                    match i.status.category {
                        StatusCategory::ToDo => todo_count += 1,
                        StatusCategory::InProgress => in_progress_count += 1,
                        StatusCategory::Done => {
                            done_count += 1;
                            completed_points += pts;
                        }
                    }
                }
                let total_issues = issues.len();
                let completion_percent = (done_count * 100).checked_div(total_issues).unwrap_or(0) as i64;
                Ok(json!({
                    "project_key": project.key,
                    "sprint": sprint,
                    "total_issues": total_issues,
                    "todo_count": todo_count,
                    "in_progress_count": in_progress_count,
                    "done_count": done_count,
                    "total_points": total_points,
                    "completed_points": completed_points,
                    "completion_percent": completion_percent,
                }))
            }
            GadgetType::SprintBurndown => {
                let browsable = PermissionService::browsable_projects(user, org_id).await?;
                let target_project = if let Some(pid) = gadget.config.get("project_id").and_then(Value::as_u64) {
                    browsable.into_iter().find(|p| p.id == pid)
                } else {
                    browsable.into_iter().next()
                };
                let Some(project) = target_project else {
                    return Ok(json!({ "sprint": null, "series": [] }));
                };
                let sprint_id = gadget.config.get("sprint_id").and_then(Value::as_u64);
                let metric = gadget.config.get("metric").and_then(Value::as_str).unwrap_or("points");
                let report = compute_visible_burndown(user, &project, sprint_id, metric).await?;
                Ok(serde_json::to_value(report)?)
            }
            GadgetType::ActivityStream => {
                let browsable_ids = CqlExecutor::project_browsable_ids(user, org_id).await?;
                if browsable_ids.is_empty() {
                    return Ok(json!({ "activities": [] }));
                }
                let raw_issues = Issue::query()
                    .filter(Issue::project_id.is_in(&browsable_ids) & Issue::archived_at.is_null())
                    .order_by(Issue::updated_at.desc())
                    .limit(200)
                    .get()
                    .await?;
                let visible_issues = IssueSecurityService::filter_visible_issues(user, org_id, raw_issues).await?;
                let issue_map: HashMap<u64, Issue> = visible_issues.into_iter().map(|i| (i.id, i)).collect();
                let issue_ids: Vec<u64> = issue_map.keys().copied().collect();
                if issue_ids.is_empty() {
                    return Ok(json!({ "activities": [] }));
                }

                let acts = IssueActivity::query()
                    .filter(IssueActivity::issue_id.is_in(&issue_ids))
                    .with(IssueActivity::actor)
                    .order_by(IssueActivity::created_at.desc())
                    .order_by(IssueActivity::id.desc())
                    .limit(limit)
                    .get()
                    .await?;

                let rows: Vec<Value> = acts
                .into_iter()
                .filter_map(|a| {
                    let iss = issue_map.get(&a.issue_id)?;
                    Some(json!({
                        "id": a.id,
                        "issue_id": a.issue_id,
                        "issue_key": iss.key,
                        "issue_summary": iss.summary,
                        "actor_name": a.actor.as_ref().map(|u| u.name.clone()).unwrap_or_else(|| "System".to_owned()),
                        "action": a.action,
                        "field_name": a.field_name,
                        "old_display": a.old_display,
                        "new_display": a.new_display,
                        "created_at": a.created_at,
                    }))
                })
                .collect();

                Ok(json!({ "activities": rows }))
            }
        }
    })
    .await
}

fn extract_group_label(item: &NavigatorIssueDto, field: &str) -> String {
    match field {
        "status" => item.status.name.clone(),
        "priority" => item.priority.name.clone(),
        "issue_type" | "issuetype" => item.issue_type.name.clone(),
        "assignee" => item
            .assignee
            .as_ref()
            .map(|u| u.name.clone())
            .unwrap_or_else(|| "Unassigned".to_owned()),
        "project" => item.project_key.clone(),
        "resolution" => item
            .resolution
            .as_ref()
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "Unresolved".to_owned()),
        _ => item.status.name.clone(),
    }
}

fn ts_to_utc_date(ts: Timestamp) -> Date {
    ts.in_tz("UTC")
        .map(|z| z.date())
        .unwrap_or_else(|_| laravel::time::today())
}

fn end_of_utc_day(d: Date) -> Timestamp {
    d.at(23, 59, 59, 999_000_000)
        .in_tz("UTC")
        .map(|z| z.timestamp())
        .unwrap_or_else(|_| laravel::now().into())
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

async fn compute_visible_burndown(
    user: &User,
    project: &Project,
    sprint_id: Option<u64>,
    metric: &str,
) -> laravel::Result<BurndownReport> {
    let metric_mode = if metric == "count" { "count" } else { "points" };
    let sprints = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.asc())
        .order_by(Sprint::id.desc())
        .get()
        .await?;

    let selected_sprint = if let Some(sid) = sprint_id {
        sprints.iter().find(|s| s.id == sid).cloned()
    } else {
        sprints
            .iter()
            .find(|s| s.state == SprintState::Active)
            .or_else(|| sprints.iter().find(|s| s.state == SprintState::Closed))
            .or_else(|| sprints.first())
            .cloned()
    };

    let Some(sprint) = selected_sprint else {
        return Ok(BurndownReport {
            sprint: None,
            sprints,
            metric: metric_mode.to_owned(),
            initial_scope: 0.0,
            remaining_scope: 0.0,
            series: Vec::new(),
            scope_events: Vec::new(),
        });
    };

    let statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .get()
        .await?;
    let done_status_ids: HashSet<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::Done)
        .map(|s| s.id)
        .collect();

    let raw_events = SprintEvent::query()
        .filter(SprintEvent::sprint_id.eq(sprint.id))
        .order_by(SprintEvent::occurred_at.asc())
        .order_by(SprintEvent::id.asc())
        .get()
        .await?;

    let raw_current_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::sprint_id.eq(sprint.id) & Issue::archived_at.is_null())
        .get()
        .await?;

    let mut involved_issue_ids: HashSet<u64> = raw_events.iter().map(|e| e.issue_id).collect();
    for iss in &raw_current_issues {
        involved_issue_ids.insert(iss.id);
    }

    let raw_issue_vec: Vec<u64> = involved_issue_ids.iter().copied().collect();
    let visible_issues = if raw_issue_vec.is_empty() {
        Vec::new()
    } else {
        let loaded = Issue::query()
            .filter(Issue::id.is_in(raw_issue_vec) & Issue::archived_at.is_null())
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(user, project.organization_id, loaded).await?
    };

    let issues_map: HashMap<u64, Issue> = visible_issues.into_iter().map(|i| (i.id, i)).collect();
    let visible_ids: HashSet<u64> = issues_map.keys().copied().collect();

    let events: Vec<SprintEvent> = raw_events
        .into_iter()
        .filter(|e| visible_ids.contains(&e.issue_id))
        .collect();
    let current_sprint_issues: Vec<Issue> = raw_current_issues
        .into_iter()
        .filter(|i| visible_ids.contains(&i.id))
        .collect();

    let visible_vec: Vec<u64> = visible_ids.into_iter().collect();
    let histories = if visible_vec.is_empty() {
        Vec::new()
    } else {
        IssueStatusHistory::query()
            .filter(IssueStatusHistory::issue_id.is_in(&visible_vec))
            .order_by(IssueStatusHistory::entered_at.asc())
            .order_by(IssueStatusHistory::id.asc())
            .get()
            .await?
    };
    let mut histories_by_issue: HashMap<u64, Vec<IssueStatusHistory>> = HashMap::new();
    for h in histories {
        histories_by_issue.entry(h.issue_id).or_default().push(h);
    }

    let start_ts = sprint.started_at.or(sprint.start_date).unwrap_or(sprint.created_at);
    let end_ts = sprint
        .closed_at
        .or(sprint.end_date)
        .unwrap_or_else(|| start_ts.plus(14.days()));

    let start_date = ts_to_utc_date(start_ts);
    let mut end_date = ts_to_utc_date(end_ts);
    if end_date < start_date {
        end_date = start_date;
    }
    let mut days = Vec::new();
    let mut cur = start_date;
    let mut guard = 0;
    while cur <= end_date && guard < 366 {
        days.push(cur);
        cur = cur.plus(1.day());
        guard += 1;
    }
    let today = laravel::time::today();

    let baseline_cutoff = start_ts.plus(5.seconds());
    let mut issue_points_in_sprint: HashMap<u64, f64> = HashMap::new();
    let mut initial_scope = 0.0_f64;
    let mut scope_events = Vec::new();

    if events.is_empty() {
        for iss in &current_sprint_issues {
            let val = if metric_mode == "count" {
                1.0
            } else {
                iss.story_points.unwrap_or(0.0)
            };
            issue_points_in_sprint.insert(iss.id, val);
            initial_scope += val;
        }
    } else {
        for ev in &events {
            let pts = if metric_mode == "count" {
                1.0
            } else {
                ev.story_points
                    .or_else(|| issues_map.get(&ev.issue_id).and_then(|i| i.story_points))
                    .unwrap_or(0.0)
            };
            let key = issues_map
                .get(&ev.issue_id)
                .map(|i| i.key.clone())
                .unwrap_or_else(|| format!("#{}", ev.issue_id));

            if ev.occurred_at <= baseline_cutoff {
                match ev.event_type {
                    SprintEventType::Added => {
                        issue_points_in_sprint.insert(ev.issue_id, pts);
                    }
                    SprintEventType::Removed => {
                        issue_points_in_sprint.remove(&ev.issue_id);
                    }
                    SprintEventType::PointsChanged => {
                        if issue_points_in_sprint.contains_key(&ev.issue_id) {
                            issue_points_in_sprint.insert(ev.issue_id, pts);
                        }
                    }
                    SprintEventType::Completed => {}
                }
            } else {
                match ev.event_type {
                    SprintEventType::Added => {
                        let prev = issue_points_in_sprint.insert(ev.issue_id, pts).unwrap_or(0.0);
                        let delta = pts - prev;
                        scope_events.push(ScopeCreepItem {
                            date: ts_to_utc_date(ev.occurred_at).to_string(),
                            occurred_at: ev.occurred_at,
                            issue_id: ev.issue_id,
                            issue_key: key,
                            event_type: ev.event_type,
                            delta_points: round2(delta),
                            story_points: ev.story_points,
                        });
                    }
                    SprintEventType::Removed => {
                        if let Some(prev) = issue_points_in_sprint.remove(&ev.issue_id) {
                            scope_events.push(ScopeCreepItem {
                                date: ts_to_utc_date(ev.occurred_at).to_string(),
                                occurred_at: ev.occurred_at,
                                issue_id: ev.issue_id,
                                issue_key: key,
                                event_type: ev.event_type,
                                delta_points: round2(-prev),
                                story_points: ev.story_points,
                            });
                        }
                    }
                    SprintEventType::PointsChanged if metric_mode == "points" => {
                        let prev = issue_points_in_sprint.get(&ev.issue_id).copied().unwrap_or(0.0);
                        issue_points_in_sprint.insert(ev.issue_id, pts);
                        let delta = pts - prev;
                        if delta.abs() > f64::EPSILON {
                            scope_events.push(ScopeCreepItem {
                                date: ts_to_utc_date(ev.occurred_at).to_string(),
                                occurred_at: ev.occurred_at,
                                issue_id: ev.issue_id,
                                issue_key: key,
                                event_type: ev.event_type,
                                delta_points: round2(delta),
                                story_points: ev.story_points,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }

        initial_scope = 0.0;
        let mut baseline_map: HashMap<u64, f64> = HashMap::new();
        for ev in events.iter().filter(|e| e.occurred_at <= baseline_cutoff) {
            let pts = if metric_mode == "count" {
                1.0
            } else {
                ev.story_points
                    .or_else(|| issues_map.get(&ev.issue_id).and_then(|i| i.story_points))
                    .unwrap_or(0.0)
            };
            match ev.event_type {
                SprintEventType::Added => {
                    baseline_map.insert(ev.issue_id, pts);
                }
                SprintEventType::Removed => {
                    baseline_map.remove(&ev.issue_id);
                }
                SprintEventType::PointsChanged => {
                    if baseline_map.contains_key(&ev.issue_id) {
                        baseline_map.insert(ev.issue_id, pts);
                    }
                }
                SprintEventType::Completed => {}
            }
        }
        for v in baseline_map.values() {
            initial_scope += *v;
        }
    }

    let total_steps = (days.len().saturating_sub(1)).max(1) as f64;
    let mut series = Vec::with_capacity(days.len());
    let mut latest_remaining = initial_scope;

    for (idx, &day) in days.iter().enumerate() {
        let ideal = if days.len() <= 1 {
            0.0
        } else {
            round2((initial_scope * (1.0 - (idx as f64 / total_steps))).max(0.0))
        };

        let show_actual = sprint.state == SprintState::Closed || day <= today;
        let actual = if show_actual {
            let cutoff = end_of_utc_day(day);
            let rem = compute_visible_remaining_at(
                cutoff,
                &events,
                &current_sprint_issues,
                &issues_map,
                &histories_by_issue,
                &done_status_ids,
                metric_mode,
            );
            latest_remaining = rem;
            Some(round2(rem))
        } else {
            None
        };

        series.push(BurndownPoint {
            date: day.to_string(),
            ideal,
            actual,
        });
    }

    Ok(BurndownReport {
        sprint: Some(sprint),
        sprints,
        metric: metric_mode.to_owned(),
        initial_scope: round2(initial_scope),
        remaining_scope: round2(latest_remaining),
        series,
        scope_events,
    })
}

fn compute_visible_remaining_at(
    cutoff: Timestamp,
    events: &[SprintEvent],
    current_issues: &[Issue],
    issues_map: &HashMap<u64, Issue>,
    histories_by_issue: &HashMap<u64, Vec<IssueStatusHistory>>,
    done_status_ids: &HashSet<u64>,
    metric_mode: &str,
) -> f64 {
    let mut active_in_sprint: HashMap<u64, f64> = HashMap::new();

    if events.is_empty() {
        for iss in current_issues {
            if iss.created_at <= cutoff {
                let pts = if metric_mode == "count" {
                    1.0
                } else {
                    iss.story_points.unwrap_or(0.0)
                };
                active_in_sprint.insert(iss.id, pts);
            }
        }
    } else {
        for ev in events {
            if ev.occurred_at > cutoff {
                break;
            }
            let pts = if metric_mode == "count" {
                1.0
            } else {
                ev.story_points
                    .or_else(|| issues_map.get(&ev.issue_id).and_then(|i| i.story_points))
                    .unwrap_or(0.0)
            };
            match ev.event_type {
                SprintEventType::Added => {
                    active_in_sprint.insert(ev.issue_id, pts);
                }
                SprintEventType::Removed => {
                    active_in_sprint.remove(&ev.issue_id);
                }
                SprintEventType::PointsChanged => {
                    if active_in_sprint.contains_key(&ev.issue_id) {
                        active_in_sprint.insert(ev.issue_id, pts);
                    }
                }
                SprintEventType::Completed => {}
            }
        }
    }

    let mut remaining = 0.0;
    for (issue_id, pts) in active_in_sprint {
        let is_done = if let Some(hist) = histories_by_issue.get(&issue_id) {
            hist.iter()
                .rfind(|h| h.entered_at <= cutoff)
                .map(|h| done_status_ids.contains(&h.to_status_id))
                .unwrap_or_else(|| {
                    issues_map
                        .get(&issue_id)
                        .is_some_and(|i| i.resolved_at.is_some_and(|r| r <= cutoff))
                })
        } else {
            issues_map
                .get(&issue_id)
                .is_some_and(|i| i.resolved_at.is_some_and(|r| r <= cutoff))
        };
        if !is_done {
            remaining += pts;
        }
    }
    remaining
}
