use hmac::{Hmac, KeyInit, Mac};
use laravel::auth::Access;
use laravel::http::client;
use laravel::model::create;
use laravel::prelude::*;
use laravel::queue::{Attempt, Queueable, job};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::models::{Issue, IssuePolicy, User, Webhook, WebhookDelivery};
use crate::services::url_safety::validate_outbound_url_for_delivery;

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Debug, Queueable)]
pub struct DeliverWebhook {
    pub webhook_id: u64,
    pub event_name: String,
    pub payload: Value,
    pub delivery_uuid: String,
}

#[job(tries = 3, backoff = [10.seconds(), 30.seconds()], timeout = 30.seconds())]
impl DeliverWebhook {
    pub async fn handle(self, attempt: &Attempt) -> laravel::Result<()> {
        let Some(webhook) = Webhook::find(self.webhook_id).await? else {
            return Ok(());
        };
        if !webhook.is_active {
            return Ok(());
        }

        if let Err(msg) = validate_outbound_url_for_delivery(&webhook.url).await {
            let _ = create!(WebhookDelivery {
                webhook_id: webhook.id,
                event_name: &self.event_name,
                payload: self.payload.clone(),
                response_status: None,
                response_body: None,
                attempt: attempt.number() as i32,
                delivered_at: laravel::now(),
                error_message: Some(msg),
            })
            .await;
            return Ok(());
        }

        let body_bytes = serde_json::to_vec(&self.payload).unwrap_or_default();
        let signature = sign_webhook_payload(&webhook.secret, &body_bytes);

        let response = client::post(&webhook.url)
            .header("Content-Type", "application/json")
            .header("X-Compasify-Event", &self.event_name)
            .header("X-Compasify-Delivery", &self.delivery_uuid)
            .header("X-Compasify-Signature", &signature)
            .body(body_bytes, "application/json")
            .timeout(10.seconds())
            .await;

        let attempt_num = attempt.number() as i32;
        match response {
            Ok(resp) => {
                let status = resp.status().as_u16() as i32;
                let text: String = resp.text().chars().take(1000).collect();
                let ok = resp.successful();
                create!(WebhookDelivery {
                    webhook_id: webhook.id,
                    event_name: &self.event_name,
                    payload: self.payload.clone(),
                    response_status: Some(status),
                    response_body: Some(text.clone()),
                    attempt: attempt_num,
                    delivered_at: laravel::now(),
                    error_message: if ok {
                        None
                    } else {
                        Some(format!("Webhook endpoint returned HTTP {status}"))
                    },
                })
                .await?;
                if !ok {
                    return Err(laravel::Error::msg(format!("Webhook returned HTTP {status}")));
                }
                Ok(())
            }
            Err(err) => {
                let err_msg = err.to_string();
                let _ = create!(WebhookDelivery {
                    webhook_id: webhook.id,
                    event_name: &self.event_name,
                    payload: self.payload.clone(),
                    response_status: None,
                    response_body: None,
                    attempt: attempt_num,
                    delivered_at: laravel::now(),
                    error_message: Some(err_msg.clone()),
                })
                .await;
                Err(laravel::Error::msg(err_msg))
            }
        }
    }
}

pub fn sign_webhook_payload(secret: &str, body: &[u8]) -> String {
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return String::new();
    };
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

/// Sends an event about one issue. When the issue has a security level, only webhooks whose creator may
/// view it receive the event.
pub async fn dispatch_webhooks_for_issue_event(
    organization_id: u64,
    project_id: u64,
    issue_id: u64,
    event_name: &str,
    payload: Value,
) -> laravel::Result<usize> {
    let Some(issue) = Issue::find(issue_id).await? else {
        return Ok(0);
    };
    let restricted = issue.security_level_id.is_some().then_some(&issue);
    dispatch_webhooks(organization_id, Some(project_id), restricted, event_name, payload).await
}

pub async fn dispatch_webhooks_for_event(
    organization_id: u64,
    project_id: Option<u64>,
    event_name: &str,
    payload: Value,
) -> laravel::Result<usize> {
    dispatch_webhooks(organization_id, project_id, None, event_name, payload).await
}

async fn dispatch_webhooks(
    organization_id: u64,
    project_id: Option<u64>,
    restricted_issue: Option<&Issue>,
    event_name: &str,
    payload: Value,
) -> laravel::Result<usize> {
    let hooks = Webhook::query()
        .filter(Webhook::organization_id.eq(organization_id) & Webhook::is_active.eq(true))
        .get()
        .await?;

    let mut dispatched = 0_usize;
    for hook in hooks {
        if let Some(hp_id) = hook.project_id
            && Some(hp_id) != project_id
        {
            continue;
        }
        let normalized_event = match event_name.replace('_', ".").to_ascii_lowercase().as_str() {
            "comment.created" => "issue.commented".to_owned(),
            other => other.to_owned(),
        };
        let subscribed = hook.events.as_array().is_some_and(|arr| {
            arr.iter().any(|v| {
                v.as_str().is_some_and(|s| {
                    let norm_sub = match s.replace('_', ".").to_ascii_lowercase().as_str() {
                        "comment.created" => "issue.commented".to_owned(),
                        other => other.to_owned(),
                    };
                    s == "*" || norm_sub == normalized_event
                })
            })
        });
        if !subscribed {
            continue;
        }
        if let Some(issue) = restricted_issue {
            let Some(creator) = User::find(hook.created_by).await? else {
                continue;
            };
            if IssuePolicy::view(&creator, issue).await? != Access::allow() {
                continue;
            }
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
