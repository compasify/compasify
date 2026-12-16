use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{Project, ProjectPolicy, User};
use crate::services::audit_logger::AuditLogger;

pub async fn store(Authenticated(user): Authenticated<User>, mut project: Project) -> laravel::Result<Redirect> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    let now = laravel::now();
    let uid = user.id;
    update!(project {
        archived_at: Some(now),
        archived_by: Some(uid),
    })
    .await?;

    crate::actions::goals::rollup::recalculate_for_project(project.id).await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.archived",
        Some("Project"),
        Some(project.id),
        format!("Archived project {}", project.key),
        serde_json::json!({}),
        None,
    )
    .await;

    inertia::flash("toast", format!("Project {} archived.", project.key))?;
    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, mut project: Project) -> laravel::Result<Redirect> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    update!(project {
        archived_at: None,
        archived_by: None,
    })
    .await?;

    crate::actions::goals::rollup::recalculate_for_project(project.id).await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.restored",
        Some("Project"),
        Some(project.id),
        format!("Restored project {}", project.key),
        serde_json::json!({}),
        None,
    )
    .await;

    inertia::flash("toast", format!("Project {} restored.", project.key))?;
    Ok(Redirect::back())
}
