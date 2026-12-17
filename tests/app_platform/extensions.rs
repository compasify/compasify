use super::*;
use app::actions::apps::{companions, kv, tool_registry};
use integration_sdk::app_manifest::{AppManifest, Capability, ExtensionSlot};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct EnvGuard {
    key: &'static str,
    prev: Option<String>,
}

impl EnvGuard {
    fn set(key: &'static str, value: &str) -> Self {
        let prev = std::env::var(key).ok();
        // SAFETY: `app_platform` integration tests run with `--test-threads=1`.
        unsafe { std::env::set_var(key, value) };
        Self { key, prev }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: `app_platform` integration tests run with `--test-threads=1`.
        unsafe {
            match &self.prev {
                Some(v) => std::env::set_var(self.key, v),
                None => std::env::remove_var(self.key),
            }
        }
    }
}

#[test]
fn extended_manifest_supports_docs_capabilities_seven_slots_and_tools() {
    let raw = serde_json::to_vec(&json!({
        "manifest_version": 1,
        "id": "acme-risk-kit",
        "version": "1.2.0",
        "targets": ["wasm"],
        "contract": {"entry": "invoke", "input": "tool-v1", "output": "tool-v1"},
        "capabilities": ["issue:read", "docs:read", "docs:write", "http:outbound"],
        "outbound": [{"destination": {"https": {"host": "api.acme.example", "port": 443}}}],
        "ui_slots": [
            "issue_detail_panel",
            "project_sidebar_tab",
            "issue_action_menu",
            "dashboard_gadget",
            "custom_field_renderer",
            "global_workspace_page",
            "interactive_tool_ui"
        ],
        "tools": [
            {
                "name": "risk_score",
                "description": "Compute delivery risk score for an issue",
                "input_schema": {"type": "object", "properties": {"issue_key": {"type": "string"}}},
                "required_capabilities": ["issue:read", "docs:read"],
                "ui_resource": "ui://acme-risk-kit/score-card",
                "approval_policy": "auto"
            },
            {
                "name": "deploy_gate",
                "description": "Trigger production deploy gate",
                "required_capabilities": ["http:outbound"],
                "approval_policy": "require_approval"
            }
        ],
        "events": ["issue.updated", "doc.published"],
        "automation_actions": [
            {
                "id": "notify_risk",
                "name": "Post Risk Summary",
                "description": "Compute and attach risk summary",
                "input_schema": {"type": "object"}
            }
        ],
        "custom_field_types": [
            {
                "id": "risk_matrix",
                "name": "Risk Matrix",
                "value_kind": "json"
            }
        ]
    }))
    .unwrap();

    let manifest = AppManifest::parse(&raw).unwrap();
    assert!(manifest.capabilities.contains(&Capability::DocsRead));
    assert!(manifest.capabilities.contains(&Capability::DocsWrite));
    assert_eq!(manifest.ui_slots.len(), 7);
    assert!(manifest.ui_slots.contains(&ExtensionSlot::InteractiveToolUi));
    assert_eq!(manifest.tools.len(), 2);
    assert_eq!(
        manifest.tools[0].ui_resource.as_deref(),
        Some("ui://acme-risk-kit/score-card")
    );
    assert_eq!(
        manifest.tools[1].approval_policy.as_deref(),
        Some("require_approval")
    );
    assert_eq!(manifest.events, vec!["issue.updated", "doc.published"]);
    assert_eq!(manifest.automation_actions.len(), 1);
    assert_eq!(manifest.custom_field_types.len(), 1);

    // Reject unsafe ui_resource scheme (javascript:)
    let unsafe_ui = serde_json::to_vec(&json!({
        "manifest_version": 1,
        "id": "bad-ui-app",
        "version": "1.0.0",
        "targets": ["wasm"],
        "contract": {"entry": "invoke", "input": "tool-v1", "output": "tool-v1"},
        "capabilities": ["issue:read"],
        "tools": [{
            "name": "xss",
            "description": "bad",
            "ui_resource": "javascript:alert(1)"
        }]
    }))
    .unwrap();
    assert!(AppManifest::parse(&unsafe_ui).is_err());
}

#[laravel::test]
async fn namespaced_app_kv_enforces_isolation_and_value_limit(_app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "Org A KV", None).await?;
    let org_b = create_organization_with_defaults(&owner_b, "Org B KV", None).await?;
    let proj_a1 = project(org_a.id, "KVA1").await?;
    let proj_a2 = project(org_a.id, "KVA2").await?;

    kv::set(
        org_a.id,
        "risk-app",
        Some(proj_a1.id),
        "score/ENG-1",
        &json!({"risk": "high", "score": 88}),
    )
    .await?;
    kv::set(
        org_a.id,
        "risk-app",
        Some(proj_a1.id),
        "score/ENG-2",
        &json!({"risk": "low", "score": 12}),
    )
    .await?;

    assert_eq!(
        kv::get(org_a.id, "risk-app", Some(proj_a1.id), "score/ENG-1").await?,
        Some(json!({"risk": "high", "score": 88}))
    );
    // Strictly isolated across projects, apps, and organizations
    assert_eq!(
        kv::get(org_a.id, "risk-app", Some(proj_a2.id), "score/ENG-1").await?,
        None
    );
    assert_eq!(
        kv::get(org_a.id, "other-app", Some(proj_a1.id), "score/ENG-1").await?,
        None
    );
    assert_eq!(
        kv::get(org_b.id, "risk-app", Some(proj_a1.id), "score/ENG-1").await?,
        None
    );

    let keys = kv::list(org_a.id, "risk-app", Some(proj_a1.id), Some("score/"), 20).await?;
    assert_eq!(keys, vec!["score/ENG-1", "score/ENG-2"]);

    assert!(kv::delete(org_a.id, "risk-app", Some(proj_a1.id), "score/ENG-2").await?);
    assert!(!kv::delete(org_a.id, "risk-app", Some(proj_a1.id), "score/ENG-2").await?);

    // Enforce 64 KiB single-value quota
    let huge = json!({ "blob": "x".repeat(70 * 1024) });
    let err = kv::set(org_a.id, "risk-app", Some(proj_a1.id), "too-big", &huge)
        .await
        .unwrap_err();
    assert_eq!(err.status().as_u16(), 413);
    Ok(())
}

#[laravel::test]
async fn remote_companion_lifecycle_hmac_unified_tools_policy_quota_and_observability(
    app: Application,
) -> laravel::Result<()> {
    let _allow = EnvGuard::set("COMPASIFY_COMPANION_ALLOWLIST_HOSTS", "127.0.0.1");

    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Compasify Platform", None).await?;
    let proj = project(org.id, "PLAT").await?;

    // 1. SSRF blocks metadata IP even when 127.0.0.1 is allowlisted
    app.post("/admin/companion-apps")
        .acting_as(&owner)
        .json(json!({
            "app_id": "ssrf-bad",
            "display_name": "Bad SSRF",
            "base_url": "http://169.254.169.254/latest/meta-data"
        }))
        .await
        .assert_status(422);

    // 2. Spawn live HTTP companion server that cryptographically verifies HMAC-SHA256 headers
    let secret_slot = Arc::new(Mutex::new(String::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_url = format!("http://127.0.0.1:{}", addr.port());
    let seen_calls = Arc::new(Mutex::new(Vec::<String>::new()));

    let secret_for_srv = secret_slot.clone();
    let seen_for_srv = seen_calls.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let secret = secret_for_srv.lock().unwrap().clone();
            let log = seen_for_srv.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let mut header_end = None;
                let mut content_len = 0usize;
                loop {
                    let n = match socket.read(&mut tmp).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    buf.extend_from_slice(&tmp[..n]);
                    if header_end.is_none()
                        && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(pos + 4);
                        let headers_str = String::from_utf8_lossy(&buf[..pos]);
                        for line in headers_str.lines() {
                            if let Some((k, v)) = line.split_once(':')
                                && k.trim().eq_ignore_ascii_case("content-length")
                            {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                    if let Some(end) = header_end
                        && buf.len() >= end + content_len
                    {
                        break;
                    }
                }
                let Some(end) = header_end else { return };
                let headers_str = String::from_utf8_lossy(&buf[..end]).to_string();
                let body = &buf[end..end + content_len];
                let mut sig = String::new();
                let mut ts = 0i64;
                let mut delivery_id = String::new();
                for line in headers_str.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim();
                        if key == "x-compasify-signature" {
                            sig = val.to_owned();
                        } else if key == "x-compasify-timestamp" {
                            ts = val.parse().unwrap_or(0);
                        } else if key == "x-compasify-delivery-id" {
                            delivery_id = val.to_owned();
                        }
                    }
                }
                let expected = companions::sign_payload(&secret, ts, &delivery_id, body).unwrap();
                let (status_line, resp_body) = if sig != expected {
                    (
                        "HTTP/1.1 401 Unauthorized",
                        json!({"error": "invalid_signature"}).to_string(),
                    )
                } else {
                    let req_json: Value = serde_json::from_slice(body).unwrap_or_else(|_| json!({}));
                    assert_eq!(req_json["jsonrpc"], "2.0");
                    assert_eq!(req_json["method"], "tools/call");
                    let tool = req_json["params"]["name"].as_str().unwrap_or("unknown").to_owned();
                    let source = req_json["params"]["context"]["caller_source"]
                        .as_str()
                        .unwrap_or("unknown")
                        .to_owned();
                    log.lock().unwrap().push(format!("{tool}:{source}"));
                    (
                        "HTTP/1.1 200 OK",
                        json!({
                            "verified_hmac": true,
                            "tool": tool,
                            "caller_source": source,
                            "echo": req_json["params"]["arguments"],
                        })
                        .to_string(),
                    )
                };
                let response = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });

    // 3. Register companion app -> draft status & one-time webhook secret
    let reg_res = app
        .post("/admin/companion-apps")
        .acting_as(&owner)
        .json(json!({
            "app_id": "acme-companion",
            "display_name": "Acme Risk Companion",
            "description": "Remote companion tool provider",
            "base_url": server_url,
            "capabilities": ["issue:read", "http:outbound"],
            "ui_slots": ["issue_detail_panel", "dashboard_gadget", "interactive_tool_ui"],
            "tools": [
                {
                    "name": "summarize_risk",
                    "description": "Compute risk card",
                    "required_capabilities": ["issue:read"],
                    "ui_resource": "ui://acme-companion/risk-card",
                    "approval_policy": "auto"
                },
                {
                    "name": "deploy_release",
                    "description": "Trigger production deploy",
                    "required_capabilities": ["http:outbound"],
                    "approval_policy": "require_approval"
                }
            ],
            "events": ["issue.updated"]
        }))
        .await;
    reg_res.assert_ok();
    let reg_body: Value = reg_res.json();
    assert_eq!(reg_body["companion_app"]["status"], "draft");
    let secret = reg_body["signing_secret"].as_str().unwrap().to_owned();
    assert!(!secret.is_empty());
    *secret_slot.lock().unwrap() = secret;

    // 4. Listing companions never leaks signing secret
    let list_res = app.get("/admin/companion-apps").acting_as(&owner).await;
    list_res.assert_ok();
    let list_body: Value = list_res.json();
    assert_eq!(list_body["companion_apps"].as_array().unwrap().len(), 1);
    assert!(list_body["companion_apps"][0].get("webhook_secret_cipher").is_none());
    assert!(list_body["companion_apps"][0].get("signing_secret").is_none());

    // 5. Draft companion cannot be invoked yet (404)
    app.post(&format!("/projects/{}/apps/tools/invoke", proj.id))
        .acting_as(&owner)
        .json(json!({
            "app_id": "acme-companion",
            "tool_name": "summarize_risk",
            "arguments": {"issue": "PLAT-1"}
        }))
        .await
        .assert_status(404);

    // 6. Lifecycle transition: draft -> pending_review -> approved
    app.patch("/admin/companion-apps/acme-companion/status")
        .acting_as(&owner)
        .json(json!({"status": "pending_review"}))
        .await
        .assert_ok();
    let approve_res = app
        .patch("/admin/companion-apps/acme-companion/status")
        .acting_as(&owner)
        .json(json!({"status": "approved"}))
        .await;
    approve_res.assert_ok();
    assert_eq!(approve_res.json()["companion_app"]["status"], "approved");

    // 7. Unified discovery lists companion tools + ui_slots
    let discovered = tool_registry::list_project_tools(&owner, &proj).await?;
    let tools = discovered["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0]["ui_resource"], "ui://acme-companion/risk-card");
    assert_eq!(discovered["ui_slots"].as_array().unwrap().len(), 3);

    // 8a. Invoke from Human UI route -> verifies HMAC signature at remote server
    let ui_res = app
        .post(&format!("/projects/{}/apps/tools/invoke", proj.id))
        .acting_as(&owner)
        .json(json!({
            "app_id": "acme-companion",
            "tool_name": "summarize_risk",
            "arguments": {"severity": "high"}
        }))
        .await;
    ui_res.assert_ok();
    let ui_body: Value = ui_res.json();
    assert_eq!(ui_body["runtime"], "remote_companion");
    assert_eq!(ui_body["dry_run"], false);
    assert_eq!(ui_body["result"]["verified_hmac"], true);
    assert_eq!(ui_body["result"]["caller_source"], "ui");
    assert_eq!(ui_body["ui_resource"], "ui://acme-companion/risk-card");

    // 8b. Invoke from Automation Engine via AutomationHost bridge
    let auto_out = compasify_automation::host::current()
        .invoke_app_tool(
            owner.id,
            proj.id,
            "acme-companion".into(),
            "summarize_risk".into(),
            json!({"trigger": "issue_created"}),
            None,
        )
        .await?;
    assert_eq!(auto_out["result"]["verified_hmac"], true);
    assert_eq!(auto_out["result"]["caller_source"], "automation");

    // 8c. Invoke from AI Agent / MCP: `auto` succeeds, `require_approval` is blocked (403) unless dry_run
    let mcp_ok = tool_registry::invoke_tool(
        &owner,
        &proj,
        tool_registry::InvokeToolInput {
            app_id: "acme-companion".into(),
            tool_name: "summarize_risk".into(),
            arguments: json!({"via": "mcp"}),
            dry_run: false,
            issue_id: None,
            caller_source: "mcp".into(),
        },
    )
    .await?;
    assert_eq!(mcp_ok["result"]["caller_source"], "mcp");

    let mcp_blocked = tool_registry::invoke_tool(
        &owner,
        &proj,
        tool_registry::InvokeToolInput {
            app_id: "acme-companion".into(),
            tool_name: "deploy_release".into(),
            arguments: json!({"env": "prod"}),
            dry_run: false,
            issue_id: None,
            caller_source: "mcp".into(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(mcp_blocked.status().as_u16(), 403);

    let mcp_dry = tool_registry::invoke_tool(
        &owner,
        &proj,
        tool_registry::InvokeToolInput {
            app_id: "acme-companion".into(),
            tool_name: "deploy_release".into(),
            arguments: json!({"env": "prod"}),
            dry_run: true,
            issue_id: None,
            caller_source: "mcp".into(),
        },
    )
    .await?;
    assert_eq!(mcp_dry["dry_run"], true);

    // Verify remote mock received all 3 live signed calls (ui, automation, mcp)
    let recorded = seen_calls.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![
            "summarize_risk:ui".to_owned(),
            "summarize_risk:automation".to_owned(),
            "summarize_risk:mcp".to_owned(),
        ]
    );

    // 9. Org capability blocklist blocks `http:outbound` tool
    app.put("/admin/managed-apps/policy")
        .acting_as(&owner)
        .json(json!({
            "blocked_capabilities": ["http:outbound"],
            "max_calls_per_minute": 100,
            "max_calls_per_day": 5000
        }))
        .await
        .assert_ok();
    app.post(&format!("/projects/{}/apps/tools/invoke", proj.id))
        .acting_as(&owner)
        .json(json!({
            "app_id": "acme-companion",
            "tool_name": "deploy_release",
            "arguments": {}
        }))
        .await
        .assert_status(403);

    // 10. Org per-minute quota triggers 429
    app.put("/admin/managed-apps/policy")
        .acting_as(&owner)
        .json(json!({
            "blocked_capabilities": [],
            "max_calls_per_minute": 2,
            "max_calls_per_day": 5000
        }))
        .await
        .assert_ok();
    app.post(&format!("/projects/{}/apps/tools/invoke", proj.id))
        .acting_as(&owner)
        .json(json!({
            "app_id": "acme-companion",
            "tool_name": "summarize_risk",
            "arguments": {}
        }))
        .await
        .assert_status(429);

    // 11. Observability endpoint reports per-app call counts, error rate, and p95 latency
    let obs_res = app.get("/admin/managed-apps/observability").acting_as(&owner).await;
    obs_res.assert_ok();
    let obs_body: Value = obs_res.json();
    let apps_metrics = obs_body["metrics"].as_array().unwrap();
    assert_eq!(apps_metrics.len(), 1);
    assert_eq!(apps_metrics[0]["app_id"], "acme-companion");
    assert!(apps_metrics[0]["total_calls"].as_i64().unwrap() >= 3);
    assert!(apps_metrics[0]["p95_latency_ms"].as_f64().unwrap() >= 0.0);
    assert!(!obs_body["recent_invocations"].as_array().unwrap().is_empty());

    Ok(())
}
