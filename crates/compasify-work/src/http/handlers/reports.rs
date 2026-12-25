use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Project, ProjectPolicy, User};
use crate::services::agile_reports::AgileReportService;
use crate::services::work_analysis::{ExploreQuery, WorkAnalysisService};
use crate::services::work_insights::{InsightFilter, WorkInsightService};

#[laravel::query]
pub struct ReportQuery {
    pub sprint_id: Option<u64>,
    pub version_id: Option<u64>,
    pub epic_id: Option<u64>,
    #[default = "points".to_owned()]
    pub metric: String,
    pub days: Option<i64>,
    pub issue_type_id: Option<u64>,
    pub assignee: Option<String>,
    pub measure: Option<String>,
    pub scope: Option<String>,
    pub by: Option<String>,
    pub split: Option<String>,
}

impl ReportQuery {
    fn insight_filter(&self, default_days: i64) -> InsightFilter {
        InsightFilter {
            days: self.days.unwrap_or(default_days),
            issue_type_id: self.issue_type_id,
            assignee: self.assignee.clone(),
        }
    }
}

#[laravel::query]
pub struct ReportOverviewQuery {
    #[default = 30]
    pub days: i64,
    pub issue_type_id: Option<u64>,
    pub assignee: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ReportOverviewQuery>,
) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let overview = WorkInsightService::overview(
        &user,
        &project,
        InsightFilter {
            days: query.days,
            issue_type_id: query.issue_type_id,
            assignee: query.assignee.clone(),
        },
    )
    .await?;

    Ok(inertia::render(
        "Projects/Reports/Index",
        props! {
            "project" => project,
            "overview" => overview,
            "filters" => json!({
                "days": query.days.clamp(7, 180),
                "issue_type_id": query.issue_type_id,
                "assignee": query.assignee,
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
            let report = AgileReportService::release_burndown(&project, &user, query.version_id, &query.metric).await?;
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
            let report = AgileReportService::cfd_for_user(&user, &project, query.days.unwrap_or(30)).await?;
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
            let report = AgileReportService::control_for_user(&user, &project, query.days.unwrap_or(90)).await?;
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
            let report =
                AgileReportService::created_vs_resolved_for_user(&user, &project, query.days.unwrap_or(30)).await?;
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
        "breakdown" => {
            let report = WorkInsightService::breakdown(&user, &project).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Breakdown",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "aging" => {
            let report = WorkInsightService::aging(&user, &project).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Aging",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "stages" => {
            let report = WorkAnalysisService::stages(&user, &project, query.insight_filter(90)).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Stages",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "time-trends" => {
            let report = WorkAnalysisService::time_trends(&user, &project, query.insight_filter(90)).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/TimeTrends",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "workload" => {
            let report = WorkAnalysisService::workload(&user, &project, query.insight_filter(30)).await?;
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Workload",
                props! {
                    "project" => project,
                    "report" => report,
                },
            )
            .into_response())
        }
        "explore" => {
            let report = {
                let explore = ExploreQuery::parse(
                    query.measure.as_deref(),
                    query.scope.as_deref(),
                    query.by.as_deref(),
                    query.split.as_deref(),
                );
                WorkAnalysisService::explore(&user, &project, query.insight_filter(90), explore).await?
            };
            if wants_json {
                return Ok(Json(report).into_response());
            }
            Ok(inertia::render(
                "Projects/Reports/Explore",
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
