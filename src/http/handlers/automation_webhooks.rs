use laravel::auth::Access;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::listeners::automation_triggers::{dispatch_single_automation_rule, valid_trigger_config};
use crate::models::{AutomationRule, AutomationRulePolicy, Issue, IssuePolicy, User};
use crate::support::provenance::{self, ActorType};
use crate::workflows::automation_run::AUTHENTICATED_WEBHOOK_EVENT;

#[laravel::query]
pub struct WebhookTriggerQuery {
    pub issue_key: Option<String>,
}

pub async fn trigger(
    Params(token): Params<String>,
    Query(query): Query<WebhookTriggerQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let token = token.trim();
    laravel::abort_unless(AutomationRule::is_current_webhook_token(token), 404)?;
    let Some(rule) = AutomationRule::first_where(
        AutomationRule::webhook_token.eq(token)
            & AutomationRule::trigger_type.eq("incoming_webhook")
            & AutomationRule::is_enabled.eq(true),
    )
    .await?
    else {
        return Err(laravel::abort(404));
    };
    laravel::abort_unless(valid_trigger_config(&rule.trigger_type, &rule.trigger_config), 404)?;
    let actor = User::find(rule.actor_user_id).await?.or_abort(404)?;
    laravel::abort_unless(
        actor.suspended_at.is_none() && AutomationRulePolicy::manage(&actor, &rule).await? == Access::allow(),
        404,
    )?;

    let body_payload: Value = match request.content().filter(|bytes| !bytes.is_empty()) {
        Some(bytes) => serde_json::from_slice(bytes).map_err(|_| laravel::abort(400))?,
        None => json!({}),
    };
    laravel::abort_unless(body_payload.is_object(), 400)?;
    laravel::abort_unless(
        body_payload.get("issue_key").is_none_or(Value::is_string)
            && body_payload
                .get("issue_id")
                .is_none_or(|id| id.as_u64().is_some_and(|id| id > 0)),
        400,
    )?;

    let issue_key = query
        .issue_key
        .as_deref()
        .or_else(|| body_payload.get("issue_key").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_uppercase());

    let issue = if let Some(key) = issue_key {
        let mut q = Issue::query().filter(Issue::organization_id.eq(rule.organization_id) & Issue::key.eq(key));
        if let Some(pid) = rule.project_id {
            q = q.filter(Issue::project_id.eq(pid));
        }
        Some(q.first().await?.or_abort(404)?)
    } else if let Some(iid) = body_payload.get("issue_id").and_then(Value::as_u64) {
        let mut q = Issue::query().filter(Issue::organization_id.eq(rule.organization_id) & Issue::id.eq(iid));
        if let Some(pid) = rule.project_id {
            q = q.filter(Issue::project_id.eq(pid));
        }
        Some(q.first().await?.or_abort(404)?)
    } else {
        None
    };

    if let Some(issue) = &issue {
        laravel::abort_unless(IssuePolicy::view(&actor, issue).await? == Access::allow(), 404)?;
    }
    let payload = json!({
        "event": "incoming_webhook",
        "actor_type": ActorType::Automation.as_str(),
        "correlation_id": provenance::generate_correlation_id(),
        "webhook_data": body_payload,
    });
    let run = dispatch_single_automation_rule(
        &rule,
        issue.map(|issue| issue.id),
        AUTHENTICATED_WEBHOOK_EVENT,
        payload,
        0,
    )
    .await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "queued": true,
            "rule_id": rule.id,
            "run_id": run.id,
            "status": run.status,
            "workflow_run_id": run.workflow_run_id,
        })),
    )
        .into_response())
}
