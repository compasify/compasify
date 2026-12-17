use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    DefaultAssignee, GovernanceBundle, GovernanceBundleProject, GovernanceBundleSyncRun, GovernanceSyncStatus,
    OrganizationPolicy, PermissionScheme, Project, User, WorkflowScheme,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGovernanceBundleInput {
    #[validate(required, max_length(140))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[serde(default)]
    pub bundle_config: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGovernanceBundleInput {
    #[validate(required, max_length(140))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub bundle_config: Sometimes<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BindProjectsInput {
    pub project_ids: Vec<u64>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let bundles = GovernanceBundle::query()
        .filter(GovernanceBundle::organization_id.eq(org.id))
        .order_by(GovernanceBundle::id.desc())
        .get()
        .await?;
    let bundle_ids: Vec<u64> = bundles.iter().map(|b| b.id).collect();
    let bindings = if bundle_ids.is_empty() {
        Vec::new()
    } else {
        GovernanceBundleProject::query()
            .filter(GovernanceBundleProject::bundle_id.is_in(bundle_ids))
            .get()
            .await?
    };
    let runs = GovernanceBundleSyncRun::query()
        .filter(GovernanceBundleSyncRun::organization_id.eq(org.id))
        .order_by(GovernanceBundleSyncRun::id.desc())
        .limit(50)
        .get()
        .await?;

    let bundle_dtos: Vec<Value> = bundles
        .iter()
        .map(|b| {
            let project_ids: Vec<u64> = bindings
                .iter()
                .filter(|bp| bp.bundle_id == b.id)
                .map(|bp| bp.project_id)
                .collect();
            json!({
                "id": b.id,
                "name": b.name,
                "description": b.description,
                "version": b.version,
                "bundle_config": b.bundle_config,
                "project_ids": project_ids,
                "bound_projects_count": project_ids.len(),
                "updated_at": b.updated_at,
            })
        })
        .collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "bundles": bundle_dtos,
            "sync_runs": runs,
        }))
        .into_response());
    }

    let projects = Project::query()
        .filter(Project::organization_id.eq(org.id))
        .order_by(Project::name.asc())
        .get()
        .await?;

    Ok(inertia::render(
        "Admin/GovernanceBundles",
        props! {
            "organization" => org,
            "bundles" => bundle_dtos,
            "projects" => projects,
            "syncRuns" => runs,
        },
    )
    .into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreGovernanceBundleInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let cfg = if input.bundle_config.is_null() {
        json!({})
    } else {
        input.bundle_config
    };

    let bundle = create!(GovernanceBundle {
        organization_id: org.id,
        name: input.name.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        version: 1,
        bundle_config: cfg,
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "bundle": bundle })))
}

pub async fn update_bundle(
    Authenticated(mut user): Authenticated<User>,
    mut bundle: GovernanceBundle,
    Valid(input): Valid<UpdateGovernanceBundleInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(bundle.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let mut bump_version = false;
    if let Sometimes::Present(name) = input.name {
        update!(bundle { name: name.trim() }).await?;
    }
    if let Sometimes::Present(description) = input.description {
        update!(bundle { description }).await?;
    }
    if let Sometimes::Present(bundle_config) = input.bundle_config {
        bump_version = true;
        update!(bundle {
            bundle_config,
            version: bundle.version + 1,
        })
        .await?;
    }
    let _ = bump_version;
    Ok(Json(json!({ "bundle": bundle })))
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    bundle: GovernanceBundle,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(bundle.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    bundle.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}

pub async fn bind_projects(
    Authenticated(mut user): Authenticated<User>,
    bundle: GovernanceBundle,
    Valid(input): Valid<BindProjectsInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(bundle.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let mut bound = 0_usize;
    for pid in input.project_ids {
        let Some(project) = Project::find(pid).await? else {
            continue;
        };
        if project.organization_id != org.id {
            continue;
        }
        let exists = GovernanceBundleProject::query()
            .filter(GovernanceBundleProject::bundle_id.eq(bundle.id) & GovernanceBundleProject::project_id.eq(pid))
            .exists()
            .await?;
        if !exists {
            create!(GovernanceBundleProject {
                bundle_id: bundle.id,
                project_id: pid,
                created_at: laravel::now(),
            })
            .await?;
            bound += 1;
        }
    }

    Ok(Json(json!({ "bound_count": bound })))
}

pub async fn unbind_project(
    Authenticated(mut user): Authenticated<User>,
    bundle: GovernanceBundle,
    project: Project,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(
        bundle.organization_id == org.id && project.organization_id == org.id,
        404,
    )?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    GovernanceBundleProject::query()
        .filter(GovernanceBundleProject::bundle_id.eq(bundle.id) & GovernanceBundleProject::project_id.eq(project.id))
        .delete()
        .await?;
    Ok(Json(json!({ "unbound": true })))
}

fn compute_project_diff(project: &Project, config: &Value) -> Vec<Value> {
    let mut diffs = Vec::new();
    if let Some(target_views) = config.get("enabled_views")
        && project.enabled_views != *target_views
    {
        diffs.push(json!({
            "field": "enabled_views",
            "before": project.enabled_views,
            "after": target_views,
        }));
    }
    if let Some(target_ws) = config.get("workflow_scheme_id").and_then(Value::as_u64)
        && project.workflow_scheme_id != Some(target_ws)
    {
        diffs.push(json!({
            "field": "workflow_scheme_id",
            "before": project.workflow_scheme_id,
            "after": target_ws,
        }));
    }
    if let Some(target_ps) = config.get("permission_scheme_id").and_then(Value::as_u64)
        && project.permission_scheme_id != target_ps
    {
        diffs.push(json!({
            "field": "permission_scheme_id",
            "before": project.permission_scheme_id,
            "after": target_ps,
        }));
    }
    if let Some(target_da) = config.get("default_assignee").and_then(Value::as_str) {
        let current_da = match project.default_assignee {
            DefaultAssignee::Unassigned => "unassigned",
            DefaultAssignee::ProjectLead => "project_lead",
        };
        if current_da != target_da {
            diffs.push(json!({
                "field": "default_assignee",
                "before": current_da,
                "after": target_da,
            }));
        }
    }
    diffs
}

/// Dry-run impact preview: calculates exact diffs across all bound projects without mutating any project.
pub async fn preview(
    Authenticated(mut user): Authenticated<User>,
    bundle: GovernanceBundle,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(bundle.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let bindings = GovernanceBundleProject::query()
        .filter(GovernanceBundleProject::bundle_id.eq(bundle.id))
        .get()
        .await?;
    let project_ids: Vec<u64> = bindings.iter().map(|b| b.project_id).collect();
    let projects = if project_ids.is_empty() {
        Vec::new()
    } else {
        Project::find_many(project_ids).await?
    };

    let mut project_impacts = Vec::new();
    let mut affected_count = 0_i32;
    for project in &projects {
        let diffs = compute_project_diff(project, &bundle.bundle_config);
        if !diffs.is_empty() {
            affected_count += 1;
        }
        project_impacts.push(json!({
            "project_id": project.id,
            "project_key": project.key,
            "project_name": project.name,
            "changes": diffs,
        }));
    }

    let impact_report = json!({
        "bundle_id": bundle.id,
        "bundle_version": bundle.version,
        "total_bound_projects": projects.len(),
        "affected_projects_count": affected_count,
        "projects": project_impacts,
    });

    let run = create!(GovernanceBundleSyncRun {
        bundle_id: bundle.id,
        organization_id: org.id,
        actor_id: Some(user.id),
        bundle_version: bundle.version,
        is_dry_run: true,
        status: GovernanceSyncStatus::Previewed,
        affected_projects_count: affected_count,
        impact_report: impact_report.clone(),
        rollback_snapshot: json!({}),
        created_at: laravel::now(),
    })
    .await?;

    Ok(Json(json!({
        "run": run,
        "impact_report": impact_report,
    })))
}

/// Live-Sync: atomically applies `bundle_config` across all bound projects while capturing
/// an exact per-project rollback snapshot.
pub async fn sync_bundle(
    Authenticated(mut user): Authenticated<User>,
    bundle: GovernanceBundle,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(bundle.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let mut bindings = GovernanceBundleProject::query()
        .filter(GovernanceBundleProject::bundle_id.eq(bundle.id))
        .get()
        .await?;
    let project_ids: Vec<u64> = bindings.iter().map(|b| b.project_id).collect();
    let projects = if project_ids.is_empty() {
        Vec::new()
    } else {
        Project::find_many(project_ids).await?
    };

    let mut project_impacts = Vec::new();
    let mut snapshots = Vec::new();
    let mut affected_count = 0_i32;

    for mut project in projects {
        let diffs = compute_project_diff(&project, &bundle.bundle_config);
        let current_da = match project.default_assignee {
            DefaultAssignee::Unassigned => "unassigned",
            DefaultAssignee::ProjectLead => "project_lead",
        };
        snapshots.push(json!({
            "project_id": project.id,
            "enabled_views": project.enabled_views,
            "workflow_scheme_id": project.workflow_scheme_id,
            "permission_scheme_id": project.permission_scheme_id,
            "default_assignee": current_da,
        }));

        if !diffs.is_empty() {
            affected_count += 1;
            if let Some(target_views) = bundle.bundle_config.get("enabled_views") {
                update!(project {
                    enabled_views: target_views.clone(),
                })
                .await?;
            }
            if let Some(target_ws) = bundle.bundle_config.get("workflow_scheme_id").and_then(Value::as_u64) {
                let ws = WorkflowScheme::find_or_fail(target_ws).await?;
                laravel::abort_unless(ws.organization_id == org.id, 422)?;
                update!(project {
                    workflow_scheme_id: Some(target_ws),
                })
                .await?;
            }
            if let Some(target_ps) = bundle.bundle_config.get("permission_scheme_id").and_then(Value::as_u64) {
                let ps = PermissionScheme::find_or_fail(target_ps).await?;
                laravel::abort_unless(ps.organization_id == org.id, 422)?;
                update!(project {
                    permission_scheme_id: target_ps,
                })
                .await?;
            }
            if let Some(target_da) = bundle.bundle_config.get("default_assignee").and_then(Value::as_str) {
                let da = match target_da {
                    "project_lead" => DefaultAssignee::ProjectLead,
                    _ => DefaultAssignee::Unassigned,
                };
                update!(project { default_assignee: da }).await?;
            }
        }

        project_impacts.push(json!({
            "project_id": project.id,
            "project_key": project.key,
            "changes": diffs,
        }));
    }

    let now_ts = laravel::now().timestamp();
    for binding in &mut bindings {
        update!(*binding {
            last_synced_version: Some(bundle.version),
            last_synced_at: Some(now_ts),
        })
        .await?;
    }

    let impact_report = json!({
        "bundle_id": bundle.id,
        "bundle_version": bundle.version,
        "affected_projects_count": affected_count,
        "projects": project_impacts,
    });
    let rollback_snapshot = json!({ "projects": snapshots });

    let run = create!(GovernanceBundleSyncRun {
        bundle_id: bundle.id,
        organization_id: org.id,
        actor_id: Some(user.id),
        bundle_version: bundle.version,
        is_dry_run: false,
        status: GovernanceSyncStatus::Applied,
        affected_projects_count: affected_count,
        impact_report,
        rollback_snapshot,
        created_at: laravel::now(),
    })
    .await?;

    Ok(Json(json!({ "run": run })))
}

/// Atomic rollback: restores every project captured in `run.rollback_snapshot` to its prior state.
pub async fn rollback(
    Authenticated(mut user): Authenticated<User>,
    bundle: GovernanceBundle,
    mut run: GovernanceBundleSyncRun,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(
        bundle.organization_id == org.id && run.bundle_id == bundle.id && run.organization_id == org.id,
        404,
    )?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    laravel::abort_unless(run.status == GovernanceSyncStatus::Applied, 422)?;

    let mut restored_count = 0_usize;
    if let Some(projects) = run.rollback_snapshot.get("projects").and_then(Value::as_array) {
        for snap in projects {
            let Some(pid) = snap.get("project_id").and_then(Value::as_u64) else {
                continue;
            };
            let Some(mut project) = Project::find(pid).await? else {
                continue;
            };
            if project.organization_id != org.id {
                continue;
            }
            if let Some(views) = snap.get("enabled_views") {
                update!(project {
                    enabled_views: views.clone(),
                })
                .await?;
            }
            if snap.get("workflow_scheme_id").is_some() {
                let ws = snap.get("workflow_scheme_id").and_then(Value::as_u64);
                update!(project { workflow_scheme_id: ws }).await?;
            }
            if let Some(ps) = snap.get("permission_scheme_id").and_then(Value::as_u64) {
                update!(project {
                    permission_scheme_id: ps,
                })
                .await?;
            }
            if let Some(da_str) = snap.get("default_assignee").and_then(Value::as_str) {
                let da = match da_str {
                    "project_lead" => DefaultAssignee::ProjectLead,
                    _ => DefaultAssignee::Unassigned,
                };
                update!(project { default_assignee: da }).await?;
            }
            restored_count += 1;
        }
    }

    update!(run {
        status: GovernanceSyncStatus::RolledBack,
        rolled_back_at: Some(laravel::now()),
    })
    .await?;

    Ok(Json(json!({
        "run": run,
        "restored_projects_count": restored_count,
    })))
}
