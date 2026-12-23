use laravel::db;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::models::{Issue, IssueType, Priority, Project, Status, StatusCategory, Team, TeamMember, User};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

const ASSIGNED_LIMIT: usize = 10;
const RECENT_LIMIT: usize = 8;

#[derive(Serialize)]
struct WorkItem {
    id: u64,
    key: String,
    summary: String,
    issue_type: IssueType,
    status: Status,
    priority: Priority,
    due_date: Option<Date>,
    is_overdue: bool,
    updated_at: Timestamp,
}

impl WorkItem {
    fn from_issue(issue: Issue, today: Date) -> Self {
        Self {
            is_overdue: issue.status.category != StatusCategory::Done && issue.due_date.is_some_and(|due| due < today),
            issue_type: (*issue.issue_type).clone(),
            status: (*issue.status).clone(),
            priority: (*issue.priority).clone(),
            id: issue.id,
            key: issue.key,
            summary: issue.summary,
            due_date: issue.due_date,
            updated_at: issue.updated_at,
        }
    }
}

#[laravel::auth::page(home)]
pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let Some(org) = sync_active_organization(&mut user).await? else {
        return Ok(Redirect::to("/organizations/settings").into_response());
    };
    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let today = laravel::now().date();

    let assigned = open_assigned_issues(&user, org.id, &projects).await?;
    let assigned_total = assigned.len();
    let assigned: Vec<WorkItem> = assigned
        .into_iter()
        .take(ASSIGNED_LIMIT)
        .map(|issue| WorkItem::from_issue(issue, today))
        .collect();
    let recent: Vec<WorkItem> = recently_updated_issues(&user, org.id, &projects)
        .await?
        .into_iter()
        .map(|issue| WorkItem::from_issue(issue, today))
        .collect();

    let team_ids = TeamMember::query()
        .filter(TeamMember::user_id.eq(user.id))
        .pluck(TeamMember::team_id)
        .await?;
    let teams = if team_ids.is_empty() {
        Vec::new()
    } else {
        Team::query()
            .filter(Team::organization_id.eq(org.id) & Team::id.is_in(&team_ids))
            .order_by(Team::name)
            .get()
            .await?
    };

    Ok(inertia::render(
        "YourWork/Index",
        props! {
            "organization" => org,
            "recentProjects" => projects,
            "teams" => teams,
            "assignedIssues" => assigned,
            "assignedTotal" => assigned_total,
            "recentIssues" => recent,
        },
    )
    .into_response())
}

/// Every open issue assigned to the user that they may see, soonest due date first, then by priority.
async fn open_assigned_issues(user: &User, organization_id: u64, projects: &[Project]) -> laravel::Result<Vec<Issue>> {
    let open_status_ids = Status::query()
        .filter(Status::organization_id.eq(organization_id) & Status::category.ne(StatusCategory::Done))
        .pluck(Status::id)
        .await?;
    if projects.is_empty() || open_status_ids.is_empty() {
        return Ok(Vec::new());
    }

    let project_ids: Vec<u64> = projects.iter().map(|project| project.id).collect();
    let issues = Issue::query()
        .filter(
            Issue::organization_id.eq(organization_id)
                & Issue::project_id.is_in(&project_ids)
                & Issue::assignee_id.eq(user.id)
                & Issue::status_id.is_in(&open_status_ids)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .with((Issue::issue_type, Issue::status, Issue::priority))
        .get()
        .await?;

    let mut visible = IssueSecurityService::filter_visible_issues(user, organization_id, issues).await?;
    visible.sort_by_key(|issue| (issue.due_date.is_none(), issue.due_date, issue.priority.rank, issue.id));
    Ok(visible)
}

/// The latest changed issues the user reported, is assigned to, or acted on.
async fn recently_updated_issues(
    user: &User,
    organization_id: u64,
    projects: &[Project],
) -> laravel::Result<Vec<Issue>> {
    if projects.is_empty() {
        return Ok(Vec::new());
    }

    let project_ids: Vec<u64> = projects.iter().map(|project| project.id).collect();
    let uid = user.id as i64;
    let issues = Issue::query()
        .filter(
            Issue::organization_id.eq(organization_id)
                & Issue::project_id.is_in(&project_ids)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null()
                & db::raw!(
                    "(issues.assignee_id = {uid} OR issues.reporter_id = {uid} OR EXISTS (
                        SELECT 1 FROM issue_activities a WHERE a.issue_id = issues.id AND a.actor_id = {uid}
                    ))"
                ),
        )
        .with((Issue::issue_type, Issue::status, Issue::priority))
        .order_by(Issue::updated_at.desc())
        .order_by(Issue::id.desc())
        // Issues hidden by a security level are dropped after this query, so fetch a few spare ones.
        .limit((RECENT_LIMIT * 5) as u64)
        .get()
        .await?;

    let mut visible = IssueSecurityService::filter_visible_issues(user, organization_id, issues).await?;
    visible.truncate(RECENT_LIMIT);
    Ok(visible)
}
