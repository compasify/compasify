//! Unified Tool Registry: upload or register an app once and expose its tools
//! uniformly across Human UI (`Cmd+K`), Automation Rules, and AI Agent MCP
//! with org capability policies, execution quotas, HITL approval checks, and
//! per-app observability metrics (latency p95, error rate, execution logs).

use std::collections::BTreeSet;
use std::time::Instant;

use integration_sdk::app_manifest::{Capability, ToolSpec};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{companions, kv};
use crate::models::{Organization, OrganizationPolicy, Project, ProjectPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[derive(Clone, Debug, Deserialize)]
pub struct InvokeToolInput {
    pub app_id: String,
    pub tool_name: String,
    #[serde(default = "default_args")]
    pub arguments: Value,
    #[serde(default)]
    pub dry_run: bool,
    pub issue_id: Option<u64>,
    #[serde(default = "default_source")]
    pub caller_source: String,
}

fn default_args() -> Value {
    json!({})
}

fn default_source() -> String {
    "api".to_owned()
}

#[derive(Deserialize)]
pub struct UpdateOrgPolicyInput {
    #[serde(default)]
    pub blocked_capabilities: Vec<String>,
    pub max_calls_per_minute: Option<i32>,
    pub max_calls_per_day: Option<i32>,
}

#[derive(db::FromRow, Serialize)]
pub struct OrgPolicyRecord {
    pub organization_id: i64,
    pub blocked_capabilities: Value,
    pub max_calls_per_minute: i32,
    pub max_calls_per_day: i32,
}

async fn load_org_policy(org_id: i64) -> laravel::Result<OrgPolicyRecord> {
    let row = db::query!(
        "SELECT organization_id, blocked_capabilities, max_calls_per_minute, max_calls_per_day
         FROM app_org_policies WHERE organization_id = {org_id}"
    )
    .select_one_as::<OrgPolicyRecord>()
    .await?;
    Ok(row.unwrap_or(OrgPolicyRecord {
        organization_id: org_id,
        blocked_capabilities: json!([]),
        max_calls_per_minute: 120,
        max_calls_per_day: 50_000,
    }))
}

pub async fn get_org_policy(user: &User, organization_id: u64) -> laravel::Result<Value> {
    let actor = super::current_actor(user.id).await?;
    let org = Organization::find_or_fail(organization_id).await?;
    actor.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let policy = load_org_policy(organization_id as i64).await?;
    Ok(json!({ "policy": policy }))
}

pub async fn update_org_policy(
    user: &User,
    organization_id: u64,
    input: UpdateOrgPolicyInput,
) -> laravel::Result<Value> {
    let actor = super::current_actor(user.id).await?;
    let org = Organization::find_or_fail(organization_id).await?;
    actor.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let per_min = input.max_calls_per_minute.unwrap_or(120);
    let per_day = input.max_calls_per_day.unwrap_or(50_000);
    abort_unless(
        (1..=10_000).contains(&per_min) && (1..=1_000_000).contains(&per_day),
        422,
    )?;
    for cap in &input.blocked_capabilities {
        let parsed: Result<Capability, _> = serde_json::from_value(json!(cap));
        abort_unless(parsed.is_ok(), 422)?;
    }

    let org_id = organization_id as i64;
    let blocked_json = serde_json::to_string(&input.blocked_capabilities).map_err(|_| laravel::abort(422))?;
    let policy = db::query!(
        "INSERT INTO app_org_policies (organization_id, blocked_capabilities, max_calls_per_minute, max_calls_per_day, updated_at)
         VALUES ({org_id}, {blocked_json}::text::jsonb, {per_min}, {per_day}, clock_timestamp())
         ON CONFLICT (organization_id) DO UPDATE
         SET blocked_capabilities = EXCLUDED.blocked_capabilities,
             max_calls_per_minute = EXCLUDED.max_calls_per_minute,
             max_calls_per_day = EXCLUDED.max_calls_per_day,
             updated_at = clock_timestamp()
         RETURNING organization_id, blocked_capabilities, max_calls_per_minute, max_calls_per_day"
    )
    .select_one_as::<OrgPolicyRecord>()
    .await?
    .or_abort(500)?;

    let _ = AuditLogger::record(
        organization_id,
        Some(user.id),
        "apps",
        "org_policy.updated",
        Some("organization"),
        Some(organization_id),
        "Updated organization app capability & quota policy",
        json!({
            "blocked_capabilities": input.blocked_capabilities,
            "max_calls_per_minute": per_min,
            "max_calls_per_day": per_day,
        }),
        None,
    )
    .await;

    Ok(json!({ "policy": policy }))
}

/// Lists all discoverable unified tools & UI slots across installed managed
/// apps and approved Remote Companion Apps for a project.
pub async fn list_project_tools(user: &User, project: &Project) -> laravel::Result<Value> {
    user.authorize(ProjectPolicy::browse, project).await?;
    let org_id = project.organization_id as i64;
    let project_id = project.id as i64;
    let policy = load_org_policy(org_id).await?;
    let blocked_caps: BTreeSet<String> = policy
        .blocked_capabilities
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();

    #[derive(db::FromRow)]
    struct ManagedBindingRow {
        app: String,
        runtime: String,
        version: String,
        manifest: Value,
        grants: Value,
    }
    let managed = db::query!(
        "SELECT b.app, r.runtime, r.version, r.manifest, b.grants
         FROM app_bindings b
         JOIN plugin_installations i ON i.id = b.installation
         JOIN app_releases r ON r.id = b.release
         WHERE b.org = {org_id}
           AND (b.scope = 0 OR b.scope = {project_id})
           AND i.enabled = TRUE
           AND NOT EXISTS (
               SELECT 1 FROM app_scopes s
               WHERE s.org = {org_id} AND s.app = b.app
                 AND s.scope IN (0, {project_id}) AND s.blocked = TRUE
           )
         ORDER BY b.app ASC, b.scope DESC"
    )
    .select_as::<ManagedBindingRow>()
    .await?;

    let mut tools = Vec::new();
    let mut ui_slots = Vec::new();
    let mut seen_apps = BTreeSet::new();
    for row in managed {
        if !seen_apps.insert(row.app.clone()) {
            continue;
        }
        if let Some(slot) = row.manifest.get("slot").and_then(Value::as_str) {
            ui_slots.push(json!({
                "app_id": row.app,
                "runtime": row.runtime,
                "slot": slot,
            }));
        }
        if let Some(slots) = row.manifest.get("ui_slots").and_then(Value::as_array) {
            for s in slots {
                if let Some(name) = s.as_str() {
                    ui_slots.push(json!({
                        "app_id": row.app,
                        "runtime": row.runtime,
                        "slot": name,
                    }));
                }
            }
        }
        if let Some(declared_tools) = row.manifest.get("tools").and_then(Value::as_array) {
            for t in declared_tools {
                let req_caps: Vec<String> = t
                    .get("required_capabilities")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                    .unwrap_or_default();
                if req_caps.iter().any(|c| blocked_caps.contains(c)) {
                    continue;
                }
                tools.push(json!({
                    "app_id": row.app,
                    "runtime": row.runtime,
                    "version": row.version,
                    "name": t["name"],
                    "description": t["description"],
                    "input_schema": t.get("input_schema").cloned().unwrap_or_else(|| json!({"type":"object"})),
                    "required_capabilities": req_caps,
                    "ui_resource": t.get("ui_resource").cloned().unwrap_or(Value::Null),
                    "approval_policy": t.get("approval_policy").cloned().unwrap_or_else(|| json!("auto")),
                    "grants": row.grants,
                }));
            }
        }
    }

    let companions_rows = db::query!(
        "SELECT id, organization_id, app_id, display_name, description, base_url, mcp_endpoint_url,
                oauth_app_id, webhook_secret_cipher, status, capabilities, slots_json, tools_json,
                events_json, automation_actions_json, custom_field_types_json, approved_by, created_by
         FROM remote_companion_apps
         WHERE organization_id = {org_id} AND status = 'approved'
         ORDER BY app_id ASC"
    )
    .select_as::<companions::CompanionAppRecord>()
    .await?;

    let mut companion_summaries = Vec::new();
    for comp in companions_rows {
        let caps: Vec<String> = comp
            .capabilities
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        if caps.iter().any(|c| blocked_caps.contains(c)) {
            continue;
        }
        if let Some(slots) = comp.slots_json.as_array() {
            for s in slots {
                if let Some(name) = s.as_str() {
                    ui_slots.push(json!({
                        "app_id": comp.app_id,
                        "display_name": comp.display_name,
                        "runtime": "remote_companion",
                        "slot": name,
                        "base_url": comp.base_url,
                    }));
                }
            }
        }
        if let Some(declared_tools) = comp.tools_json.as_array() {
            for t in declared_tools {
                tools.push(json!({
                    "app_id": comp.app_id,
                    "display_name": comp.display_name,
                    "runtime": "remote_companion",
                    "version": "remote",
                    "name": t["name"],
                    "description": t["description"],
                    "input_schema": t.get("input_schema").cloned().unwrap_or_else(|| json!({"type":"object"})),
                    "required_capabilities": t.get("required_capabilities").cloned().unwrap_or_else(|| json!([])),
                    "ui_resource": t.get("ui_resource").cloned().unwrap_or(Value::Null),
                    "approval_policy": t.get("approval_policy").cloned().unwrap_or_else(|| json!("auto")),
                }));
            }
        }
        companion_summaries.push(json!({
            "id": comp.id,
            "app_id": comp.app_id,
            "display_name": comp.display_name,
            "description": comp.description,
            "base_url": comp.base_url,
            "mcp_endpoint_url": comp.mcp_endpoint_url,
            "capabilities": comp.capabilities,
            "ui_slots": comp.slots_json,
        }));
    }

    Ok(json!({
        "project_id": project.id,
        "project_key": project.key,
        "tools": tools,
        "ui_slots": ui_slots,
        "companion_apps": companion_summaries,
    }))
}

#[allow(clippy::too_many_arguments)]
async fn record_invocation(
    org_id: i64,
    project_id: i64,
    app_id: &str,
    tool_name: &str,
    runtime: &str,
    caller_source: &str,
    actor_id: i64,
    status: &str,
    elapsed_ms: i32,
    error_code: Option<&str>,
) {
    let _ = db::query!(
        "INSERT INTO app_tool_invocations
            (organization_id, project_id, app_id, tool_name, runtime, caller_source, actor_id, status, elapsed_ms, error_code)
         VALUES ({org_id}, {project_id}, {app_id}, {tool_name}, {runtime}, {caller_source}, {actor_id}, {status}, {elapsed_ms}, {error_code})"
    )
    .statement()
    .await;
}

/// Unified execution entrypoint for UI (`Cmd+K`), Automation Rules, MCP, and API v1.
pub async fn invoke_tool(user: &User, project: &Project, input: InvokeToolInput) -> laravel::Result<Value> {
    user.authorize(ProjectPolicy::browse, project).await?;
    abort_unless(
        matches!(input.caller_source.as_str(), "ui" | "automation" | "mcp" | "api"),
        422,
    )?;
    abort_unless(input.arguments.is_object(), 422)?;

    let org_id = project.organization_id as i64;
    let project_id = project.id as i64;
    let app_id = input.app_id.trim();
    let tool_name = input.tool_name.trim();
    abort_unless(!app_id.is_empty() && !tool_name.is_empty(), 422)?;

    let started = Instant::now();
    let policy = load_org_policy(org_id).await?;
    let blocked_caps: BTreeSet<String> = policy
        .blocked_capabilities
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();

    // Enforce org per-minute and per-day execution quotas
    #[derive(db::FromRow)]
    struct QuotaUsage {
        per_min: i64,
        per_day: i64,
    }
    let usage = db::query!(
        "SELECT
            count(*) FILTER (WHERE created_at >= clock_timestamp() - interval '1 minute') AS per_min,
            count(*) FILTER (WHERE created_at >= clock_timestamp() - interval '1 day') AS per_day
         FROM app_tool_invocations
         WHERE organization_id = {org_id} AND app_id = {app_id}"
    )
    .select_one_as::<QuotaUsage>()
    .await?
    .unwrap_or(QuotaUsage { per_min: 0, per_day: 0 });
    if usage.per_min >= i64::from(policy.max_calls_per_minute) || usage.per_day >= i64::from(policy.max_calls_per_day) {
        record_invocation(
            org_id,
            project_id,
            app_id,
            tool_name,
            "remote_companion",
            &input.caller_source,
            user.id as i64,
            "quota_exceeded",
            started.elapsed().as_millis() as i32,
            Some("quota_exceeded"),
        )
        .await;
        return Err(laravel::abort_with(429, "App tool execution quota exceeded"));
    }

    // 1. Check Approved Remote Companion Apps
    let companion = db::query!(
        "SELECT id, organization_id, app_id, display_name, description, base_url, mcp_endpoint_url,
                oauth_app_id, webhook_secret_cipher, status, capabilities, slots_json, tools_json,
                events_json, automation_actions_json, custom_field_types_json, approved_by, created_by
         FROM remote_companion_apps
         WHERE organization_id = {org_id} AND app_id = {app_id} AND status = 'approved'"
    )
    .select_one_as::<companions::CompanionAppRecord>()
    .await?;

    if let Some(comp) = companion {
        let declared_tools: Vec<ToolSpec> = serde_json::from_value(comp.tools_json.clone()).unwrap_or_default();
        let spec = declared_tools.iter().find(|t| t.name == tool_name).or_abort(404)?;

        for cap in &spec.required_capabilities {
            let cap_str = serde_json::to_value(cap)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            if blocked_caps.contains(&cap_str) {
                record_invocation(
                    org_id,
                    project_id,
                    app_id,
                    tool_name,
                    "remote_companion",
                    &input.caller_source,
                    user.id as i64,
                    "denied",
                    started.elapsed().as_millis() as i32,
                    Some("capability_blocked"),
                )
                .await;
                return Err(laravel::abort_with(
                    403,
                    "Tool capability blocked by organization policy",
                ));
            }
        }

        if (user.is_agent() || input.caller_source == "mcp")
            && !input.dry_run
            && spec.approval_policy.as_deref() == Some("require_approval")
        {
            record_invocation(
                org_id,
                project_id,
                app_id,
                tool_name,
                "remote_companion",
                &input.caller_source,
                user.id as i64,
                "denied",
                started.elapsed().as_millis() as i32,
                Some("approval_required"),
            )
            .await;
            return Err(laravel::abort_with(
                403,
                "This app tool requires human approval before autonomous execution",
            ));
        }

        let context = json!({
            "organization_id": project.organization_id,
            "project_id": project.id,
            "project_key": project.key,
            "issue_id": input.issue_id,
            "actor_id": user.id,
            "actor_is_agent": user.is_agent(),
            "caller_source": input.caller_source,
        });

        if input.dry_run || spec.approval_policy.as_deref() == Some("dry_run") {
            let elapsed = started.elapsed().as_millis() as i32;
            record_invocation(
                org_id,
                project_id,
                app_id,
                tool_name,
                "remote_companion",
                &input.caller_source,
                user.id as i64,
                "ok",
                elapsed,
                None,
            )
            .await;
            return Ok(json!({
                "dry_run": true,
                "app_id": app_id,
                "tool_name": tool_name,
                "runtime": "remote_companion",
                "ui_resource": spec.ui_resource,
                "context": context,
                "arguments": input.arguments,
            }));
        }

        match companions::invoke_remote_tool(&comp, tool_name, &input.arguments, &context).await {
            Ok(result) => {
                let elapsed = started.elapsed().as_millis() as i32;
                record_invocation(
                    org_id,
                    project_id,
                    app_id,
                    tool_name,
                    "remote_companion",
                    &input.caller_source,
                    user.id as i64,
                    "ok",
                    elapsed,
                    None,
                )
                .await;
                return Ok(json!({
                    "dry_run": false,
                    "app_id": app_id,
                    "tool_name": tool_name,
                    "runtime": "remote_companion",
                    "ui_resource": spec.ui_resource,
                    "elapsed_ms": elapsed,
                    "result": result,
                }));
            }
            Err(err) => {
                let elapsed = started.elapsed().as_millis() as i32;
                record_invocation(
                    org_id,
                    project_id,
                    app_id,
                    tool_name,
                    "remote_companion",
                    &input.caller_source,
                    user.id as i64,
                    "error",
                    elapsed,
                    Some("remote_error"),
                )
                .await;
                return Err(err);
            }
        }
    }

    // 2. Check Installed Managed Apps (WASM / Native) with KV tool support
    #[derive(db::FromRow)]
    struct ManagedAppRow {
        runtime: String,
        manifest: Value,
        grants: Value,
    }
    let managed = db::query!(
        "SELECT r.runtime, r.manifest, b.grants
         FROM app_bindings b
         JOIN plugin_installations i ON i.id = b.installation
         JOIN app_releases r ON r.id = b.release
         WHERE b.org = {org_id} AND b.app = {app_id}
           AND (b.scope = 0 OR b.scope = {project_id})
           AND i.enabled = TRUE
           AND NOT EXISTS (
               SELECT 1 FROM app_scopes s
               WHERE s.org = {org_id} AND s.app = b.app
                 AND s.scope IN (0, {project_id}) AND s.blocked = TRUE
           )
         ORDER BY b.scope DESC LIMIT 1"
    )
    .select_one_as::<ManagedAppRow>()
    .await?
    .or_abort(404)?;

    let grants: BTreeSet<String> = managed
        .grants
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();

    let result = match tool_name {
        "kv_get" => {
            abort_unless(grants.contains("kv:read") && !blocked_caps.contains("kv:read"), 403)?;
            let key = input.arguments["key"].as_str().or_abort(422)?;
            let val = kv::get(project.organization_id, app_id, Some(project.id), key).await?;
            json!({ "key": key, "value": val })
        }
        "kv_set" => {
            abort_unless(grants.contains("kv:write") && !blocked_caps.contains("kv:write"), 403)?;
            let key = input.arguments["key"].as_str().or_abort(422)?;
            let val = input.arguments.get("value").or_abort(422)?;
            if input.dry_run {
                json!({ "dry_run": true, "key": key })
            } else {
                kv::set(project.organization_id, app_id, Some(project.id), key, val).await?
            }
        }
        "kv_delete" => {
            abort_unless(grants.contains("kv:write") && !blocked_caps.contains("kv:write"), 403)?;
            let key = input.arguments["key"].as_str().or_abort(422)?;
            if input.dry_run {
                json!({ "dry_run": true, "key": key })
            } else {
                let deleted = kv::delete(project.organization_id, app_id, Some(project.id), key).await?;
                json!({ "key": key, "deleted": deleted })
            }
        }
        "kv_list" => {
            abort_unless(grants.contains("kv:read") && !blocked_caps.contains("kv:read"), 403)?;
            let prefix = input.arguments.get("prefix").and_then(Value::as_str);
            let keys = kv::list(project.organization_id, app_id, Some(project.id), prefix, 100).await?;
            json!({ "keys": keys })
        }
        _ => {
            let declared_tools: Vec<ToolSpec> = managed
                .manifest
                .get("tools")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let spec = declared_tools.iter().find(|t| t.name == tool_name).or_abort(404)?;
            for cap in &spec.required_capabilities {
                let cap_str = serde_json::to_value(cap)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                abort_unless(grants.contains(&cap_str) && !blocked_caps.contains(&cap_str), 403)?;
            }
            if (user.is_agent() || input.caller_source == "mcp")
                && !input.dry_run
                && spec.approval_policy.as_deref() == Some("require_approval")
            {
                return Err(laravel::abort_with(
                    403,
                    "This app tool requires human approval before autonomous execution",
                ));
            }
            json!({
                "acknowledged": true,
                "dry_run": input.dry_run,
                "ui_resource": spec.ui_resource,
                "arguments": input.arguments,
            })
        }
    };

    let elapsed = started.elapsed().as_millis() as i32;
    record_invocation(
        org_id,
        project_id,
        app_id,
        tool_name,
        &managed.runtime,
        &input.caller_source,
        user.id as i64,
        "ok",
        elapsed,
        None,
    )
    .await;

    Ok(json!({
        "dry_run": input.dry_run,
        "app_id": app_id,
        "tool_name": tool_name,
        "runtime": managed.runtime,
        "elapsed_ms": elapsed,
        "result": result,
    }))
}

/// Returns per-app execution metrics (calls, error rate, avg/p95 latency,
/// quota usage) and recent invocation logs for an organization.
pub async fn observability(user: &User, organization_id: u64) -> laravel::Result<Value> {
    let actor = super::current_actor(user.id).await?;
    let org = Organization::find_or_fail(organization_id).await?;
    actor.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let org_id = organization_id as i64;
    let policy = load_org_policy(org_id).await?;

    #[derive(db::FromRow, Serialize)]
    struct AppMetricRow {
        app_id: String,
        total_calls: i64,
        error_calls: i64,
        calls_last_minute: i64,
        calls_last_day: i64,
        avg_latency_ms: f64,
        p95_latency_ms: f64,
    }
    let metrics = db::query!(
        "SELECT
            app_id,
            count(*) AS total_calls,
            count(*) FILTER (WHERE status <> 'ok') AS error_calls,
            count(*) FILTER (WHERE created_at >= clock_timestamp() - interval '1 minute') AS calls_last_minute,
            count(*) FILTER (WHERE created_at >= clock_timestamp() - interval '1 day') AS calls_last_day,
            COALESCE(AVG(elapsed_ms)::double precision, 0.0) AS avg_latency_ms,
            COALESCE(percentile_cont(0.95) WITHIN GROUP (ORDER BY elapsed_ms)::double precision, 0.0) AS p95_latency_ms
         FROM app_tool_invocations
         WHERE organization_id = {org_id}
         GROUP BY app_id
         ORDER BY total_calls DESC, app_id ASC"
    )
    .select_as::<AppMetricRow>()
    .await?;

    #[derive(db::FromRow, Serialize)]
    struct LogRow {
        id: i64,
        project_id: Option<i64>,
        app_id: String,
        tool_name: String,
        runtime: String,
        caller_source: String,
        status: String,
        elapsed_ms: i32,
        error_code: Option<String>,
        created_at: laravel::time::Timestamp,
    }
    let logs = db::query!(
        "SELECT id, project_id, app_id, tool_name, runtime, caller_source, status, elapsed_ms, error_code, created_at
         FROM app_tool_invocations
         WHERE organization_id = {org_id}
         ORDER BY id DESC LIMIT 100"
    )
    .select_as::<LogRow>()
    .await?;

    Ok(json!({
        "organization_id": organization_id,
        "policy": policy,
        "metrics": metrics,
        "recent_invocations": logs,
    }))
}
