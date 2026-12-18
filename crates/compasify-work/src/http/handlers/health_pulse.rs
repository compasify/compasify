use std::collections::HashSet;

use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    AsyncCheckin, AsyncCheckinResponse, HillChartScope, HillChartSnapshot, Issue, Project, ProjectHealthStatus,
    ProjectHealthUpdate, ProjectPolicy, Status, StatusCategory, User,
};
use crate::services::permissions::PermissionService;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreHealthUpdateInput {
    #[serde(default)]
    pub status: ProjectHealthStatus,
    #[validate(required, max_length(2000))]
    pub summary: String,
    pub highlights: Option<String>,
    pub risks: Option<String>,
    pub update_cadence_days: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreHillScopeInput {
    #[validate(required, max_length(140))]
    pub name: String,
    #[validate(max_length(24))]
    pub color: Option<String>,
    pub position: Option<i32>,
    pub linked_issue_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateHillScopeInput {
    #[validate(required, max_length(140))]
    pub name: Sometimes<String>,
    pub color: Sometimes<String>,
    pub position: Sometimes<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreHillSnapshotInput {
    #[validate(required, max_length(140))]
    pub label: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCheckinInput {
    #[validate(required, max_length(140))]
    pub title: String,
    #[validate(required, max_length(500))]
    pub prompt: String,
    #[validate(max_length(16))]
    pub cadence: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCheckinResponseInput {
    #[validate(required, max_length(2000))]
    pub body: String,
    #[validate(max_length(16))]
    pub mood: Option<String>,
}

async fn compute_live_project_metrics(project: &Project) -> laravel::Result<Value> {
    let done_ids: HashSet<u64> = Status::query()
        .filter(Status::organization_id.eq(project.organization_id) & Status::category.eq(StatusCategory::Done))
        .pluck(Status::id)
        .await?
        .into_iter()
        .collect();
    let issues: Vec<Issue> = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null() & Issue::archived_at.is_null())
        .get()
        .await?
        .into_iter()
        .filter(Issue::is_active_work_item)
        .collect();
    let today = laravel::now().date();
    let total = issues.len();
    let done = issues.iter().filter(|i| done_ids.contains(&i.status_id)).count();
    let overdue = issues
        .iter()
        .filter(|i| !done_ids.contains(&i.status_id) && i.due_date.is_some_and(|d| d < today))
        .count();
    let milestones = issues.iter().filter(|i| i.is_milestone).count();
    Ok(json!({
        "total_issues": total,
        "done_issues": done,
        "overdue_issues": overdue,
        "milestones_count": milestones,
    }))
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_edit = user.can(ProjectPolicy::edit_issues, &project).await?;

    let updates = ProjectHealthUpdate::query()
        .filter(ProjectHealthUpdate::project_id.eq(project.id))
        .order_by(ProjectHealthUpdate::created_at.desc())
        .limit(30)
        .get()
        .await?;
    let scopes = HillChartScope::query()
        .filter(HillChartScope::project_id.eq(project.id))
        .order_by(HillChartScope::id.asc())
        .get()
        .await?;
    let snapshots = HillChartSnapshot::query()
        .filter(HillChartSnapshot::project_id.eq(project.id))
        .order_by(HillChartSnapshot::created_at.desc())
        .limit(12)
        .get()
        .await?;
    let checkins = AsyncCheckin::query()
        .filter(AsyncCheckin::project_id.eq(project.id))
        .order_by(AsyncCheckin::id.asc())
        .get()
        .await?;
    let checkin_ids: Vec<u64> = checkins.iter().map(|c| c.id).collect();
    let responses = if checkin_ids.is_empty() {
        Vec::new()
    } else {
        AsyncCheckinResponse::query()
            .filter(AsyncCheckinResponse::checkin_id.is_in(&checkin_ids))
            .order_by(AsyncCheckinResponse::created_at.desc())
            .limit(50)
            .get()
            .await?
    };
    let live_metrics = compute_live_project_metrics(&project).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "updates": updates,
            "scopes": scopes,
            "snapshots": snapshots,
            "checkins": checkins,
            "responses": responses,
            "live_metrics": live_metrics,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/HealthPulse",
        props! {
            "project" => project,
            "updates" => updates,
            "scopes" => scopes,
            "snapshots" => snapshots,
            "checkins" => checkins,
            "responses" => responses,
            "liveMetrics" => live_metrics,
            "canEdit" => can_edit,
        },
    )
    .into_response())
}

pub async fn store_update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreHealthUpdateInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let metrics_snapshot = compute_live_project_metrics(&project).await?;
    let upd = create!(ProjectHealthUpdate {
        organization_id: project.organization_id,
        project_id: project.id,
        author_id: Some(user.id),
        status: input.status,
        summary: input.summary.trim(),
        highlights: input.highlights.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        risks: input.risks.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        metrics_snapshot,
        update_cadence_days: input.update_cadence_days.unwrap_or(7).clamp(1, 90),
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "update": upd })))
}

pub async fn store_hill_scope(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreHillScopeInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let scope = create!(HillChartScope {
        organization_id: project.organization_id,
        project_id: project.id,
        name: input.name.trim(),
        color: input.color.as_deref().unwrap_or("#0C66E4"),
        position: input.position.unwrap_or(15).clamp(0, 100),
        linked_issue_id: input.linked_issue_id,
        updated_by: Some(user.id),
    })
    .await?;
    Ok(Created(json!({ "scope": scope })))
}

pub async fn update_hill_scope(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut scope: HillChartScope,
    Valid(input): Valid<UpdateHillScopeInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(scope.project_id == project.id, 404)?;

    if let Sometimes::Present(name) = input.name {
        update!(scope { name: name.trim() }).await?;
    }
    if let Sometimes::Present(color) = input.color {
        update!(scope { color: color.trim() }).await?;
    }
    if let Sometimes::Present(pos) = input.position {
        update!(scope {
            position: pos.clamp(0, 100),
            updated_by: Some(user.id),
        })
        .await?;
    }
    Ok(Json(json!({ "scope": scope })))
}

pub async fn store_hill_snapshot(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreHillSnapshotInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let scopes = HillChartScope::query()
        .filter(HillChartScope::project_id.eq(project.id))
        .order_by(HillChartScope::id.asc())
        .get()
        .await?;
    let snap_val: Value = scopes
        .iter()
        .map(|s| json!({ "id": s.id, "name": s.name, "color": s.color, "position": s.position }))
        .collect();
    let snap = create!(HillChartSnapshot {
        organization_id: project.organization_id,
        project_id: project.id,
        label: input.label.trim(),
        scopes_snapshot: snap_val,
        created_by: Some(user.id),
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "snapshot": snap })))
}

pub async fn store_checkin(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreCheckinInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let cadence = match input.cadence.as_deref() {
        Some("weekly") => "weekly",
        _ => "daily",
    };
    let checkin = create!(AsyncCheckin {
        organization_id: project.organization_id,
        project_id: project.id,
        title: input.title.trim(),
        prompt: input.prompt.trim(),
        cadence,
        is_active: true,
        created_by: Some(user.id),
    })
    .await?;
    Ok(Created(json!({ "checkin": checkin })))
}

pub async fn store_checkin_response(
    Authenticated(user): Authenticated<User>,
    project: Project,
    checkin: AsyncCheckin,
    Valid(input): Valid<StoreCheckinResponseInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    laravel::abort_unless(checkin.project_id == project.id, 404)?;
    let mood = match input.mood.as_deref() {
        Some("great") => "great",
        Some("blocked") => "blocked",
        _ => "ok",
    };
    let resp = create!(AsyncCheckinResponse {
        checkin_id: checkin.id,
        user_id: user.id,
        body: input.body.trim(),
        mood,
        created_at: laravel::now(),
    })
    .await?;
    Ok(Created(json!({ "response": resp })))
}

/// Executive Mission Control / Lineup across all browsable organization projects:
/// aggregates latest Health Status, `update_missing` cadence flag, and Hill Chart progress.
pub async fn mission_control(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let now_ts = laravel::now().timestamp();

    let mut rows = Vec::with_capacity(projects.len());
    for p in &projects {
        let latest = ProjectHealthUpdate::query()
            .filter(ProjectHealthUpdate::project_id.eq(p.id))
            .order_by(ProjectHealthUpdate::created_at.desc())
            .first()
            .await?;
        let update_missing = match &latest {
            None => true,
            Some(u) => {
                let threshold = u
                    .created_at
                    .checked_add(((u.update_cadence_days.max(1) as i64) * 24).hours())
                    .unwrap_or(u.created_at);
                threshold < now_ts
            }
        };
        let scopes = HillChartScope::query()
            .filter(HillChartScope::project_id.eq(p.id))
            .get()
            .await?;
        let avg_hill = if scopes.is_empty() {
            None
        } else {
            let sum: i64 = scopes.iter().map(|s| s.position as i64).sum();
            Some((sum as f64 / scopes.len() as f64).round() as i32)
        };
        let metrics = compute_live_project_metrics(p).await?;
        let can_edit = user.can(ProjectPolicy::edit_issues, p).await?;

        rows.push(json!({
            "project_id": p.id,
            "key": p.key,
            "name": p.name,
            "avatar_color": p.avatar_color,
            "latest_update": latest,
            "update_missing": update_missing,
            "hill_scopes_count": scopes.len(),
            "hill_avg_position": avg_hill,
            "metrics": metrics,
            "can_edit": can_edit,
        }));
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "projects": rows })).into_response());
    }

    Ok(inertia::render(
        "Workspace/MissionControl",
        props! {
            "organization" => org,
            "projects" => rows,
        },
    )
    .into_response())
}
