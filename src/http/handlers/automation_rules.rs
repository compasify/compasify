use std::collections::HashMap;

use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::console::is_valid_cron_expression;
use crate::models::{
    AutomationRule, AutomationRulePolicy, AutomationRuleRun, ChatConnection, ConfluenceInstance, GitLabInstance, Group,
    OrganizationMember, OrganizationPolicy, PluginInstallation, Priority, Project, ProjectPolicy, ProjectRole, Status,
    User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::enterprise_integrations::{chat_connection_to_dto, confluence_instance_to_dto};
use crate::services::plugin_registry::global_registry;
use crate::services::url_safety::validate_outbound_url_with_allowlist;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAutomationRuleInput {
    #[validate(required, max_length(160))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub project_id: Option<u64>,
    #[validate(required, max_length(64))]
    pub trigger_type: String,
    #[serde(default)]
    pub trigger_config: Value,
    #[serde(default)]
    pub rule_tree: Value,
    pub is_enabled: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAutomationRuleInput {
    #[validate(required, max_length(160))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub trigger_type: Sometimes<String>,
    pub trigger_config: Sometimes<Value>,
    pub rule_tree: Sometimes<Value>,
    pub is_enabled: Sometimes<bool>,
}

pub async fn project_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let rules = AutomationRule::query()
        .filter(AutomationRule::organization_id.eq(project.organization_id) & AutomationRule::project_id.eq(project.id))
        .order_by(AutomationRule::id.desc())
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(rules).into_response());
    }

    let meta = build_builder_metadata(project.organization_id).await?;
    Ok(inertia::render(
        "Settings/Automation/Index",
        props! {
            "project" => project,
            "rules" => rules,
            "metadata" => meta,
            "isGlobal" => false,
        },
    )
    .into_response())
}

pub async fn project_create_builder(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let meta = build_builder_metadata(project.organization_id).await?;
    Ok(inertia::render(
        "Settings/Automation/Builder",
        props! {
            "project" => project,
            "rule" => Option::<AutomationRule>::None,
            "metadata" => meta,
            "isGlobal" => false,
        },
    ))
}

pub async fn project_edit_builder(
    Authenticated(user): Authenticated<User>,
    project: Project,
    rule: AutomationRule,
) -> laravel::Result<Page> {
    if rule.organization_id != project.organization_id || rule.project_id != Some(project.id) {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let meta = build_builder_metadata(project.organization_id).await?;
    Ok(inertia::render(
        "Settings/Automation/Builder",
        props! {
            "project" => project,
            "rule" => Some(rule),
            "metadata" => meta,
            "isGlobal" => false,
        },
    ))
}

pub async fn project_store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreAutomationRuleInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();
    create_rule_inner(&user, project.organization_id, Some(project.id), form, &request).await
}

pub async fn project_update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    rule: AutomationRule,
    input: ValidRequest<UpdateAutomationRuleInput>,
) -> laravel::Result<Response> {
    if rule.organization_id != project.organization_id || rule.project_id != Some(project.id) {
        return Err(laravel::abort(404));
    }
    user.authorize(AutomationRulePolicy::manage, &rule).await?;
    let (form, request) = input.into_parts();
    update_rule_inner(&user, rule, form, &request).await
}

pub async fn project_destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    rule: AutomationRule,
    request: Request,
) -> laravel::Result<Response> {
    if rule.organization_id != project.organization_id || rule.project_id != Some(project.id) {
        return Err(laravel::abort(404));
    }
    user.authorize(AutomationRulePolicy::manage, &rule).await?;
    delete_rule_inner(&user, rule, &request).await
}

pub async fn project_runs(
    Authenticated(user): Authenticated<User>,
    project: Project,
    rule: AutomationRule,
    request: Request,
) -> laravel::Result<Response> {
    if rule.organization_id != project.organization_id || rule.project_id != Some(project.id) {
        return Err(laravel::abort(404));
    }
    user.authorize(AutomationRulePolicy::view, &rule).await?;

    let runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(rule.id))
        .order_by(AutomationRuleRun::id.desc())
        .limit(100)
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(runs).into_response());
    }

    Ok(inertia::render(
        "Settings/Automation/AuditLog",
        props! {
            "project" => project,
            "rule" => rule,
            "runs" => runs,
            "isGlobal" => false,
        },
    )
    .into_response())
}

pub async fn project_audit_log(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    let rules = AutomationRule::query()
        .filter(AutomationRule::organization_id.eq(project.organization_id) & AutomationRule::project_id.eq(project.id))
        .order_by(AutomationRule::id.desc())
        .get()
        .await?;

    let rule_ids: Vec<u64> = rules.iter().map(|r| r.id).collect();
    let rule_names: HashMap<String, String> = rules.into_iter().map(|r| (r.id.to_string(), r.name)).collect();

    let runs = if rule_ids.is_empty() {
        Vec::new()
    } else {
        AutomationRuleRun::query()
            .filter(AutomationRuleRun::automation_rule_id.is_in(&rule_ids))
            .order_by(AutomationRuleRun::id.desc())
            .limit(200)
            .get()
            .await?
    };

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "runs": runs,
            "ruleNames": rule_names,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Settings/Automation/AuditLog",
        props! {
            "project" => project,
            "rule" => Option::<AutomationRule>::None,
            "runs" => runs,
            "ruleNames" => rule_names,
            "isGlobal" => false,
        },
    )
    .into_response())
}

pub async fn admin_index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    ensure_organization_metadata_defaults(org.id).await?;

    let rules = AutomationRule::query()
        .filter(AutomationRule::organization_id.eq(org.id))
        .order_by(AutomationRule::id.desc())
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(rules).into_response());
    }

    let meta = build_builder_metadata(org.id).await?;
    Ok(inertia::render(
        "Settings/Automation/Index",
        props! {
            "project" => Option::<Project>::None,
            "rules" => rules,
            "metadata" => meta,
            "isGlobal" => true,
        },
    )
    .into_response())
}

pub async fn admin_create_builder(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    ensure_organization_metadata_defaults(org.id).await?;

    let meta = build_builder_metadata(org.id).await?;
    Ok(inertia::render(
        "Settings/Automation/Builder",
        props! {
            "project" => Option::<Project>::None,
            "rule" => Option::<AutomationRule>::None,
            "metadata" => meta,
            "isGlobal" => true,
        },
    ))
}

pub async fn admin_edit_builder(
    Authenticated(mut user): Authenticated<User>,
    rule: AutomationRule,
) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if rule.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    ensure_organization_metadata_defaults(org.id).await?;

    let meta = build_builder_metadata(org.id).await?;
    Ok(inertia::render(
        "Settings/Automation/Builder",
        props! {
            "project" => Option::<Project>::None,
            "rule" => Some(rule),
            "metadata" => meta,
            "isGlobal" => true,
        },
    ))
}

pub async fn admin_store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreAutomationRuleInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();
    let project_id = if let Some(pid) = form.project_id {
        let proj = Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(org.id))
            .await?
            .or_abort(422)?;
        Some(proj.id)
    } else {
        None
    };
    create_rule_inner(&user, org.id, project_id, form, &request).await
}

pub async fn admin_update(
    Authenticated(mut user): Authenticated<User>,
    rule: AutomationRule,
    input: ValidRequest<UpdateAutomationRuleInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if rule.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();
    update_rule_inner(&user, rule, form, &request).await
}

pub async fn admin_destroy(
    Authenticated(mut user): Authenticated<User>,
    rule: AutomationRule,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if rule.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    delete_rule_inner(&user, rule, &request).await
}

pub async fn admin_runs(
    Authenticated(mut user): Authenticated<User>,
    rule: AutomationRule,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if rule.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(rule.id))
        .order_by(AutomationRuleRun::id.desc())
        .limit(100)
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(runs).into_response());
    }

    Ok(inertia::render(
        "Settings/Automation/AuditLog",
        props! {
            "project" => Option::<Project>::None,
            "rule" => rule,
            "runs" => runs,
            "isGlobal" => true,
        },
    )
    .into_response())
}

async fn create_rule_inner(
    user: &User,
    org_id: u64,
    project_id: Option<u64>,
    form: StoreAutomationRuleInput,
    request: &Request,
) -> laravel::Result<Response> {
    let trigger_type = form.trigger_type.trim().to_owned();
    let rule_tree = if form.rule_tree.is_object() {
        form.rule_tree
    } else {
        json!({ "conditions": [], "branches": [], "actions": [] })
    };
    let trigger_config = if form.trigger_config.is_object() {
        form.trigger_config
    } else {
        json!({})
    };

    validate_rule_payload(org_id, &trigger_type, &trigger_config, &rule_tree).await?;

    let webhook_token = if trigger_type == "incoming_webhook" {
        Some(generate_webhook_token())
    } else {
        None
    };

    let rule = create!(AutomationRule {
        organization_id: org_id,
        project_id,
        name: form.name.trim(),
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        is_enabled: form.is_enabled.unwrap_or(true),
        trigger_type: &trigger_type,
        trigger_config,
        rule_tree,
        webhook_token: webhook_token.as_deref(),
        actor_user_id: user.id,
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        request,
        org_id,
        user.id,
        "automation",
        "automation_rule.created",
        Some("AutomationRule"),
        Some(rule.id),
        format!("Created automation rule '{}' ({})", rule.name, rule.trigger_type),
        json!({ "project_id": project_id, "trigger_type": rule.trigger_type }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(rule).into_response());
    }

    inertia::flash("toast", format!("Automation rule '{}' created.", rule.name))?;
    if let Some(pid) = project_id {
        Ok(Redirect::to(format!("/projects/{pid}/automation")).into_response())
    } else {
        Ok(Redirect::to("/admin/automation").into_response())
    }
}

async fn update_rule_inner(
    user: &User,
    mut rule: AutomationRule,
    form: UpdateAutomationRuleInput,
    request: &Request,
) -> laravel::Result<Response> {
    let next_tt = match form.trigger_type {
        Sometimes::Present(tt) => tt.trim().to_owned(),
        Sometimes::Missing => rule.trigger_type.clone(),
    };
    let next_cfg = match form.trigger_config {
        Sometimes::Present(cfg) => cfg,
        Sometimes::Missing => rule.trigger_config.clone(),
    };
    let next_tree = match form.rule_tree {
        Sometimes::Present(tree) => tree,
        Sometimes::Missing => rule.rule_tree.clone(),
    };

    validate_rule_payload(rule.organization_id, &next_tt, &next_cfg, &next_tree).await?;

    if let Sometimes::Present(name) = form.name {
        update!(rule { name: name.trim() }).await?;
    }
    if let Sometimes::Present(desc) = form.description {
        update!(rule {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    let next_token = if next_tt == "incoming_webhook" && rule.webhook_token.is_none() {
        Some(generate_webhook_token())
    } else {
        rule.webhook_token.clone()
    };
    update!(rule {
        trigger_type: &next_tt,
        webhook_token: next_token.as_deref(),
        trigger_config: next_cfg,
        rule_tree: next_tree,
    })
    .await?;
    if let Sometimes::Present(enabled) = form.is_enabled {
        update!(rule { is_enabled: enabled }).await?;
    }

    let _ = AuditLogger::record_from_request(
        request,
        rule.organization_id,
        user.id,
        "automation",
        "automation_rule.updated",
        Some("AutomationRule"),
        Some(rule.id),
        format!("Updated automation rule '{}'", rule.name),
        json!({ "is_enabled": rule.is_enabled, "trigger_type": rule.trigger_type }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(rule).into_response());
    }

    inertia::flash("toast", format!("Automation rule '{}' updated.", rule.name))?;
    Ok(Redirect::back().into_response())
}

async fn delete_rule_inner(user: &User, rule: AutomationRule, request: &Request) -> laravel::Result<Response> {
    let org_id = rule.organization_id;
    let id = rule.id;
    let name = rule.name.clone();
    rule.delete().await?;

    let _ = AuditLogger::record_from_request(
        request,
        org_id,
        user.id,
        "automation",
        "automation_rule.deleted",
        Some("AutomationRule"),
        Some(id),
        format!("Deleted automation rule '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Automation rule '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}

async fn validate_rule_payload(
    org_id: u64,
    trigger_type: &str,
    trigger_config: &Value,
    rule_tree: &Value,
) -> laravel::Result<()> {
    if trigger_type == "scheduled" {
        let cron_expr = trigger_config
            .get("cron")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if cron_expr.is_empty() || !is_valid_cron_expression(cron_expr) {
            invalid!(trigger_config => "Scheduled automation requires a valid 5-field cron expression.");
        }
    }

    let allowlist = load_org_ssrf_allowlist(org_id).await?;
    if let Some(actions) = rule_tree.get("actions").and_then(Value::as_array) {
        validate_actions_urls(actions, &allowlist)?;
    }
    if let Some(branches) = rule_tree.get("branches").and_then(Value::as_array) {
        for br in branches {
            if let Some(actions) = br.get("actions").and_then(Value::as_array) {
                validate_actions_urls(actions, &allowlist)?;
            }
        }
    }

    Ok(())
}

async fn load_org_ssrf_allowlist(org_id: u64) -> laravel::Result<Vec<String>> {
    let (confs, gls, chats, plugins) = tokio::try_join!(
        ConfluenceInstance::query()
            .filter(ConfluenceInstance::organization_id.eq(org_id) & ConfluenceInstance::is_active.eq(true))
            .get(),
        GitLabInstance::query()
            .filter(GitLabInstance::organization_id.eq(org_id) & GitLabInstance::is_active.eq(true))
            .get(),
        ChatConnection::query()
            .filter(ChatConnection::organization_id.eq(org_id) & ChatConnection::is_active.eq(true))
            .get(),
        PluginInstallation::query()
            .filter(PluginInstallation::organization_id.eq(org_id) & PluginInstallation::enabled.eq(true))
            .get(),
    )?;
    let mut allowlist = Vec::new();
    for c in confs {
        allowlist.extend(c.ssrf_allowlist.0);
    }
    for g in gls {
        allowlist.extend(g.ssrf_allowlist.0);
    }
    for ch in chats {
        allowlist.extend(ch.ssrf_allowlist.0);
    }
    for p in plugins {
        allowlist.extend(p.ssrf_allowlist.0);
    }
    Ok(allowlist)
}

fn validate_actions_urls(actions: &[Value], allowlist: &[String]) -> laravel::Result<()> {
    for act in actions {
        let kind = act.get("type").and_then(Value::as_str).unwrap_or("");
        if matches!(
            kind,
            "send_webhook" | "send_chat_message" | "create_confluence_page" | "plugin_action"
        ) {
            let params = act.get("params").unwrap_or(act);
            for candidate in [
                act.get("url").and_then(Value::as_str),
                act.get("webhook_url").and_then(Value::as_str),
                params.get("url").and_then(Value::as_str),
                params.get("webhook_url").and_then(Value::as_str),
                params.get("base_url").and_then(Value::as_str),
            ]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            {
                if let Err(msg) = validate_outbound_url_with_allowlist(candidate, allowlist) {
                    invalid!(rule_tree => msg);
                }
            }
        }
    }
    Ok(())
}

fn generate_webhook_token() -> String {
    format!("jc_{}", laravel::str::random(36))
}

async fn build_builder_metadata(org_id: u64) -> laravel::Result<Value> {
    let (statuses, priorities, projects, groups, roles, members, chat_connections_raw, confluence_instances_raw) = tokio::try_join!(
        Status::query()
            .filter(Status::organization_id.eq(org_id))
            .order_by(Status::id)
            .get(),
        Priority::query()
            .filter(Priority::organization_id.eq(org_id))
            .order_by(Priority::rank)
            .get(),
        Project::query()
            .filter(Project::organization_id.eq(org_id) & Project::archived_at.is_null())
            .order_by(Project::name)
            .get(),
        Group::query()
            .filter(Group::organization_id.eq(org_id))
            .order_by(Group::name)
            .get(),
        ProjectRole::query()
            .filter(ProjectRole::organization_id.eq(org_id))
            .order_by(ProjectRole::id)
            .get(),
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org_id))
            .with(OrganizationMember::user)
            .get(),
        ChatConnection::query()
            .filter(ChatConnection::organization_id.eq(org_id) & ChatConnection::is_active.eq(true))
            .order_by(ChatConnection::name.asc())
            .get(),
        ConfluenceInstance::query()
            .filter(ConfluenceInstance::organization_id.eq(org_id) & ConfluenceInstance::is_active.eq(true))
            .order_by(ConfluenceInstance::name.asc())
            .get(),
    )?;

    let users: Vec<_> = members.into_iter().map(|m| m.user.to_summary()).collect();
    let plugin_actions = global_registry().all_automation_actions();
    let chat_connections: Vec<Value> = chat_connections_raw.iter().map(chat_connection_to_dto).collect();
    let confluence_instances: Vec<Value> = confluence_instances_raw
        .iter()
        .map(confluence_instance_to_dto)
        .collect();
    Ok(json!({
        "statuses": statuses,
        "priorities": priorities,
        "projects": projects,
        "groups": groups,
        "roles": roles,
        "users": users,
        "pluginActions": plugin_actions,
        "chatConnections": chat_connections,
        "confluenceInstances": confluence_instances,
    }))
}
