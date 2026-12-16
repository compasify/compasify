use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::models::{
    IssueType, OrganizationPolicy, Project, ProjectPolicy, User, Workflow, WorkflowScheme, WorkflowSchemeEntry,
};
use crate::services::audit_logger::AuditLogger;

#[derive(Serialize)]
pub struct WorkflowSchemeDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub is_default: bool,
    pub entries: Vec<WorkflowSchemeEntry>,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct WorkflowSchemeEntryInput {
    pub issue_type_id: Option<u64>,
    pub workflow_id: u64,
}

#[laravel::query]
pub struct WorkflowSchemeIndexQuery {
    pub project_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWorkflowSchemeInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[serde(default)]
    pub entries: Vec<WorkflowSchemeEntryInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateWorkflowSchemeInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub entries: Option<Vec<WorkflowSchemeEntryInput>>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<WorkflowSchemeIndexQuery>,
) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    ensure_organization_metadata_defaults(org.id).await?;

    let can_manage = user.can(OrganizationPolicy::manage_schemes, &org).await?;
    let project = if let Some(pid) = query.project_id
        && let Some(p) = Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(org.id)).await?
        && user.can(ProjectPolicy::browse, &p).await?
    {
        Some(p)
    } else {
        None
    };

    let schemes = WorkflowScheme::query()
        .filter(WorkflowScheme::organization_id.eq(org.id))
        .with(WorkflowScheme::entries)
        .order_by(WorkflowScheme::id)
        .get()
        .await?;

    let scheme_dtos: Vec<WorkflowSchemeDto> = schemes
        .into_iter()
        .map(|s| WorkflowSchemeDto {
            id: s.id,
            organization_id: s.organization_id,
            name: s.name,
            description: s.description,
            is_default: s.is_default,
            entries: s.entries.to_vec(),
        })
        .collect();

    let workflows = Workflow::query()
        .filter(Workflow::organization_id.eq(org.id))
        .order_by(Workflow::id)
        .get()
        .await?;
    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id))
        .order_by(IssueType::hierarchy_level.desc())
        .order_by(IssueType::id)
        .get()
        .await?;

    Ok(inertia::render(
        "Projects/Settings/WorkflowSchemes",
        props! {
            "organization" => org,
            "project" => project,
            "schemes" => scheme_dtos,
            "workflows" => workflows,
            "issueTypes" => issue_types,
            "canManage" => can_manage,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreWorkflowSchemeInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let valid_wf_ids: std::collections::HashSet<u64> = Workflow::query()
        .filter(Workflow::organization_id.eq(org.id))
        .pluck(Workflow::id)
        .await?
        .into_iter()
        .collect();
    let valid_type_ids: std::collections::HashSet<u64> = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id))
        .pluck(IssueType::id)
        .await?
        .into_iter()
        .collect();

    for e in &form.entries {
        if !valid_wf_ids.contains(&e.workflow_id) {
            invalid!(entries => "Invalid workflow for this organization.");
        }
        if let Some(tid) = e.issue_type_id
            && !valid_type_ids.contains(&tid)
        {
            invalid!(entries => "Invalid issue type for this organization.");
        }
    }

    let default_wf_id = Workflow::first_where(Workflow::organization_id.eq(org.id) & Workflow::is_default.eq(true))
        .await?
        .map(|w| w.id);

    let name = form.name.trim().to_owned();
    let desc = form.description.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let scheme = db::transaction(async |_| {
        let scheme = create!(WorkflowScheme {
            organization_id: org.id,
            name: &name,
            description: desc,
            is_default: false,
        })
        .await?;

        let mut seen_types: std::collections::HashSet<Option<u64>> = std::collections::HashSet::new();
        for e in &form.entries {
            if !seen_types.insert(e.issue_type_id) {
                continue;
            }
            create!(WorkflowSchemeEntry {
                workflow_scheme_id: scheme.id,
                issue_type_id: e.issue_type_id,
                workflow_id: e.workflow_id,
            })
            .await?;
        }
        if !seen_types.contains(&None)
            && let Some(wf_id) = default_wf_id
        {
            create!(WorkflowSchemeEntry {
                workflow_scheme_id: scheme.id,
                issue_type_id: None,
                workflow_id: wf_id,
            })
            .await?;
        }

        crate::services::workflow_engine::WorkflowEngine::validate_assignment(org.id, Some(scheme.id)).await?;
        Ok(scheme)
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "workflows",
        "workflow_scheme.created",
        Some("WorkflowScheme"),
        Some(scheme.id),
        format!("Created workflow scheme '{}'", scheme.name),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({ "id": scheme.id, "name": scheme.name })).into_response());
    }

    inertia::flash("toast", format!("Workflow scheme '{}' created.", scheme.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    mut workflow_scheme: WorkflowScheme,
    input: ValidRequest<UpdateWorkflowSchemeInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if workflow_scheme.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    if let Some(ref entries) = form.entries {
        let valid_wf_ids: std::collections::HashSet<u64> = Workflow::query()
            .filter(Workflow::organization_id.eq(org.id))
            .pluck(Workflow::id)
            .await?
            .into_iter()
            .collect();
        let valid_type_ids: std::collections::HashSet<u64> = IssueType::query()
            .filter(IssueType::organization_id.eq(org.id))
            .pluck(IssueType::id)
            .await?
            .into_iter()
            .collect();

        for e in entries {
            if !valid_wf_ids.contains(&e.workflow_id) {
                invalid!(entries => "Invalid workflow for this organization.");
            }
            if let Some(tid) = e.issue_type_id
                && !valid_type_ids.contains(&tid)
            {
                invalid!(entries => "Invalid issue type for this organization.");
            }
        }
    }

    db::transaction(async |_| {
        if let Sometimes::Present(ref name) = form.name {
            update!(workflow_scheme { name: name.trim() }).await?;
        }
        if let Sometimes::Present(ref desc) = form.description {
            update!(workflow_scheme {
                description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            })
            .await?;
        }

        if let Some(ref entries) = form.entries {
            let sid = workflow_scheme.id as i64;
            db::query!("SELECT id FROM workflow_schemes WHERE id = {sid} FOR UPDATE")
                .scalar::<i64>()
                .await?
                .or_abort(404)?;
            db::query!("DELETE FROM workflow_scheme_entries WHERE workflow_scheme_id = {sid}")
                .delete()
                .await?;
            let mut seen_types: std::collections::HashSet<Option<u64>> = std::collections::HashSet::new();
            for e in entries {
                if !seen_types.insert(e.issue_type_id) {
                    continue;
                }
                create!(WorkflowSchemeEntry {
                    workflow_scheme_id: workflow_scheme.id,
                    issue_type_id: e.issue_type_id,
                    workflow_id: e.workflow_id,
                })
                .await?;
            }
            crate::services::workflow_engine::WorkflowEngine::validate_assignment(org.id, Some(workflow_scheme.id))
                .await?;
        }

        Ok(())
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "workflows",
        "workflow_scheme.updated",
        Some("WorkflowScheme"),
        Some(workflow_scheme.id),
        format!("Updated workflow scheme '{}'", workflow_scheme.name),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "id": workflow_scheme.id, "updated": true })).into_response());
    }

    inertia::flash("toast", "Workflow scheme updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    workflow_scheme: WorkflowScheme,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    if workflow_scheme.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let sid = workflow_scheme.id as i64;
    db::transaction(async |_| {
        // Assignments hold FOR SHARE through commit. Check usage only after
        // acquiring the conflicting lock so a completed assignment is visible.
        let scheme = db::query!("SELECT * FROM workflow_schemes WHERE id = {sid} FOR UPDATE")
            .select_one_as::<WorkflowScheme>()
            .await?
            .or_abort(404)?;
        laravel::abort_unless(scheme.organization_id == org.id, 404)?;
        if scheme.is_default {
            invalid!(workflow_scheme => "The default workflow scheme cannot be deleted.");
        }
        if db::query!("SELECT EXISTS(SELECT 1 FROM projects WHERE workflow_scheme_id = {sid})")
            .scalar::<bool>()
            .await?
            .unwrap_or(true)
        {
            invalid!(workflow_scheme => "Cannot delete a workflow scheme assigned to projects.");
        }
        scheme.delete().await?;
        Ok(())
    })
    .await?;
    inertia::flash("toast", "Workflow scheme deleted.")?;
    Ok(Redirect::back())
}
