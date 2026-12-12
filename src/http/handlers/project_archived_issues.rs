use std::collections::{HashMap, HashSet};

use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Issue, IssuePolicy, Project, ProjectPolicy, User, UserSummary};
use crate::services::issue_security::IssueSecurityService;

#[laravel::query]
pub struct ArchivedIssuesQuery {
    pub q: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ArchivedIssuesQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let search_raw = query.q.unwrap_or_default();
    let search_lower = search_raw.trim().to_ascii_lowercase();

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_not_null() & Issue::deleted_at.is_null())
        .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
        .order_by(Issue::archived_at.desc())
        .order_by(Issue::id.desc())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let filtered_issues: Vec<Issue> = if search_lower.is_empty() {
        visible_issues
    } else {
        visible_issues
            .into_iter()
            .filter(|i| {
                i.key.to_ascii_lowercase().contains(&search_lower)
                    || i.summary.to_ascii_lowercase().contains(&search_lower)
            })
            .collect()
    };

    let archived_by_ids: Vec<u64> = filtered_issues
        .iter()
        .filter_map(|i| i.archived_by)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let archived_by_map: HashMap<u64, UserSummary> = if archived_by_ids.is_empty() {
        HashMap::new()
    } else {
        User::find_many(archived_by_ids)
            .await?
            .into_iter()
            .map(|u| (u.id, u.to_summary()))
            .collect()
    };

    let mut rows: Vec<Value> = Vec::with_capacity(filtered_issues.len());
    for issue in filtered_issues {
        let can_restore = user.can(IssuePolicy::update, &issue).await?;
        let can_delete = user.can(IssuePolicy::delete, &issue).await?;
        let archived_by_user = issue.archived_by.and_then(|uid| archived_by_map.get(&uid).cloned());

        rows.push(json!({
            "id": issue.id,
            "key": issue.key,
            "summary": issue.summary,
            "issue_type": *issue.issue_type,
            "status": *issue.status,
            "priority": *issue.priority,
            "assignee": issue.assignee.as_ref().map(User::to_summary),
            "archived_at": issue.archived_at,
            "archived_by": issue.archived_by,
            "archived_by_user": archived_by_user,
            "updated_at": issue.updated_at,
            "can_restore": can_restore,
            "can_delete": can_delete,
        }));
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "issues": rows,
            "searchQuery": search_raw,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/ArchivedIssues",
        props! {
            "project" => project,
            "issues" => rows,
            "searchQuery" => search_raw,
        },
    )
    .into_response())
}
