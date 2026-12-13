use std::collections::HashMap;

use laravel::http::Created;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Map, Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    AutomationRule, Board, BoardColumn, BoardQuickFilter, BoardType, CustomField, IssueType, OrganizationMember,
    OrganizationPolicy, OrganizationProjectTemplate, OrganizationProjectTemplatePolicy, Project, ProjectPolicy, Status,
    User, Workflow, WorkflowSchemeEntry, WorkflowStatus, WorkflowTransition,
};
use crate::support::project_blueprints::{
    BlueprintAutomationPreset, BlueprintBoard, BlueprintBoardColumn, BlueprintBoardQuickFilter, BlueprintCategory,
    BlueprintCustomField, BlueprintIssueType, BlueprintSampleData, BlueprintWorkflow, BlueprintWorkflowStatus,
    BlueprintWorkflowTransition, ProjectTemplateBlueprint, ProjectTemplateBlueprintDto,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectTemplateInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[validate(max_length(32))]
    pub category: Option<String>,
    #[validate(max_length(64))]
    pub icon: Option<String>,
    #[validate(max_length(24))]
    pub color: Option<String>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
) -> laravel::Result<Json<Vec<ProjectTemplateBlueprintDto>>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;

    let templates = OrganizationProjectTemplate::query()
        .filter(OrganizationProjectTemplate::organization_id.eq(org.id))
        .order_by(OrganizationProjectTemplate::id.desc())
        .get()
        .await?;

    let dtos: Vec<ProjectTemplateBlueprintDto> = templates
        .into_iter()
        .filter_map(|tpl| {
            serde_json::from_value::<ProjectTemplateBlueprint>(tpl.blueprint_json.clone())
                .ok()
                .map(|mut bp| {
                    bp.key = format!("custom:{}", tpl.id);
                    bp.category = BlueprintCategory::from_slug(&tpl.category);
                    bp.display_name = tpl.name;
                    bp.display_description = tpl.description.unwrap_or_default();
                    bp.icon = tpl.icon;
                    bp.color = tpl.color;
                    bp.base_template = tpl.base_template;
                    bp.to_dto(true, Some(tpl.id))
                })
        })
        .collect();

    Ok(Json(dtos))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreProjectTemplateInput>,
) -> laravel::Result<Response> {
    let is_member = OrganizationMember::query()
        .filter(
            OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .exists()
        .await?;
    laravel::abort_unless(is_member, 404)?;

    user.authorize(ProjectPolicy::administer, &project).await?;
    user.authorize(OrganizationProjectTemplatePolicy::create, &project)
        .await?;

    let (form, request) = input.into_parts();
    let name = form.name.trim().to_owned();
    let description = form
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let category = form
        .category
        .as_deref()
        .map(BlueprintCategory::from_slug)
        .unwrap_or(BlueprintCategory::Custom);
    let icon = form
        .icon
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("folder-kanban")
        .to_owned();
    let color = form
        .color
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&project.avatar_color)
        .to_owned();

    let base_slug = {
        let s = name.slug();
        if s.is_empty() { "template".to_owned() } else { s }
    };
    let mut candidate_slug = base_slug.clone();
    let mut suffix = 2_u32;
    while OrganizationProjectTemplate::query()
        .filter(
            OrganizationProjectTemplate::organization_id.eq(project.organization_id)
                & OrganizationProjectTemplate::slug.eq(&candidate_slug),
        )
        .exists()
        .await?
    {
        candidate_slug = format!("{base_slug}-{suffix}");
        suffix += 1;
        if suffix > 100 {
            candidate_slug = format!("{base_slug}-{}", laravel::str::random(6).to_lowercase());
            break;
        }
    }

    let blueprint = extract_blueprint_from_project(
        &project,
        &name,
        description.as_deref().unwrap_or(""),
        category,
        &icon,
        &color,
    )
    .await?;

    if blueprint.workflow.statuses.iter().filter(|s| s.is_initial).count() != 1 {
        laravel::validation::invalid!(workflow => "Select exactly one initial status in the source workflow before saving this template.");
    }
    let blueprint_json = serde_json::to_value(&blueprint)
        .map_err(|e| laravel::Error::msg(format!("Failed to serialize project blueprint: {e}")))?;

    let template = create!(OrganizationProjectTemplate {
        organization_id: project.organization_id,
        name: &name,
        slug: &candidate_slug,
        category: category.as_str(),
        description: description.as_deref(),
        icon: &icon,
        color: &color,
        base_template: project.template,
        blueprint_json,
        created_by: Some(user.id),
    })
    .await?;

    let mut saved_bp = blueprint;
    saved_bp.key = format!("custom:{}", template.id);
    let dto = saved_bp.to_dto(true, Some(template.id));

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", format!("Saved template '{}'.", template.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(template_id): Params<u64>,
    request: Request,
) -> laravel::Result<Response> {
    let template = OrganizationProjectTemplate::find_or_fail(template_id).await?;
    user.authorize(OrganizationProjectTemplatePolicy::delete, &template)
        .await?;

    let name = template.name.clone();
    template.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Template '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}

async fn extract_blueprint_from_project(
    project: &Project,
    name: &str,
    description: &str,
    category: BlueprintCategory,
    icon: &str,
    color: &str,
) -> laravel::Result<ProjectTemplateBlueprint> {
    let org_id = project.organization_id;

    let statuses = Status::query()
        .filter(Status::organization_id.eq(org_id))
        .order_by(Status::id)
        .get()
        .await?;
    let status_by_id: HashMap<u64, Status> = statuses.into_iter().map(|s| (s.id, s)).collect();

    let issue_types = IssueType::for_project(project, &[]).await?;
    let bp_issue_types: Vec<BlueprintIssueType> = issue_types
        .into_iter()
        .map(|it| BlueprintIssueType {
            name: it.name,
            slug: it.slug,
            icon: it.icon,
            color: it.color,
            hierarchy_level: it.hierarchy_level,
            is_subtask: it.is_subtask,
        })
        .collect();

    let workflow = resolve_project_workflow(project).await?;
    let bp_workflow = if let Some(wf) = workflow {
        let wf_statuses = WorkflowStatus::query()
            .filter(WorkflowStatus::workflow_id.eq(wf.id))
            .order_by(WorkflowStatus::id)
            .get()
            .await?;
        let wf_transitions = WorkflowTransition::query()
            .filter(WorkflowTransition::workflow_id.eq(wf.id))
            .order_by(WorkflowTransition::id)
            .get()
            .await?;

        let bp_statuses: Vec<BlueprintWorkflowStatus> = wf_statuses
            .into_iter()
            .filter_map(|ws| {
                status_by_id.get(&ws.status_id).map(|st| BlueprintWorkflowStatus {
                    name: st.name.clone(),
                    slug: st.slug.clone(),
                    category: st.category,
                    pos_x: ws.pos_x,
                    pos_y: ws.pos_y,
                    is_initial: ws.is_initial,
                })
            })
            .collect();

        let bp_transitions: Vec<BlueprintWorkflowTransition> = wf_transitions
            .into_iter()
            .filter_map(|wt| {
                let to_st = status_by_id.get(&wt.to_status_id)?;
                let from_slug = wt
                    .from_status_id
                    .and_then(|fid| status_by_id.get(&fid).map(|s| s.slug.clone()));
                Some(BlueprintWorkflowTransition {
                    from_slug,
                    to_slug: to_st.slug.clone(),
                    name: wt.name,
                    description: wt.description,
                    transition_fields: wt.transition_fields,
                    conditions: wt.conditions,
                    validators: wt.validators,
                    post_functions: wt.post_functions,
                    field_screen_id: wt.field_screen_id,
                })
            })
            .collect();

        BlueprintWorkflow {
            name: wf.name,
            statuses: bp_statuses,
            transitions: bp_transitions,
        }
    } else {
        BlueprintWorkflow {
            name: "Default Workflow".to_owned(),
            statuses: Vec::new(),
            transitions: Vec::new(),
        }
    };

    let board = Board::first_where(Board::project_id.eq(project.id)).await?;
    let bp_board = if let Some(b) = board {
        let cols = BoardColumn::query()
            .filter(BoardColumn::board_id.eq(b.id))
            .order_by(BoardColumn::position.asc())
            .order_by(BoardColumn::id.asc())
            .get()
            .await?;
        let qfs = BoardQuickFilter::query()
            .filter(BoardQuickFilter::board_id.eq(b.id))
            .order_by(BoardQuickFilter::position.asc())
            .order_by(BoardQuickFilter::id.asc())
            .get()
            .await?;

        BlueprintBoard {
            board_type: b.board_type,
            columns: cols
                .into_iter()
                .map(|c| {
                    let status_slugs: Vec<String> = c
                        .status_ids
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_u64)
                                .filter_map(|sid| status_by_id.get(&sid).map(|s| s.slug.clone()))
                                .collect()
                        })
                        .unwrap_or_default();
                    BlueprintBoardColumn {
                        name: c.name,
                        status_slugs,
                        min_wip: c.min_wip,
                        max_wip: c.max_wip,
                    }
                })
                .collect(),
            quick_filters: qfs
                .into_iter()
                .map(|q| BlueprintBoardQuickFilter {
                    name: q.name,
                    jql: q.jql,
                    filter_spec: q.filter_spec,
                })
                .collect(),
        }
    } else {
        BlueprintBoard {
            board_type: match project.template {
                crate::models::ProjectTemplate::Scrum => BoardType::Scrum,
                crate::models::ProjectTemplate::Kanban => BoardType::Kanban,
            },
            columns: Vec::new(),
            quick_filters: Vec::new(),
        }
    };

    let rules = AutomationRule::query()
        .filter(AutomationRule::organization_id.eq(org_id) & AutomationRule::project_id.eq(project.id))
        .order_by(AutomationRule::id.asc())
        .get()
        .await?;
    let rules: Vec<_> = rules
        .into_iter()
        .filter(|rule| crate::support::project_blueprints::transferable_automation_tree(&rule.rule_tree))
        .collect();

    let rules_json_text = rules
        .iter()
        .map(|r| format!("{} {}", r.trigger_config, r.rule_tree))
        .collect::<Vec<_>>()
        .join(" ");

    let all_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org_id))
        .with(CustomField::contexts)
        .order_by(CustomField::id)
        .get()
        .await?;
    let mut cf_by_id: HashMap<u64, CustomField> = HashMap::new();
    let mut bp_custom_fields = Vec::new();
    for cf in all_fields {
        let scoped_match = cf.contexts.iter().find(|ctx| {
            ctx.project_ids
                .as_ref()
                .and_then(Value::as_array)
                .is_some_and(|arr| arr.iter().filter_map(Value::as_u64).any(|id| id == project.id))
        });
        let cf_token = format!("cf_{}", cf.id);
        let referenced_in_automation = rules_json_text.contains(&cf_token);
        if let Some(ctx) = scoped_match {
            bp_custom_fields.push(BlueprintCustomField {
                name: cf.name.clone(),
                field_key: cf.field_key.clone(),
                field_type: cf.field_type,
                options: cf.options.clone(),
                is_required: ctx.is_required,
            });
            cf_by_id.insert(cf.id, cf);
        } else if referenced_in_automation {
            bp_custom_fields.push(BlueprintCustomField {
                name: cf.name.clone(),
                field_key: cf.field_key.clone(),
                field_type: cf.field_type,
                options: cf.options.clone(),
                is_required: false,
            });
            cf_by_id.insert(cf.id, cf);
        } else {
            cf_by_id.insert(cf.id, cf);
        }
    }

    let bp_automation: Vec<BlueprintAutomationPreset> = rules
        .into_iter()
        .map(|r| {
            let mut trigger_config = reverse_automation_symbols(&r.trigger_config, &status_by_id, &cf_by_id);
            if let Some(config) = trigger_config.as_object_mut() {
                config.remove("round_robin_cursor");
            }
            BlueprintAutomationPreset {
                name: r.name,
                description: r.description.unwrap_or_default(),
                trigger_type: r.trigger_type,
                trigger_config,
                rule_tree: reverse_automation_symbols(&r.rule_tree, &status_by_id, &cf_by_id),
                is_enabled: false,
            }
        })
        .collect();

    let enabled_views: Vec<String> = project
        .enabled_views
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();

    Ok(ProjectTemplateBlueprint {
        key: "custom:draft".to_owned(),
        category,
        extra_categories: Vec::new(),
        name_key: String::new(),
        description_key: String::new(),
        display_name: name.to_owned(),
        display_description: description.to_owned(),
        icon: icon.to_owned(),
        color: color.to_owned(),
        base_template: project.template,
        enabled_views,
        issue_types: bp_issue_types,
        workflow: bp_workflow,
        board: bp_board,
        custom_fields: bp_custom_fields,
        automation_presets: bp_automation,
        sample_data: BlueprintSampleData::default(),
    })
}

async fn resolve_project_workflow(project: &Project) -> laravel::Result<Option<Workflow>> {
    if let Some(scheme_id) = project.workflow_scheme_id {
        let entries = WorkflowSchemeEntry::query()
            .filter(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
            .order_by(WorkflowSchemeEntry::id)
            .get()
            .await?;
        if let Some(entry) = entries
            .iter()
            .find(|e| e.issue_type_id.is_none())
            .or_else(|| entries.first())
            && let Some(wf) = Workflow::find(entry.workflow_id).await?
        {
            return Ok(Some(wf));
        }
    }

    Workflow::first_where(Workflow::organization_id.eq(project.organization_id) & Workflow::is_default.eq(true)).await
}

fn reverse_automation_symbols(
    value: &Value,
    status_by_id: &HashMap<u64, Status>,
    cf_by_id: &HashMap<u64, CustomField>,
) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), reverse_automation_symbols(v, status_by_id, cf_by_id));
            }

            if let Some(sid) = out.get("to_status_id").and_then(Value::as_u64)
                && let Some(st) = status_by_id.get(&sid)
            {
                out.insert("to_status_slug".to_owned(), json!(st.slug));
                out.remove("to_status_id");
            }

            if let Some(sid) = out.get("status_id").and_then(Value::as_u64)
                && let Some(st) = status_by_id.get(&sid)
            {
                out.insert("status_slug".to_owned(), json!(st.slug));
                out.remove("status_id");
            }

            if let Some(field_str) = out.get("field").and_then(Value::as_str).map(str::to_owned)
                && let Some(id_str) = field_str.strip_prefix("cf_")
                && let Ok(cf_id) = id_str.parse::<u64>()
                && let Some(cf) = cf_by_id.get(&cf_id)
            {
                out.insert("field_key".to_owned(), json!(cf.field_key));
                out.remove("field");
            }

            if let Some(Value::Array(fields)) = out.get_mut("fields") {
                for item in fields.iter_mut() {
                    if let Some(field_str) = item.as_str()
                        && let Some(id_str) = field_str.strip_prefix("cf_")
                        && let Ok(cf_id) = id_str.parse::<u64>()
                        && let Some(cf) = cf_by_id.get(&cf_id)
                    {
                        *item = json!(cf.field_key);
                    }
                }
            }

            if let Some(Value::Object(values)) = out.get_mut("custom_fields") {
                *values = std::mem::take(values)
                    .into_iter()
                    .map(|(k, v)| {
                        let key = k
                            .strip_prefix("cf_")
                            .and_then(|id| id.parse::<u64>().ok())
                            .and_then(|id| cf_by_id.get(&id))
                            .map_or(k, |cf| cf.field_key.clone());
                        (key, v)
                    })
                    .collect();
            }

            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|item| reverse_automation_symbols(item, status_by_id, cf_by_id))
                .collect(),
        ),
        _ => value.clone(),
    }
}
