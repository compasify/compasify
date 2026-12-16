use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::models::{
    FieldScreen, Group, OrganizationPolicy, Project, ProjectPolicy, ProjectRole, Resolution, Status, StatusCategory,
    User, Workflow, WorkflowSchemeEntry, WorkflowStatus, WorkflowTransition,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::workflow_engine::HandoffContract;

#[derive(Serialize)]
pub struct WorkflowDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub is_default: bool,
    pub statuses: Vec<WorkflowStatusDto>,
    pub transitions: Vec<EditorTransition>,
}

#[derive(Serialize)]
pub struct EditorTransition {
    #[serde(flatten)]
    transition: WorkflowTransition,
    validator_errors: Vec<ValidatorError>,
}

#[derive(Serialize)]
struct ValidatorError {
    index: Option<usize>,
    message: &'static str,
}

// Use the execution parser, including its cross-rule checks. Never rewrite
// stored JSON on read, even when the entire value is not an array.
fn editor_transition(transition: WorkflowTransition) -> EditorTransition {
    let mut validator_errors = Vec::new();
    if let Err(message) = HandoffContract::parse(&transition.validators) {
        if let Some(rules) = transition.validators.as_array() {
            let mut has_handoff = false;
            for (index, rule) in rules.iter().enumerate() {
                let reason = match HandoffContract::parse(&json!([rule])) {
                    Err(error) => error,
                    Ok(Some(_)) if has_handoff => "Only one handoff validator is allowed.",
                    Ok(contract) => {
                        has_handoff |= contract.is_some();
                        continue;
                    }
                };
                validator_errors.push(ValidatorError {
                    index: Some(index),
                    message: reason,
                });
            }
        }
        if validator_errors.is_empty() {
            validator_errors.push(ValidatorError { index: None, message });
        }
    }
    EditorTransition {
        transition,
        validator_errors,
    }
}

#[derive(Serialize)]
pub struct WorkflowStatusDto {
    pub id: u64,
    pub workflow_id: u64,
    pub status_id: u64,
    pub pos_x: i32,
    pub pos_y: i32,
    pub is_initial: bool,
    pub status: Status,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct WorkflowStatusInput {
    pub status_id: u64,
    #[serde(default)]
    pub pos_x: i32,
    #[serde(default)]
    pub pos_y: i32,
    #[serde(default)]
    pub is_initial: bool,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct WorkflowTransitionInput {
    pub from_status_id: Option<u64>,
    pub to_status_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[serde(default = "empty_array")]
    pub transition_fields: Value,
    #[serde(default = "empty_array")]
    pub conditions: Value,
    #[serde(default = "empty_array")]
    pub validators: Value,
    #[serde(default = "empty_array")]
    pub post_functions: Value,
    pub field_screen_id: Option<u64>,
}

fn empty_array() -> Value {
    json!([])
}

fn validate_initial(nodes: &[WorkflowStatusInput]) -> laravel::Result<()> {
    if nodes.iter().filter(|node| node.is_initial).count() != 1 {
        invalid!(statuses => "Select exactly one initial status before saving the workflow.");
    }
    let mut ids = std::collections::HashSet::new();
    if nodes.iter().any(|node| !ids.insert(node.status_id)) {
        invalid!(statuses => "Add each workflow status only once.");
    }
    Ok(())
}

#[laravel::query]
pub struct WorkflowIndexQuery {
    pub project_id: Option<u64>,
    pub workflow_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWorkflowInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    pub statuses: Sometimes<Vec<WorkflowStatusInput>>,
    #[serde(default)]
    pub transitions: Vec<WorkflowTransitionInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateWorkflowInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub statuses: Option<Vec<WorkflowStatusInput>>,
    pub transitions: Option<Vec<WorkflowTransitionInput>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreStatusInput {
    #[validate(required, max_length(80))]
    pub name: String,
    pub category: StatusCategory,
    #[validate(max_length(400))]
    pub description: Option<String>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<WorkflowIndexQuery>,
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

    let workflows = Workflow::query()
        .filter(Workflow::organization_id.eq(org.id))
        .with((Workflow::statuses, Workflow::transitions))
        .order_by(Workflow::id)
        .get()
        .await?;

    let statuses = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .order_by(Status::id)
        .get()
        .await?;
    let status_map: std::collections::HashMap<u64, Status> = statuses.iter().cloned().map(|s| (s.id, s)).collect();

    let workflow_dtos: Vec<WorkflowDto> = workflows
        .into_iter()
        .map(|w| {
            let ws_dtos = w
                .statuses
                .iter()
                .filter_map(|ws| {
                    status_map.get(&ws.status_id).cloned().map(|st| WorkflowStatusDto {
                        id: ws.id,
                        workflow_id: ws.workflow_id,
                        status_id: ws.status_id,
                        pos_x: ws.pos_x,
                        pos_y: ws.pos_y,
                        is_initial: ws.is_initial,
                        status: st,
                    })
                })
                .collect();
            WorkflowDto {
                id: w.id,
                organization_id: w.organization_id,
                name: w.name,
                description: w.description,
                is_default: w.is_default,
                statuses: ws_dtos,
                transitions: w.transitions.iter().cloned().map(editor_transition).collect(),
            }
        })
        .collect();

    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id))
        .order_by(ProjectRole::id)
        .get()
        .await?;
    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;
    let resolutions = Resolution::query()
        .filter(Resolution::organization_id.eq(org.id))
        .order_by(Resolution::id)
        .get()
        .await?;
    let field_screens = FieldScreen::query()
        .filter(FieldScreen::organization_id.eq(org.id))
        .order_by(FieldScreen::name)
        .get()
        .await?;

    Ok(inertia::render(
        "Projects/Settings/WorkflowEditor",
        props! {
            "organization" => org,
            "project" => project,
            "selectedWorkflowId" => query.workflow_id,
            "workflows" => workflow_dtos,
            "statuses" => statuses,
            "roles" => roles,
            "groups" => groups,
            "resolutions" => resolutions,
            "fieldScreens" => field_screens,
            "canManage" => can_manage,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreWorkflowInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let name = form.name.trim().to_owned();
    let desc = form.description.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let valid_status_ids: std::collections::HashSet<u64> = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .pluck(Status::id)
        .await?
        .into_iter()
        .collect();

    let valid_screen_ids: std::collections::HashSet<u64> = FieldScreen::query()
        .filter(FieldScreen::organization_id.eq(org.id))
        .pluck(FieldScreen::id)
        .await?
        .into_iter()
        .collect();

    if let Sometimes::Present(nodes) = &form.statuses {
        validate_initial(nodes)?;
    }
    for st in form.statuses.present().into_iter().flatten() {
        if !valid_status_ids.contains(&st.status_id) {
            invalid!(statuses => "Invalid status for this organization.");
        }
    }
    for tr in &form.transitions {
        if let Err(message) = HandoffContract::parse(&tr.validators) {
            invalid!(transitions => message);
        }
        if let Some(fid) = tr.from_status_id
            && !valid_status_ids.contains(&fid)
        {
            invalid!(transitions => "Invalid source status for this organization.");
        }
        if !valid_status_ids.contains(&tr.to_status_id) {
            invalid!(transitions => "Invalid target status for this organization.");
        }
        if let Some(screen_id) = tr.field_screen_id
            && !valid_screen_ids.contains(&screen_id)
        {
            invalid!(transitions => "Invalid field screen for this organization.");
        }
    }

    let workflow = db::transaction(async |_| {
        let wf = create!(Workflow {
            organization_id: org.id,
            name: &name,
            description: desc,
            is_default: false,
        })
        .await?;

        if form.statuses.is_missing() {
            if let Some(todo) =
                Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do")).await?
            {
                create!(WorkflowStatus {
                    workflow_id: wf.id,
                    status_id: todo.id,
                    pos_x: 120,
                    pos_y: 160,
                    is_initial: true,
                })
                .await?;
            } else {
                invalid!(statuses => "No To Do status is available. Supply a workflow with exactly one initial status.");
            }
        } else if let Sometimes::Present(nodes) = &form.statuses {
            for st in nodes {
                create!(WorkflowStatus {
                    workflow_id: wf.id,
                    status_id: st.status_id,
                    pos_x: st.pos_x,
                    pos_y: st.pos_y,
                    is_initial: st.is_initial,
                })
                .await?;
            }
        }

        for tr in &form.transitions {
            create!(WorkflowTransition {
                workflow_id: wf.id,
                from_status_id: tr.from_status_id,
                to_status_id: tr.to_status_id,
                name: tr.name.trim(),
                description: tr.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                transition_fields: tr.transition_fields.clone(),
                conditions: tr.conditions.clone(),
                validators: tr.validators.clone(),
                post_functions: tr.post_functions.clone(),
                field_screen_id: tr.field_screen_id,
            })
            .await?;
        }

        Ok(wf)
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "workflows",
        "workflow.created",
        Some("Workflow"),
        Some(workflow.id),
        format!("Created workflow '{}'", workflow.name),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({ "id": workflow.id, "name": workflow.name })).into_response());
    }

    inertia::flash("toast", format!("Workflow '{}' created.", workflow.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    mut workflow: Workflow,
    input: ValidRequest<UpdateWorkflowInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if workflow.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let valid_status_ids: std::collections::HashSet<u64> = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .pluck(Status::id)
        .await?
        .into_iter()
        .collect();

    if let Some(ref statuses) = form.statuses {
        validate_initial(statuses)?;
        for st in statuses {
            if !valid_status_ids.contains(&st.status_id) {
                invalid!(statuses => "Invalid status for this organization.");
            }
        }
    }
    if let Some(ref transitions) = form.transitions {
        let valid_screen_ids: std::collections::HashSet<u64> = FieldScreen::query()
            .filter(FieldScreen::organization_id.eq(org.id))
            .pluck(FieldScreen::id)
            .await?
            .into_iter()
            .collect();
        for tr in transitions {
            if let Err(message) = HandoffContract::parse(&tr.validators) {
                invalid!(transitions => message);
            }
            if let Some(fid) = tr.from_status_id
                && !valid_status_ids.contains(&fid)
            {
                invalid!(transitions => "Invalid source status for this organization.");
            }
            if !valid_status_ids.contains(&tr.to_status_id) {
                invalid!(transitions => "Invalid target status for this organization.");
            }
            if let Some(screen_id) = tr.field_screen_id
                && !valid_screen_ids.contains(&screen_id)
            {
                invalid!(transitions => "Invalid field screen for this organization.");
            }
            if tr.name.trim().is_empty() {
                invalid!(transitions => "Transition name is required.");
            }
        }
    }

    db::transaction(async |_| {
        let wid = workflow.id as i64;
        db::query!("SELECT id FROM workflows WHERE id = {wid} FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        if form.statuses.is_none() {
            crate::services::workflow_engine::WorkflowEngine::validate_initial(workflow.id).await?;
        }
        if let Sometimes::Present(ref name) = form.name {
            update!(workflow { name: name.trim() }).await?;
        }
        if let Sometimes::Present(ref desc) = form.description {
            update!(workflow {
                description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            })
            .await?;
        }

        if let Some(ref statuses) = form.statuses {
            db::query!("DELETE FROM workflow_statuses WHERE workflow_id = {wid}")
                .delete()
                .await?;
            for st in statuses {
                create!(WorkflowStatus {
                    workflow_id: workflow.id,
                    status_id: st.status_id,
                    pos_x: st.pos_x,
                    pos_y: st.pos_y,
                    is_initial: st.is_initial,
                })
                .await?;
            }
        }

        if let Some(ref transitions) = form.transitions {
            db::query!("DELETE FROM workflow_transitions WHERE workflow_id = {wid}")
                .delete()
                .await?;
            for tr in transitions {
                create!(WorkflowTransition {
                    workflow_id: workflow.id,
                    from_status_id: tr.from_status_id,
                    to_status_id: tr.to_status_id,
                    name: tr.name.trim(),
                    description: tr.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                    transition_fields: tr.transition_fields.clone(),
                    conditions: tr.conditions.clone(),
                    validators: tr.validators.clone(),
                    post_functions: tr.post_functions.clone(),
                    field_screen_id: tr.field_screen_id,
                })
                .await?;
            }
        }

        Ok(())
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "workflows",
        "workflow.updated",
        Some("Workflow"),
        Some(workflow.id),
        format!("Updated workflow '{}'", workflow.name),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "id": workflow.id, "updated": true })).into_response());
    }

    inertia::flash("toast", "Workflow saved.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(Authenticated(mut user): Authenticated<User>, workflow: Workflow) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    if workflow.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    if workflow.is_default {
        invalid!(workflow => "The default workflow cannot be deleted.");
    }
    let in_use = WorkflowSchemeEntry::query()
        .filter(WorkflowSchemeEntry::workflow_id.eq(workflow.id))
        .exists()
        .await?;
    if in_use {
        invalid!(workflow => "Cannot delete a workflow assigned to a workflow scheme.");
    }

    workflow.delete().await?;
    inertia::flash("toast", "Workflow deleted.")?;
    Ok(Redirect::back())
}

pub async fn store_status(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreStatusInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let name = form.name.trim().to_owned();
    let slug = name.slug();
    if slug.is_empty() {
        invalid!(name => "Status name must contain alphanumeric characters.");
    }
    let description = form.description.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let Some(status) = Status::insert_if_slug_available(org.id, &name, &slug, form.category, description).await? else {
        invalid!(name => "A status with this name already exists.");
    };

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "workflows",
        "status.created",
        Some("Status"),
        Some(status.id),
        format!("Created status '{}'", status.name),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(status).into_response());
    }

    inertia::flash("toast", format!("Status '{}' created.", status.name))?;
    Ok(Redirect::back().into_response())
}
