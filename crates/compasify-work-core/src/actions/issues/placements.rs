use std::collections::HashSet;

use laravel::db;

use crate::models::{Issue, Project, User};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

/// Returns all issue IDs placed (multi-homed) into `project_id`.
pub async fn placed_issue_ids_for_project(project_id: u64) -> laravel::Result<Vec<u64>> {
    let pid = project_id as i64;
    let rows = db::query!(
        "SELECT issue_id FROM issue_project_placements WHERE project_id = {pid} ORDER BY id ASC"
    )
    .select()
    .await?;
    let mut ids = Vec::with_capacity(rows.len());
    for row in rows {
        let id: i64 = row.try_get("issue_id")?;
        ids.push(id as u64);
    }
    Ok(ids)
}

/// Loads all non-archived, non-deleted issues that either belong to `project`
/// as their Home Project OR are multi-homed into `project` via `issue_project_placements`,
/// strictly enforcing Home Project `BrowseProjects` permission and `IssueSecurityService`.
pub async fn visible_project_issues_with_placements(
    user: &User,
    project: &Project,
) -> laravel::Result<Vec<Issue>> {
    let placed_ids = placed_issue_ids_for_project(project.id).await?;
    let browsable_ids: HashSet<u64> = if placed_ids.is_empty() {
        HashSet::from([project.id])
    } else {
        PermissionService::browsable_projects(user, project.organization_id)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect()
    };

    let raw = if placed_ids.is_empty() {
        Issue::query()
            .filter(
                Issue::project_id.eq(project.id)
                    & Issue::organization_id.eq(project.organization_id)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::labels))
            .order_by(Issue::rank.asc())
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
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::labels))
            .order_by(Issue::rank.asc())
            .order_by(Issue::id.asc())
            .get()
            .await?
    };

    // Enforce Home Project BrowseProjects & active-intake isolation before IssueSecurityService!
    let home_authorized: Vec<Issue> = raw
        .into_iter()
        .filter(|i| browsable_ids.contains(&i.project_id) && i.is_active_work_item())
        .collect();

    IssueSecurityService::filter_visible_issues(user, project.organization_id, home_authorized).await
}
