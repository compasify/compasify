use laravel::prelude::*;
use serde_json::{Value, json};

use crate::listeners::automation_triggers::dispatch_single_automation_rule;
use crate::models::{AutomationRule, Issue};

#[laravel::query]
pub struct WebhookTriggerQuery {
    pub issue_key: Option<String>,
}

pub async fn trigger(
    Params(token): Params<String>,
    Query(query): Query<WebhookTriggerQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(rule) = AutomationRule::first_where(
        AutomationRule::webhook_token.eq(token.trim())
            & AutomationRule::trigger_type.eq("incoming_webhook")
            & AutomationRule::is_enabled.eq(true),
    )
    .await?
    else {
        return Err(laravel::abort(404));
    };

    let body_payload: Value = request
        .content()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .unwrap_or_else(|| json!({}));

    let issue_key = query
        .issue_key
        .as_deref()
        .or_else(|| body_payload.get("issue_key").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_uppercase());

    let issue_id = if let Some(key) = issue_key {
        let mut q = Issue::query().filter(Issue::organization_id.eq(rule.organization_id) & Issue::key.eq(key));
        if let Some(pid) = rule.project_id {
            q = q.filter(Issue::project_id.eq(pid));
        }
        q.first().await?.map(|i| i.id)
    } else if let Some(iid) = body_payload.get("issue_id").and_then(Value::as_u64) {
        let mut q = Issue::query().filter(Issue::organization_id.eq(rule.organization_id) & Issue::id.eq(iid));
        if let Some(pid) = rule.project_id {
            q = q.filter(Issue::project_id.eq(pid));
        }
        q.first().await?.map(|i| i.id)
    } else {
        None
    };

    let run = dispatch_single_automation_rule(&rule, issue_id, "incoming_webhook", body_payload, 0).await?;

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
