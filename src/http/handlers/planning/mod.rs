use std::collections::HashSet;

use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{
    Issue, IssueLink, IssueLinkType, PortfolioPlan, Project, ProjectPolicy, ScheduleBaseline, User, Version,
    VersionStatus,
};
use crate::services::issue_security::IssueSecurityService;

pub mod baselines;
pub mod capacity;
pub mod evm;
pub mod exchange;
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
                    baselines.push(json!({"slot":snapshot.slot,"id":row["id"],"start":row["start"],"end":row["end"]}));
                }
            }
        }
    }
    let links = links(&ids).await?;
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
    let data = json!({"engine":preview::template()?,"tasks":tasks,"links":links,"baselines":baselines,"releases":releases,"plan":portfolio,
        "today":laravel::now().date(),"capture":plan.is_none() && !project.is_archived() && can_administer,
        "canAnalyzeCosts":plan.is_none() && can_administer});
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(data).into_response());
    }
    let creation_types =
        if plan.is_none() && !project.is_archived() && user.can(ProjectPolicy::create_issues, project).await? {
            use crate::models::IssueType;
            IssueType::for_project(project, &[])
                .await?
                .into_iter()
                .filter(|issue_type| !issue_type.is_subtask)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
    Ok(inertia::render(
        "Projects/Timeline",
        props! {"project" => project.clone(), "schedule" => data, "creationTypes" => creation_types},
    )
    .into_response())
}

pub(crate) async fn links(ids: &[u64]) -> laravel::Result<Vec<Value>> {
    let mut links = Vec::new();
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
            let lag = compasify_sched::working_day_lag(edge.delay_days).map_err(|_| laravel::abort(409))?;
            links.push(
                json!({"id":edge.id,"from":edge.source_issue_id,"to":edge.target_issue_id,
                "kind":edge.link_type,"delayDays":edge.delay_days,"lag":lag}),
            );
        }
    }
    Ok(links)
}

async fn visible(user: &User, project: &Project) -> laravel::Result<Vec<Issue>> {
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
    json!({"id":i.id,"key":i.key,"summary":i.summary,"project":i.project_id,
        "epic":i.issue_type.hierarchy_level >= 2,"parent":i.parent_id.filter(|id| ids.contains(id)).or(i.epic_id.filter(|id| ids.contains(id))),"rank":i.rank,
        "start":i.start_date,"end":i.due_date,"sprint":i.sprint_id,"priority":i.priority.rank,
        "minutes":i.remaining_estimate_minutes.or(i.original_estimate_minutes),"points":i.story_points,
        "done":i.status.category == crate::models::StatusCategory::Done,
        "member":i.assignee_id,"memberName":i.assignee.as_ref().map(|u| &u.name),
        "team":i.team_id,"teamName":i.team.as_ref().map(|t| &t.name),
        "releases":i.fix_versions.iter().filter(|v| v.project_id == i.project_id && v.status != VersionStatus::Archived).map(|v| v.id).collect::<Vec<_>>()})
}
