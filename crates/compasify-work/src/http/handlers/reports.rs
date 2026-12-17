use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Issue, Project, ProjectPolicy, Sprint, SprintState, User};
use crate::services::agile_reports::AgileReportService;
use crate::services::issue_security::IssueSecurityService;

#[laravel::query]
pub struct ReportQuery {
    pub sprint_id: Option<u64>,
    pub version_id: Option<u64>,
    pub epic_id: Option<u64>,
    #[default = "points".to_owned()]
    pub metric: String,
    #[default = 30]
    pub days: i64,
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;
    let total_issues = visible_issues.len() as u64;
    let resolved_issues = visible_issues.iter().filter(|i| i.resolved_at.is_some()).count() as u64;
    let weekly = AgileReportService::created_vs_resolved_from_issues(&visible_issues, 7);
    let active_sprint =
        Sprint::first_where(Sprint::project_id.eq(project.id) & Sprint::state.eq(SprintState::Active)).await?;
    let closed_sprints_count = Sprint::query()
        .filter(Sprint::project_id.eq(project.id) & Sprint::state.eq(SprintState::Closed))
        .count()
        .await?;

    Ok(inertia::render(
        "Projects/Reports/Index",
        props! {
            "project" => project,
            "weekly" => weekly.series,
            "summary" => json!({
                "totalIssues": total_issues,
                "resolvedIssues": resolved_issues,
                "activeSprint": active_sprint,
                "closedSprintsCount": closed_sprints_count,
            }),
        },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, report_type)): Params<(String, String)>,
    Query(query): Query<ReportQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let wants_json = request.wants_json() && request.header("x-inertia").is_none();

    match report_type.as_str() {
        "burndown" => {
            let report = AgileReportService::burndown_for_user(&user, &project, query.sprint_id, &query.metric).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Burndown",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "burnup" => {
            let report = AgileReportService::sprint_burnup(&project, &user, query.sprint_id, &query.metric).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Burnup",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "release-burndown" => {
            let report =
                AgileReportService::release_burndown(&project, &user, query.version_id, &query.metric).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/ReleaseBurndown",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "epic-burndown" => {
            let report = AgileReportService::epic_burndown(&project, &user, query.epic_id, &query.metric).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/EpicBurndown",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "velocity" => {
            let report = AgileReportService::velocity_for_user(&user, &project).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Velocity",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "cfd" => {
            let report = AgileReportService::cfd_for_user(&user, &project, query.days).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Cfd",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "control" => {
            let days = if query.days == 30 { 90 } else { query.days };
            let report = AgileReportService::control_for_user(&user, &project, days).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Control",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "created-vs-resolved" => {
            let report = AgileReportService::created_vs_resolved_for_user(&user, &project, query.days).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/CreatedVsResolved",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        _ => Err(laravel::abort(404)),
    }
}
