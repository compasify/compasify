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
    FieldScreen, Group, Issue, IssuePolicy, IssueType, Organization, OrganizationPolicy, Project, ProjectPolicy,
    ProjectRole, Resolution, Status, StatusCategory, User, Workflow, WorkflowSchemeEntry, WorkflowStatus,
    WorkflowTransition,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::workflow_engine::{HandoffContract, WorkflowEngine};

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

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateStatusInput {
    #[validate(max_length(80))]
    pub name: Sometimes<String>,
    pub category: Sometimes<StatusCategory>,
    #[validate(max_length(400))]
    pub description: Sometimes<Option<String>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AttachIssueWorkflowStatusInput {
    pub status_id: Option<u64>,
    #[validate(max_length(80))]
    pub name: Option<String>,
    pub category: Option<StatusCategory>,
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

pub async fn update_status(
    Authenticated(mut user): Authenticated<User>,
    mut status: Status,
    input: ValidRequest<UpdateStatusInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if status.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let next_name = match form.name {
        Sometimes::Present(raw) => {
            let trimmed = raw.trim().to_owned();
            if trimmed.is_empty() {
                invalid!(name => "Status name is required.");
            }
            trimmed
        }
        Sometimes::Missing => status.name.clone(),
    };
    let next_category = match form.category {
        Sometimes::Present(cat) => cat,
        Sometimes::Missing => status.category,
    };
    let next_description = match form.description {
        Sometimes::Present(raw) => raw
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Sometimes::Missing => status.description.clone(),
    };

    let next_slug = if status.is_system || next_name == status.name {
        status.slug.clone()
    } else {
        let candidate = next_name.slug();
        if candidate.is_empty() {
            invalid!(name => "Status name must contain alphanumeric characters.");
        }
        let conflict = Status::query()
            .filter(Status::organization_id.eq(org.id) & Status::slug.eq(&candidate) & Status::id.ne(status.id))
            .exists()
            .await?;
        if conflict {
            invalid!(name => "A status with this name already exists.");
        }
        candidate
    };

    let name_conflict = Status::query()
        .filter(Status::organization_id.eq(org.id) & Status::name.eq(&next_name) & Status::id.ne(status.id))
        .exists()
        .await?;
    if name_conflict {
        invalid!(name => "A status with this name already exists.");
    }

    update!(status {
        name: next_name,
        slug: next_slug,
        category: next_category,
        description: next_description,
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "workflows",
        "status.updated",
        Some("Status"),
        Some(status.id),
        format!("Updated status '{}'", status.name),
        json!({ "category": status.category }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(status).into_response());
    }

    inertia::flash("toast", format!("Status '{}' updated.", status.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn issue_workflow(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Json<Value>> {
    user.authorize(IssuePolicy::view, &issue).await?;

    let project = Project::find(issue.project_id).await?.or_abort(404)?;
    let org = Organization::find(issue.organization_id).await?.or_abort(404)?;
    let current_status = Status::find(issue.status_id).await?.or_abort(404)?;
    let issue_type = IssueType::find(issue.issue_type_id).await?.or_abort(404)?;
    let can_manage = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    let all_statuses = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .order_by(Status::id)
        .get()
        .await?;
    let status_map: std::collections::HashMap<u64, Status> = all_statuses.iter().cloned().map(|s| (s.id, s)).collect();

    let resolved = WorkflowEngine::resolve_workflow(&project, issue.issue_type_id).await?;
    let workflow_dto = if let Some(wf) = resolved {
        let ws_rows = WorkflowStatus::query()
            .filter(WorkflowStatus::workflow_id.eq(wf.id))
            .order_by(WorkflowStatus::id)
            .get()
            .await?;
        let tr_rows = WorkflowTransition::query()
            .filter(WorkflowTransition::workflow_id.eq(wf.id))
            .order_by(WorkflowTransition::id)
            .get()
            .await?;
        let ws_dtos: Vec<WorkflowStatusDto> = ws_rows
            .into_iter()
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
        Some(WorkflowDto {
            id: wf.id,
            organization_id: wf.organization_id,
            name: wf.name,
            description: wf.description,
            is_default: wf.is_default,
            statuses: ws_dtos,
            transitions: tr_rows.into_iter().map(editor_transition).collect(),
        })
    } else {
        None
    };

    let available_transitions = WorkflowEngine::available_transitions(&user, &project, &issue).await?;
    let edit_url = match &workflow_dto {
        Some(wf) => format!(
            "/organizations/workflows?project_id={}&workflow_id={}",
            project.id, wf.id
        ),
        None => format!("/organizations/workflows?project_id={}", project.id),
    };

    Ok(Json(json!({
        "workflow": workflow_dto,
        "issue_type": issue_type,
        "current_status": current_status,
        "available_transitions": available_transitions,
        "all_statuses": all_statuses,
        "can_manage": can_manage,
        "edit_url": edit_url,
    })))
}

pub async fn attach_status_to_issue_workflow(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<AttachIssueWorkflowStatusInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let org = Organization::find(issue.organization_id).await?.or_abort(404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let project = Project::find(issue.project_id).await?.or_abort(404)?;
    let (form, request) = input.into_parts();

    let status = if let Some(sid) = form.status_id {
        match Status::first_where(Status::id.eq(sid) & Status::organization_id.eq(org.id)).await? {
            Some(existing) => existing,
            None => invalid!(status_id => "Selected status was not found in this organization."),
        }
    } else if let Some(raw_name) = form.name {
        let name = raw_name.trim().to_owned();
        let slug = name.slug();
        if slug.is_empty() {
            invalid!(name => "Status name must contain alphanumeric characters.");
        }
        let category = form.category.unwrap_or(StatusCategory::InProgress);
        let description = form.description.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let Some(created) = Status::insert_if_slug_available(org.id, &name, &slug, category, description).await? else {
            invalid!(name => "A status with this name already exists.");
        };
        created
    } else {
        invalid!(name => "Select an existing status or enter a new status name.");
    };

    let resolved_wf = WorkflowEngine::resolve_workflow(&project, issue.issue_type_id).await?;
    let mut workflow_id: Option<u64> = None;
    let mut added_to_workflow = false;

    if let Some(wf) = resolved_wf {
        workflow_id = Some(wf.id);
        let existing_nodes = WorkflowStatus::query()
            .filter(WorkflowStatus::workflow_id.eq(wf.id))
            .get()
            .await?;
        let already_in_wf = existing_nodes.iter().any(|n| n.status_id == status.id);

        if !already_in_wf {
            let next_x = existing_nodes.iter().map(|n| n.pos_x).max().map_or(120, |x| x + 180);
            let is_initial = existing_nodes.is_empty();
            create!(WorkflowStatus {
                workflow_id: wf.id,
                status_id: status.id,
                pos_x: next_x,
                pos_y: 160,
                is_initial,
            })
            .await?;
            added_to_workflow = true;
        }

        let has_incoming = WorkflowTransition::query()
            .filter(WorkflowTransition::workflow_id.eq(wf.id) & WorkflowTransition::to_status_id.eq(status.id))
            .exists()
            .await?;
        if !has_incoming {
            create!(WorkflowTransition {
                workflow_id: wf.id,
                from_status_id: None,
                to_status_id: status.id,
                name: status.name.clone(),
                description: None,
                transition_fields: json!([]),
                conditions: json!([]),
                validators: json!([]),
                post_functions: json!([]),
                field_screen_id: None,
            })
            .await?;
        }
    }

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "workflows",
        "workflow.status_added",
        Some("Status"),
        Some(status.id),
        format!("Added status '{}' to workflow", status.name),
        json!({ "workflow_id": workflow_id, "added_to_workflow": added_to_workflow }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "status": status,
            "workflow_id": workflow_id,
            "added_to_workflow": added_to_workflow,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Status '{}' added.", status.name))?;
    Ok(Redirect::back().into_response())
}
