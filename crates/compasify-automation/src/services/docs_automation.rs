use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::events::{PageCreated, UserNotificationCreated};
use crate::http::handlers::page_approvals;
use crate::models::{
    AutomationRule, Issue, MemoryRevision, Notification, OrganizationMember, Page, PageAccess, PageContentType,
    PageLabel, PageLabelAssignment, PagePolicy, PageScope, PageSpace, PageTemplate, PageVerificationStatus,
    PageVersionReason, PageWatcher, Project, ProjectMemory, ProjectPage, ProjectPolicy, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs_templates::TemplateVariableResolver;
use crate::services::page_search::DocsVisibility;
use crate::services::{docs, docs_cql, docs_spaces, tiptap};
use crate::support::provenance::{self, ActorType};

pub fn is_docs_condition_type(condition_type: &str) -> bool {
    matches!(
        condition_type,
        "space" | "label" | "cql_matches" | "author_actor_type" | "days_since_updated"
    )
}

pub fn is_docs_action_type(action_type: &str) -> bool {
    matches!(
        action_type,
        "create_doc_from_template"
            | "attach_label"
            | "move_to_archive"
            | "request_approval"
            | "send_notification"
            | "sync_project_memory"
    )
}

pub fn validate_docs_condition(condition_type: &str, raw_config: &Value) -> Result<(), &'static str> {
    let config = raw_config
        .get("config")
        .or_else(|| raw_config.get("params"))
        .unwrap_or(raw_config);
    match condition_type {
        "space" => {
            if let Some(op) = config.get("operator").and_then(Value::as_str) {
                if !matches!(op, "eq" | "neq" | "in" | "not_in") {
                    return Err("Project condition operator must be eq, neq, in, or not_in");
                }
            }
            let (space_ids, space_keys) = parse_space_targets(config);
            if space_ids.is_empty() && space_keys.is_empty() {
                return Err("Space condition requires space_id, space_key, space_ids, or space_keys");
            }
            Ok(())
        }
        "label" => {
            let label_id = config.get("label_id").and_then(Value::as_u64).filter(|id| *id > 0);
            let label_name = config
                .get("label_name")
                .or_else(|| config.get("value"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if label_id.is_none() && label_name.is_none() {
                return Err("Label condition requires label_id or label_name");
            }
            if let Some(op) = config.get("operator").and_then(Value::as_str) {
                if !matches!(op, "has" | "not_has" | "eq" | "neq") {
                    return Err("Label condition operator must be has, not_has, eq, or neq");
                }
            }
            Ok(())
        }
        "cql_matches" => {
            let raw = config
                .get("cql")
                .or_else(|| config.get("query"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if raw.is_empty() {
                return Err("CQL condition requires a non-empty cql query");
            }
            if docs_cql::parse_cql(raw).is_err() {
                return Err("CQL condition contains invalid CQL syntax");
            }
            Ok(())
        }
        "author_actor_type" => {
            let raw = config
                .get("actor_type")
                .or_else(|| config.get("value"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if ActorType::parse(raw).is_none() {
                return Err("author_actor_type condition requires one of: human, agent, automation, sync");
            }
            if let Some(op) = config.get("operator").and_then(Value::as_str) {
                if !matches!(op, "eq" | "neq") {
                    return Err("author_actor_type operator must be eq or neq");
                }
            }
            Ok(())
        }
        "days_since_updated" => {
            let days = config
                .get("days")
                .or_else(|| config.get("value"))
                .and_then(Value::as_i64);
            let Some(days) = days else {
                return Err("days_since_updated condition requires numeric days");
            };
            if !(0..=3650).contains(&days) {
                return Err("days_since_updated days must be between 0 and 3650");
            }
            if let Some(op) = config.get("operator").and_then(Value::as_str) {
                if !matches!(op, "gte" | "gt" | "lte" | "lt" | "eq") {
                    return Err("days_since_updated operator must be gte, gt, lte, lt, or eq");
                }
            }
            Ok(())
        }
        _ => Err("Unsupported docs condition type"),
    }
}

pub fn validate_docs_action(action_type: &str, raw_config: &Value) -> Result<(), &'static str> {
    let config = raw_config
        .get("config")
        .or_else(|| raw_config.get("params"))
        .unwrap_or(raw_config);
    match action_type {
        "create_doc_from_template" => {
            let template_id = config.get("template_id").and_then(Value::as_u64).unwrap_or(0);
            if template_id == 0 {
                return Err("create_doc_from_template action requires template_id");
            }
            if let Some(title) = config
                .get("title_template")
                .or_else(|| config.get("title"))
                .and_then(Value::as_str)
            {
                if title.len() > 500 {
                    return Err("create_doc_from_template title_template cannot exceed 500 characters");
                }
            }
            if let Some(raw_labels) = config.get("label_names").or_else(|| config.get("labels")) {
                let Some(arr) = raw_labels.as_array() else {
                    return Err("create_doc_from_template label_names must be an array");
                };
                if arr.len() > 20 {
                    return Err("create_doc_from_template label_names cannot exceed 20 entries");
                }
                for item in arr {
                    let Some(name) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                        return Err("create_doc_from_template label_names entries must be non-empty strings");
                    };
                    if name.len() > 64 {
                        return Err("create_doc_from_template label_names entries cannot exceed 64 characters");
                    }
                }
            }
            Ok(())
        }
        "attach_label" => {
            let label_id = config.get("label_id").and_then(Value::as_u64).filter(|id| *id > 0);
            let label_name = config
                .get("label_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if label_id.is_none() && label_name.is_none() {
                return Err("attach_label action requires label_id or label_name");
            }
            if let Some(name) = label_name {
                if name.len() > 64 {
                    return Err("attach_label label_name cannot exceed 64 characters");
                }
            }
            Ok(())
        }
        "move_to_archive" => Ok(()),
        "request_approval" => {
            let reviewers = parse_u64_list(config.get("reviewer_ids"));
            if reviewers.len() > 25 {
                return Err("request_approval action accepts at most 25 reviewer_ids");
            }
            if let Some(due_days) = config.get("due_days").and_then(Value::as_i64) {
                if !(1..=365).contains(&due_days) {
                    return Err("request_approval due_days must be between 1 and 365");
                }
            }
            Ok(())
        }
        "send_notification" => {
            let recipient_type = config
                .get("recipient_type")
                .and_then(Value::as_str)
                .unwrap_or("page_owner")
                .trim();
            if !matches!(recipient_type, "page_owner" | "watchers" | "users" | "actor") {
                return Err("send_notification recipient_type must be page_owner, watchers, users, or actor");
            }
            if recipient_type == "users" && parse_u64_list(config.get("user_ids")).is_empty() {
                return Err("send_notification with recipient_type=users requires non-empty user_ids");
            }
            let message = config
                .get("body_template")
                .or_else(|| config.get("message"))
                .or_else(|| config.get("title_template"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if message.is_empty() {
                return Err("send_notification requires title_template, body_template, or message");
            }
            Ok(())
        }
        "sync_project_memory" => {
            if let Some(category) = config.get("category").and_then(Value::as_str) {
                if !matches!(
                    category.trim(),
                    "decision"
                        | "architecture"
                        | "conventions"
                        | "runbook"
                        | "domain_facts"
                        | "lessons"
                        | "active_context"
                ) {
                    return Err("sync_project_memory category must be a valid memory category");
                }
            }
            if let Some(max_chars) = config.get("max_chars").and_then(Value::as_u64) {
                if !(100..=16_000).contains(&max_chars) {
                    return Err("sync_project_memory max_chars must be between 100 and 16000");
                }
            }
            Ok(())
        }
        _ => Err("Unsupported docs action type"),
    }
}

pub async fn resolve_page_project_id(page: &Page) -> laravel::Result<Option<u64>> {
    if let Some(pp) = ProjectPage::first_where(ProjectPage::page_id.eq(page.id)).await? {
        return Ok(Some(pp.project_id));
    }
    if let Some(space_id) = page.space_id {
        if let Some(space) = PageSpace::find(space_id).await? {
            return Ok(space.project_id);
        }
    }
    Ok(None)
}

pub async fn evaluate_docs_condition(
    condition_type: &str,
    raw_config: &Value,
    actor: &User,
    page: Option<&Page>,
    trigger_payload: &Value,
) -> laravel::Result<bool> {
    let config = raw_config
        .get("config")
        .or_else(|| raw_config.get("params"))
        .unwrap_or(raw_config);
    let Some(page) = page else {
        return Ok(false);
    };

    if PagePolicy::view(actor, page).await? != Access::allow() {
        return Ok(false);
    }

    match condition_type {
        "space" => {
            let op = config.get("operator").and_then(Value::as_str).unwrap_or("eq");
            let (expected_ids, expected_keys) = parse_space_targets(config);

            let matched = if expected_ids.is_empty() && expected_keys.is_empty() {
                false
            } else if let Some(sid) = page.space_id {
                if expected_ids.contains(&sid) {
                    true
                } else if !expected_keys.is_empty() {
                    PageSpace::find(sid)
                        .await?
                        .is_some_and(|space| expected_keys.iter().any(|k| space.key.eq_ignore_ascii_case(k)))
                } else {
                    false
                }
            } else {
                false
            };

            Ok(if matches!(op, "neq" | "not_in") {
                !matched
            } else {
                matched
            })
        }
        "label" => {
            let op = config.get("operator").and_then(Value::as_str).unwrap_or("has");
            let label_id = config.get("label_id").and_then(Value::as_u64).filter(|id| *id > 0);
            let label_name = config
                .get("label_name")
                .or_else(|| config.get("value"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let has_label = if let Some(lid) = label_id {
                PageLabelAssignment::query()
                    .filter(
                        PageLabelAssignment::organization_id.eq(page.organization_id)
                            & PageLabelAssignment::page_id.eq(page.id)
                            & PageLabelAssignment::page_label_id.eq(lid),
                    )
                    .exists()
                    .await?
            } else if let Some(name) = label_name {
                let labels = PageLabel::query()
                    .filter(PageLabel::organization_id.eq(page.organization_id))
                    .get()
                    .await?;
                let matching_ids: Vec<u64> = labels
                    .into_iter()
                    .filter(|l| l.name.eq_ignore_ascii_case(name))
                    .map(|l| l.id)
                    .collect();
                if matching_ids.is_empty() {
                    false
                } else {
                    PageLabelAssignment::query()
                        .filter(
                            PageLabelAssignment::organization_id.eq(page.organization_id)
                                & PageLabelAssignment::page_id.eq(page.id)
                                & PageLabelAssignment::page_label_id.is_in(matching_ids),
                        )
                        .exists()
                        .await?
                }
            } else {
                false
            };

            Ok(if matches!(op, "not_has" | "neq") {
                !has_label
            } else {
                has_label
            })
        }
        "cql_matches" => {
            let raw_cql = config
                .get("cql")
                .or_else(|| config.get("query"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if raw_cql.is_empty() {
                return Ok(false);
            }
            docs_cql::parse_cql(raw_cql)
                .map_err(|cql_err| laravel::Error::msg(format!("Invalid CQL condition: {cql_err}")))?;
            let mut visibility = DocsVisibility::for_user(actor, page.organization_id).await?;
            if !visibility.visible_page_ids.contains(&page.id) {
                return Ok(false);
            }
            visibility.visible_page_ids.clear();
            visibility.visible_page_ids.insert(page.id);

            let filtered_cql = strip_cql_order_by(raw_cql);
            if filtered_cql.trim().is_empty() {
                return Ok(true);
            }
            let matched_ids = docs_cql::search_matching_page_ids(actor, &visibility, filtered_cql, 1, true)
                .await
                .map_err(|err| match err {
                    docs_cql::CqlExecError::Cql(cql_err) => {
                        laravel::Error::msg(format!("Invalid CQL condition: {cql_err}"))
                    }
                    docs_cql::CqlExecError::Framework(fw_err) => fw_err,
                })?;
            Ok(matched_ids.contains(&page.id))
        }
        "author_actor_type" => {
            let op = config.get("operator").and_then(Value::as_str).unwrap_or("eq");
            let expected = config
                .get("actor_type")
                .or_else(|| config.get("value"))
                .and_then(Value::as_str)
                .and_then(ActorType::parse);
            let Some(expected) = expected else {
                return Ok(false);
            };
            let actual = trigger_payload
                .get("actor_type")
                .and_then(Value::as_str)
                .and_then(ActorType::parse)
                .unwrap_or_else(provenance::current_actor_type);
            let matched = actual == expected;
            Ok(if op == "neq" { !matched } else { matched })
        }
        "days_since_updated" => {
            let op = config.get("operator").and_then(Value::as_str).unwrap_or("gte");
            let threshold = config
                .get("days")
                .or_else(|| config.get("value"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let elapsed_secs = (laravel::now().timestamp().as_second() - page.updated_at.as_second()).max(0);
            let elapsed_days = elapsed_secs / 86_400;
            Ok(match op {
                "gt" => elapsed_days > threshold,
                "lte" => elapsed_days <= threshold,
                "lt" => elapsed_days < threshold,
                "eq" => elapsed_days == threshold,
                _ => elapsed_days >= threshold,
            })
        }
        _ => Ok(false),
    }
}

pub async fn authorize_docs_action(
    organization_id: u64,
    project_id: Option<u64>,
    actor: &User,
    action_type: &str,
    raw_config: &Value,
    target_page: Option<&Page>,
) -> laravel::Result<()> {
    let config = raw_config
        .get("config")
        .or_else(|| raw_config.get("params"))
        .unwrap_or(raw_config);
    match action_type {
        "create_doc_from_template" => {
            let template_id = config.get("template_id").and_then(Value::as_u64).unwrap_or(0);
            let template = PageTemplate::find(template_id)
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            if let Some(org_id) = template.organization_id {
                if org_id != organization_id {
                    return Err(laravel::abort(404));
                }
            }
            let space =
                resolve_target_space_for_create(organization_id, project_id, actor, config, target_page).await?;
            if PagePolicy::create_in_space(actor, &space).await? != Access::allow() {
                return Err(laravel::abort(403));
            }
            if let Some(parent_id) = config.get("parent_id").and_then(Value::as_u64).filter(|id| *id > 0) {
                let parent = Page::find(parent_id)
                    .await?
                    .filter(|p| !p.is_deleted() && p.organization_id == organization_id && p.space_id == Some(space.id))
                    .ok_or_else(|| laravel::abort(404))?;
                if PagePolicy::view(actor, &parent).await? != Access::allow() {
                    return Err(laravel::abort(403));
                }
            }
            Ok(())
        }
        "attach_label" | "request_approval" => {
            let page = require_target_page(organization_id, config, target_page).await?;
            if PagePolicy::update(actor, &page).await? != Access::allow() {
                return Err(laravel::abort(403));
            }
            if action_type == "attach_label" {
                if let Some(lid) = config.get("label_id").and_then(Value::as_u64).filter(|id| *id > 0) {
                    let exists = PageLabel::query()
                        .filter(PageLabel::id.eq(lid) & PageLabel::organization_id.eq(organization_id))
                        .exists()
                        .await?;
                    if !exists {
                        return Err(laravel::abort(404));
                    }
                }
            }
            Ok(())
        }
        "move_to_archive" => {
            let page = require_target_page(organization_id, config, target_page).await?;
            if PagePolicy::archive(actor, &page).await? != Access::allow() {
                return Err(laravel::abort(403));
            }
            Ok(())
        }
        "send_notification" => {
            if let Some(page) = resolve_optional_target_page(organization_id, config, target_page).await? {
                if PagePolicy::view(actor, &page).await? != Access::allow() {
                    return Err(laravel::abort(403));
                }
            }
            Ok(())
        }
        "sync_project_memory" => {
            let page = require_target_page(organization_id, config, target_page).await?;
            if PagePolicy::view(actor, &page).await? != Access::allow() {
                return Err(laravel::abort(403));
            }
            let project = resolve_target_project_for_memory(organization_id, project_id, config, &page).await?;
            if !actor.can(ProjectPolicy::browse, &project).await?
                || !actor.can(ProjectPolicy::edit_issues, &project).await?
            {
                return Err(laravel::abort(403));
            }
            Ok(())
        }
        _ => Err(laravel::Error::msg("Unsupported docs automation action")),
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_docs_action(
    rule: &AutomationRule,
    actor: &User,
    action_type: &str,
    raw_config: &Value,
    target_page: Option<&Page>,
    trigger_issue: Option<&Issue>,
    trigger_payload: &Value,
    correlation_id: &str,
) -> laravel::Result<Value> {
    let config = raw_config
        .get("config")
        .or_else(|| raw_config.get("params"))
        .unwrap_or(raw_config);
    let custom_ns = build_doc_template_context(target_page, None, trigger_issue, trigger_payload).await;
    let corr = Some(correlation_id.to_owned());

    match action_type {
        "create_doc_from_template" => {
            let template_id = config
                .get("template_id")
                .and_then(Value::as_u64)
                .ok_or_else(|| laravel::Error::msg("Missing template_id"))?;
            let template = PageTemplate::find(template_id)
                .await?
                .ok_or_else(|| laravel::Error::msg("Template not found"))?;
            let space =
                resolve_target_space_for_create(rule.organization_id, rule.project_id, actor, config, target_page)
                    .await?;
            // The template speaks of the project the rule runs in, wherever the page goes.
            let project = match rule.project_id.or(space.project_id) {
                Some(pid) => Project::find(pid)
                    .await?
                    .filter(|p| p.organization_id == rule.organization_id),
                None => None,
            };

            let mut inputs = HashMap::new();
            for source_key in ["variables", "inputs"] {
                if let Some(vars) = config.get(source_key).and_then(Value::as_object) {
                    for (k, v) in vars {
                        if let Some(s) = v.as_str() {
                            inputs.insert(k.clone(), s.to_owned());
                        } else if !v.is_null() {
                            inputs.insert(k.clone(), v.to_string());
                        }
                    }
                }
            }

            let mut full_ns = custom_ns;
            full_ns.insert("space.key".to_owned(), space.key.clone());
            full_ns.insert("space.name".to_owned(), space.name.clone());
            if let Some(ref proj) = project {
                full_ns.insert("project.key".to_owned(), proj.key.clone());
                full_ns.insert("project.name".to_owned(), proj.name.clone());
            }

            let resolver = TemplateVariableResolver::new(actor, Some(&space), project.as_ref(), Some(inputs))
                .with_custom_namespaces(full_ns);
            let title_template = config
                .get("title_template")
                .or_else(|| config.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&template.name);
            let resolved_title = docs::normalize_title(&resolver.resolve_title(title_template));
            let resolved_doc = tiptap::sanitize_doc_for_page(&resolver.resolve_doc(&template.content_json));
            let parent_id = config.get("parent_id").and_then(Value::as_u64).filter(|id| *id > 0);
            if let Some(pid) = parent_id {
                docs::ensure_valid_parent_in_space(rule.organization_id, pid, space.id, None).await?;
            }

            let target_project_id = space.project_id;
            let scope = if target_project_id.is_some() {
                PageScope::Project
            } else {
                PageScope::Workspace
            };
            let content_html = tiptap::to_clean_html("", &resolved_doc, true, &HashMap::new());
            let content_stripped = tiptap::extract_text(&resolved_doc);
            let slug = docs::slugify(&resolved_title);
            let sort_order = docs::next_sibling_rank_in_space(rule.organization_id, space.id, parent_id).await?;
            let label_names = parse_label_names(config);
            let organization_id = rule.organization_id;
            let space_id = space.id;
            let corr_str = correlation_id.to_owned();

            let (created, attached_labels) =
                provenance::with_provenance(ActorType::Automation, corr.clone(), Some(rule.id), async {
                    db::transaction(async |_| {
                        let page = create!(Page {
                            organization_id,
                            space_id: Some(space_id),
                            owned_by_id: actor.id,
                            parent_id,
                            sort_order: &sort_order,
                            title: &resolved_title,
                            slug: &slug,
                            icon_emoji: template.icon_emoji.as_deref(),
                            cover_color: template.cover_color.as_deref(),
                            access: PageAccess::Public,
                            is_global: scope == PageScope::Workspace,
                            scope,
                            content_type: PageContentType::Page,
                            published_at: None::<Timestamp>,
                            content_json: resolved_doc.clone(),
                            content_html: &content_html,
                            content_stripped: Some(content_stripped.as_str()),
                            external_source: None::<&str>,
                            external_id: None::<&str>,
                            last_actor_type: ActorType::Automation,
                            last_correlation_id: Some(corr_str.as_str()),
                            created_by_id: actor.id,
                            updated_by_id: Some(actor.id),
                        })
                        .await?;

                        if let Some(pid) = target_project_id {
                            create!(ProjectPage {
                                organization_id,
                                project_id: pid,
                                page_id: page.id,
                            })
                            .await?;
                        }

                        docs::snapshot(&page, actor.id, PageVersionReason::Auto).await?;
                        docs::sync_page_logs(&page, &resolved_doc, actor.id).await?;
                        let attached = attach_labels_by_name_tx(organization_id, page.id, &label_names).await?;
                        Ok::<_, laravel::Error>((page, attached))
                    })
                    .await
                })
                .await?;

            let depth = laravel::context::get::<u8>("automation.depth").unwrap_or(1);
            let _ = (PageCreated {
                page_id: created.id,
                organization_id: created.organization_id,
                space_id: created.space_id.unwrap_or(space_id),
                project_id: target_project_id,
                title: created.title.clone(),
                slug: created.slug.clone(),
                actor_id: actor.id,
                actor_type: ActorType::Automation,
                correlation_id: corr,
                origin_rule_id: Some(rule.id),
                automation_depth: depth,
            })
            .dispatch()
            .await;
            let _ = (crate::jobs::IndexPageEmbeddingsJob { page_id: created.id })
                .dispatch()
                .await;

            Ok(json!({
                "created_page_id": created.id,
                "created_page_ids": [created.id],
                "space_id": space.id,
                "title": created.title,
                "slug": created.slug,
                "template_id": template.id,
                "attached_labels": attached_labels,
            }))
        }
        "attach_label" => {
            let page = require_target_page(rule.organization_id, config, target_page).await?;
            let label = provenance::with_provenance(ActorType::Automation, corr, Some(rule.id), async {
                db::transaction(async |_| {
                    let label = resolve_or_create_label(rule.organization_id, config).await?;
                    insert_page_label_assignment_idempotent(rule.organization_id, page.id, label.id).await?;
                    Ok(label)
                })
                .await
            })
            .await?;

            Ok(json!({
                "target_page_id": page.id,
                "label_id": label.id,
                "label_name": label.name,
                "attached": true,
            }))
        }
        "move_to_archive" => {
            let page = require_target_page(rule.organization_id, config, target_page).await?;
            let already_archived = page.archived_at.is_some();
            if !already_archived {
                provenance::with_provenance(ActorType::Automation, corr, Some(rule.id), async {
                    docs::set_archived(&page, true).await?;
                    let _ = AuditLogger::record(
                        page.organization_id,
                        Some(actor.id),
                        "automation",
                        "page.archived",
                        Some("page"),
                        Some(page.id),
                        format!("Automation rule '{}' archived page '{}'", rule.name, page.title),
                        json!({
                            "rule_id": rule.id,
                            "page_id": page.id,
                        }),
                        None,
                    )
                    .await;
                    Ok::<_, laravel::Error>(())
                })
                .await?;
            }
            Ok(json!({
                "target_page_id": page.id,
                "archived": true,
                "already_archived": already_archived,
            }))
        }
        "request_approval" => {
            let page = require_target_page(rule.organization_id, config, target_page).await?;
            let reviewer_ids = parse_u64_list(config.get("reviewer_ids"));
            let due_at = config
                .get("due_days")
                .and_then(Value::as_i64)
                .filter(|d| *d > 0)
                .map(|days| {
                    Timestamp::from_second(laravel::now().timestamp().as_second() + days * 86_400)
                        .unwrap_or_else(|_| laravel::now().into())
                });
            let raw_note = config
                .get("note")
                .and_then(Value::as_str)
                .map(|s| render_template_text(s, actor, target_page, trigger_issue, &custom_ns));

            let approval_payload = provenance::with_provenance(ActorType::Automation, corr, Some(rule.id), async {
                page_approvals::store_from_automation(actor, &page, reviewer_ids.clone(), due_at, raw_note).await
            })
            .await?;

            Ok(json!({
                "target_page_id": page.id,
                "reviewer_ids": reviewer_ids,
                "approval": approval_payload.get("approval").cloned().unwrap_or(Value::Null),
            }))
        }
        "send_notification" => {
            let page = resolve_optional_target_page(rule.organization_id, config, target_page).await?;
            let recipient_type = config
                .get("recipient_type")
                .and_then(Value::as_str)
                .unwrap_or("page_owner")
                .trim();

            let mut candidate_ids = Vec::new();
            match recipient_type {
                "page_owner" => {
                    if let Some(ref p) = page {
                        candidate_ids.push(p.owned_by_id);
                    } else {
                        candidate_ids.push(actor.id);
                    }
                }
                "watchers" => {
                    if let Some(ref p) = page {
                        candidate_ids.extend(PageWatcher::effective_watcher_ids(p).await?);
                    }
                }
                "users" => {
                    candidate_ids.extend(parse_u64_list(config.get("user_ids")));
                }
                "actor" => {
                    if let Some(trig_actor) = trigger_payload
                        .get("actor_id")
                        .and_then(Value::as_u64)
                        .filter(|id| *id > 0)
                    {
                        candidate_ids.push(trig_actor);
                    } else {
                        candidate_ids.push(actor.id);
                    }
                }
                _ => {}
            }

            let mut seen = HashSet::new();
            candidate_ids.retain(|id| *id > 0 && seen.insert(*id));

            let raw_title = config
                .get("title_template")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(match &page {
                    Some(_) => "Docs automation: {{page.title}}",
                    None => "Automation notification",
                });
            let raw_body = config
                .get("body_template")
                .or_else(|| config.get("message"))
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(raw_title);

            let rendered_title: String =
                render_template_text(raw_title, actor, page.as_ref(), trigger_issue, &custom_ns)
                    .chars()
                    .take(240)
                    .collect();
            let rendered_body: String = render_template_text(raw_body, actor, page.as_ref(), trigger_issue, &custom_ns)
                .chars()
                .take(2000)
                .collect();
            let target_url = if let Some(ref p) = page {
                let pid = resolve_page_project_id(p).await?;
                p.url_for(pid)
            } else if let Some(issue) = trigger_issue {
                format!("/browse/{}", issue.key)
            } else {
                "/".to_owned()
            };

            let mut notified_ids = Vec::new();
            for uid in candidate_ids {
                let is_member = OrganizationMember::query()
                    .filter(
                        OrganizationMember::organization_id.eq(rule.organization_id)
                            & OrganizationMember::user_id.eq(uid),
                    )
                    .exists()
                    .await?;
                if !is_member {
                    continue;
                }
                let Some(recipient) = User::find(uid).await? else {
                    continue;
                };
                if recipient.suspended_at.is_some() {
                    continue;
                }
                if let Some(ref p) = page {
                    if PagePolicy::view(&recipient, p).await? != Access::allow() {
                        continue;
                    }
                }
                let notif = create!(Notification {
                    organization_id: rule.organization_id,
                    user_id: recipient.id,
                    issue_id: trigger_issue.map(|i| i.id),
                    actor_id: Some(actor.id),
                    event_type: "docs_automation",
                    title: rendered_title.clone(),
                    body: rendered_body.clone(),
                    url: target_url.clone(),
                    created_at: laravel::now(),
                })
                .await?;
                let unread_count = Notification::query()
                    .filter(Notification::user_id.eq(recipient.id) & Notification::read_at.is_null())
                    .count()
                    .await?;
                let _ = broadcast::event(UserNotificationCreated {
                    user_id: recipient.id,
                    notification_id: notif.id,
                    issue_id: trigger_issue.map(|i| i.id),
                    event_type: notif.event_type.clone(),
                    title: notif.title.clone(),
                    body: notif.body.clone(),
                    url: notif.url.clone(),
                    unread_count: unread_count as i64,
                })
                .await;
                notified_ids.push(recipient.id);
            }

            Ok(json!({
                "target_page_id": page.as_ref().map(|p| p.id),
                "notified_user_ids": notified_ids,
                "count": notified_ids.len(),
            }))
        }
        "sync_project_memory" => {
            let page = require_target_page(rule.organization_id, config, target_page).await?;
            let verified_only = config.get("verified_only").and_then(Value::as_bool).unwrap_or(true);
            if verified_only && page.verification_status != PageVerificationStatus::Verified {
                return Ok(json!({
                    "target_page_id": page.id,
                    "skipped": true,
                    "reason": "page_not_verified",
                }));
            }

            let project =
                resolve_target_project_for_memory(rule.organization_id, rule.project_id, config, &page).await?;
            if project.is_archived() {
                return Err(laravel::Error::msg("Target project is archived"));
            }

            let category = config
                .get("category")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| {
                    matches!(
                        *c,
                        "decision"
                            | "architecture"
                            | "conventions"
                            | "runbook"
                            | "domain_facts"
                            | "lessons"
                            | "active_context"
                    )
                })
                .unwrap_or("domain_facts")
                .to_owned();
            let max_chars = config
                .get("max_chars")
                .and_then(Value::as_u64)
                .map(|n| n.clamp(100, 16_000) as usize)
                .unwrap_or(4_000);

            let plain = extract_page_plain_text(&page);
            let formatted = if plain.is_empty() {
                page.title.clone()
            } else {
                format!("{}\n\n{}", page.title, plain)
            };
            let truncated: String = formatted.chars().take(max_chars).collect();
            let source_ref = format!("doc:{}", page.id);
            let default_state = if actor.can(ProjectPolicy::approve_memories, &project).await? {
                "approved"
            } else {
                "pending"
            };

            let (memory, created_new) =
                provenance::with_provenance(ActorType::Automation, corr, Some(rule.id), async {
                    db::transaction(async |_| {
                        let existing = ProjectMemory::first_where(
                            ProjectMemory::project_id.eq(project.id)
                                & ProjectMemory::source_ref.eq(source_ref.as_str()),
                        )
                        .await?;
                        if let Some(mut mem) = existing {
                            let next_version = mem.version + 1;
                            // New text in an approved entry needs the same right as approving it.
                            let new_state = if matches!(mem.state.as_str(), "approved" | "archived") {
                                default_state.to_owned()
                            } else {
                                mem.state.clone()
                            };
                            update!(mem {
                                category: category.clone(),
                                content: truncated.clone(),
                                version: next_version,
                                state: new_state,
                            })
                            .await?;
                            let snapshot = serde_json::to_value(&mem)?;
                            create!(MemoryRevision {
                                project_memory_id: mem.id,
                                actor_id: Some(actor.id),
                                version: mem.version,
                                snapshot: laravel::db::Json(snapshot),
                            })
                            .await?;
                            Ok((mem, false))
                        } else {
                            let mem = create!(ProjectMemory {
                                project_id: project.id,
                                author_id: Some(actor.id),
                                category: category.clone(),
                                content: truncated.clone(),
                                source_ref: source_ref.clone(),
                                confidence: 90,
                                version: 1,
                                state: default_state.to_owned(),
                                pinned: false,
                                expires_at: None,
                            })
                            .await?;
                            let snapshot = serde_json::to_value(&mem)?;
                            create!(MemoryRevision {
                                project_memory_id: mem.id,
                                actor_id: Some(actor.id),
                                version: mem.version,
                                snapshot: laravel::db::Json(snapshot),
                            })
                            .await?;
                            Ok((mem, true))
                        }
                    })
                    .await
                })
                .await?;

            Ok(json!({
                "target_page_id": page.id,
                "project_id": project.id,
                "memory_id": memory.id,
                "source_ref": source_ref,
                "category": memory.category,
                "version": memory.version,
                "state": memory.state,
                "created": created_new,
            }))
        }
        _ => Err(laravel::Error::msg("Unsupported docs automation action")),
    }
}

pub async fn build_doc_template_context(
    page: Option<&Page>,
    space: Option<&PageSpace>,
    issue: Option<&Issue>,
    trigger_payload: &Value,
) -> HashMap<String, String> {
    let mut ns = HashMap::new();

    if let Some(issue) = issue {
        ns.insert("issue.key".to_owned(), issue.key.clone());
        ns.insert("issue.summary".to_owned(), issue.summary.clone());
    }

    if let Some(page) = page {
        ns.insert("page.id".to_owned(), page.id.to_string());
        ns.insert("page.title".to_owned(), page.title.clone());
        ns.insert("page.slug".to_owned(), page.slug.clone());
        let project_id = resolve_page_project_id(page).await.ok().flatten();
        ns.insert("page.url".to_owned(), page.url_for(project_id));
        if let Some(sp) = space {
            ns.insert("space.key".to_owned(), sp.key.clone());
            ns.insert("space.name".to_owned(), sp.name.clone());
        } else if let Some(space_id) = page.space_id {
            if let Ok(Some(sp)) = PageSpace::find(space_id).await {
                ns.insert("space.key".to_owned(), sp.key);
                ns.insert("space.name".to_owned(), sp.name);
            }
        }
    }

    if let Some(obj) = trigger_payload.as_object() {
        for (key, val) in obj {
            let text = match val {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => continue,
            };
            match key.as_str() {
                "sprint_name" => {
                    ns.entry("sprint.name".to_owned()).or_insert(text);
                }
                "sprint_goal" => {
                    ns.entry("sprint.goal".to_owned()).or_insert(text);
                }
                "version_name" => {
                    ns.entry("release.name".to_owned()).or_insert_with(|| text.clone());
                    ns.entry("version.name".to_owned()).or_insert(text);
                }
                "title" => {
                    ns.entry("page.title".to_owned()).or_insert(text);
                }
                "slug" => {
                    ns.entry("page.slug".to_owned()).or_insert(text);
                }
                _ => {}
            }
        }
    }

    ns
}

pub fn render_template_text(
    template: &str,
    actor: &User,
    page: Option<&Page>,
    issue: Option<&Issue>,
    custom_ns: &HashMap<String, String>,
) -> String {
    let mut resolver = TemplateVariableResolver::new(actor, None, None, None).with_custom_namespaces(custom_ns.clone());
    // Also resolve legacy single/double braces for issue/page shorthand safely
    let first_pass = resolver.resolve_text(template);
    let mut out = first_pass;
    if let Some(page) = page {
        out = out.replace("{{page.title}}", &page.title);
        out = out.replace("{{page.slug}}", &page.slug);
    }
    if let Some(issue) = issue {
        out = out.replace("{{issue.key}}", &issue.key);
        out = out.replace("{{issue.summary}}", &issue.summary);
    }
    let _ = &mut resolver;
    out
}

async fn resolve_optional_target_page(
    organization_id: u64,
    config: &Value,
    trigger_page: Option<&Page>,
) -> laravel::Result<Option<Page>> {
    if let Some(target_id) = config
        .get("target_page_id")
        .and_then(Value::as_u64)
        .filter(|id| *id > 0)
    {
        let page = Page::find(target_id)
            .await?
            .filter(|p| !p.is_deleted() && p.organization_id == organization_id);
        return Ok(page);
    }
    Ok(trigger_page
        .filter(|p| !p.is_deleted() && p.organization_id == organization_id)
        .cloned())
}

async fn require_target_page(
    organization_id: u64,
    config: &Value,
    trigger_page: Option<&Page>,
) -> laravel::Result<Page> {
    resolve_optional_target_page(organization_id, config, trigger_page)
        .await?
        .ok_or_else(|| laravel::abort(404))
}

async fn resolve_target_space_for_create(
    organization_id: u64,
    project_id: Option<u64>,
    actor: &User,
    config: &Value,
    trigger_page: Option<&Page>,
) -> laravel::Result<PageSpace> {
    if let Some(space_id) = config.get("space_id").and_then(Value::as_u64).filter(|id| *id > 0) {
        let space = PageSpace::find(space_id)
            .await?
            .filter(|s| s.organization_id == organization_id && s.archived_at.is_none())
            .ok_or_else(|| laravel::abort(404))?;
        return Ok(space);
    }
    if let Some(cfg_pid) = config.get("project_id").and_then(Value::as_u64).filter(|id| *id > 0) {
        let project = Project::find(cfg_pid)
            .await?
            .filter(|p| p.organization_id == organization_id)
            .ok_or_else(|| laravel::abort(404))?;
        return docs_spaces::ensure_project_space(&project, actor.id).await;
    }
    if let Some(page) = trigger_page {
        if let Some(sid) = page.space_id {
            if let Some(space) = PageSpace::find(sid).await? {
                if space.organization_id == organization_id && space.archived_at.is_none() {
                    return Ok(space);
                }
            }
        }
    }
    if let Some(pid) = project_id {
        if let Some(project) = Project::find(pid).await? {
            if project.organization_id == organization_id {
                return docs_spaces::ensure_project_space(&project, actor.id).await;
            }
        }
    }
    docs_spaces::ensure_default_workspace_space(organization_id, actor.id).await
}

async fn resolve_target_project_for_memory(
    organization_id: u64,
    rule_project_id: Option<u64>,
    config: &Value,
    page: &Page,
) -> laravel::Result<Project> {
    let project_id = config
        .get("project_id")
        .and_then(Value::as_u64)
        .filter(|id| *id > 0)
        .or(resolve_page_project_id(page).await?)
        .or(rule_project_id)
        .ok_or_else(|| laravel::abort(404))?;
    Project::find(project_id)
        .await?
        .filter(|p| p.organization_id == organization_id)
        .ok_or_else(|| laravel::abort(404))
}

async fn resolve_or_create_label(organization_id: u64, config: &Value) -> laravel::Result<PageLabel> {
    if let Some(lid) = config.get("label_id").and_then(Value::as_u64).filter(|id| *id > 0) {
        return PageLabel::query()
            .filter(PageLabel::id.eq(lid) & PageLabel::organization_id.eq(organization_id))
            .first()
            .await?
            .ok_or_else(|| laravel::Error::msg("Page label not found"));
    }
    let name = config
        .get("label_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| laravel::Error::msg("Missing label_id or label_name"))?;
    let existing = PageLabel::query()
        .filter(PageLabel::organization_id.eq(organization_id))
        .get()
        .await?;
    if let Some(found) = existing.into_iter().find(|l| l.name.eq_ignore_ascii_case(name)) {
        return Ok(found);
    }
    let truncated: String = name.chars().take(64).collect();
    match create!(PageLabel {
        organization_id,
        name: truncated.as_str(),
        color: "slate",
    })
    .await
    {
        Ok(created) => Ok(created),
        Err(err) => {
            let retry = PageLabel::query()
                .filter(PageLabel::organization_id.eq(organization_id))
                .get()
                .await?;
            retry
                .into_iter()
                .find(|l| l.name.eq_ignore_ascii_case(&truncated))
                .ok_or(err)
        }
    }
}

async fn insert_page_label_assignment_idempotent(
    organization_id: u64,
    page_id: u64,
    label_id: u64,
) -> laravel::Result<()> {
    let oid = organization_id as i64;
    let pid = page_id as i64;
    let lid = label_id as i64;
    let now = laravel::now();
    db::query!(
        "INSERT INTO page_label_assignments (organization_id, page_id, page_label_id, created_at)
         VALUES ({oid}, {pid}, {lid}, {now})
         ON CONFLICT (page_id, page_label_id) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(())
}

fn parse_label_names(config: &Value) -> Vec<String> {
    let Some(arr) = config
        .get("label_names")
        .or_else(|| config.get("labels"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in arr {
        if let Some(name) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            let truncated: String = name.chars().take(64).collect();
            let key = truncated.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(truncated);
            }
        }
    }
    out
}

async fn attach_labels_by_name_tx(
    organization_id: u64,
    page_id: u64,
    label_names: &[String],
) -> laravel::Result<Vec<Value>> {
    if label_names.is_empty() {
        return Ok(Vec::new());
    }
    let mut org_labels = PageLabel::query()
        .filter(PageLabel::organization_id.eq(organization_id))
        .get()
        .await?;
    let mut attached = Vec::with_capacity(label_names.len());
    for name in label_names {
        let label = if let Some(found) = org_labels.iter().find(|l| l.name.eq_ignore_ascii_case(name)).cloned() {
            found
        } else {
            match create!(PageLabel {
                organization_id,
                name: name.as_str(),
                color: "slate",
            })
            .await
            {
                Ok(created) => {
                    org_labels.push(created.clone());
                    created
                }
                Err(err) => {
                    let retry = PageLabel::query()
                        .filter(PageLabel::organization_id.eq(organization_id))
                        .get()
                        .await?;
                    if let Some(found) = retry.into_iter().find(|l| l.name.eq_ignore_ascii_case(name)) {
                        org_labels.push(found.clone());
                        found
                    } else {
                        return Err(err);
                    }
                }
            }
        };
        insert_page_label_assignment_idempotent(organization_id, page_id, label.id).await?;
        attached.push(json!({
            "label_id": label.id,
            "label_name": label.name,
        }));
    }
    Ok(attached)
}

fn parse_u64_list(value: Option<&Value>) -> Vec<u64> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in arr {
        if let Some(id) = item.as_u64().filter(|id| *id > 0) {
            if seen.insert(id) {
                out.push(id);
            }
        }
    }
    out
}

fn parse_space_targets(config: &Value) -> (Vec<u64>, Vec<String>) {
    let mut ids = Vec::new();
    let mut keys = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut seen_keys = HashSet::new();

    if let Some(id) = config.get("space_id").and_then(Value::as_u64).filter(|id| *id > 0) {
        if seen_ids.insert(id) {
            ids.push(id);
        }
    }
    if let Some(key) = config
        .get("space_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let lower = key.to_ascii_lowercase();
        if seen_keys.insert(lower) {
            keys.push(key.to_owned());
        }
    }
    for id in parse_u64_list(config.get("space_ids")) {
        if seen_ids.insert(id) {
            ids.push(id);
        }
    }
    if let Some(arr) = config.get("space_keys").and_then(Value::as_array) {
        for item in arr {
            if let Some(key) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let lower = key.to_ascii_lowercase();
                if seen_keys.insert(lower) {
                    keys.push(key.to_owned());
                }
            }
        }
    }
    if let Some(val) = config.get("value") {
        if let Some(id) = val.as_u64().filter(|id| *id > 0) {
            if seen_ids.insert(id) {
                ids.push(id);
            }
        } else if let Some(key) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            let lower = key.to_ascii_lowercase();
            if seen_keys.insert(lower) {
                keys.push(key.to_owned());
            }
        } else if let Some(arr) = val.as_array() {
            for item in arr {
                if let Some(id) = item.as_u64().filter(|id| *id > 0) {
                    if seen_ids.insert(id) {
                        ids.push(id);
                    }
                } else if let Some(key) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    let lower = key.to_ascii_lowercase();
                    if seen_keys.insert(lower) {
                        keys.push(key.to_owned());
                    }
                }
            }
        }
    }

    (ids, keys)
}

fn strip_cql_order_by(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    let mut i = 0;
    let mut in_quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            in_quote = Some(b);
            i += 1;
            continue;
        }
        let rest = &raw[i..];
        let prev_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_';
        if prev_boundary && rest.len() >= 5 && rest[..5].eq_ignore_ascii_case("ORDER") {
            let after_order = &rest[5..];
            let trimmed = after_order.trim_start();
            if after_order.len() > trimmed.len()
                && trimmed.len() >= 2
                && trimmed[..2].eq_ignore_ascii_case("BY")
                && trimmed
                    .as_bytes()
                    .get(2)
                    .is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_')
            {
                return raw[..i].trim_end();
            }
        }
        i += 1;
    }
    raw
}

fn extract_page_plain_text(page: &Page) -> String {
    if let Some(stripped) = page
        .content_stripped
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return stripped.to_owned();
    }
    let mut parts = Vec::new();
    collect_tiptap_text(&page.content_json, &mut parts);
    parts.join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn collect_tiptap_text(node: &Value, out: &mut Vec<String>) {
    match node {
        Value::Object(map) => {
            if let Some(text) = map.get("text").and_then(Value::as_str) {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    out.push(trimmed.to_owned());
                }
            }
            if let Some(content) = map.get("content") {
                collect_tiptap_text(content, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_tiptap_text(item, out);
            }
        }
        _ => {}
    }
}
