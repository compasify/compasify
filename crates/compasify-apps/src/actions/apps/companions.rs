//! Remote Companion Apps: OAuth 2.0 3LO + HMAC-SHA256 signed webhooks +
//! Remote MCP tool/event execution with SSRF-safe DNS-pinned HTTP transport
//! and strict Draft -> Pending Review -> Approved -> Disabled org lifecycle.

use std::collections::BTreeSet;

use hmac::{Hmac, KeyInit, Mac};
use integration_sdk::{
    SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy,
    app_manifest::{AutomationActionSpec, Capability, CustomFieldTypeSpec, ExtensionSlot, ToolSpec, canonical_id},
};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::config::services::app_secret_cipher;
use crate::models::{Organization, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[derive(Deserialize)]
pub struct RegisterCompanionInput {
    pub app_id: String,
    pub display_name: String,
    pub description: Option<String>,
    pub base_url: String,
    pub mcp_endpoint_url: Option<String>,
    pub oauth_app_id: Option<i64>,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    #[serde(default)]
    pub ui_slots: Vec<ExtensionSlot>,
    #[serde(default)]
    pub tools: Vec<ToolSpec>,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default)]
    pub automation_actions: Vec<AutomationActionSpec>,
    #[serde(default)]
    pub custom_field_types: Vec<CustomFieldTypeSpec>,
}

#[derive(db::FromRow, Serialize)]
pub struct CompanionAppRecord {
    pub id: i64,
    pub organization_id: i64,
    pub app_id: String,
    pub display_name: String,
    pub description: Option<String>,
    pub base_url: String,
    pub mcp_endpoint_url: Option<String>,
    pub oauth_app_id: Option<i64>,
    #[serde(skip_serializing)]
    pub webhook_secret_cipher: String,
    pub status: String,
    pub capabilities: Value,
    pub slots_json: Value,
    pub tools_json: Value,
    pub events_json: Value,
    pub automation_actions_json: Value,
    pub custom_field_types_json: Value,
    pub approved_by: Option<i64>,
    pub created_by: i64,
}

fn secret_aad(org_id: i64, app_id: &str) -> String {
    format!("remote-companion-secret-v1:{org_id}:{app_id}")
}

fn companion_ssrf_policy() -> SsrfPolicy {
    let allowlist: Vec<String> = std::env::var("COMPASIFY_COMPANION_ALLOWLIST_HOSTS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if allowlist.is_empty() {
        SsrfPolicy::strict()
    } else {
        SsrfPolicy::new(allowlist)
    }
}

fn validate_endpoint_url(raw: &str) -> laravel::Result<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    abort_unless(!trimmed.is_empty() && trimmed.len() <= 2048, 422)?;
    companion_ssrf_policy()
        .validate_http_url(trimmed)
        .map_err(|_| laravel::abort_with(422, "Endpoint URL blocked by SSRF policy"))?;
    Ok(trimmed.to_owned())
}

pub fn sign_payload(secret: &str, timestamp: i64, delivery_id: &str, body: &[u8]) -> laravel::Result<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|_| laravel::abort(500))?;
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(delivery_id.as_bytes());
    mac.update(b".");
    mac.update(body);
    Ok(format!("sha256={}", hex::encode(mac.finalize().into_bytes())))
}

async fn require_org_admin(user: &User, organization_id: u64) -> laravel::Result<Organization> {
    let actor = super::current_actor(user.id).await?;
    let org = Organization::find_or_fail(organization_id).await?;
    actor.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    Ok(org)
}

async fn check_org_capability_policy(organization_id: i64, caps: &[Capability]) -> laravel::Result<()> {
    let blocked = db::query!(
        "SELECT blocked_capabilities FROM app_org_policies WHERE organization_id = {organization_id}"
    )
    .scalar::<Value>()
    .await?;
    if let Some(arr) = blocked.as_ref().and_then(Value::as_array) {
        let blocked_set: BTreeSet<String> = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        for cap in caps {
            let cap_name = serde_json::to_value(cap)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            if blocked_set.contains(&cap_name) {
                return Err(laravel::abort_with(
                    403,
                    format!("Organization policy blocks capability '{cap_name}'"),
                ));
            }
        }
    }
    Ok(())
}

pub async fn list(user: &User, organization_id: u64) -> laravel::Result<Value> {
    require_org_admin(user, organization_id).await?;
    let org = organization_id as i64;
    let rows = db::query!(
        "SELECT id, organization_id, app_id, display_name, description, base_url, mcp_endpoint_url,
                oauth_app_id, webhook_secret_cipher, status, capabilities, slots_json, tools_json,
                events_json, automation_actions_json, custom_field_types_json, approved_by, created_by
         FROM remote_companion_apps
         WHERE organization_id = {org}
         ORDER BY id DESC"
    )
    .select_as::<CompanionAppRecord>()
    .await?;
    Ok(json!({ "companion_apps": rows }))
}

pub async fn register(
    user: &User,
    organization_id: u64,
    input: RegisterCompanionInput,
) -> laravel::Result<Value> {
    require_org_admin(user, organization_id).await?;
    let app_id = canonical_id(&input.app_id).map_err(|_| laravel::abort(422))?;
    abort_unless(
        app_id == input.app_id && !super::namespace::reserved(&app_id),
        422,
    )?;
    let display_name = input.display_name.trim();
    abort_unless(!display_name.is_empty() && display_name.chars().count() <= 80, 422)?;
    let base_url = validate_endpoint_url(&input.base_url)?;
    let mcp_url = match input.mcp_endpoint_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(url) => Some(validate_endpoint_url(url)?),
        None => None,
    };
    abort_unless(
        input.tools.len() <= 32
            && input.ui_slots.len() <= 7
            && input.events.len() <= 32
            && input.automation_actions.len() <= 32
            && input.custom_field_types.len() <= 16,
        422,
    )?;

    let org = organization_id as i64;
    check_org_capability_policy(org, &input.capabilities).await?;

    let raw_secret = format!("whsec_{}", hex::encode(rand::random::<[u8; 24]>()));
    let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
    let secret_cipher = cipher
        .encrypt_str(&raw_secret, secret_aad(org, &app_id).as_bytes())
        .map_err(|_| laravel::abort(503))?;

    let caps_json = serde_json::to_string(&input.capabilities).map_err(|_| laravel::abort(422))?;
    let slots_json = serde_json::to_string(&input.ui_slots).map_err(|_| laravel::abort(422))?;
    let tools_json = serde_json::to_string(&input.tools).map_err(|_| laravel::abort(422))?;
    let events_json = serde_json::to_string(&input.events).map_err(|_| laravel::abort(422))?;
    let actions_json = serde_json::to_string(&input.automation_actions).map_err(|_| laravel::abort(422))?;
    let fields_json = serde_json::to_string(&input.custom_field_types).map_err(|_| laravel::abort(422))?;
    let desc = input.description.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let oauth_app_id = input.oauth_app_id;
    let actor = user.id as i64;

    let record = db::transaction(async |_| {
        if let Some(oid) = oauth_app_id {
            db::query!("SELECT id FROM oauth_apps WHERE id = {oid} AND organization_id = {org}")
                .scalar::<i64>()
                .await?
                .or_abort(404)?;
        }
        let rec = db::query!(
            "INSERT INTO remote_companion_apps
                (organization_id, app_id, display_name, description, base_url, mcp_endpoint_url,
                 oauth_app_id, webhook_secret_cipher, status, capabilities, slots_json, tools_json,
                 events_json, automation_actions_json, custom_field_types_json, created_by)
             VALUES ({org}, {app_id}, {display_name}, {desc}, {base_url}, {mcp_url},
                     {oauth_app_id}, {secret_cipher}, 'draft', {caps_json}::text::jsonb,
                     {slots_json}::text::jsonb, {tools_json}::text::jsonb,
                     {events_json}::text::jsonb, {actions_json}::text::jsonb,
                     {fields_json}::text::jsonb, {actor})
             RETURNING id, organization_id, app_id, display_name, description, base_url, mcp_endpoint_url,
                       oauth_app_id, webhook_secret_cipher, status, capabilities, slots_json, tools_json,
                       events_json, automation_actions_json, custom_field_types_json, approved_by, created_by"
        )
        .select_one_as::<CompanionAppRecord>()
        .await?
        .or_abort(409)?;

        AuditLogger::record(
            organization_id,
            Some(user.id),
            "apps",
            "companion.registered",
            Some("remote_companion_app"),
            Some(rec.id as u64),
            format!("Registered remote companion app '{app_id}'"),
            json!({ "app_id": app_id, "base_url": base_url }),
            None,
        )
        .await?;
        Ok(rec)
    })
    .await?;

    Ok(json!({
        "companion_app": record,
        "signing_secret": raw_secret,
    }))
}

pub async fn transition_status(
    user: &User,
    organization_id: u64,
    app_id: &str,
    next_status: &str,
) -> laravel::Result<Value> {
    require_org_admin(user, organization_id).await?;
    abort_unless(
        matches!(next_status, "pending_review" | "approved" | "disabled"),
        422,
    )?;
    let org = organization_id as i64;
    let actor = user.id as i64;

    db::transaction(async |_| {
        let existing = db::query!(
            "SELECT id, organization_id, app_id, display_name, description, base_url, mcp_endpoint_url,
                    oauth_app_id, webhook_secret_cipher, status, capabilities, slots_json, tools_json,
                    events_json, automation_actions_json, custom_field_types_json, approved_by, created_by
             FROM remote_companion_apps
             WHERE organization_id = {org} AND app_id = {app_id}
             FOR UPDATE"
        )
        .select_one_as::<CompanionAppRecord>()
        .await?
        .or_abort(404)?;

        if next_status == "approved" {
            let caps: Vec<Capability> = serde_json::from_value(existing.capabilities.clone()).unwrap_or_default();
            check_org_capability_policy(org, &caps).await?;
        }
        let approver = if next_status == "approved" { Some(actor) } else { existing.approved_by };
        let rec = db::query!(
            "UPDATE remote_companion_apps
             SET status = {next_status}, approved_by = {approver}, updated_at = clock_timestamp()
             WHERE organization_id = {org} AND app_id = {app_id}
             RETURNING id, organization_id, app_id, display_name, description, base_url, mcp_endpoint_url,
                       oauth_app_id, webhook_secret_cipher, status, capabilities, slots_json, tools_json,
                       events_json, automation_actions_json, custom_field_types_json, approved_by, created_by"
        )
        .select_one_as::<CompanionAppRecord>()
        .await?
        .or_abort(404)?;

        AuditLogger::record(
            organization_id,
            Some(user.id),
            "apps",
            "companion.status_changed",
            Some("remote_companion_app"),
            Some(rec.id as u64),
            format!("Changed remote companion app '{app_id}' status to {next_status}"),
            json!({ "app_id": app_id, "status": next_status }),
            None,
        )
        .await?;
        Ok(json!({ "companion_app": rec }))
    })
    .await
}

pub async fn destroy(user: &User, organization_id: u64, app_id: &str) -> laravel::Result<Value> {
    require_org_admin(user, organization_id).await?;
    let org = organization_id as i64;
    let deleted = db::query!(
        "DELETE FROM remote_companion_apps WHERE organization_id = {org} AND app_id = {app_id} RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(404)?;
    Ok(json!({ "deleted": true, "id": deleted, "app_id": app_id }))
}

/// Executes an HMAC-SHA256 signed JSON-RPC tool invocation against an approved
/// Remote Companion App outside any DB transaction, honoring SSRF & timeout bounds.
pub async fn invoke_remote_tool(
    record: &CompanionAppRecord,
    tool_name: &str,
    arguments: &Value,
    context: &Value,
) -> laravel::Result<Value> {
    abort_unless(record.status == "approved", 403)?;
    let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
    let secret = cipher
        .decrypt_str(
            &record.webhook_secret_cipher,
            secret_aad(record.organization_id, &record.app_id).as_bytes(),
        )
        .map_err(|_| laravel::abort(503))?;

    let target_url = record
        .mcp_endpoint_url
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{}/tools/invoke", record.base_url.trim_end_matches('/')));

    let validated = companion_ssrf_policy()
        .validate_http_url_with_dns(&target_url)
        .await
        .map_err(|_| laravel::abort_with(403, "Remote companion destination blocked by SSRF policy"))?;
    let http = SelfHostedHttpClient::build_client(
        &SelfHostedTlsConfig {
            timeout_secs: 10,
            allow_insecure_tls: false,
            custom_ca_pem: None,
        },
        Some(&validated),
    )
    .map_err(|_| laravel::abort(503))?;

    let delivery_id = format!("cmp_{}", hex::encode(rand::random::<[u8; 12]>()));
    let timestamp = laravel::now().timestamp().as_second();
    let payload = json!({
        "jsonrpc": "2.0",
        "id": delivery_id,
        "method": "tools/call",
        "params": {
            "name": tool_name,
            "arguments": arguments,
            "context": context,
        }
    });
    let body_bytes = serde_json::to_vec(&payload).map_err(|_| laravel::abort(422))?;
    let sig = sign_payload(&secret, timestamp, &delivery_id, &body_bytes)?;

    let response = http
        .post(&target_url)
        .header("content-type", "application/json")
        .header("x-compasify-signature", sig)
        .header("x-compasify-timestamp", timestamp.to_string())
        .header("x-compasify-delivery-id", &delivery_id)
        .body(body_bytes)
        .send()
        .await
        .map_err(|_| laravel::abort_with(502, "Remote companion app request failed"))?;

    let status_code = response.status().as_u16();
    abort_unless((200..300).contains(&status_code), 502)?;
    let bytes = response.bytes().await.map_err(|_| laravel::abort(502))?;
    abort_unless(bytes.len() <= 256 * 1024, 502)?;
    let parsed: Value = serde_json::from_slice(&bytes).map_err(|_| laravel::abort(502))?;
    Ok(parsed)
}
