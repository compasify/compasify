use laravel::auth::Access;
use laravel::event::{Event, listener};
use laravel::model::create;
use serde_json::{Value, json};

use crate::events::board_events::ReleasePublished;
use crate::events::{
    IssueCommented, IssueCreated, IssueUpdated, PageApprovalRequested, PageApproved, PageCommented, PageCreated,
    PagePublished, PageStaleDetected, PageUpdated, PageVerifiedExpired, SprintUpdated,
};
use crate::jobs::deliver_webhook::{DeliverWebhook, dispatch_webhooks_for_event, dispatch_webhooks_for_issue_event};
use crate::models::{
    AutomationRule, AutomationRuleRun, AutomationRunStatus, Issue, Page, PagePolicy, Project, Sprint, User, Webhook,
};
use crate::services::docs_automation::resolve_page_project_id;
use crate::support::provenance::{self, ActorType};
use crate::workflows::AutomationRunWorkflow;
use crate::workflows::automation_run::MAX_AUTOMATION_DEPTH;

const MAX_AGENT_AUTOMATION_DEPTH: u8 = 1;

fn should_dispatch_outbound_webhook(automation_depth: u8, actor_type: ActorType) -> bool {
    automation_depth == 0 && !matches!(actor_type, ActorType::Automation | ActorType::Sync)
}

#[listener(queued)]
pub async fn handle_automation_issue_created(event: Event<IssueCreated>) -> laravel::Result<()> {
    let actor_type = provenance::current_actor_type();
    let correlation_id = provenance::current_correlation_id().unwrap_or_else(provenance::generate_correlation_id);
    let payload = json!({
        "event": "issue_created",
        "issue_id": event.issue_id,
        "issue_key": event.issue_key,
        "summary": event.summary,
        "project_id": event.project_id,
        "actor_id": event.actor_id,
        "actor_type": actor_type.as_str(),
        "correlation_id": &correlation_id,
    });

    trigger_matching_rules(
        event.organization_id,
        Some(event.project_id),
        "issue_created",
        Some(event.issue_id),
        payload.clone(),
        event.automation_depth,
        None,
    )
    .await?;

    if should_dispatch_outbound_webhook(event.automation_depth, actor_type) {
        let _ = dispatch_webhooks_for_issue_event(
            event.organization_id,
            event.project_id,
            event.issue_id,
            "issue.created",
            payload,
        )
        .await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_automation_issue_updated(event: Event<IssueUpdated>) -> laravel::Result<()> {
    let actor_type = provenance::current_actor_type();
    let correlation_id = provenance::current_correlation_id().unwrap_or_else(provenance::generate_correlation_id);
    let payload = json!({
        "event": "issue_updated",
        "issue_id": event.issue_id,
        "issue_key": event.issue_key,
        "project_id": event.project_id,
        "actor_id": event.actor_id,
        "actor_type": actor_type.as_str(),
        "correlation_id": &correlation_id,
        "updated_fields": event.updated_fields,
    });

    if event.updated_fields.iter().any(|f| f == "status_id") {
        let current_status_id = Issue::find(event.issue_id).await?.map(|i| i.status_id);
        trigger_matching_rules(
            event.organization_id,
            Some(event.project_id),
            "issue_transitioned",
            Some(event.issue_id),
            json!({
                "event": "issue_transitioned",
                "issue_id": event.issue_id,
                "issue_key": event.issue_key,
                "project_id": event.project_id,
                "actor_id": event.actor_id,
                "actor_type": actor_type.as_str(),
                "correlation_id": &correlation_id,
                "to_status_id": current_status_id,
                "updated_fields": event.updated_fields,
            }),
            event.automation_depth,
            current_status_id,
        )
        .await?;
    }

    if !event.updated_fields.is_empty() {
        trigger_matching_rules(
            event.organization_id,
            Some(event.project_id),
            "field_value_changed",
            Some(event.issue_id),
            payload.clone(),
            event.automation_depth,
            None,
        )
        .await?;
    }

    if should_dispatch_outbound_webhook(event.automation_depth, actor_type) {
        let _ = dispatch_webhooks_for_issue_event(
            event.organization_id,
            event.project_id,
            event.issue_id,
            "issue.updated",
            payload,
        )
        .await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_automation_issue_commented(event: Event<IssueCommented>) -> laravel::Result<()> {
    let actor_type = provenance::current_actor_type();
    let correlation_id = provenance::current_correlation_id().unwrap_or_else(provenance::generate_correlation_id);
    let payload = json!({
        "event": "comment_added",
        "issue_id": event.issue_id,
        "comment_id": event.comment_id,
        "issue_key": event.issue_key,
        "project_id": event.project_id,
        "actor_id": event.actor_id,
        "actor_type": actor_type.as_str(),
        "correlation_id": &correlation_id,
        "excerpt": event.excerpt,
    });

    trigger_matching_rules(
        event.organization_id,
        Some(event.project_id),
        "comment_added",
        Some(event.issue_id),
        payload.clone(),
        event.automation_depth,
        None,
    )
    .await?;

    if should_dispatch_outbound_webhook(event.automation_depth, actor_type) {
        let _ = dispatch_webhooks_for_issue_event(
            event.organization_id,
            event.project_id,
            event.issue_id,
            "issue.commented",
            payload,
        )
        .await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_automation_sprint_updated(event: Event<SprintUpdated>) -> laravel::Result<()> {
    let Some(project) = Project::find(event.project_id).await? else {
        return Ok(());
    };
    let actor_type = provenance::current_actor_type();
    let correlation_id = provenance::current_correlation_id().unwrap_or_else(provenance::generate_correlation_id);
    let trigger_type = match event.action.as_str() {
        "started" => Some("sprint_started"),
        "completed" => Some("sprint_completed"),
        _ => None,
    };
    let sprint = Sprint::find(event.sprint_id).await?;
    let payload = json!({
        "event": format!("sprint.{}", event.action),
        "sprint_id": event.sprint_id,
        "sprint_name": sprint.as_ref().map(|s| s.name.as_str()).unwrap_or(""),
        "sprint_goal": sprint.as_ref().and_then(|s| s.goal.as_deref()).unwrap_or(""),
        "project_id": event.project_id,
        "state": event.state,
        "action": event.action,
        "actor_id": event.actor_id,
        "actor_type": actor_type.as_str(),
        "correlation_id": &correlation_id,
    });

    if let Some(tt) = trigger_type {
        let first_issue_id = Issue::query()
            .filter(Issue::project_id.eq(event.project_id) & Issue::sprint_id.eq(event.sprint_id))
            .order_by(Issue::id.asc())
            .first()
            .await?
            .map(|i| i.id);

        trigger_matching_rules(
            project.organization_id,
            Some(project.id),
            tt,
            first_issue_id,
            payload.clone(),
            0,
            None,
        )
        .await?;
    }

    if should_dispatch_outbound_webhook(0, actor_type) {
        let _ = dispatch_webhooks_for_event(
            project.organization_id,
            Some(project.id),
            &format!("sprint.{}", event.action),
            payload,
        )
        .await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_automation_release_published(event: Event<ReleasePublished>) -> laravel::Result<()> {
    let correlation_id = event
        .correlation_id
        .clone()
        .or_else(provenance::current_correlation_id)
        .unwrap_or_else(provenance::generate_correlation_id);
    let payload = json!({
        "event": "release.published",
        "version_id": event.version_id,
        "version_name": event.version_name,
        "project_id": event.project_id,
        "actor_id": event.actor_id,
        "actor_type": event.actor_type.as_str(),
        "correlation_id": &correlation_id,
    });

    trigger_matching_rules(
        event.organization_id,
        Some(event.project_id),
        "release.published",
        None,
        payload.clone(),
        event.automation_depth,
        None,
    )
    .await?;

    if should_dispatch_outbound_webhook(event.automation_depth, event.actor_type) {
        let _ = dispatch_webhooks_for_event(
            event.organization_id,
            Some(event.project_id),
            "release.published",
            payload,
        )
        .await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_automation_page_created(event: Event<PageCreated>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.created",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({}),
    )
    .await
}

#[listener(queued)]
pub async fn handle_automation_page_updated(event: Event<PageUpdated>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.updated",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({
            "updated_fields": event.updated_fields,
        }),
    )
    .await
}

#[listener(queued)]
pub async fn handle_automation_page_published(event: Event<PagePublished>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.published",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({
            "version_number": event.version_number,
        }),
    )
    .await
}

#[listener(queued)]
pub async fn handle_automation_page_commented(event: Event<PageCommented>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.commented",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({
            "comment_id": event.comment_id,
        }),
    )
    .await
}

#[listener(queued)]
pub async fn handle_automation_page_approval_requested(event: Event<PageApprovalRequested>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.approval_requested",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({
            "approval_id": event.approval_id,
            "reviewer_ids": event.reviewer_ids,
        }),
    )
    .await
}

#[listener(queued)]
pub async fn handle_automation_page_approved(event: Event<PageApproved>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.approved",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({
            "approval_id": event.approval_id,
        }),
    )
    .await
}

#[listener(queued)]
pub async fn handle_automation_page_verified_expired(event: Event<PageVerifiedExpired>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.verified_expired",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({}),
    )
    .await
}

#[listener(queued)]
pub async fn handle_automation_page_stale_detected(event: Event<PageStaleDetected>) -> laravel::Result<()> {
    handle_docs_page_event(
        event.page_id,
        event.organization_id,
        event.space_id,
        event.project_id,
        "page.stale",
        &event.title,
        &event.slug,
        event.actor_id,
        event.actor_type,
        event.correlation_id.as_deref(),
        event.origin_rule_id,
        event.automation_depth,
        json!({
            "days_since_updated": event.days_since_updated,
            "rule_id": event.rule_id,
        }),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn handle_docs_page_event(
    page_id: u64,
    organization_id: u64,
    space_id: u64,
    project_id: Option<u64>,
    trigger_type: &str,
    title: &str,
    slug: &str,
    actor_id: u64,
    actor_type: ActorType,
    correlation_id: Option<&str>,
    origin_rule_id: Option<u64>,
    automation_depth: u8,
    extra: Value,
) -> laravel::Result<()> {
    let corr = correlation_id
        .and_then(provenance::sanitize_correlation_id)
        .or_else(provenance::current_correlation_id)
        .unwrap_or_else(provenance::generate_correlation_id);

    let mut payload = json!({
        "event": trigger_type,
        "page_id": page_id,
        "organization_id": organization_id,
        "space_id": (space_id > 0).then_some(space_id),
        "project_id": project_id,
        "title": title,
        "slug": slug,
        "actor_id": actor_id,
        "actor_type": actor_type.as_str(),
        "correlation_id": &corr,
        "origin_rule_id": origin_rule_id,
    });
    if let (Some(target_map), Some(extra_map)) = (payload.as_object_mut(), extra.as_object()) {
        for (k, v) in extra_map {
            target_map.insert(k.clone(), v.clone());
        }
    }

    let resolved_project_id = match project_id {
        Some(pid) => Some(pid),
        None => match Page::find(page_id).await? {
            Some(ref page) => resolve_page_project_id(page).await.ok().flatten(),
            None => None,
        },
    };

    trigger_matching_rules(
        organization_id,
        resolved_project_id,
        trigger_type,
        None,
        payload.clone(),
        automation_depth,
        None,
    )
    .await?;

    if should_dispatch_outbound_webhook(automation_depth, actor_type) {
        if let Some(page) = Page::find(page_id).await? {
            let _ = dispatch_docs_outbound_webhook_for_page(
                &page,
                trigger_type,
                actor_id,
                actor_type,
                Some(&corr),
                automation_depth,
                extra,
            )
            .await;
        }
    }

    Ok(())
}

pub async fn dispatch_docs_outbound_webhook_for_page(
    page: &Page,
    event_name: &str,
    actor_id: u64,
    actor_type: ActorType,
    correlation_id: Option<&str>,
    automation_depth: u8,
    extra: Value,
) -> laravel::Result<usize> {
    if !should_dispatch_outbound_webhook(automation_depth, actor_type) || page.is_deleted() {
        return Ok(0);
    }

    let project_id = resolve_page_project_id(page).await.ok().flatten();
    let corr = correlation_id
        .and_then(provenance::sanitize_correlation_id)
        .unwrap_or_else(provenance::generate_correlation_id);

    let payload = json!({
        "event": event_name,
        "organization_id": page.organization_id,
        "project_id": project_id,
        "space_id": page.space_id,
        "page_id": page.id,
        "title": page.title,
        "slug": page.slug,
        "url": page.url_for(project_id),
        "access": page.access.as_str(),
        "verification_status": page.verification_status.as_str(),
        "approval_status": page.approval_status.as_str(),
        "actor_id": actor_id,
        "actor_type": actor_type.as_str(),
        "correlation_id": corr,
        "occurred_at": laravel::now().to_string(),
        "meta": extra,
    });

    // Always verify each webhook creator can view the page (even if page.access is Public,
    // an ancestor page or space may be restricted) before delivering non-secret metadata.
    let hooks = Webhook::query()
        .filter(Webhook::organization_id.eq(page.organization_id) & Webhook::is_active.eq(true))
        .order_by(Webhook::id.asc())
        .get()
        .await?;

    let normalized_event = event_name.replace('_', ".").to_ascii_lowercase();
    let mut dispatched = 0_usize;
    for hook in hooks {
        if let Some(hp_id) = hook.project_id
            && Some(hp_id) != project_id
        {
            continue;
        }
        let subscribed = hook.events.as_array().is_some_and(|arr| {
            arr.iter().any(|v| {
                v.as_str().is_some_and(|s| {
                    let norm_sub = s.replace('_', ".").to_ascii_lowercase();
                    s == "*" || norm_sub == normalized_event
                })
            })
        });
        if !subscribed {
            continue;
        }
        let Some(creator) = User::find(hook.created_by).await? else {
            continue;
        };
        if PagePolicy::view(&creator, page).await? != Access::allow() {
            continue;
        }

        let delivery_uuid = format!("del-{}-{}", hook.id, laravel::now().timestamp().as_millisecond());
        let envelope = json!({
            "event": event_name,
            "delivery_id": delivery_uuid,
            "timestamp": laravel::now().to_string(),
            "data": payload,
        });
        DeliverWebhook {
            webhook_id: hook.id,
            event_name: event_name.to_owned(),
            payload: envelope,
            delivery_uuid,
        }
        .dispatch()
        .await?;
        dispatched += 1;
    }

    Ok(dispatched)
}

pub async fn trigger_matching_rules(
    organization_id: u64,
    project_id: Option<u64>,
    trigger_type: &str,
    trigger_issue_id: Option<u64>,
    trigger_payload: Value,
    automation_depth: u8,
    to_status_id: Option<u64>,
) -> laravel::Result<usize> {
    let rules = AutomationRule::query()
        .filter(
            AutomationRule::organization_id.eq(organization_id)
                & AutomationRule::trigger_type.eq(trigger_type)
                & AutomationRule::is_enabled.eq(true),
        )
        .order_by(AutomationRule::id.asc())
        .get()
        .await?;

    let mut started = 0_usize;
    for rule in rules {
        if let Some(rule_pid) = rule.project_id
            && Some(rule_pid) != project_id
        {
            continue;
        }
        if trigger_type == "page.stale"
            && let Some(target_rule_id) = trigger_payload.get("rule_id").and_then(Value::as_u64)
            && rule.id != target_rule_id
        {
            continue;
        }

        if !matches_trigger_config(trigger_type, &rule.trigger_config, &trigger_payload, to_status_id) {
            continue;
        }

        dispatch_single_automation_rule(
            &rule,
            trigger_issue_id,
            trigger_type,
            trigger_payload.clone(),
            automation_depth,
        )
        .await?;
        started += 1;
    }

    Ok(started)
}

pub(crate) fn matches_trigger_config(
    trigger_type: &str,
    config: &Value,
    payload: &Value,
    to_status_id: Option<u64>,
) -> bool {
    if !valid_trigger_config(trigger_type, config) {
        return false;
    }
    match trigger_type {
        "issue_transitioned" => config
            .get("to_status_id")
            .and_then(Value::as_u64)
            .is_none_or(|status_id| Some(status_id) == to_status_id),
        "field_value_changed" => config.get("fields").and_then(Value::as_array).is_none_or(|watched| {
            watched.is_empty()
                || payload
                    .get("updated_fields")
                    .and_then(Value::as_array)
                    .is_some_and(|changed| {
                        watched
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|field| changed.iter().any(|value| value.as_str() == Some(field)))
                    })
        }),
        "page.created"
        | "page.updated"
        | "page.published"
        | "page.commented"
        | "page.approval_requested"
        | "page.approved"
        | "page.verified_expired" => config
            .get("space_id")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
            .is_none_or(|space_id| payload.get("space_id").and_then(Value::as_u64) == Some(space_id)),
        "page.stale" => {
            let space_ok = config
                .get("space_id")
                .and_then(Value::as_u64)
                .filter(|id| *id > 0)
                .is_none_or(|space_id| payload.get("space_id").and_then(Value::as_u64) == Some(space_id));
            let days_ok = config.get("days").and_then(Value::as_i64).is_none_or(|threshold| {
                payload
                    .get("days_since_updated")
                    .and_then(Value::as_i64)
                    .is_none_or(|actual| actual >= threshold)
            });
            space_ok && days_ok
        }
        _ => true,
    }
}

pub fn valid_trigger_config(trigger_type: &str, config: &Value) -> bool {
    const MAX_DEPTH: usize = 6;
    const MAX_VALUES: usize = 256;
    const MAX_TEXT_BYTES: usize = 16 * 1024;
    const MAX_WATCHED_FIELDS: usize = 64;
    const MAX_FIELD_BYTES: usize = 128;
    const MAX_CQL_BYTES: usize = 4096;
    const CURSOR: &str = "round_robin_cursor";

    let cursor = config.get(CURSOR);
    if cursor.is_some_and(|value| !value.is_u64()) {
        return false;
    }
    let cursor_values = usize::from(cursor.is_some());

    if !config.is_object()
        || !AutomationRule::within_json_budget(
            config,
            MAX_DEPTH,
            MAX_VALUES + cursor_values,
            MAX_TEXT_BYTES + CURSOR.len() * cursor_values,
        )
        || ["allow_sync_actor", "allow_agent_actor"]
            .iter()
            .any(|key| config.get(key).is_some_and(|value| !value.is_boolean()))
    {
        return false;
    }
    match trigger_type {
        "issue_transitioned" => {
            config
                .get("to_status_id")
                .is_none_or(|value| value.as_u64().is_some_and(|id| id > 0))
                && config.get("to_status_slug").is_none()
        }
        "field_value_changed" => config.get("fields").is_none_or(|value| {
            value.as_array().is_some_and(|fields| {
                fields.len() <= MAX_WATCHED_FIELDS
                    && fields.iter().all(|field| {
                        field
                            .as_str()
                            .is_some_and(|name| name.len() <= MAX_FIELD_BYTES && !name.trim().is_empty())
                    })
            })
        }),
        "scheduled" => {
            config
                .get("cron")
                .is_none_or(|value| value.as_str().is_some_and(|cron| cron.len() <= 128))
                && config
                    .get("cql")
                    .is_none_or(|value| value.as_str().is_some_and(|cql| cql.len() <= MAX_CQL_BYTES))
        }
        "issue_created" | "comment_added" | "sprint_started" | "sprint_completed" | "incoming_webhook" => true,
        "manual_button" => {
            config.get("button_label").is_none_or(|value| {
                value
                    .as_str()
                    .is_some_and(|label| !label.trim().is_empty() && label.len() <= 80)
            }) && config
                .get("placement")
                .is_none_or(|value| matches!(value.as_str(), Some("issue_card" | "board" | "both")))
                && config
                    .get("cql_condition")
                    .is_none_or(|value| value.as_str().is_some_and(|j| j.len() <= MAX_CQL_BYTES))
        }
        "page.created"
        | "page.updated"
        | "page.published"
        | "page.commented"
        | "page.approval_requested"
        | "page.approved"
        | "page.verified_expired" => config
            .get("space_id")
            .is_none_or(|value| value.as_u64().is_some_and(|id| id > 0)),
        "page.stale" => {
            config
                .get("space_id")
                .is_none_or(|value| value.as_u64().is_some_and(|id| id > 0))
                && config
                    .get("days")
                    .is_none_or(|value| value.as_i64().is_some_and(|d| (1..=3650).contains(&d)))
                && config
                    .get("cooldown_days")
                    .is_none_or(|value| value.as_i64().is_some_and(|d| (1..=365).contains(&d)))
        }
        "release.published" => true,
        _ => false,
    }
}

async fn anti_loop_reason(
    rule: &AutomationRule,
    actor_type: ActorType,
    correlation_id: &str,
    origin_rule_id: Option<u64>,
    automation_depth: u8,
) -> laravel::Result<Option<String>> {
    if automation_depth >= MAX_AUTOMATION_DEPTH {
        return Ok(Some(format!(
            "Stopped at automation_depth {} (max {})",
            automation_depth, MAX_AUTOMATION_DEPTH
        )));
    }

    if actor_type == ActorType::Sync
        && rule.trigger_config.get("allow_sync_actor").and_then(Value::as_bool) != Some(true)
    {
        return Ok(Some(
            "Anti-loop guard: sync actor events do not trigger automation rules unless allow_sync_actor is enabled"
                .to_owned(),
        ));
    }

    if actor_type == ActorType::Agent {
        if rule.trigger_config.get("allow_agent_actor").and_then(Value::as_bool) == Some(false) {
            return Ok(Some(
                "Anti-loop guard: agent actor is excluded by rule configuration".to_owned(),
            ));
        }
        if automation_depth >= MAX_AGENT_AUTOMATION_DEPTH {
            return Ok(Some(format!(
                "Anti-loop guard: agent actor chain stopped at automation_depth {} (max {})",
                automation_depth, MAX_AGENT_AUTOMATION_DEPTH
            )));
        }
    }

    if matches!(
        rule.trigger_type.as_str(),
        "page.created" | "page.updated" | "page.published" | "page.stale" | "page.approval_requested"
    ) && actor_type == ActorType::Automation
    {
        return Ok(Some(format!(
            "Anti-loop guard: automation actor events do not re-trigger Docs rule #{} ({})",
            rule.id, rule.trigger_type
        )));
    }

    if actor_type == ActorType::Automation && origin_rule_id == Some(rule.id) {
        return Ok(Some(format!(
            "Anti-loop guard: rule #{} cannot re-trigger itself via automation actor",
            rule.id
        )));
    }

    if actor_type != ActorType::Human || automation_depth > 0 {
        let already_ran = AutomationRuleRun::query()
            .filter(
                AutomationRuleRun::automation_rule_id.eq(rule.id)
                    & AutomationRuleRun::correlation_id.eq(correlation_id)
                    & AutomationRuleRun::status.ne(AutomationRunStatus::SkippedCycleGuard),
            )
            .exists()
            .await?;
        if already_ran {
            return Ok(Some(format!(
                "Anti-loop guard: rule #{} already executed for correlation_id '{}'",
                rule.id, correlation_id
            )));
        }
    }

    Ok(None)
}

pub async fn dispatch_single_automation_rule(
    rule: &AutomationRule,
    trigger_issue_id: Option<u64>,
    trigger_event: &str,
    trigger_payload: Value,
    automation_depth: u8,
) -> laravel::Result<AutomationRuleRun> {
    let now = laravel::now();
    let actor_type = trigger_payload
        .get("actor_type")
        .and_then(Value::as_str)
        .and_then(ActorType::parse)
        .unwrap_or_else(provenance::current_actor_type);
    let correlation_id = trigger_payload
        .get("correlation_id")
        .and_then(Value::as_str)
        .and_then(provenance::sanitize_correlation_id)
        .or_else(provenance::current_correlation_id)
        .unwrap_or_else(provenance::generate_correlation_id);
    let origin_rule_id = trigger_payload
        .get("origin_rule_id")
        .and_then(Value::as_u64)
        .or_else(provenance::current_origin_rule_id);
    let trigger_page_id = trigger_payload
        .get("page_id")
        .and_then(Value::as_u64)
        .filter(|id| *id > 0);

    if let Some(detail) = anti_loop_reason(rule, actor_type, &correlation_id, origin_rule_id, automation_depth).await? {
        return create!(AutomationRuleRun {
            automation_rule_id: rule.id,
            trigger_issue_id,
            trigger_page_id,
            workflow_run_id: None,
            status: AutomationRunStatus::SkippedCycleGuard,
            actor_type,
            correlation_id: Some(correlation_id.as_str()),
            duration_ms: Some(0),
            attempts: 1,
            steps_log: json!([{
                "step": "cycle_guard",
                "trigger_issue_id": trigger_issue_id,
                "trigger_page_id": trigger_page_id,
                "status": "skipped_cycle_guard",
                "actor_type": actor_type.as_str(),
                "correlation_id": &correlation_id,
                "detail": detail,
            }]),
            error_message: None,
            started_at: &now,
            finished_at: Some(now),
        })
        .await;
    }

    let run_rec = create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id,
        trigger_page_id,
        workflow_run_id: None,
        status: AutomationRunStatus::Queued,
        actor_type,
        correlation_id: Some(correlation_id.as_str()),
        steps_log: json!([]),
        started_at: &now,
    })
    .await?;

    let rule_id = rule.id;
    let run_record_id = run_rec.id;
    let org_id_str = rule.organization_id.to_string();
    let rule_id_str = rule.id.to_string();
    let event_owned = trigger_event.to_owned();
    let actor_type_str = actor_type.as_str().to_owned();
    let corr_owned = correlation_id.clone();
    Box::pin(async move {
        AutomationRunWorkflow {
            rule_id,
            run_record_id,
            trigger_issue_id,
            trigger_event: event_owned,
            trigger_payload,
            automation_depth,
            actor_type: actor_type_str,
            correlation_id: corr_owned,
        }
        .start()
        .attribute("organization_id", org_id_str)
        .attribute("rule_id", rule_id_str)
        .await
    })
    .await?;

    Ok(AutomationRuleRun::find(run_rec.id).await?.unwrap_or(run_rec))
}
