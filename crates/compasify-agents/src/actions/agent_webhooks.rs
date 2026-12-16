use hmac::{Hmac, KeyInit, Mac};
use laravel::db;
use laravel::http::client;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::Sha256;

use crate::config::services::app_secret_cipher;
use crate::models::AgentAccount;
use crate::services::audit_logger::AuditLogger;
use crate::services::url_safety::{
    validate_outbound_url_for_delivery_with_allowlist, validate_outbound_url_with_allowlist,
};
use crate::support::provenance;

type HmacSha256 = Hmac<Sha256>;

#[derive(db::FromRow)]
struct WebhookRow {
    id: i64,
    agent_account_id: i64,
    organization_id: i64,
    project_id: i64,
    url: String,
    secret_ciphertext: String,
    ssrf_allowlist: Value,
    enabled: bool,
    last_delivery_status: Option<i32>,
    last_delivered_at: Option<Timestamp>,
    last_error: Option<String>,
    created_at: Timestamp,
    updated_at: Timestamp,
}

#[derive(Serialize)]
pub struct WebhookDeliveryOutcome {
    pub delivered: bool,
    pub status: Option<i32>,
    pub error: Option<String>,
}

fn webhook_aad(organization_id: u64, agent_account_id: u64) -> String {
    format!("agent_webhook:{organization_id}:{agent_account_id}")
}

fn parse_allowlist(raw: &Value) -> Vec<String> {
    raw.as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub fn sign_payload(secret: &str, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key size");
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

fn row_to_dto(row: &WebhookRow, plaintext_secret_once: Option<&str>) -> Value {
    let mut dto = json!({
        "id": row.id,
        "agent_account_id": row.agent_account_id,
        "project_id": row.project_id,
        "url": row.url,
        "enabled": row.enabled,
        "has_secret": !row.secret_ciphertext.is_empty(),
        "ssrf_allowlist": parse_allowlist(&row.ssrf_allowlist),
        "last_delivery_status": row.last_delivery_status,
        "last_delivered_at": row.last_delivered_at,
        "last_error": row.last_error,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    });
    if let Some(secret) = plaintext_secret_once {
        dto["signing_secret"] = json!(secret);
    }
    dto
}

pub async fn get_for_agent(agent: &AgentAccount) -> laravel::Result<Option<Value>> {
    let id = agent.id as i64;
    let row = db::query!("SELECT * FROM agent_webhook_endpoints WHERE agent_account_id = {id}")
        .select_one_as::<WebhookRow>()
        .await?;
    Ok(row.as_ref().map(|r| row_to_dto(r, None)))
}

pub async fn upsert_for_agent(
    agent: &AgentAccount,
    actor_id: u64,
    url: &str,
    secret: Option<&str>,
    ssrf_allowlist: Option<Vec<String>>,
    enabled: bool,
) -> laravel::Result<Value> {
    let trimmed_url = url.trim();
    if trimmed_url.is_empty() || trimmed_url.len() > 1024 {
        return Err(laravel::abort_with(422, "Webhook URL must be 1..=1024 characters."));
    }

    let account_id = agent.id as i64;
    let existing = db::query!("SELECT * FROM agent_webhook_endpoints WHERE agent_account_id = {account_id}")
        .select_one_as::<WebhookRow>()
        .await?;

    let clean_allowlist: Vec<String> = match ssrf_allowlist {
        Some(list) => list
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty() && s.len() <= 255)
            .take(20)
            .collect(),
        None => existing
            .as_ref()
            .map(|prev| parse_allowlist(&prev.ssrf_allowlist))
            .unwrap_or_default(),
    };
    validate_outbound_url_with_allowlist(trimmed_url, &clean_allowlist).map_err(|msg| laravel::abort_with(422, msg))?;

    let cipher = app_secret_cipher().map_err(|_| laravel::abort_with(500, "Encryption unavailable."))?;

    let aad = webhook_aad(agent.organization_id, agent.id);
    let (ciphertext, created_secret) = match secret.map(str::trim).filter(|s| !s.is_empty()) {
        Some(provided) => {
            if provided.len() < 16 || provided.len() > 256 {
                return Err(laravel::abort_with(422, "Webhook secret must be 16..=256 characters."));
            }
            let enc = cipher
                .encrypt_str(provided, aad.as_bytes())
                .map_err(|_| laravel::abort_with(500, "Failed to encrypt webhook secret."))?;
            (enc, None)
        }
        None => match existing {
            Some(prev) => (prev.secret_ciphertext, None),
            None => {
                let generated = format!("whsec_{}", laravel::str::random(32));
                let enc = cipher
                    .encrypt_str(&generated, aad.as_bytes())
                    .map_err(|_| laravel::abort_with(500, "Failed to encrypt webhook secret."))?;
                (enc, Some(generated))
            }
        },
    };

    let org_id = agent.organization_id as i64;
    let project_id = agent.project_id as i64;
    let allowlist_json = json!(clean_allowlist);
    let now = laravel::now();
    let row = db::query!(
        "INSERT INTO agent_webhook_endpoints
            (agent_account_id, organization_id, project_id, url, secret_ciphertext, ssrf_allowlist, enabled, created_at, updated_at)
         VALUES ({account_id}, {org_id}, {project_id}, {trimmed_url}, {ciphertext}, {allowlist_json}, {enabled}, {now}, {now})
         ON CONFLICT (agent_account_id) DO UPDATE SET
            url = EXCLUDED.url,
            secret_ciphertext = EXCLUDED.secret_ciphertext,
            ssrf_allowlist = EXCLUDED.ssrf_allowlist,
            enabled = EXCLUDED.enabled,
            updated_at = EXCLUDED.updated_at
         RETURNING *"
    )
    .select_one_as::<WebhookRow>()
    .await?
    .or_abort(500)?;

    AuditLogger::record(
        agent.organization_id,
        Some(actor_id),
        "agents",
        "agent.webhook_upserted",
        Some("agent_account"),
        Some(agent.id),
        "Configured agent push webhook endpoint",
        json!({"project_id": agent.project_id, "enabled": enabled, "url": trimmed_url}),
        None,
    )
    .await?;

    Ok(row_to_dto(&row, created_secret.as_deref()))
}

pub async fn delete_for_agent(agent: &AgentAccount, actor_id: u64) -> laravel::Result<()> {
    let account_id = agent.id as i64;
    db::query!("DELETE FROM agent_webhook_endpoints WHERE agent_account_id = {account_id}")
        .delete()
        .await?;
    AuditLogger::record(
        agent.organization_id,
        Some(actor_id),
        "agents",
        "agent.webhook_deleted",
        Some("agent_account"),
        Some(agent.id),
        "Removed agent push webhook endpoint",
        json!({"project_id": agent.project_id}),
        None,
    )
    .await?;
    Ok(())
}

pub async fn deliver_event(
    agent_account_id: u64,
    delivery_id: i64,
    event_kind: &str,
    payload: Value,
) -> laravel::Result<Option<WebhookDeliveryOutcome>> {
    let kind = event_kind.to_owned();
    let fut: std::pin::Pin<
        Box<dyn std::future::Future<Output = laravel::Result<Option<WebhookDeliveryOutcome>>> + Send>,
    > = Box::pin(deliver_event_inner(agent_account_id, delivery_id, kind, payload));
    fut.await
}

async fn deliver_event_inner(
    agent_account_id: u64,
    delivery_id: i64,
    event_kind: String,
    payload: Value,
) -> laravel::Result<Option<WebhookDeliveryOutcome>> {
    let event_kind = event_kind.as_str();
    let account_id = agent_account_id as i64;
    let Some(endpoint) =
        db::query!("SELECT * FROM agent_webhook_endpoints WHERE agent_account_id = {account_id} AND enabled = TRUE")
            .select_one_as::<WebhookRow>()
            .await?
    else {
        return Ok(None);
    };

    let allowlist = parse_allowlist(&endpoint.ssrf_allowlist);
    if let Err(msg) = validate_outbound_url_for_delivery_with_allowlist(&endpoint.url, &allowlist).await {
        record_delivery_status(endpoint.id, None, Some(&msg)).await?;
        return Ok(Some(WebhookDeliveryOutcome {
            delivered: false,
            status: None,
            error: Some(msg),
        }));
    }

    let cipher = match app_secret_cipher() {
        Ok(c) => c,
        Err(_) => {
            let msg = "Webhook encryption key unavailable.";
            record_delivery_status(endpoint.id, None, Some(msg)).await?;
            return Ok(Some(WebhookDeliveryOutcome {
                delivered: false,
                status: None,
                error: Some(msg.to_owned()),
            }));
        }
    };
    let aad = webhook_aad(endpoint.organization_id as u64, endpoint.agent_account_id as u64);
    let secret = match cipher.decrypt_str(&endpoint.secret_ciphertext, aad.as_bytes()) {
        Ok(s) => s,
        Err(_) => {
            let msg = "Webhook secret could not be decrypted.";
            record_delivery_status(endpoint.id, None, Some(msg)).await?;
            return Ok(Some(WebhookDeliveryOutcome {
                delivered: false,
                status: None,
                error: Some(msg.to_owned()),
            }));
        }
    };

    let envelope = json!({
        "delivery_id": delivery_id,
        "event_kind": event_kind,
        "agent_account_id": endpoint.agent_account_id,
        "organization_id": endpoint.organization_id,
        "project_id": endpoint.project_id,
        "payload": payload,
    });
    let body = serde_json::to_vec(&envelope).unwrap_or_default();
    let signature = sign_payload(&secret, &body);
    let actor_type = provenance::current_actor_type().as_str();
    let correlation_id = provenance::current_correlation_id().unwrap_or_default();

    let mut req = client::post(&endpoint.url)
        .header("Content-Type", "application/json")
        .header("X-Compasify-Event", event_kind)
        .header("X-Compasify-Delivery-Id", delivery_id.to_string())
        .header("X-Compasify-Signature-256", &signature)
        .header("X-Compasify-Actor-Type", actor_type);
    if !correlation_id.is_empty() {
        req = req.header("X-Compasify-Correlation-Id", &correlation_id);
    }

    let outcome = match req.body(body, "application/json").timeout(3.seconds()).await {
        Ok(resp) => {
            let status = resp.status().as_u16() as i32;
            let ok = resp.successful();
            let err = if ok { None } else { Some(format!("HTTP {status}")) };
            record_delivery_status(endpoint.id, Some(status), err.as_deref()).await?;
            WebhookDeliveryOutcome {
                delivered: ok,
                status: Some(status),
                error: err,
            }
        }
        Err(e) => {
            let msg: String = e.to_string().chars().take(240).collect();
            record_delivery_status(endpoint.id, None, Some(&msg)).await?;
            WebhookDeliveryOutcome {
                delivered: false,
                status: None,
                error: Some(msg),
            }
        }
    };

    Ok(Some(outcome))
}

pub async fn test_for_agent(agent: &AgentAccount) -> laravel::Result<WebhookDeliveryOutcome> {
    deliver_event(
        agent.id,
        0,
        "agent.webhook.ping",
        json!({"ping": true, "project_id": agent.project_id}),
    )
    .await?
    .ok_or_else(|| laravel::abort_with(404, "No enabled webhook configured for this agent."))
}

async fn record_delivery_status(id: i64, status: Option<i32>, error: Option<&str>) -> laravel::Result<()> {
    let now = laravel::now();
    db::query!(
        "UPDATE agent_webhook_endpoints
         SET last_delivery_status = {status}, last_delivered_at = {now}, last_error = {error}, updated_at = {now}
         WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(())
}
