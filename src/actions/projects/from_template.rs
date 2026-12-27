use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::invalid;
use serde_json::{Map, Value, json};

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::models::{
    ActivityAction, AutomationRule, Board, BoardColumn, BoardQuickFilter, BoardType, CustomField, CustomFieldContext,
    DefaultAssignee, FieldScreen, Group, Issue, IssueActivity, IssueStatusHistory, IssueType, IssueWatcher,
    NotificationScheme, Organization, OrganizationMember, OrganizationProjectTemplate, PermissionScheme, Priority,
    Project, ProjectAccessLevel, ProjectCategory, ProjectRole, ProjectRoleAssignment, ProjectTemplate, Sprint,
    SprintEvent, SprintEventType, SprintState, Status, StatusCategory, SubjectType, SwimlaneBy, User, Workflow,
    WorkflowScheme, WorkflowSchemeEntry, WorkflowStatus, WorkflowTransition,
};
use crate::support::lexorank;
use crate::support::project_blueprints::{self, BlueprintCategory, ProjectTemplateBlueprint};

pub struct CreateProjectFromTemplateParams<'a> {
    pub organization: &'a Organization,
    pub creator: &'a User,
    pub key: &'a str,
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub blueprint_key: &'a str,
    pub template_override: Option<ProjectTemplate>,
    pub access_level: ProjectAccessLevel,
    pub lead_id: Option<u64>,
    pub default_assignee: DefaultAssignee,
    pub avatar_color: Option<&'a str>,
    pub permission_scheme_id: Option<u64>,
    pub category_id: Option<u64>,
    pub notification_scheme_id: Option<u64>,
    pub seed_sample_data: bool,
}

pub async fn create_project_from_template(params: CreateProjectFromTemplateParams<'_>) -> laravel::Result<Project> {
    Box::pin(create_project_from_template_inner(params)).await
}

async fn create_project_from_template_inner(params: CreateProjectFromTemplateParams<'_>) -> laravel::Result<Project> {
    let org = params.organization;
    let key = params.key.trim().to_uppercase();

    let key_taken = Project::query()
        .filter(Project::organization_id.eq(org.id) & Project::key.eq(&key))
        .exists()
        .await?;
    if key_taken {
        invalid!(key => "A project with this key already exists in this organization.");
    }

    let blueprint = resolve_blueprint(org.id, params.blueprint_key).await?;

    let scheme_id = if let Some(sid) = params.permission_scheme_id {
        let valid_scheme = PermissionScheme::query()
            .filter(PermissionScheme::id.eq(sid) & PermissionScheme::organization_id.eq(org.id))
            .exists()
            .await?;
        if !valid_scheme {
            invalid!(permission_scheme_id => "Invalid permission scheme for this organization.");
        }
        sid
    } else {
        PermissionScheme::first_where(
            PermissionScheme::organization_id.eq(org.id) & PermissionScheme::is_default.eq(true),
        )
        .await?
        .or_abort(500)?
        .id
    };

    ensure_organization_metadata_defaults(org.id).await?;

    let notification_scheme_id = if let Some(nsid) = params.notification_scheme_id {
        let valid_ns = NotificationScheme::query()
            .filter(NotificationScheme::id.eq(nsid) & NotificationScheme::organization_id.eq(org.id))
            .exists()
            .await?;
        if !valid_ns {
            invalid!(notification_scheme_id => "Invalid notification scheme for this organization.");
        }
        Some(nsid)
    } else {
        NotificationScheme::first_where(
            NotificationScheme::organization_id.eq(org.id) & NotificationScheme::is_default.eq(true),
        )
        .await?
        .map(|s| s.id)
    };

    if let Some(cid) = params.category_id {
        let valid_cat = ProjectCategory::query()
            .filter(ProjectCategory::id.eq(cid) & ProjectCategory::organization_id.eq(org.id))
            .exists()
            .await?;
        if !valid_cat {
            invalid!(category_id => "Invalid project category for this organization.");
        }
    }

    let lead_id = params.lead_id.unwrap_or(params.creator.id);
    let lead_in_org = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(lead_id))
        .exists()
        .await?;
    if !lead_in_org {
        invalid!(lead_id => "Project lead must be a member of the organization.");
    }

    let effective_base_template = params.template_override.unwrap_or(blueprint.base_template);
    let blueprint = project_blueprints::with_board_model(blueprint, effective_base_template);
    if blueprint.key != "blank" {
        let nodes = &blueprint.workflow.statuses;
        let slugs: std::collections::HashSet<_> = nodes.iter().map(|s| &s.slug).collect();
        if nodes.iter().filter(|s| s.is_initial).count() != 1 || slugs.len() != nodes.len() {
            invalid!(blueprint_key => "This template needs distinct statuses and exactly one initial status. Repair its source workflow and save a new template.");
        }
        // An unresolved source must never be converted into a global transition.
        if blueprint.workflow.transitions.iter().any(|edge| {
            !slugs.contains(&edge.to_slug) || edge.from_slug.as_ref().is_some_and(|slug| !slugs.contains(slug))
        }) {
            invalid!(blueprint_key => "A template transition references a missing workflow status. Repair the source workflow and save a new template.");
        }
    }

    let effective_board_type = match effective_base_template {
        ProjectTemplate::Scrum => BoardType::Scrum,
        ProjectTemplate::Kanban => BoardType::Kanban,
    };

    let mut effective_enabled_views = blueprint.enabled_views.clone();
    if effective_enabled_views.is_empty() {
        effective_enabled_views = match effective_base_template {
            ProjectTemplate::Scrum => vec![
                "backlog".into(),
                "board".into(),
                "issues".into(),
                "releases".into(),
                "components".into(),
                "reports".into(),
            ],
            ProjectTemplate::Kanban => vec![
                "board".into(),
                "issues".into(),
                "releases".into(),
                "components".into(),
                "reports".into(),
            ],
        };
    }

    let effective_avatar_color = params
        .avatar_color
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&blueprint.color)
        .to_owned();

    let project = db::transaction(async |_| {
        let issue_type_by_slug = ensure_blueprint_issue_types(org.id, &blueprint).await?;
        let status_by_slug = ensure_blueprint_statuses(org.id, &blueprint).await?;
        let mut issue_type_ids: Vec<u64> = blueprint
            .issue_types
            .iter()
            .filter_map(|bit| issue_type_by_slug.get(&bit.slug).map(|it| it.id))
            .collect();
        issue_type_ids.sort_unstable();
        issue_type_ids.dedup();
        let issue_type_ids = (!issue_type_ids.is_empty()).then(|| json!(issue_type_ids));

        let workflow_scheme_id = if blueprint.key != "blank" {
            let wf_name = format!("{} — {}", key, blueprint.workflow.name);
            let wf = create!(Workflow {
                organization_id: org.id,
                name: &wf_name,
                description: Some(blueprint.display_description.as_str()),
                is_default: false,
            })
            .await?;

            for bs in &blueprint.workflow.statuses {
                if let Some(st) = status_by_slug.get(&bs.slug) {
                    create!(WorkflowStatus {
                        workflow_id: wf.id,
                        status_id: st.id,
                        pos_x: bs.pos_x,
                        pos_y: bs.pos_y,
                        is_initial: bs.is_initial,
                    })
                    .await?;
                }
            }

            let valid_screen_ids: std::collections::HashSet<u64> = if blueprint
                .workflow
                .transitions
                .iter()
                .any(|bt| bt.field_screen_id.is_some())
            {
                FieldScreen::query()
                    .filter(FieldScreen::organization_id.eq(org.id))
                    .pluck(FieldScreen::id)
                    .await?
                    .into_iter()
                    .collect()
            } else {
                std::collections::HashSet::new()
            };

            for bt in &blueprint.workflow.transitions {
                let from_status = bt.from_slug.as_deref().and_then(|s| status_by_slug.get(s));
                let Some(to_status) = status_by_slug.get(&bt.to_slug) else {
                    continue;
                };
                let post_functions =
                    ensure_post_functions(&bt.post_functions, from_status.map(|s| s.category), to_status.category);
                let transition_fields = if bt.transition_fields.is_null() {
                    json!([])
                } else {
                    bt.transition_fields.clone()
                };
                let conditions = if bt.conditions.is_null() {
                    json!([])
                } else {
                    bt.conditions.clone()
                };
                let validators = if bt.validators.is_null() {
                    json!([])
                } else {
                    bt.validators.clone()
                };
                if let Err(message) = crate::services::workflow_engine::HandoffContract::parse(&validators) {
                    invalid!(blueprint_key => message);
                }
                let field_screen_id = bt.field_screen_id;
                if field_screen_id.is_some_and(|sid| !valid_screen_ids.contains(&sid)) {
                    invalid!(blueprint_key => "A template transition screen is unavailable. Repair the source workflow and save a new template.");
                }
                create!(WorkflowTransition {
                    workflow_id: wf.id,
                    from_status_id: from_status.map(|s| s.id),
                    to_status_id: to_status.id,
                    name: bt.name.trim(),
                    description: bt.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                    transition_fields,
                    conditions,
                    validators,
                    post_functions,
                    field_screen_id,
                })
                .await?;
            }

            let wf_scheme_name = format!("{key} Workflow Scheme");
            let wf_scheme = create!(WorkflowScheme {
                organization_id: org.id,
                name: &wf_scheme_name,
                description: Some("Template-provisioned workflow scheme."),
                is_default: false,
            })
            .await?;

            create!(WorkflowSchemeEntry {
                workflow_scheme_id: wf_scheme.id,
                issue_type_id: None,
                workflow_id: wf.id,
            })
            .await?;

            Some(wf_scheme.id)
        } else {
            WorkflowScheme::first_where(
                WorkflowScheme::organization_id.eq(org.id) & WorkflowScheme::is_default.eq(true),
            )
            .await?
            .map(|s| s.id)
        };

        crate::services::workflow_engine::WorkflowEngine::validate_assignment(org.id, workflow_scheme_id).await?;
        let mut project = create!(Project {
            organization_id: org.id,
            key: &key,
            name: params.name.trim(),
            description: params.description.map(str::trim).filter(|d| !d.is_empty()),
            template: effective_base_template,
            blueprint_key: Some(blueprint.key.clone()),
            access_level: params.access_level,
            enabled_views: json!(effective_enabled_views),
            view_config: blueprint.view_config(),
            lead_id: Some(lead_id),
            default_assignee: params.default_assignee,
            avatar_color: &effective_avatar_color,
            permission_scheme_id: scheme_id,
            category_id: params.category_id,
            notification_scheme_id,
            workflow_scheme_id,
            issue_type_ids,
        })
        .await?;

        assign_project_roles(org.id, project.id, params.creator.id, lead_id, params.access_level).await?;
        create_blueprint_board(&project, effective_board_type, &blueprint, &status_by_slug).await?;

        let cf_by_key = attach_blueprint_custom_fields(org.id, project.id, &blueprint).await?;

        let is_custom = blueprint.key.starts_with("custom:");
        for preset in &blueprint.automation_presets {
            if is_custom && !project_blueprints::transferable_automation_tree(&preset.rule_tree) {
                continue;
            }
            let mut trigger_config = resolve_automation_symbols(&preset.trigger_config, &status_by_slug, &cf_by_key);
            if let Some(config) = trigger_config.as_object_mut() {
                config.remove("round_robin_cursor");
            }
            let rule_tree = resolve_automation_symbols(&preset.rule_tree, &status_by_slug, &cf_by_key);
            create!(AutomationRule {
                organization_id: org.id,
                project_id: Some(project.id),
                name: &preset.name,
                description: Some(preset.description.as_str()),
                is_enabled: !is_custom && preset.is_enabled,
                trigger_type: &preset.trigger_type,
                trigger_config,
                rule_tree,
                actor_user_id: params.creator.id,
            })
            .await?;
        }

        if params.seed_sample_data {
            seed_blueprint_sample_data(
                &mut project,
                params.creator.id,
                &blueprint,
                &issue_type_by_slug,
                &status_by_slug,
            )
            .await?;
        }

        Ok(project)
    })
    .await?;

    Ok(project)
}

async fn resolve_blueprint(org_id: u64, raw_key: &str) -> laravel::Result<ProjectTemplateBlueprint> {
    let key = raw_key.trim();
    if let Some(id_str) = key.strip_prefix("custom:") {
        let Ok(tpl_id) = id_str.parse::<u64>() else {
            return Err(laravel::abort(404));
        };
        let tpl = OrganizationProjectTemplate::first_where(
            OrganizationProjectTemplate::id.eq(tpl_id) & OrganizationProjectTemplate::organization_id.eq(org_id),
        )
        .await?
        .or_abort(404)?;

        let mut bp: ProjectTemplateBlueprint = serde_json::from_value(tpl.blueprint_json.clone())
            .map_err(|e| laravel::Error::msg(format!("Corrupt custom project template blueprint: {e}")))?;
        bp.key = format!("custom:{}", tpl.id);
        bp.category = BlueprintCategory::from_slug(&tpl.category);
        bp.display_name = tpl.name;
        bp.display_description = tpl.description.unwrap_or_default();
        bp.icon = tpl.icon;
        bp.color = tpl.color;
        bp.base_template = tpl.base_template;
        return Ok(bp);
    }

    if let Some(bp) = project_blueprints::find_builtin(key) {
        return Ok(bp);
    }

    invalid!(blueprint_key => "Unknown project template blueprint.");
}

async fn ensure_blueprint_issue_types(
    org_id: u64,
    blueprint: &ProjectTemplateBlueprint,
) -> laravel::Result<HashMap<String, IssueType>> {
    let existing = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id))
        .get()
        .await?;
    let mut by_slug: HashMap<String, IssueType> = existing.into_iter().map(|it| (it.slug.clone(), it)).collect();

    for bit in &blueprint.issue_types {
        if !by_slug.contains_key(&bit.slug) {
            let created = create!(IssueType {
                organization_id: org_id,
                name: &bit.name,
                slug: &bit.slug,
                icon: &bit.icon,
                color: &bit.color,
                hierarchy_level: bit.hierarchy_level,
                is_subtask: bit.is_subtask,
                is_system: false,
            })
            .await?;
            by_slug.insert(created.slug.clone(), created);
        }
    }

    Ok(by_slug)
}

async fn ensure_blueprint_statuses(
    org_id: u64,
    blueprint: &ProjectTemplateBlueprint,
) -> laravel::Result<HashMap<String, Status>> {
    let existing = Status::query().filter(Status::organization_id.eq(org_id)).get().await?;
    let mut by_slug: HashMap<String, Status> = existing.into_iter().map(|st| (st.slug.clone(), st)).collect();

    for bs in &blueprint.workflow.statuses {
        if !by_slug.contains_key(&bs.slug) {
            let created = create!(Status {
                organization_id: org_id,
                name: &bs.name,
                slug: &bs.slug,
                category: bs.category,
                is_system: false,
            })
            .await?;
            by_slug.insert(created.slug.clone(), created);
        }
    }

    Ok(by_slug)
}

fn ensure_post_functions(raw_pf: &Value, from_cat: Option<StatusCategory>, to_cat: StatusCategory) -> Value {
    let mut items = raw_pf.as_array().cloned().unwrap_or_default();
    if to_cat == StatusCategory::Done {
        let has_resolved = items
            .iter()
            .any(|v| v.get("type").and_then(Value::as_str) == Some("set_resolved_at"));
        if !has_resolved {
            items.push(json!({ "type": "set_resolved_at" }));
        }
    } else if from_cat.is_none() || from_cat == Some(StatusCategory::Done) {
        let has_clear = items
            .iter()
            .any(|v| v.get("type").and_then(Value::as_str) == Some("clear_resolution"));
        if !has_clear {
            items.push(json!({ "type": "clear_resolution" }));
        }
    }
    Value::Array(items)
}

async fn assign_project_roles(
    org_id: u64,
    project_id: u64,
    creator_id: u64,
    lead_id: u64,
    access_level: ProjectAccessLevel,
) -> laravel::Result<()> {
    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org_id))
        .get()
        .await?;

    if let Some(admin_role) = roles.iter().find(|r| r.name == "Administrators") {
        create!(ProjectRoleAssignment {
            project_id,
            project_role_id: admin_role.id,
            subject_type: SubjectType::User,
            subject_id: creator_id,
        })
        .await?;

        if lead_id != creator_id {
            create!(ProjectRoleAssignment {
                project_id,
                project_role_id: admin_role.id,
                subject_type: SubjectType::User,
                subject_id: lead_id,
            })
            .await?;
        }
    }

    let role_name = match access_level {
        ProjectAccessLevel::Open => Some("Developers"),
        ProjectAccessLevel::Limited => Some("Viewers"),
        ProjectAccessLevel::Private => None,
    };

    if let Some(target_role_name) = role_name
        && let Some(target_role) = roles.iter().find(|r| r.name == target_role_name)
        && let Some(users_group) =
            Group::first_where(Group::organization_id.eq(org_id) & Group::slug.eq("users")).await?
    {
        create!(ProjectRoleAssignment {
            project_id,
            project_role_id: target_role.id,
            subject_type: SubjectType::Group,
            subject_id: users_group.id,
        })
        .await?;
    }

    Ok(())
}

async fn create_blueprint_board(
    project: &Project,
    board_type: BoardType,
    blueprint: &ProjectTemplateBlueprint,
    status_by_slug: &HashMap<String, Status>,
) -> laravel::Result<Board> {
    let board_name = format!("{} Board", project.key);
    let board = create!(Board {
        organization_id: project.organization_id,
        project_id: Some(project.id),
        name: &board_name,
        board_type,
        swimlane_by: SwimlaneBy::None,
        swimlane_queries: json!([]),
        is_default: true,
        position: 0,
        card_layout: json!({
            "show_key": true,
            "show_assignee": true,
            "show_priority": true,
            "show_story_points": true,
            "show_labels": true,
            "show_epic": true,
            "show_due_date": true,
        }),
    })
    .await?;

    for (pos, col) in blueprint.board.columns.iter().enumerate() {
        let status_ids: Vec<u64> = col
            .status_slugs
            .iter()
            .filter_map(|slug| status_by_slug.get(slug).map(|s| s.id))
            .collect();
        create!(BoardColumn {
            board_id: board.id,
            name: &col.name,
            position: pos as i32,
            min_wip: col.min_wip,
            max_wip: col.max_wip,
            status_ids: json!(status_ids),
        })
        .await?;
    }

    for (pos, qf) in blueprint.board.quick_filters.iter().enumerate() {
        let spec = if qf.filter_spec.is_null() {
            json!({})
        } else {
            qf.filter_spec.clone()
        };
        create!(BoardQuickFilter {
            board_id: board.id,
            name: &qf.name,
            filter_spec: spec,
            cql: qf.cql.as_deref(),
            position: pos as i32,
        })
        .await?;
    }

    Ok(board)
}

async fn attach_blueprint_custom_fields(
    org_id: u64,
    project_id: u64,
    blueprint: &ProjectTemplateBlueprint,
) -> laravel::Result<HashMap<String, CustomField>> {
    let existing_org_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org_id))
        .get()
        .await?;
    let mut cf_by_key: HashMap<String, CustomField> = existing_org_fields
        .into_iter()
        .map(|cf| (cf.field_key.clone(), cf))
        .collect();

    for bcf in &blueprint.custom_fields {
        let cf = match cf_by_key.get(&bcf.field_key).cloned() {
            None => {
                let created = create!(CustomField {
                    organization_id: org_id,
                    name: &bcf.name,
                    field_key: &bcf.field_key,
                    field_type: bcf.field_type,
                    options: bcf.options.clone(),
                })
                .await?;

                create!(CustomFieldContext {
                    custom_field_id: created.id,
                    project_ids: Some(json!([project_id])),
                    issue_type_ids: None,
                    default_value: None,
                    is_required: bcf.is_required,
                })
                .await?;

                created
            }
            Some(cf) => {
                let contexts = CustomFieldContext::query()
                    .filter(CustomFieldContext::custom_field_id.eq(cf.id))
                    .order_by(CustomFieldContext::id)
                    .get()
                    .await?;

                // Never narrow an implicit global field (contexts.is_empty()) or an explicit global context
                let has_global = contexts.is_empty()
                    || contexts.iter().any(|c| {
                        c.project_ids
                            .as_ref()
                            .and_then(Value::as_array)
                            .is_none_or(|arr| arr.is_empty())
                    });

                if !has_global {
                    let already_attached = contexts.iter().any(|c| {
                        c.project_ids
                            .as_ref()
                            .and_then(Value::as_array)
                            .is_some_and(|arr| arr.iter().filter_map(Value::as_u64).any(|id| id == project_id))
                    });

                    if !already_attached {
                        let matching_ctx = contexts.into_iter().find(|c| {
                            c.is_required == bcf.is_required
                                && c.issue_type_ids
                                    .as_ref()
                                    .and_then(Value::as_array)
                                    .is_none_or(|arr| arr.is_empty())
                                && c.project_ids
                                    .as_ref()
                                    .and_then(Value::as_array)
                                    .is_some_and(|arr| !arr.is_empty())
                        });

                        if let Some(mut ctx) = matching_ctx {
                            let mut ids: Vec<u64> = ctx
                                .project_ids
                                .as_ref()
                                .and_then(Value::as_array)
                                .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                                .unwrap_or_default();
                            ids.push(project_id);
                            update!(ctx {
                                project_ids: Some(json!(ids)),
                            })
                            .await?;
                        } else {
                            create!(CustomFieldContext {
                                custom_field_id: cf.id,
                                project_ids: Some(json!([project_id])),
                                issue_type_ids: None,
                                default_value: None,
                                is_required: bcf.is_required,
                            })
                            .await?;
                        }
                    }
                }

                cf
            }
        };

        cf_by_key.insert(bcf.field_key.clone(), cf);
    }

    Ok(cf_by_key)
}

fn resolve_automation_symbols(
    value: &Value,
    status_by_slug: &HashMap<String, Status>,
    cf_by_key: &HashMap<String, CustomField>,
) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), resolve_automation_symbols(v, status_by_slug, cf_by_key));
            }

            if let Some(slug) = out.get("to_status_slug").and_then(Value::as_str).map(str::to_owned)
                && let Some(st) = status_by_slug.get(&slug)
            {
                out.insert("to_status_id".to_owned(), json!(st.id));
                out.entry("status_name".to_owned()).or_insert_with(|| json!(st.name));
                out.remove("to_status_slug");
            }

            if let Some(slug) = out.get("status_slug").and_then(Value::as_str).map(str::to_owned)
                && let Some(st) = status_by_slug.get(&slug)
            {
                out.insert("status_id".to_owned(), json!(st.id));
                out.entry("status_name".to_owned()).or_insert_with(|| json!(st.name));
                if out.get("field").and_then(Value::as_str) == Some("status_id") && !out.contains_key("value") {
                    out.insert("value".to_owned(), json!(st.id));
                }
                out.remove("status_slug");
            }

            if let Some(fkey) = out.get("field_key").and_then(Value::as_str).map(str::to_owned)
                && let Some(cf) = cf_by_key.get(&fkey)
            {
                let cf_ref = format!("cf_{}", cf.id);
                out.insert("field".to_owned(), json!(cf_ref));
                out.remove("field_key");
            }

            if let Some(Value::Array(fields)) = out.get_mut("fields") {
                for item in fields.iter_mut() {
                    if let Some(s) = item.as_str()
                        && let Some(cf) = cf_by_key.get(s)
                    {
                        *item = json!(format!("cf_{}", cf.id));
                    }
                }
            }

            if let Some(Value::Object(values)) = out.get_mut("custom_fields") {
                *values = std::mem::take(values)
                    .into_iter()
                    .map(|(k, v)| match cf_by_key.get(&k) {
                        Some(cf) => (format!("cf_{}", cf.id), v),
                        None => (k, v),
                    })
                    .collect();
            }

            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|item| resolve_automation_symbols(item, status_by_slug, cf_by_key))
                .collect(),
        ),
        _ => value.clone(),
    }
}

async fn seed_blueprint_sample_data(
    project: &mut Project,
    creator_id: u64,
    blueprint: &ProjectTemplateBlueprint,
    issue_type_by_slug: &HashMap<String, IssueType>,
    status_by_slug: &HashMap<String, Status>,
) -> laravel::Result<()> {
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let default_priority = priorities
        .iter()
        .find(|p| p.is_default)
        .or_else(|| priorities.first())
        .or_abort(500)?;

    let fallback_type = issue_type_by_slug
        .get("task")
        .or_else(|| {
            issue_type_by_slug
                .values()
                .find(|t| !t.is_subtask && t.hierarchy_level < 2)
        })
        .or_else(|| issue_type_by_slug.values().next())
        .or_abort(500)?;
    let fallback_status = blueprint
        .workflow
        .statuses
        .iter()
        .find(|s| s.is_initial)
        .and_then(|s| status_by_slug.get(&s.slug))
        .or_abort(422)?;

    let now = laravel::now();
    let mut created_sprints: Vec<Sprint> = Vec::with_capacity(blueprint.sample_data.sprints.len());
    for (idx, sp) in blueprint.sample_data.sprints.iter().enumerate() {
        let (start_date, end_date, started_at) = if sp.state == SprintState::Active {
            let start = now.clone();
            let end = now.plus(14.days());
            (Some(start.clone()), Some(end), Some(start))
        } else {
            (None, None, None)
        };
        let sprint = create!(Sprint {
            project_id: project.id,
            name: &sp.name,
            goal: sp.goal.as_deref(),
            state: sp.state,
            position: idx as i32,
            start_date,
            end_date,
            started_at,
        })
        .await?;
        created_sprints.push(sprint);
    }

    let mut created_issues: Vec<Issue> = Vec::with_capacity(blueprint.sample_data.issues.len());
    let mut issue_counter = project.issue_counter;
    let mut current_rank = lexorank::INITIAL_RANK.to_owned();

    for (idx, si) in blueprint.sample_data.issues.iter().enumerate() {
        if idx > 0 {
            current_rank = lexorank::after(&current_rank);
        }

        let issue_type = issue_type_by_slug.get(&si.issue_type_slug).unwrap_or(fallback_type);
        let status = status_by_slug.get(&si.status_slug).unwrap_or(fallback_status);
        let priority = priorities
            .iter()
            .find(|p| p.slug == si.priority_slug)
            .unwrap_or(default_priority);

        let (parent_id, epic_id) = if issue_type.is_subtask || issue_type.hierarchy_level == 0 {
            let parent = si
                .parent_index
                .and_then(|pi| created_issues.get(pi))
                .or_else(|| created_issues.iter().find(|c| c.parent_id.is_none()));
            match parent {
                Some(p) => (Some(p.id), p.epic_id),
                None => continue,
            }
        } else if issue_type.hierarchy_level >= 2 {
            (None, None)
        } else {
            let eid = si.epic_index.and_then(|ei| created_issues.get(ei)).map(|e| e.id);
            (eid, eid)
        };

        let sprint_id = si
            .sprint_index
            .and_then(|s_idx| created_sprints.get(s_idx))
            .map(|s| s.id);
        let resolved_at = if status.category == StatusCategory::Done {
            Some(now.timestamp())
        } else {
            None
        };

        issue_counter += 1;
        let issue_key = format!("{}-{issue_counter}", project.key);

        let issue = create!(Issue {
            organization_id: project.organization_id,
            project_id: project.id,
            issue_type_id: issue_type.id,
            status_id: status.id,
            priority_id: priority.id,
            key: &issue_key,
            issue_number: issue_counter,
            summary: &si.summary,
            description_version: 1,
            reporter_id: creator_id,
            parent_id,
            epic_id,
            sprint_id,
            rank: &current_rank,
            story_points: si.story_points,
            time_spent_minutes: 0,
            resolved_at,
        })
        .await?;

        IssueWatcher::watch(issue.id, creator_id).await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(creator_id),
            action: ActivityAction::Created,
            new_display: Some(format!("{} created", issue.key)),
            created_at: &now,
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(creator_id),
            action: ActivityAction::Created,
            field_name: Some("status_id"),
            new_value: Some(json!(status.id)),
            new_display: Some(status.name.clone()),
            created_at: &now,
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(creator_id),
            action: ActivityAction::Created,
            field_name: Some("priority_id"),
            new_value: Some(json!(priority.id)),
            new_display: Some(priority.name.clone()),
            created_at: &now,
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(creator_id),
            action: ActivityAction::Created,
            field_name: Some("assignee_id"),
            new_value: None,
            new_display: None,
            created_at: &now,
        })
        .await?;

        create!(IssueStatusHistory {
            issue_id: issue.id,
            from_status_id: None,
            to_status_id: status.id,
            entered_at: &now,
        })
        .await?;

        if let Some(sid) = sprint_id {
            create!(SprintEvent {
                sprint_id: sid,
                issue_id: issue.id,
                event_type: SprintEventType::Added,
                story_points: issue.story_points,
                occurred_at: &now,
            })
            .await?;
        }

        created_issues.push(issue);
    }

    update!(project { issue_counter }).await?;
    Ok(())
}
