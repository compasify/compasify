use laravel::event::{Event, listener};
use laravel::model::create;
use serde_json::{Value, json};

use crate::events::{IssueCommented, IssueCreated, IssueUpdated, SprintUpdated};
use crate::jobs::deliver_webhook::dispatch_webhooks_for_event;
use crate::models::{AutomationRule, AutomationRuleRun, AutomationRunStatus, Issue, Project};
use crate::workflows::AutomationRunWorkflow;
use crate::workflows::automation_run::MAX_AUTOMATION_DEPTH;

#[listener(queued)]
pub async fn handle_automation_issue_created(event: Event<IssueCreated>) -> laravel::Result<()> {
    let payload = json!({
        "event": "issue_created",
        "issue_id": event.issue_id,
        "issue_key": event.issue_key,
        "summary": event.summary,
        "project_id": event.project_id,
        "actor_id": event.actor_id,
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

    if event.automation_depth == 0 {
        let _ =
            dispatch_webhooks_for_event(event.organization_id, Some(event.project_id), "issue.created", payload).await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_automation_issue_updated(event: Event<IssueUpdated>) -> laravel::Result<()> {
    let payload = json!({
        "event": "issue_updated",
        "issue_id": event.issue_id,
        "issue_key": event.issue_key,
        "project_id": event.project_id,
        "actor_id": event.actor_id,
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

    if event.automation_depth == 0 {
        let _ =
            dispatch_webhooks_for_event(event.organization_id, Some(event.project_id), "issue.updated", payload).await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_automation_issue_commented(event: Event<IssueCommented>) -> laravel::Result<()> {
    let payload = json!({
        "event": "comment_added",
        "issue_id": event.issue_id,
        "comment_id": event.comment_id,
        "issue_key": event.issue_key,
        "project_id": event.project_id,
        "actor_id": event.actor_id,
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

    if event.automation_depth == 0 {
        let _ = dispatch_webhooks_for_event(
            event.organization_id,
            Some(event.project_id),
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
    let trigger_type = match event.action.as_str() {
        "started" => Some("sprint_started"),
        "completed" => Some("sprint_completed"),
        _ => None,
    };
    let payload = json!({
        "event": format!("sprint.{}", event.action),
        "sprint_id": event.sprint_id,
        "project_id": event.project_id,
        "state": event.state,
        "action": event.action,
        "actor_id": event.actor_id,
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

    let _ = dispatch_webhooks_for_event(
        project.organization_id,
        Some(project.id),
        &format!("sprint.{}", event.action),
        payload,
    )
    .await;

    Ok(())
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

        if trigger_type == "issue_transitioned"
            && let Some(req_to_status_id) = rule.trigger_config.get("to_status_id").and_then(Value::as_u64)
            && Some(req_to_status_id) != to_status_id
        {
            continue;
        }

        if trigger_type == "field_value_changed"
            && let Some(watched_fields) = rule.trigger_config.get("fields").and_then(Value::as_array)
            && !watched_fields.is_empty()
        {
            let changed = trigger_payload
                .get("updated_fields")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let any_match = watched_fields.iter().any(|wf| {
                wf.as_str()
                    .is_some_and(|w| changed.iter().any(|c| c.as_str() == Some(w)))
            });
            if !any_match {
                continue;
            }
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

pub async fn dispatch_single_automation_rule(
    rule: &AutomationRule,
    trigger_issue_id: Option<u64>,
    trigger_event: &str,
    trigger_payload: Value,
    automation_depth: u8,
) -> laravel::Result<AutomationRuleRun> {
    let now = laravel::now();
    if automation_depth >= MAX_AUTOMATION_DEPTH {
        return create!(AutomationRuleRun {
            automation_rule_id: rule.id,
            trigger_issue_id,
            workflow_run_id: None,
            status: AutomationRunStatus::SkippedCycleGuard,
            duration_ms: Some(0),
            attempts: 1,
            steps_log: json!([{
                "step": "cycle_guard",
                "status": "skipped_cycle_guard",
                "detail": format!("Stopped at automation_depth {} (max {})", automation_depth, MAX_AUTOMATION_DEPTH),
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
        workflow_run_id: None,
        status: AutomationRunStatus::Queued,
        steps_log: json!([]),
        started_at: &now,
    })
    .await?;

    let rule_id = rule.id;
    let run_record_id = run_rec.id;
    let org_id_str = rule.organization_id.to_string();
    let rule_id_str = rule.id.to_string();
    let event_owned = trigger_event.to_owned();
    Box::pin(async move {
        AutomationRunWorkflow {
            rule_id,
            run_record_id,
            trigger_issue_id,
            trigger_event: event_owned,
            trigger_payload,
            automation_depth,
        }
        .start()
        .attribute("organization_id", org_id_str)
        .attribute("rule_id", rule_id_str)
        .await
    })
    .await?;

    Ok(AutomationRuleRun::find(run_rec.id).await?.unwrap_or(run_rec))
}
