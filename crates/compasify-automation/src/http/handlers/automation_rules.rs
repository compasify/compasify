use std::collections::HashMap;

use laravel::auth::Access;
use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::console::is_valid_cron_expression;
use crate::listeners::automation_triggers::valid_trigger_config;
use crate::models::{
    AutomationRule, AutomationRulePolicy, AutomationRuleRun, ChatConnection, ConfluenceInstance, GitLabInstance, Group,
    Issue, IssuePolicy, OrganizationMember, OrganizationPolicy, Page as DocPage, PageLabel, PagePolicy, PageSpace,
    PageSpacePolicy, PageTemplate, PluginInstallation, Priority, Project, ProjectPolicy, ProjectRole, Status, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::plugin_registry::global_registry;
use crate::services::url_safety::validate_outbound_url_with_allowlist;
use crate::workflows::automation_run::validate_rule_tree;

pub mod preview;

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

    let rules: Vec<_> = rules.iter().map(rule_summary).collect();
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(rules).into_response());
    }

    Ok(inertia::render(
        "Settings/Automation/Index",
        props! {
            "project" => project,
            "rules" => rules,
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

    let meta = build_builder_metadata(project.organization_id, &user).await?;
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

    let meta = if rule.actor_user_id == user.id {
        Some(build_builder_metadata(project.organization_id, &user).await?)
    } else {
        None
    };
    Ok(inertia::render(
        "Settings/Automation/Builder",
        props! {
            "project" => project,
            "rule" => rule_for_builder(&rule, &user),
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

    let runs = visible_runs(&user, rule.organization_id, &[rule.id], 100).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(runs).into_response());
    }

    Ok(inertia::render(
        "Settings/Automation/AuditLog",
        props! {
            "project" => project,
            "rule" => rule_summary(&rule),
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

    let runs = visible_runs(&user, project.organization_id, &rule_ids, 200).await?;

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

    let rules: Vec<_> = rules.iter().map(rule_summary).collect();
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(rules).into_response());
    }

    Ok(inertia::render(
        "Settings/Automation/Index",
        props! {
            "project" => Option::<Project>::None,
            "rules" => rules,
            "isGlobal" => true,
        },
    )
    .into_response())
}

pub async fn admin_create_builder(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    ensure_organization_metadata_defaults(org.id).await?;

    let meta = build_builder_metadata(org.id, &user).await?;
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

    let meta = if rule.actor_user_id == user.id {
        Some(build_builder_metadata(org.id, &user).await?)
    } else {
        None
    };
    Ok(inertia::render(
        "Settings/Automation/Builder",
        props! {
            "project" => Option::<Project>::None,
            "rule" => rule_for_builder(&rule, &user),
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

    let runs = visible_runs(&user, rule.organization_id, &[rule.id], 100).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(runs).into_response());
    }

    Ok(inertia::render(
        "Settings/Automation/AuditLog",
        props! {
            "project" => Option::<Project>::None,
            "rule" => rule_summary(&rule),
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
    let rule_tree = if form.rule_tree.is_null() {
        json!({ "conditions": [], "branches": [], "actions": [] })
    } else {
        form.rule_tree
    };
    let trigger_config = normalize_trigger_config(form.trigger_config);

    validate_rule_payload(org_id, &trigger_type, &trigger_config, &rule_tree).await?;

    let webhook_token = if trigger_type == "incoming_webhook" {
        Some(AutomationRule::generate_webhook_token())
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
        return Ok(Created(rule_for_builder(&rule, user)).into_response());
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
    rule: AutomationRule,
    form: UpdateAutomationRuleInput,
    request: &Request,
) -> laravel::Result<Response> {
    let rule = db::transaction(async |_| apply_rule_update(user, rule.id, form).await).await?;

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
        return Ok(Json(rule_for_builder(&rule, user)).into_response());
    }

    inertia::flash("toast", format!("Automation rule '{}' updated.", rule.name))?;
    Ok(Redirect::back().into_response())
}

async fn apply_rule_update(
    user: &User,
    rule_id: u64,
    form: UpdateAutomationRuleInput,
) -> laravel::Result<AutomationRule> {
    let mut rule = AutomationRule::query()
        .filter(AutomationRule::id.eq(rule_id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)?;
    user.authorize(AutomationRulePolicy::manage, &rule).await?;
    let changes_execution = matches!(&form.trigger_type, Sometimes::Present(_))
        || matches!(&form.trigger_config, Sometimes::Present(_))
        || matches!(&form.rule_tree, Sometimes::Present(_))
        || matches!(&form.is_enabled, Sometimes::Present(true));
    if changes_execution && rule.actor_user_id != user.id {
        Access::deny("Only the rule actor can change how the rule runs or enable it.").authorize()?;
    }
    let next_tt = match form.trigger_type {
        Sometimes::Present(tt) => tt.trim().to_owned(),
        Sometimes::Missing => rule.trigger_type.clone(),
    };
    let mut next_cfg = match form.trigger_config {
        Sometimes::Present(cfg) => normalize_trigger_config(cfg),
        Sometimes::Missing => rule.trigger_config.clone(),
    };
    let next_tree = match form.rule_tree {
        Sometimes::Present(tree) => tree,
        Sometimes::Missing => rule.rule_tree.clone(),
    };

    if changes_execution {
        validate_rule_payload(rule.organization_id, &next_tt, &next_cfg, &next_tree).await?;
        if let Some(config) = next_cfg.as_object_mut() {
            config.remove("round_robin_cursor");
            if let Some(cursor) = rule.trigger_config.get("round_robin_cursor").and_then(Value::as_u64) {
                config.insert("round_robin_cursor".to_owned(), json!(cursor));
            }
        }
    }

    if let Sometimes::Present(name) = form.name {
        update!(rule { name: name.trim() }).await?;
    }
    if let Sometimes::Present(desc) = form.description {
        update!(rule {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if changes_execution {
        let next_token = (next_tt == "incoming_webhook").then(|| {
            rule.webhook_token
                .as_deref()
                .filter(|token| AutomationRule::is_current_webhook_token(token))
                .map(str::to_owned)
                .unwrap_or_else(AutomationRule::generate_webhook_token)
        });
        update!(rule {
            trigger_type: &next_tt,
            webhook_token: next_token.as_deref(),
            trigger_config: next_cfg,
            rule_tree: next_tree,
        })
        .await?;
    }
    if let Sometimes::Present(enabled) = form.is_enabled {
        update!(rule { is_enabled: enabled }).await?;
    }

    Ok(rule)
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

async fn visible_runs(
    user: &User,
    organization_id: u64,
    rule_ids: &[u64],
    limit: u64,
) -> laravel::Result<Vec<AutomationRuleRun>> {
    if rule_ids.is_empty() {
        return Ok(Vec::new());
    }
    let runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.is_in(rule_ids))
        .order_by(AutomationRuleRun::id.desc())
        .limit(limit)
        .get()
        .await?;
    let mut visibility = HashMap::new();
    let mut page_visibility = HashMap::new();
    let mut visible = Vec::new();
    'runs: for mut run in runs {
        let logs = run.steps_log.as_array().map(Vec::as_slice).unwrap_or_default();
        let mut issue_ids: Vec<u64> = run.trigger_issue_id.into_iter().collect();
        let mut page_ids: Vec<u64> = run.trigger_page_id.into_iter().collect();
        let mut has_unscoped_relation = false;
        let mut has_related_scope = false;
        let mut legacy_subtask_log = false;
        let mut recorded_subtasks = false;
        let mut outbound_log = false;
        for entry in logs {
            issue_ids.extend(entry.get("trigger_issue_id").and_then(Value::as_u64));
            issue_ids.extend(entry.get("target_issue_id").and_then(Value::as_u64));
            page_ids.extend(entry.get("trigger_page_id").and_then(Value::as_u64));
            page_ids.extend(entry.get("target_page_id").and_then(Value::as_u64));
            if let Some(created) = entry.get("created_issue_ids").and_then(Value::as_array) {
                issue_ids.extend(created.iter().filter_map(Value::as_u64));
                recorded_subtasks = true;
            }
            if let Some(created_pages) = entry.get("created_page_ids").and_then(Value::as_array) {
                page_ids.extend(created_pages.iter().filter_map(Value::as_u64));
            }
            legacy_subtask_log |= entry.get("action_type").and_then(Value::as_str) == Some("create_subtasks");
            outbound_log |= is_outbound_log(entry);
            if let Some(related) = entry.get("related_issue_ids").and_then(Value::as_array) {
                has_related_scope = true;
                issue_ids.extend(related.iter().filter_map(Value::as_u64));
            }
            if entry.get("step").and_then(Value::as_str).is_some_and(|step| {
                step.starts_with("branch_") || step.starts_with("condition_") && step.ends_with("_related_issues")
            }) {
                has_unscoped_relation = true;
            }
        }
        if has_unscoped_relation && !has_related_scope {
            continue;
        }
        for issue_id in issue_ids {
            let allowed = match visibility.get(&issue_id) {
                Some(allowed) => *allowed,
                None => {
                    let allowed = match Issue::find(issue_id).await? {
                        Some(issue) if issue.organization_id == organization_id => {
                            IssuePolicy::view(user, &issue).await? == Access::allow()
                        }
                        _ => false,
                    };
                    visibility.insert(issue_id, allowed);
                    allowed
                }
            };
            if !allowed {
                continue 'runs;
            }
        }
        for page_id in page_ids {
            let allowed = match page_visibility.get(&page_id) {
                Some(allowed) => *allowed,
                None => {
                    let allowed = match DocPage::find(page_id).await? {
                        Some(doc_page) if !doc_page.is_deleted() && doc_page.organization_id == organization_id => {
                            PagePolicy::view(user, &doc_page).await? == Access::allow()
                        }
                        _ => false,
                    };
                    page_visibility.insert(page_id, allowed);
                    allowed
                }
            };
            if !allowed {
                continue 'runs;
            }
        }
        // A hard-deleted legacy trigger has the same null foreign key as an issue-less run.
        if let Some(entries) = run.steps_log.as_array_mut() {
            entries.retain(|entry| entry.get("round_robin_step_key").is_none());
            for entry in entries {
                let outbound = is_outbound_log(entry);
                if let Some(entry) = entry.as_object_mut() {
                    entry.remove("subtask_step_key");
                    entry.remove("correlation_id");
                    if !has_related_scope
                        || outbound
                        || entry.get("step").and_then(Value::as_str) == Some("cycle_guard")
                        || entry.get("step").and_then(Value::as_str) != Some("subtask_creation")
                            && entry.get("action_type").and_then(Value::as_str) == Some("create_subtasks")
                    {
                        entry.remove("detail");
                    }
                    if !has_related_scope {
                        entry.retain(|key, _| {
                            matches!(
                                key.as_str(),
                                "step" | "action_type" | "status" | "duration_ms" | "attempts"
                            )
                        });
                    }
                }
            }
        }
        if !has_related_scope || outbound_log || legacy_subtask_log && !recorded_subtasks {
            run.error_message = None;
        }
        run.correlation_id = None;
        visible.push(run);
    }
    Ok(visible)
}

fn is_outbound_log(entry: &Value) -> bool {
    matches!(
        entry.get("action_type").and_then(Value::as_str),
        Some(
            "send_webhook"
                | "send_email"
                | "send_chat_message"
                | "send_notification"
                | "create_confluence_page"
                | "plugin_action"
        )
    )
}

async fn validate_rule_payload(
    org_id: u64,
    trigger_type: &str,
    trigger_config: &Value,
    rule_tree: &Value,
) -> laravel::Result<()> {
    validate_rule_tree(rule_tree)?;
    if !valid_trigger_config(trigger_type, trigger_config) {
        invalid!(trigger_config => "Unsupported trigger or malformed trigger configuration.");
    }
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
        if kind == "send_webhook" {
            let url = act.get("url").and_then(Value::as_str).unwrap_or_default();
            if integration_sdk::SsrfPolicy::strict().validate_http_url(url).is_err() {
                invalid!(rule_tree => "Direct webhooks require an allowed public HTTP(S) destination.");
            }
            continue;
        }
        if matches!(kind, "send_chat_message" | "create_confluence_page" | "plugin_action") {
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

fn normalize_trigger_config(config: Value) -> Value {
    if config.is_null() {
        return json!({});
    }
    let mut config = config;
    if let Some(fields) = config.as_object_mut() {
        fields.remove("round_robin_cursor");
    }
    config
}

fn rule_summary(rule: &AutomationRule) -> Value {
    let count = |key: &str| rule.rule_tree.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    json!({
        "id": rule.id,
        "organization_id": rule.organization_id,
        "project_id": rule.project_id,
        "name": rule.name,
        "description": rule.description,
        "is_enabled": rule.is_enabled,
        "trigger_type": rule.trigger_type,
        "condition_count": count("conditions"),
        "branch_count": count("branches"),
        "action_count": count("actions"),
        "actor_user_id": rule.actor_user_id,
        "last_triggered_at": rule.last_triggered_at,
        "created_at": rule.created_at,
        "updated_at": rule.updated_at,
    })
}

fn rule_for_builder(rule: &AutomationRule, user: &User) -> Value {
    let mut dto = rule_summary(rule);
    if user.id != rule.actor_user_id {
        return dto;
    }
    dto["trigger_config"] = normalize_trigger_config(rule.trigger_config.clone());
    dto["rule_tree"] = rule.rule_tree.clone();
    if rule.trigger_type == "incoming_webhook" {
        dto["webhook_token"] = json!(
            rule.webhook_token
                .as_deref()
                .filter(|token| AutomationRule::is_current_webhook_token(token))
        );
    }
    dto
}

async fn build_builder_metadata(org_id: u64, user: &User) -> laravel::Result<Value> {
    let (
        statuses,
        priorities,
        groups,
        roles,
        members,
        chat_connections_raw,
        confluence_instances_raw,
        spaces_raw,
        page_labels_raw,
        page_templates_raw,
    ) = tokio::try_join!(
        Status::query()
            .filter(Status::organization_id.eq(org_id))
            .order_by(Status::id)
            .get(),
        Priority::query()
            .filter(Priority::organization_id.eq(org_id))
            .order_by(Priority::rank)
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
        PageSpace::query()
            .filter(PageSpace::organization_id.eq(org_id) & PageSpace::archived_at.is_null())
            .order_by(PageSpace::name.asc())
            .get(),
        PageLabel::query()
            .filter(PageLabel::organization_id.eq(org_id))
            .order_by(PageLabel::name.asc())
            .get(),
        PageTemplate::query()
            .filter(PageTemplate::organization_id.is_null() | PageTemplate::organization_id.eq(org_id))
            .order_by(PageTemplate::name.asc())
            .get(),
    )?;

    let users: Vec<_> = members.into_iter().map(|m| m.user.to_summary()).collect();
    let plugin_actions = global_registry().all_automation_actions();
    let chat_connections: Vec<Value> = chat_connections_raw
        .iter()
        .map(|connection| json!({ "id": connection.id, "name": connection.name, "platform": connection.platform }))
        .collect();
    let confluence_instances: Vec<Value> = confluence_instances_raw
        .iter()
        .map(|instance| json!({ "id": instance.id, "name": instance.name }))
        .collect();
    let mut spaces = Vec::with_capacity(spaces_raw.len());
    for space in &spaces_raw {
        if PageSpacePolicy::view(user, space).await? == Access::allow() {
            spaces.push(json!({
                "id": space.id,
                "key": space.key,
                "name": space.name,
                "kind": space.kind,
                "project_id": space.project_id,
            }));
        }
    }
    let page_labels: Vec<Value> = page_labels_raw
        .iter()
        .map(|label| json!({ "id": label.id, "name": label.name, "color": label.color }))
        .collect();
    let page_templates: Vec<Value> = page_templates_raw
        .iter()
        .map(|tpl| {
            json!({
                "id": tpl.id,
                "name": tpl.name,
                "slug": tpl.slug,
                "category": tpl.category,
                "space_id": tpl.space_id,
                "project_id": tpl.project_id,
            })
        })
        .collect();
    Ok(json!({
        "statuses": statuses,
        "priorities": priorities,
        "groups": groups,
        "roles": roles,
        "users": users,
        "pluginActions": plugin_actions,
        "chatConnections": chat_connections,
        "confluenceInstances": confluence_instances,
        "spaces": spaces,
        "pageLabels": page_labels,
        "pageTemplates": page_templates,
    }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ManualTriggerInput {
    pub issue_id: Option<u64>,
    #[serde(default)]
    pub payload: Value,
}

/// Lists enabled manual-button automation rules applicable to a project (and optionally
/// filtered by `issue_id` via each rule's `jql_condition`).
pub async fn manual_buttons(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let mut placement_filter: Option<String> = None;
    let mut issue_id_filter: Option<u64> = None;
    if let Some(qs) = request.uri().query() {
        for pair in qs.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "placement" && !v.is_empty() {
                    placement_filter = Some(v.to_owned());
                } else if k == "issue_id" {
                    issue_id_filter = v.parse::<u64>().ok();
                }
            }
        }
    }

    let rules = AutomationRule::query()
        .filter(
            AutomationRule::organization_id.eq(project.organization_id)
                & AutomationRule::is_enabled.eq(true)
                & AutomationRule::trigger_type.eq("manual_button")
                & (AutomationRule::project_id.eq(project.id) | AutomationRule::project_id.is_null()),
        )
        .order_by(AutomationRule::id.asc())
        .get()
        .await?;

    let mut buttons = Vec::new();
    for rule in rules {
        let placement = rule
            .trigger_config
            .get("placement")
            .and_then(Value::as_str)
            .unwrap_or("both");
        if let Some(ref wanted) = placement_filter
            && placement != "both"
            && placement != wanted
        {
            continue;
        }
        if let (Some(iid), Some(jql_cond)) = (
            issue_id_filter,
            rule.trigger_config
                .get("jql_condition")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        ) {
            let scoped_jql = format!("id = {iid} AND ({jql_cond})");
            let matched = crate::services::jql_executor::JqlExecutor::search_paginated(
                &user,
                project.organization_id,
                &scoped_jql,
                1,
                1,
            )
            .await
            .map(|p| p.total() > 0)
            .unwrap_or(false);
            if !matched {
                continue;
            }
        }
        let label = rule
            .trigger_config
            .get("button_label")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&rule.name);
        buttons.push(json!({
            "id": rule.id,
            "name": rule.name,
            "button_label": label,
            "placement": placement,
            "project_id": rule.project_id,
        }));
    }

    Ok(Json(json!({ "buttons": buttons })))
}

/// Executes a manual-button automation rule on demand for an issue or project board.
pub async fn manual_trigger(
    Authenticated(user): Authenticated<User>,
    rule: AutomationRule,
    Valid(input): Valid<ManualTriggerInput>,
) -> laravel::Result<Json<Value>> {
    laravel::abort_unless(rule.is_enabled && rule.trigger_type == "manual_button", 422)?;
    let member_exists = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(rule.organization_id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;
    laravel::abort_unless(member_exists, 403)?;

    let mut payload = if input.payload.is_object() {
        input.payload
    } else {
        json!({})
    };
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("actor_id".to_owned(), json!(user.id));
        obj.insert("event".to_owned(), json!("manual_button"));
    }

    let issue_id = if let Some(iid) = input.issue_id {
        let issue = Issue::find_or_fail(iid).await?;
        laravel::abort_unless(
            issue.organization_id == rule.organization_id
                && rule.project_id.is_none_or(|pid| pid == issue.project_id)
                && IssuePolicy::view(&user, &issue).await? == Access::allow(),
            404,
        )?;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("project_id".to_owned(), json!(issue.project_id));
        }
        Some(issue.id)
    } else {
        if let Some(pid) = rule.project_id {
            let project = Project::find_or_fail(pid).await?;
            user.authorize(ProjectPolicy::browse, &project).await?;
        }
        None
    };

    let run = crate::listeners::automation_triggers::dispatch_single_automation_rule(
        &rule,
        issue_id,
        "manual_button",
        payload,
        0,
    )
    .await?;

    Ok(Json(json!({
        "run_id": run.id,
        "status": run.status,
    })))
}

/// Lists recent automation rule runs triggered on a specific issue (for the Issue Detail Automation panel).
pub async fn issue_runs(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Json<Value>> {
    user.authorize(IssuePolicy::view, &issue).await?;

    let rows = AutomationRuleRun::query()
        .filter(AutomationRuleRun::trigger_issue_id.eq(issue.id))
        .with(AutomationRuleRun::automation_rule)
        .order_by(AutomationRuleRun::id.desc())
        .limit(20)
        .get()
        .await?;

    let runs: Vec<Value> = rows
        .into_iter()
        .filter(|run| run.automation_rule.organization_id == issue.organization_id)
        .map(|run| {
            json!({
                "id": run.id,
                "automation_rule_id": run.automation_rule_id,
                "rule_name": run.automation_rule.name,
                "trigger_type": run.automation_rule.trigger_type,
                "status": run.status,
                "duration_ms": run.duration_ms,
                "error_message": run.error_message,
                "started_at": run.started_at,
                "finished_at": run.finished_at,
            })
        })
        .collect();

    Ok(Json(json!({ "runs": runs })))
}
