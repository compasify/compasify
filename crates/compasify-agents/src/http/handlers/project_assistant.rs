use std::collections::{HashMap, HashSet};

use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use crate::models::{
    Issue, IssueLink, IssueLinkType, Project, ProjectPolicy, Sprint, SprintState, StatusCategory, User,
};
use crate::services::permissions::IssueSecurityService;

#[derive(Serialize)]
pub(super) struct SprintOption {
    id: u64,
    name: String,
    state: SprintState,
}

pub(super) async fn sprint_options(project: &Project) -> laravel::Result<Vec<SprintOption>> {
    Ok(Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.desc())
        .order_by(Sprint::id.desc())
        .get()
        .await?
        .into_iter()
        .map(|sprint| SprintOption {
            id: sprint.id,
            name: sprint.name,
            state: sprint.state,
        })
        .collect())
}

#[derive(Serialize)]
struct SprintRisk {
    id: u64,
    key: String,
    summary: String,
    reasons: Vec<&'static str>,
    blockers: Vec<(u64, String)>,
}

pub async fn sprint_summary(
    Authenticated(user): Authenticated<User>,
    project: Project,
    sprint: Sprint,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    laravel::abort_unless(sprint.project_id == project.id, 404)?;
    let issues = Issue::query()
        .filter(
            Issue::project_id.eq(project.id)
                & Issue::sprint_id.eq(sprint.id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .order_by(Issue::issue_number.asc())
        .with(Issue::status)
        .get()
        .await?;
    let issues = IssueSecurityService::filter_visible_issues(&user, project.organization_id, issues).await?;
    let open: Vec<_> = issues
        .iter()
        .filter(|issue| issue.status.category != StatusCategory::Done)
        .collect();
    let risks = if sprint.state == SprintState::Closed {
        Vec::new()
    } else {
        sprint_risks(&user, &project, &sprint, &open).await?
    };
    Ok(private_json(json!({
        "sprint_id": sprint.id,
        "total": issues.len(),
        "done": issues.len() - open.len(),
        "remaining": open.len(),
        "risks": risks,
    })))
}

async fn sprint_risks(
    user: &User,
    project: &Project,
    sprint: &Sprint,
    open: &[&Issue],
) -> laravel::Result<Vec<SprintRisk>> {
    if open.is_empty() {
        return Ok(Vec::new());
    }
    let target_ids: Vec<_> = open.iter().map(|issue| issue.id).collect();
    let links = IssueLink::query()
        .filter(IssueLink::target_issue_id.is_in(target_ids) & IssueLink::link_type.eq(IssueLinkType::Blocks))
        .get()
        .await?;
    let source_ids: HashSet<_> = links.iter().map(|link| link.source_issue_id).collect();
    let sources = Issue::query()
        .filter(
            Issue::id.is_in(source_ids)
                & Issue::project_id.eq(project.id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .with(Issue::status)
        .get()
        .await?;
    let visible = IssueSecurityService::filter_visible_issues(user, project.organization_id, sources).await?;
    let active_keys: HashMap<_, _> = visible
        .into_iter()
        .filter(|issue| issue.status.category != StatusCategory::Done)
        .map(|issue| (issue.id, issue.key))
        .collect();
    let mut blockers: HashMap<u64, Vec<(u64, String)>> = HashMap::new();
    for link in links {
        if let Some(key) = active_keys.get(&link.source_issue_id) {
            blockers
                .entry(link.target_issue_id)
                .or_default()
                .push((link.source_issue_id, key.clone()));
        }
    }

    let today = laravel::now().date();
    let sprint_end = sprint
        .end_date
        .and_then(|time| time.in_tz("UTC").ok())
        .map(|time| time.date());
    let mut risks = Vec::new();
    for issue in open {
        let mut reasons = Vec::new();
        let mut issue_blockers = blockers.remove(&issue.id).unwrap_or_default();
        issue_blockers.sort();
        issue_blockers.dedup();
        if !issue_blockers.is_empty() {
            reasons.push("blocked");
        }
        if issue.is_flagged {
            reasons.push("flagged");
        }
        if issue.assignee_id.is_none() {
            reasons.push("unassigned");
        }
        if issue.due_date.is_some_and(|date| date < today) {
            reasons.push("overdue");
        }
        if issue.due_date.zip(sprint_end).is_some_and(|(due, end)| due > end) {
            reasons.push("after_sprint");
        }
        if !reasons.is_empty() {
            risks.push(SprintRisk {
                id: issue.id,
                key: issue.key.clone(),
                summary: issue.summary.clone(),
                reasons,
                blockers: issue_blockers,
            });
        }
    }
    Ok(risks)
}

fn private_json(value: impl Serialize) -> Response {
    Json(value)
        .into_response()
        .with_header("cache-control", "private, no-store")
}
