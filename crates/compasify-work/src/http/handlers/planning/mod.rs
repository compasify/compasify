use std::collections::HashSet;

use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::issue_menu;
use crate::models::{
    DependencyKind, Issue, IssueLink, IssueLinkType, IssueType, LagUnit, PortfolioPlan, Project, ProjectPolicy,
    ScheduleBaseline, ScheduleCommitBatch, ScheduleImportRun, Sprint, SprintState, TimeBasis, User, Version,
    VersionStatus,
};
use crate::services::issue_security::IssueSecurityService;

pub mod baselines;
pub mod capacity;
pub mod commits;
pub mod config;
pub mod evm;
pub mod exchange;
pub mod imports;
pub mod plans;
pub mod preview;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    timeline(&user, &project, std::slice::from_ref(&project), None, request).await
}

async fn timeline(
    user: &User,
    project: &Project,
    projects: &[Project],
    plan: Option<&PortfolioPlan>,
    request: Request,
) -> laravel::Result<Response> {
    let editable = plan.is_none_or(|p| p.owner_id == user.id);
    let mut tasks = Vec::new();
    let mut releases = Vec::new();
    let mut baselines = Vec::new();
    let mut ids = Vec::new();
    let mut available_epics = HashSet::new();
    for source in projects {
        let issues = visible(user, source).await?;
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
            releases.push(json!({"id":release.id, "name":format!("{} · {}", source.key, release.name), "date":release.release_date}));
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
                        "name": snapshot.name,
                        "id": row["id"],
                        "start": row["start"],
                        "end": row["end"],
                        "durationMinutes": row.get("duration_minutes").cloned().unwrap_or(Value::Null),
                        "workMinutes": row.get("work_minutes").cloned().unwrap_or(Value::Null),
                        "costCents": row.get("cost_cents").cloned().unwrap_or(Value::Null),
                    }));
                }
            }
        }
    }
    let scheduling_config = config::load_or_default(project.id).await?;
    let links = links_with_hours(&ids, scheduling_config.hours_per_day).await?;
    let recent_commits = if plan.is_none() {
        ScheduleCommitBatch::query()
            .filter(ScheduleCommitBatch::project_id.eq(project.id) & ScheduleCommitBatch::undone_at.is_null())
            .order_by(ScheduleCommitBatch::id.desc())
            .limit(5)
            .get()
            .await?
            .into_iter()
            .map(|b| {
                json!({
                    "id": b.id,
                    "sourceKind": b.source_kind,
                    "undoToken": b.undo_token,
                    "summary": b.summary,
                    "createdAt": b.created_at,
                })
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let import_runs = if plan.is_none() {
        ScheduleImportRun::query()
            .filter(ScheduleImportRun::project_id.eq(project.id))
            .order_by(ScheduleImportRun::id.desc())
            .limit(10)
            .get()
            .await?
            .into_iter()
            .map(|r| {
                json!({
                    "id": r.id,
                    "sourceFormat": r.source_format,
                    "filename": r.filename,
                    "status": r.status,
                    "report": r.report_json,
                    "createdAt": r.created_at,
                })
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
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
        json!({"id":p.id,"name":p.name,"owner":editable,"shared":p.shared,"filters":filters,
            "projects":projects.iter().map(|p| &p.name).collect::<Vec<_>>()})
    });
    let can_administer = user.can(ProjectPolicy::administer, project).await?;
    let data = json!({
        "engine": preview::template()?,
        "tasks": tasks,
        "links": links,
        "baselines": baselines,
        "releases": releases,
        "plan": portfolio,
        "today": laravel::now().date(),
        "capture": plan.is_none() && !project.is_archived() && can_administer,
        "canAnalyzeCosts": plan.is_none() && can_administer,
        "schedulingConfig": scheduling_config,
        "recentCommits": recent_commits,
        "importRuns": import_runs,
    });
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(data).into_response());
    }
    let open = plan.is_none() && !project.is_archived();
    let issue_types = if open {
        IssueType::for_project(project, &[]).await?
    } else {
        Vec::new()
    };
    let menu = if open {
        let sprints = Sprint::query()
            .filter(Sprint::project_id.eq(project.id) & Sprint::state.ne(SprintState::Closed))
            .order_by(Sprint::position.asc())
            .order_by(Sprint::id.asc())
            .get()
            .await?;
        let mut options = issue_menu::options(project).await?;
        options["sprints"] = json!(sprints);
        options["issueTypes"] = json!(issue_types);
        Some(json!({"permissions": issue_menu::permissions(user, project).await?, "options": options}))
    } else {
        None
    };
    let creation_types = if open && user.can(ProjectPolicy::create_issues, project).await? {
        issue_types
            .into_iter()
            .filter(|issue_type| !issue_type.is_subtask)
            .collect()
    } else {
        Vec::new()
    };
    Ok(inertia::render(
        "Projects/Timeline",
        props! {"project" => project.clone(), "schedule" => data, "creationTypes" => creation_types, "menu" => menu},
    )
    .into_response())
}

pub async fn links(ids: &[u64]) -> laravel::Result<Vec<Value>> {
    links_with_hours(ids, 8).await
}

pub async fn links_with_hours(ids: &[u64], hours_per_day: i32) -> laravel::Result<Vec<Value>> {
    let mut links = Vec::new();
    let minutes_per_day = i64::from(hours_per_day.clamp(1, 24)) * 60;
    if !ids.is_empty() {
        for edge in IssueLink::query()
            .filter(
                IssueLink::source_issue_id.is_in(ids)
                    & IssueLink::target_issue_id.is_in(ids)
                    & (IssueLink::link_type.eq(IssueLinkType::Blocks)
                        | IssueLink::link_type.eq(IssueLinkType::Precedes)),
            )
            .get()
            .await?
        {
            let unit_str = match edge.lag_unit {
                LagUnit::Minute => "minute",
                LagUnit::Hour => "hour",
                LagUnit::Day => "day",
                LagUnit::Week => "week",
                LagUnit::Percent => "percent",
            };
            let basis_str = match edge.lag_basis {
                TimeBasis::Working => "working",
                TimeBasis::Elapsed => "elapsed",
            };
            let effective_value = if edge.lag_value != 0.0 {
                edge.lag_value
            } else {
                f64::from(edge.delay_days)
            };
            let lag = compasify_sched::build_lag(effective_value, unit_str, basis_str, minutes_per_day)
                .map_err(|_| laravel::abort(409))?;
            let engine_kind = match edge.dependency_type {
                DependencyKind::Fs => "finish_to_start",
                DependencyKind::Ss => "start_to_start",
                DependencyKind::Ff => "finish_to_finish",
                DependencyKind::Sf => "start_to_finish",
            };
            links.push(json!({
                "id": edge.id,
                "from": edge.source_issue_id,
                "to": edge.target_issue_id,
                "kind": edge.link_type,
                "dependencyType": edge.dependency_type,
                "engineKind": engine_kind,
                "delayDays": edge.delay_days,
                "lagValue": effective_value,
                "lagUnit": edge.lag_unit,
                "lagBasis": edge.lag_basis,
                "lag": lag,
            }));
        }
    }
    Ok(links)
}

async fn visible(user: &User, project: &Project) -> laravel::Result<Vec<Issue>> {
    let placed_ids = crate::actions::issues::placements::placed_issue_ids_for_project(project.id).await?;
    let browsable_ids: HashSet<u64> = if placed_ids.is_empty() {
        HashSet::from([project.id])
    } else {
        crate::services::permissions::PermissionService::browsable_projects(user, project.organization_id)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect()
    };
    let issues = if placed_ids.is_empty() {
        Issue::query()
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
            .await?
    } else {
        Issue::query()
            .filter(
                (Issue::project_id.eq(project.id) | Issue::id.is_in(&placed_ids))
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
            .await?
            .into_iter()
            .filter(|i| browsable_ids.contains(&i.project_id))
            .collect()
    };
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
        "rank": i.rank,
        "start": i.start_date,
        "end": i.due_date,
        "sprint": i.sprint_id,
        "priority": i.priority.rank,
        "minutes": i.remaining_estimate_minutes.or(i.original_estimate_minutes),
        "originalMinutes": i.original_estimate_minutes,
        "timeSpentMinutes": i.time_spent_minutes,
        "points": i.story_points,
        "statusName": i.status.name,
        "done": i.status.category == crate::models::StatusCategory::Done,
        "member": i.assignee_id,
        "memberName": i.assignee.as_ref().map(|u| &u.name),
        "team": i.team_id,
        "teamName": i.team.as_ref().map(|t| &t.name),
        "releases": i.fix_versions.iter().filter(|v| v.project_id == i.project_id && v.status != VersionStatus::Archived).map(|v| v.id).collect::<Vec<_>>(),
        "schedulingMode": i.scheduling_mode,
        "constraintType": i.constraint_type,
        "constraintDate": i.constraint_date,
        "deadlineDate": i.deadline_date,
        "taskType": i.task_type,
        "effortDriven": i.effort_driven,
        "isInactive": i.is_inactive,
        "percentCompleteMode": i.percent_complete_mode,
        "manualPercentComplete": i.manual_percent_complete,
        "durationMinutes": i.duration_minutes,
        "durationUnit": i.duration_unit,
        "durationBasis": i.duration_basis,
        "isMilestone": i.is_milestone,
        "levelingDelayMinutes": i.leveling_delay_minutes,
    })
}
