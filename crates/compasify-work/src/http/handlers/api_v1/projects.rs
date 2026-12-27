use std::collections::{BTreeSet, HashMap};

use laravel::db;
use laravel::http::Created;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, Valid, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::actions::projects::create::{CreateProjectParams, create_project};
use crate::http::guards;
use crate::models::{
    DefaultAssignee, IssueType, OrganizationMember, OrganizationPolicy, PluginInstallation, Priority, Project,
    ProjectPolicy, ProjectTemplate, Status, User, Workflow, WorkflowSchemeEntry, WorkflowStatus, WorkflowTransition,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::permissions::PermissionService;
use crate::services::workflow_engine::HandoffContract;
use crate::support::project_blueprints::find_builtin;

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreProjectInput {
    #[validate(required, min_length(2), max_length(16))]
    pub key: String,
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    /// `software` (the default), or `designs` or `documents` for one without boards or sprints.
    pub kind: Option<String>,
    pub template: Option<ProjectTemplate>,
    pub lead_id: Option<u64>,
    pub default_assignee: Option<DefaultAssignee>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdateProjectInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub lead_id: Sometimes<Option<u64>>,
    pub default_assignee: Sometimes<DefaultAssignee>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<Vec<Project>>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut projects = PermissionService::browsable_projects(&user, org.id).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request) {
        projects.retain(|p| allowed.contains(&p.id));
    }
    Ok(Json(projects))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ApiStoreProjectInput>,
) -> laravel::Result<Created<Project>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;

    let focus = match form.kind.as_deref() {
        None | Some("software") => None,
        Some(kind @ ("designs" | "documents")) => find_builtin(kind),
        Some(_) => invalid!(kind => "Choose software, designs or documents."),
    };
    let mut project = create_project(CreateProjectParams {
        organization: &org,
        creator: &user,
        key: &form.key,
        name: &form.name,
        description: form.description.as_deref(),
        template: form.template.unwrap_or(ProjectTemplate::Scrum),
        lead_id: form.lead_id,
        default_assignee: form.default_assignee.unwrap_or(DefaultAssignee::Unassigned),
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;
    if let Some(focus) = focus {
        update!(project {
            enabled_views: json!(focus.enabled_views),
            view_config: focus.view_config(),
            blueprint_key: Some(focus.key.as_str()),
        })
        .await?;
    }

    let _ = AuditLogger::record(
        org.id,
        Some(user.id),
        "projects",
        "project.created_api",
        Some("Project"),
        Some(project.id),
        format!("Created project {} ({}) via API", project.name, project.key),
        json!({ "key": project.key }),
        None,
    )
    .await;

    Ok(Created(project))
}

pub async fn show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Project>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    Ok(Json(project))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
    Valid(form): Valid<ApiUpdateProjectInput>,
) -> laravel::Result<Json<Project>> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    if let Sometimes::Present(name) = form.name {
        update!(project { name: name.trim() }).await?;
    }
    if let Sometimes::Present(desc) = form.description {
        update!(project {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(lead_id) = form.lead_id {
        if let Some(lid) = lead_id {
            let member = OrganizationMember::query()
                .filter(
                    OrganizationMember::organization_id.eq(project.organization_id)
                        & OrganizationMember::user_id.eq(lid),
                )
                .exists()
                .await?;
            if !member {
                invalid!(lead_id => "Project lead must belong to the organization.");
            }
        }
        update!(project { lead_id }).await?;
    }
    if let Sometimes::Present(da) = form.default_assignee {
        update!(project { default_assignee: da }).await?;
    }

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.updated_api",
        Some("Project"),
        Some(project.id),
        format!("Updated project {} via API", project.key),
        json!({}),
        None,
    )
    .await;

    Ok(Json(project))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    update!(project {
        archived_at: Some(laravel::now()),
        archived_by: Some(user.id),
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.archived_api",
        Some("Project"),
        Some(project.id),
        format!("Archived project {} via API", project.key),
        json!({}),
        None,
    )
    .await;

    Ok(Json(json!({ "archived": true, "id": project.id })))
}

pub async fn project_workflows_payload(user: &User, project: &Project) -> laravel::Result<Value> {
    user.authorize(ProjectPolicy::browse, project).await?;

    let mut mappings = Vec::new();
    let mut workflow_ids = BTreeSet::new();
    let mut has_default_entry = false;

    if let Some(scheme_id) = project.workflow_scheme_id {
        let entries = WorkflowSchemeEntry::query()
            .filter(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
            .order_by(WorkflowSchemeEntry::id.asc())
            .get()
            .await?;
        for entry in entries {
            if entry.issue_type_id.is_none() {
                has_default_entry = true;
            }
            workflow_ids.insert(entry.workflow_id);
            mappings.push(json!({
                "issue_type_id": entry.issue_type_id,
                "workflow_id": entry.workflow_id,
            }));
        }
    }

    if !has_default_entry
        && let Some(default_wf) =
            Workflow::first_where(Workflow::organization_id.eq(project.organization_id) & Workflow::is_default.eq(true))
                .await?
    {
        workflow_ids.insert(default_wf.id);
        mappings.push(json!({
            "issue_type_id": Value::Null,
            "workflow_id": default_wf.id,
        }));
    }

    let org_statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .get()
        .await?;
    let status_map: HashMap<u64, Status> = org_statuses.into_iter().map(|s| (s.id, s)).collect();

    let mut workflows_json = Vec::with_capacity(workflow_ids.len());
    for wid in workflow_ids {
        let Some(wf) = Workflow::find(wid).await? else {
            continue;
        };
        if wf.organization_id != project.organization_id {
            continue;
        }
        let wf_statuses = WorkflowStatus::query()
            .filter(WorkflowStatus::workflow_id.eq(wf.id))
            .order_by(WorkflowStatus::id.asc())
            .get()
            .await?;
        let wf_transitions = WorkflowTransition::query()
            .filter(WorkflowTransition::workflow_id.eq(wf.id))
            .order_by(WorkflowTransition::id.asc())
            .get()
            .await?;

        let statuses: Vec<Value> = wf_statuses
            .into_iter()
            .map(|ws| {
                let st = status_map.get(&ws.status_id);
                json!({
                    "status_id": ws.status_id,
                    "name": st.map(|s| s.name.as_str()).unwrap_or(""),
                    "category": st.map(|s| s.category),
                    "is_initial": ws.is_initial,
                })
            })
            .collect();

        let transitions: Vec<Value> = wf_transitions
            .into_iter()
            .map(|t| {
                let handoff = HandoffContract::parse(&t.validators).ok().flatten();
                let mut item = json!({
                    "id": t.id,
                    "name": t.name,
                    "description": t.description,
                    "from_status_id": t.from_status_id,
                    "to_status_id": t.to_status_id,
                    "to_status_name": status_map.get(&t.to_status_id).map(|s| s.name.as_str()),
                    "field_screen_id": t.field_screen_id,
                    "transition_fields": t.transition_fields,
                    "conditions": t.conditions,
                    "validators": t.validators,
                    "post_functions": t.post_functions,
                });
                if let Some(contract) = handoff {
                    item["handoff"] = json!(contract);
                }
                item
            })
            .collect();

        workflows_json.push(json!({
            "id": wf.id,
            "name": wf.name,
            "description": wf.description,
            "is_default": wf.is_default,
            "statuses": statuses,
            "transitions": transitions,
        }));
    }

    let allowed_types = project.scoped_issue_type_ids();
    let issue_types: Vec<Value> = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .order_by(IssueType::id.asc())
        .get()
        .await?
        .into_iter()
        .filter(|kind| allowed_types.as_ref().is_none_or(|ids| ids.contains(&kind.id)))
        .map(|kind| json!({ "id": kind.id, "name": kind.name, "is_subtask": kind.is_subtask }))
        .collect();
    let priorities: Vec<Value> = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank.asc())
        .get()
        .await?
        .into_iter()
        .map(|item| json!({ "id": item.id, "name": item.name, "is_default": item.is_default }))
        .collect();

    Ok(json!({
        "project_id": project.id,
        "project_key": project.key,
        "issue_types": issue_types,
        "priorities": priorities,
        "workflow_scheme_id": project.workflow_scheme_id,
        "mappings": mappings,
        "workflows": workflows_json,
    }))
}

pub async fn workflows_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(
        guards::token_allowed_project_ids(&request).is_none_or(|allowed| allowed.contains(&project.id)),
        404,
    )?;
    Ok(Json(project_workflows_payload(&user, &project).await?))
}

#[derive(db::FromRow)]
struct ActiveManagedAppRow {
    installation_id: i64,
    scope: i64,
    app: String,
    runtime: String,
    version: String,
    manifest: Value,
    grants: Value,
    display_name: String,
}

pub async fn project_app_tools_payload(user: &User, project: &Project) -> laravel::Result<Value> {
    user.authorize(ProjectPolicy::browse, project).await?;

    let org_id = project.organization_id as i64;
    let project_id = project.id as i64;

    let managed_rows = db::query!(
        "SELECT b.installation AS installation_id, b.scope, b.app, r.runtime, r.version,
                r.manifest, b.grants, i.display_name
         FROM app_bindings b
         JOIN plugin_installations i ON i.id = b.installation
         JOIN app_releases r ON r.id = b.release
         WHERE b.org = {org_id}
           AND (b.scope = 0 OR b.scope = {project_id})
           AND i.enabled = TRUE
           AND NOT EXISTS (
               SELECT 1 FROM app_scopes s
               WHERE s.org = {org_id} AND s.app = b.app
                 AND s.scope IN (0, {project_id}) AND s.blocked = TRUE
           )
         ORDER BY b.app ASC, b.scope DESC"
    )
    .select_as::<ActiveManagedAppRow>()
    .await?;

    let mut seen_apps = BTreeSet::new();
    let mut managed_apps = Vec::new();
    let mut unified_tools = Vec::new();
    let mut ui_slots = Vec::new();
    for row in managed_rows {
        if !seen_apps.insert(row.app.clone()) {
            continue;
        }
        let manifest_name = row.manifest.get("name").and_then(Value::as_str);
        let description = row.manifest.get("description").and_then(Value::as_str);
        let slot = row.manifest.get("slot").cloned().unwrap_or(Value::Null);
        let contract = row.manifest.get("contract").cloned().unwrap_or(Value::Null);
        let capabilities = row.manifest.get("capabilities").cloned().unwrap_or_else(|| json!([]));
        if let Some(slot_name) = slot.as_str() {
            ui_slots.push(json!({ "app_id": row.app, "runtime": row.runtime, "slot": slot_name }));
        }
        if let Some(extra_slots) = row.manifest.get("ui_slots").and_then(Value::as_array) {
            for s in extra_slots {
                if let Some(name) = s.as_str() {
                    ui_slots.push(json!({ "app_id": row.app, "runtime": row.runtime, "slot": name }));
                }
            }
        }
        if let Some(declared_tools) = row.manifest.get("tools").and_then(Value::as_array) {
            for t in declared_tools {
                unified_tools.push(json!({
                    "app_id": row.app,
                    "runtime": row.runtime,
                    "name": t["name"],
                    "description": t["description"],
                    "input_schema": t.get("input_schema").cloned().unwrap_or_else(|| json!({"type":"object"})),
                    "ui_resource": t.get("ui_resource").cloned().unwrap_or(Value::Null),
                    "approval_policy": t.get("approval_policy").cloned().unwrap_or_else(|| json!("auto")),
                }));
            }
        }
        managed_apps.push(json!({
            "installation_id": row.installation_id,
            "app_id": row.app,
            "display_name": manifest_name.unwrap_or(&row.display_name),
            "description": description,
            "scope": if row.scope == 0 { "organization" } else { "project" },
            "runtime": row.runtime,
            "version": row.version,
            "slot": slot,
            "capabilities": capabilities,
            "grants": row.grants,
            "contract": contract,
        }));
    }

    #[derive(db::FromRow)]
    struct CompanionToolRow {
        id: i64,
        app_id: String,
        display_name: String,
        base_url: String,
        slots_json: Value,
        tools_json: Value,
        capabilities: Value,
    }
    let companions = db::query!(
        "SELECT id, app_id, display_name, base_url, slots_json, tools_json, capabilities
         FROM remote_companion_apps
         WHERE organization_id = {org_id} AND status = 'approved'
         ORDER BY app_id ASC"
    )
    .select_as::<CompanionToolRow>()
    .await?;
    let mut companion_apps = Vec::new();
    for comp in companions {
        if let Some(slots) = comp.slots_json.as_array() {
            for s in slots {
                if let Some(name) = s.as_str() {
                    ui_slots.push(json!({
                        "app_id": comp.app_id,
                        "display_name": comp.display_name,
                        "runtime": "remote_companion",
                        "slot": name,
                        "base_url": comp.base_url,
                    }));
                }
            }
        }
        if let Some(tools) = comp.tools_json.as_array() {
            for t in tools {
                unified_tools.push(json!({
                    "app_id": comp.app_id,
                    "display_name": comp.display_name,
                    "runtime": "remote_companion",
                    "name": t["name"],
                    "description": t["description"],
                    "input_schema": t.get("input_schema").cloned().unwrap_or_else(|| json!({"type":"object"})),
                    "ui_resource": t.get("ui_resource").cloned().unwrap_or(Value::Null),
                    "approval_policy": t.get("approval_policy").cloned().unwrap_or_else(|| json!("auto")),
                }));
            }
        }
        companion_apps.push(json!({
            "id": comp.id,
            "app_id": comp.app_id,
            "display_name": comp.display_name,
            "base_url": comp.base_url,
            "capabilities": comp.capabilities,
            "ui_slots": comp.slots_json,
        }));
    }

    let plugins = PluginInstallation::query()
        .filter(PluginInstallation::organization_id.eq(project.organization_id) & PluginInstallation::enabled.eq(true))
        .order_by(PluginInstallation::plugin_id.asc())
        .get()
        .await?;

    let integrations: Vec<Value> = plugins
        .into_iter()
        .filter(|p| p.category != "managed" && p.project_id.is_none_or(|pid| pid == project.id))
        .map(|p| {
            json!({
                "installation_id": p.id,
                "plugin_id": p.plugin_id,
                "display_name": p.display_name,
                "category": p.category,
                "scope": if p.project_id.is_some() { "project" } else { "organization" },
                "health_status": p.health_status,
            })
        })
        .collect();

    Ok(json!({
        "project_id": project.id,
        "project_key": project.key,
        "managed_apps": managed_apps,
        "companion_apps": companion_apps,
        "tools": unified_tools,
        "ui_slots": ui_slots,
        "integrations": integrations,
    }))
}

pub async fn app_tools_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(
        guards::token_allowed_project_ids(&request).is_none_or(|allowed| allowed.contains(&project.id)),
        404,
    )?;
    Ok(Json(project_app_tools_payload(&user, &project).await?))
}
