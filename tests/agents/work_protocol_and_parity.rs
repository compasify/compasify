use std::sync::{Arc, Mutex};

use app::actions::agent_webhooks;
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::listeners::automation_triggers::dispatch_single_automation_rule;
use app::models::{
    AgentAccount, AgentDelivery, AutomationRule, DevIntegration, DevLinkKind, DevProvider, Issue, IssueActivity,
    IssueDevLink, IssueType, OrgRole, OrganizationMember, Page, PageAccess, PageLog, PageLogEntityType,
    PersonalApiToken, PluginInstallation, Project, ProjectPage, ProjectRole, ProjectRoleAssignment, SignalEvent,
    SubjectType, User, WorkflowTransition,
};
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn create_human_token(user: &User, name: &str) -> laravel::Result<String> {
    let raw = format!("jc_m11_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn setup_project(
    app: &Application,
) -> laravel::Result<(
    User,
    User,
    app::models::Organization,
    Project,
    ProjectRole,
    IssueType,
    String,
)> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Agent Protocol Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "AGT", "name": "Agent Platform", "template": "scrum" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("AGT"))
        .await?
        .expect("project created");
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("developers role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .expect("task issue type");
    let owner_token = create_human_token(&owner, "Owner Token").await?;
    Ok((owner, member, org, project, dev_role, task_type, owner_token))
}

async fn create_agent(
    app: &Application,
    owner: &User,
    project: &Project,
    role: &ProjectRole,
    name: &str,
    skills: &[&str],
    scopes: &[&str],
) -> laravel::Result<(AgentAccount, String)> {
    let created: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(owner)
        .json(json!({
            "name": name,
            "project_role_id": role.id,
            "expires_in_days": 7,
            "skills": skills,
            "scopes": scopes,
        }))
        .await
        .assert_created()
        .json();
    let token = created["plaintext_token"].as_str().expect("plaintext_token").to_owned();
    let account_id = created["agent"]["id"].as_u64().expect("agent id");
    let account = AgentAccount::find_or_fail(account_id).await?;
    Ok((account, token))
}

#[laravel::test(app = app::testing::create)]
async fn mentions_and_comment_mention_events_for_issues_and_docs(app: Application) -> laravel::Result<()> {
    let (owner, _member, org, project, dev_role, task_type, owner_token) = setup_project(&app).await?;
    let (active_agent, agent_token) = create_agent(
        &app,
        &owner,
        &project,
        &dev_role,
        "Rust Reviewer",
        &["rust", "security"],
        &["read:issues", "read:projects", "read:docs", "work:events"],
    )
    .await?;
    let (revoked_agent, _) = create_agent(
        &app,
        &owner,
        &project,
        &dev_role,
        "Revoked Bot",
        &["rust"],
        &["read:issues", "work:events"],
    )
    .await?;
    app.delete(format!("/projects/{}/agents/{}", project.id, revoked_agent.id))
        .acting_as(&owner)
        .await
        .assert_no_content();

    // Mentions search finds active project agent by skill tag and excludes revoked agent.
    let mention_res: Value = app
        .get(format!("/mentions/search?q=security&project_id={}", project.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    let users = mention_res["users"].as_array().expect("users array");
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["id"], active_agent.user_id);
    assert_eq!(users[0]["is_agent"], true);
    assert_eq!(users[0]["skills"], json!(["rust", "security"]));

    let rust_mentions: Value = app
        .get(format!("/mentions/search?q=rust&project_id={}", project.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    let rust_ids: Vec<u64> = rust_mentions["users"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|u| u["id"].as_u64())
        .collect();
    assert!(rust_ids.contains(&active_agent.user_id));
    assert!(!rust_ids.contains(&revoked_agent.user_id));

    // Subscribe active agent to comment.mentioned.
    app.post("/api/v1/agent-events/subscriptions")
        .token(&agent_token)
        .json(json!({ "event_kind": "comment.mentioned", "enabled": true }))
        .await
        .assert_ok();

    // Create an issue and post an API comment mentioning the agent via TipTap mention node.
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Review mention queue",
        }))
        .await
        .assert_created()
        .json();
    let issue_key = issue["key"].as_str().unwrap();

    let mention_doc = json!({
        "type": "doc",
        "content": [{
            "type": "paragraph",
            "content": [
                { "type": "mention", "attrs": { "id": active_agent.user_id.to_string(), "label": "Rust Reviewer" } },
                { "type": "text", "text": " please inspect this issue" }
            ]
        }]
    });
    app.post(format!("/api/v1/issues/{issue_key}/comments"))
        .token(&owner_token)
        .json(json!({ "body_json": mention_doc }))
        .await
        .assert_created();

    let ready: Value = app
        .get("/api/v1/agent-events/ready")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    let events = ready["data"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_kind"], "comment.mentioned");
    assert_eq!(events[0]["issue_key"], issue_key);
    assert_eq!(events[0]["payload"]["source"], "issue_comment");

    // Claim and ack the signal delivery.
    let delivery_id = events[0]["delivery_id"].as_i64().unwrap();
    let claimed: Value = app
        .post("/api/v1/agent-events/claim")
        .token(&agent_token)
        .json(json!({ "delivery_id": delivery_id, "attempts": 0 }))
        .await
        .assert_ok()
        .json();
    let receipt = claimed["receipt"].as_str().unwrap();
    assert_eq!(claimed["attempts"], 1);

    app.post("/api/v1/agent-events/settle")
        .token(&agent_token)
        .json(json!({ "delivery_id": delivery_id, "receipt": receipt, "outcome": "ack" }))
        .await
        .assert_ok();

    let after_ack: Value = app
        .get("/api/v1/agent-events/ready")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    assert!(after_ack["data"].as_array().unwrap().is_empty());

    // Create a visible project doc and a private doc; mention agent on both.
    let public_page = create!(Page {
        organization_id: org.id,
        title: "Agent Architecture Spec",
        slug: "agent-architecture-spec",
        access: PageAccess::Public,
        owned_by_id: owner.id,
        created_by_id: owner.id,
        updated_by_id: owner.id,
    })
    .await?;
    create!(ProjectPage {
        organization_id: org.id,
        project_id: project.id,
        page_id: public_page.id,
    })
    .await?;

    let private_page = create!(Page {
        organization_id: org.id,
        title: "Owner Private Notes",
        slug: "owner-private-notes",
        access: PageAccess::Private,
        owned_by_id: owner.id,
        created_by_id: owner.id,
        updated_by_id: owner.id,
    })
    .await?;
    create!(ProjectPage {
        organization_id: org.id,
        project_id: project.id,
        page_id: private_page.id,
    })
    .await?;

    for page_id in [public_page.id, private_page.id] {
        app.post(format!("/docs/{page_id}/comments"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({ "body_json": mention_doc }))
            .await
            .assert_created();
    }

    let doc_ready: Value = app
        .get("/api/v1/agent-events/ready")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    let doc_events = doc_ready["data"].as_array().unwrap();
    assert_eq!(doc_events.len(), 1, "private page mention must not be delivered");
    assert_eq!(doc_events[0]["event_kind"], "comment.mentioned");
    assert_eq!(doc_events[0]["page_id"], public_page.id);
    assert_eq!(doc_events[0]["payload"]["source"], "page_comment");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn workflow_post_function_and_automation_auto_assign_agent(app: Application) -> laravel::Result<()> {
    let (owner, _member, org, project, dev_role, task_type, owner_token) = setup_project(&app).await?;
    let (agent, agent_token) = create_agent(
        &app,
        &owner,
        &project,
        &dev_role,
        "Triage Agent",
        &["triage"],
        &["read:issues", "read:projects", "work:events"],
    )
    .await?;

    app.post("/api/v1/agent-events/subscriptions")
        .token(&agent_token)
        .json(json!({ "event_kind": "issue.assigned", "enabled": true }))
        .await
        .assert_ok();

    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Auto-assign on transition",
        }))
        .await
        .assert_created()
        .json();
    let issue_id = issue["id"].as_u64().unwrap();
    let issue_key = issue["key"].as_str().unwrap();

    // Add assign_to_agent post-function to an available transition.
    let available: Value = app
        .get(format!("/api/v1/issues/{issue_key}/transitions"))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    let target = available["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["allowed"] == true && t["requires_screen"] == false && t["to_status_id"] != issue["status_id"])
        .expect("available transition");
    let mut transition = WorkflowTransition::find_or_fail(target["id"].as_u64().unwrap()).await?;
    update!(transition {
        post_functions: json!([{ "type": "assign_to_agent", "skill": "triage" }])
    })
    .await?;

    app.post(format!("/api/v1/issues/{issue_key}/transitions"))
        .token(&owner_token)
        .json(json!({ "transition_id": transition.id }))
        .await
        .assert_ok();

    let updated = Issue::find_or_fail(issue_id).await?;
    assert_eq!(updated.assignee_id, Some(agent.user_id));

    let ready: Value = app
        .get("/api/v1/agent-events/ready")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    assert!(
        ready["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event_kind"] == "issue.assigned" && e["issue_key"] == issue_key),
        "assign_to_agent post-function should enqueue issue.assigned"
    );

    // Automation rule with mode="agent" assigns a second issue by skill.
    let issue2: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Auto-assign via automation",
        }))
        .await
        .assert_created()
        .json();
    let issue2_id = issue2["id"].as_u64().unwrap();

    let rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Assign triage agent",
        is_enabled: true,
        actor_user_id: owner.id,
        trigger_type: "issue_created",
        rule_tree: json!({
            "conditions": [],
            "actions": [
                { "type": "assign", "mode": "agent", "skill": "triage" }
            ]
        }),
    })
    .await?;

    dispatch_single_automation_rule(&rule, Some(issue2_id), "issue_created", json!({}), 0).await?;

    let assigned2 = Issue::find_or_fail(issue2_id).await?;
    assert_eq!(assigned2.assignee_id, Some(agent.user_id));

    // Revoking agent prevents subsequent automation assignment from assigning revoked user.
    app.delete(format!("/projects/{}/agents/{}", project.id, agent.id))
        .acting_as(&owner)
        .await
        .assert_no_content();

    let issue3: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Should not assign revoked agent",
        }))
        .await
        .assert_created()
        .json();
    let issue3_id = issue3["id"].as_u64().unwrap();

    dispatch_single_automation_rule(&rule, Some(issue3_id), "issue_created", json!({}), 0).await?;

    assert_eq!(Issue::find_or_fail(issue3_id).await?.assignee_id, None);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn seven_event_kinds_sse_stream_and_signed_push_webhook(app: Application) -> laravel::Result<()> {
    let (owner, _member, org, project, dev_role, _task_type, owner_token) = setup_project(&app).await?;
    let (agent, agent_token) = create_agent(
        &app,
        &owner,
        &project,
        &dev_role,
        "Protocol Bot",
        &["ops"],
        &[
            "read:issues",
            "read:projects",
            "read:docs",
            "write:projects",
            "work:events",
        ],
    )
    .await?;
    let (_readonly_agent, readonly_token) = create_agent(
        &app,
        &owner,
        &project,
        &dev_role,
        "Readonly Event Bot",
        &["ops"],
        &["read:issues", "work:events"],
    )
    .await?;

    // Subscribe to all 7 work protocol event kinds; reject unknown kind.
    for kind in AgentDelivery::ALL_EVENT_KINDS {
        app.post("/api/v1/agent-events/subscriptions")
            .token(&agent_token)
            .json(json!({ "event_kind": kind, "enabled": true }))
            .await
            .assert_ok();
    }
    app.post("/api/v1/agent-events/subscriptions")
        .token(&agent_token)
        .json(json!({ "event_kind": "unknown.event", "enabled": true }))
        .await
        .assert_unprocessable();

    let subs: Value = app
        .get("/api/v1/agent-events/subscriptions")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(subs["subscriptions"].as_array().unwrap().len(), 7);

    // Emit doc.updated via API doc update (listener -> agent_signal_deliveries).
    let page = create!(Page {
        organization_id: org.id,
        title: "Runbook v1",
        slug: "runbook-v1",
        access: PageAccess::Public,
        owned_by_id: owner.id,
        created_by_id: owner.id,
        updated_by_id: owner.id,
    })
    .await?;
    create!(ProjectPage {
        organization_id: org.id,
        project_id: project.id,
        page_id: page.id,
    })
    .await?;

    app.patch(format!("/api/v1/docs/{}", page.id))
        .token(&owner_token)
        .json(json!({ "title": "Runbook v2", "content_markdown": "# Updated" }))
        .await
        .assert_ok();

    // Emit approval.resolved, schedule.triggered, and deal.won signals.
    let approval_ids = AgentDelivery::enqueue_signal(SignalEvent {
        organization_id: org.id,
        project_id: project.id,
        event_kind: AgentDelivery::APPROVAL_RESOLVED,
        event_key: "approval:9001:approved".to_owned(),
        target_agent_user_ids: Some(vec![agent.user_id]),
        issue_id: None,
        page_id: None,
        payload_json: json!({ "approval_id": 9001, "state": "approved" }),
    })
    .await?;
    assert_eq!(approval_ids.len(), 1);

    let sched_ids = AgentDelivery::enqueue_signal(SignalEvent {
        organization_id: org.id,
        project_id: project.id,
        event_kind: AgentDelivery::SCHEDULE_TRIGGERED,
        event_key: "schedule:42:run-1".to_owned(),
        target_agent_user_ids: None,
        issue_id: None,
        page_id: None,
        payload_json: json!({ "rule_id": 42, "run_id": 1 }),
    })
    .await?;
    assert_eq!(sched_ids.len(), 1);

    let deal_ids = AgentDelivery::enqueue_deal_won(
        org.id,
        project.id,
        777,
        "Enterprise Annual Plan",
        12_000_000,
        json!({ "tier": "enterprise" }),
    )
    .await?;
    assert_eq!(deal_ids.len(), 1);
    // Dedupe on same deal_id:
    assert!(
        AgentDelivery::enqueue_deal_won(org.id, project.id, 777, "Enterprise Annual Plan", 12_000_000, json!({}))
            .await?
            .is_empty()
    );

    // Authenticated SSE stream (?once=true) emits text/event-stream frames and honors Last-Event-ID.
    let sse_resp = app
        .get("/api/v1/agent-events/stream?once=true")
        .token(&agent_token)
        .await;
    sse_resp.assert_ok();
    let ct = sse_resp.header("content-type").expect("content-type header").to_owned();
    assert!(ct.starts_with("text/event-stream"), "unexpected content-type: {ct}");
    let body = sse_resp.text();
    assert!(
        body.contains("event: doc.updated"),
        "missing doc.updated in SSE: {body}"
    );
    assert!(
        body.contains("event: approval.resolved"),
        "missing approval.resolved in SSE: {body}"
    );
    assert!(
        body.contains("event: schedule.triggered"),
        "missing schedule.triggered in SSE: {body}"
    );
    assert!(body.contains("event: deal.won"), "missing deal.won in SSE: {body}");

    // Resuming with Last-Event-ID = sched_ids[0] omits earlier events and emits deal.won.
    let resumed_body = app
        .get("/api/v1/agent-events/stream?once=true")
        .token(&agent_token)
        .header("Last-Event-ID", sched_ids[0].to_string())
        .await
        .assert_ok()
        .text();
    assert!(
        !resumed_body.contains("event: approval.resolved"),
        "resumed stream must skip older IDs"
    );
    assert!(
        resumed_body.contains("event: deal.won"),
        "resumed stream must include newer deal.won"
    );

    // Push webhook security: agent without write:projects gets 403; loopback URL without allowlist gets 422.
    app.put("/api/v1/agent-events/webhook")
        .token(&readonly_token)
        .json(json!({ "url": "https://example.org/hook" }))
        .await
        .assert_status(403);
    app.put("/api/v1/agent-events/webhook")
        .token(&agent_token)
        .json(json!({ "url": "http://127.0.0.1:19999/hook" }))
        .await
        .assert_unprocessable();

    // Start local HTTP receiver and configure webhook with explicit admin SSRF allowlist for 127.0.0.1.
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    type CapturedDelivery = (String, String, Vec<u8>);
    let captured: Arc<Mutex<Vec<CapturedDelivery>>> = Arc::new(Mutex::new(Vec::new()));
    let cap_clone = Arc::clone(&captured);
    let server_task = tokio::spawn(async move {
        for _ in 0..2 {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            let header_end = loop {
                let n = sock.read(&mut chunk).await.unwrap_or(0);
                if n == 0 {
                    break None;
                }
                raw.extend_from_slice(&chunk[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break Some(pos + 4);
                }
            };
            let Some(h_end) = header_end else { continue };
            let headers = String::from_utf8_lossy(&raw[..h_end]).to_string();
            let content_len = headers
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.trim()
                        .eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            while raw.len() < h_end + content_len {
                let n = sock.read(&mut chunk).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            let body = raw[h_end..h_end + content_len].to_vec();
            let event = headers
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.trim()
                        .eq_ignore_ascii_case("x-compasify-event")
                        .then(|| v.trim().to_owned())
                })
                .unwrap_or_default();
            let sig = headers
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.trim()
                        .eq_ignore_ascii_case("x-compasify-signature-256")
                        .then(|| v.trim().to_owned())
                })
                .unwrap_or_default();
            cap_clone.lock().unwrap().push((event, sig, body));
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
        }
    });

    let created_wh = agent_webhooks::upsert_for_agent(
        &agent,
        owner.id,
        &format!("http://{addr}/agent-hook"),
        None,
        Some(vec!["127.0.0.1".to_owned()]),
        true,
    )
    .await?;
    let secret = created_wh["signing_secret"]
        .as_str()
        .expect("one-time signing_secret")
        .to_owned();
    assert!(secret.starts_with("whsec_"));

    // GET never returns plaintext secret.
    let shown: Value = app
        .get("/api/v1/agent-events/webhook")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(shown["webhook"]["has_secret"], true);
    assert!(shown["webhook"].get("signing_secret").is_none());

    // Ping test endpoint + automatic deal.won push delivery.
    let ping_res: Value = app
        .post("/api/v1/agent-events/webhook/test")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(ping_res["delivered"], true);
    assert_eq!(ping_res["status"], 200);

    AgentDelivery::enqueue_deal_won(org.id, project.id, 888, "Expansion Deal", 500_000, json!({})).await?;
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), server_task).await;

    {
        let deliveries = captured.lock().unwrap();
        assert_eq!(deliveries.len(), 2);
        assert_eq!(deliveries[0].0, "agent.webhook.ping");
        assert_eq!(deliveries[0].1, agent_webhooks::sign_payload(&secret, &deliveries[0].2));
        assert_eq!(deliveries[1].0, "deal.won");
        assert_eq!(deliveries[1].1, agent_webhooks::sign_payload(&secret, &deliveries[1].2));
    }

    // Delete webhook via API.
    app.delete("/api/v1/agent-events/webhook")
        .token(&agent_token)
        .await
        .assert_ok();
    let after_del: Value = app
        .get("/api/v1/agent-events/webhook")
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    assert!(after_del["webhook"].is_null());
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn enhanced_handoff_schema_and_parity_api_and_http_mcp(app: Application) -> laravel::Result<()> {
    let (owner, _member, org, project, dev_role, task_type, owner_token) = setup_project(&app).await?;
    let (agent, agent_token) = create_agent(
        &app,
        &owner,
        &project,
        &dev_role,
        "Full Parity Agent",
        &["fullstack"],
        &[
            "read:issues",
            "write:issues",
            "read:projects",
            "write:projects",
            "read:docs",
            "write:docs",
            "work:runs",
            "work:events",
        ],
    )
    .await?;

    // Create an issue assigned to the agent so we can start an active agent_run.
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&owner_token)
        .json(json!({
            "project_id": project.id,
            "issue_type_id": task_type.id,
            "summary": "Implement handoff schema",
            "assignee_id": agent.user_id,
        }))
        .await
        .assert_created()
        .json();
    let issue_id = issue["id"].as_u64().unwrap();
    let issue_key = issue["key"].as_str().unwrap();

    // Agent Docs write without X-Agent-Run-Id is rejected (403); with an active agent_run it succeeds.
    app.post(format!("/api/v1/projects/{}/docs", project.id))
        .token(&agent_token)
        .json(json!({
            "title": "Blocked without run",
            "content_markdown": "# Nope",
            "access": "public"
        }))
        .await
        .assert_status(403);

    let lease: Value = app
        .post(format!("/api/v1/issues/{issue_key}/lease"))
        .token(&agent_token)
        .json(json!({ "lease_ttl": 300 }))
        .await
        .assert_ok()
        .json();
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(&agent_token)
        .json(json!({ "issue_id": issue_id, "lease_id": lease["id"] }))
        .await
        .assert_ok()
        .json();
    let run_id = run["id"].as_u64().expect("agent run id").to_string();

    // Agent with write:docs + active agent_run can create and update a project Native Doc via API v1.
    let created_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", project.id))
        .token(&agent_token)
        .header("X-Agent-Run-Id", &run_id)
        .json(json!({
            "title": "Handoff Design Doc",
            "content_markdown": "# Design\nReady for implementation.",
            "access": "public"
        }))
        .await
        .assert_created()
        .json();
    let doc_id = created_doc["id"].as_u64().expect("doc id");

    app.patch(format!("/api/v1/docs/{doc_id}"))
        .token(&agent_token)
        .header("X-Agent-Run-Id", &run_id)
        .json(json!({ "title": "Handoff Design Doc v2" }))
        .await
        .assert_ok();

    // Upload attachment, link a PR dev link, and link the Native Doc.

    let upload: Value = app
        .post(format!("/api/v1/issues/{issue_key}/attachments"))
        .token(&owner_token)
        .attach("file", Attachment::from_data(b"spec content".as_slice(), "spec.md"))
        .await
        .assert_created()
        .json();
    let attachment_id = upload["id"].as_u64().unwrap();

    let dev_int = create!(DevIntegration {
        organization_id: org.id,
        provider: DevProvider::Github,
        name: "GitHub Main",
        webhook_secret: "dev-hook-secret-12345",
        is_active: true,
    })
    .await?;
    let pr_link = create!(IssueDevLink {
        issue_id,
        dev_integration_id: dev_int.id,
        kind: DevLinkKind::PullRequest,
        external_id: "pr-42",
        title: "feat: implement handoff",
        url: "https://github.com/example/repo/pull/42",
        repo_name: "example/repo",
        branch_name: Some("feat/handoff"),
        status: "open",
        author_name: Some("agent"),
        metadata: json!({}),
        occurred_at: laravel::now(),
    })
    .await?;
    create!(PageLog {
        organization_id: org.id,
        page_id: doc_id,
        entity_type: PageLogEntityType::Issue,
        entity_identifier: Some(issue_key),
        entity_id: Some(issue_id),
        target_issue_id: Some(issue_id),
        target_page_id: None,
        created_by_id: Some(owner.id),
    })
    .await?;

    // Configure enhanced handoff contract with inputs + attachment + pr_link + doc_link.
    let available: Value = app
        .get(format!("/api/v1/issues/{issue_key}/transitions"))
        .token(&owner_token)
        .await
        .assert_ok()
        .json();
    let target = available["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["allowed"] == true && t["requires_screen"] == false && t["to_status_id"] != issue["status_id"])
        .expect("available transition");
    let mut transition = WorkflowTransition::find_or_fail(target["id"].as_u64().unwrap()).await?;
    update!(transition {
        validators: json!([{
            "type": "handoff",
            "version": 1,
            "inputs": ["docs", "dev_links"],
            "outputs": ["spec", "pr_link", "doc_link"]
        }])
    })
    .await?;

    // Verify GET /api/v1/projects/{project}/workflows exposes the parsed handoff schema.
    let workflows_res: Value = app
        .get(format!("/api/v1/projects/{}/workflows", project.id))
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    let wf_transitions = workflows_res["workflows"][0]["transitions"].as_array().unwrap();
    let wf_tr = wf_transitions
        .iter()
        .find(|t| t["id"] == transition.id)
        .expect("transition in workflows response");
    assert_eq!(
        wf_tr["handoff"],
        json!({ "version": 1, "inputs": ["docs", "dev_links"], "outputs": ["spec", "pr_link", "doc_link"] })
    );

    // Missing pr_link/doc_link fails validation (422); valid evidence passes (200).
    app.post(format!("/api/v1/issues/{issue_key}/transitions"))
        .token(&owner_token)
        .json(json!({
            "transition_id": transition.id,
            "fields": { "handoff": { "spec": attachment_id, "pr_link": 999999, "doc_link": doc_id } }
        }))
        .await
        .assert_unprocessable();

    app.post(format!("/api/v1/issues/{issue_key}/transitions"))
        .token(&owner_token)
        .json(json!({
            "transition_id": transition.id,
            "fields": { "handoff": { "spec": attachment_id, "pr_link": pr_link.id, "doc_link": doc_id } }
        }))
        .await
        .assert_ok();

    let handoff_log =
        IssueActivity::first_where(IssueActivity::issue_id.eq(issue_id) & IssueActivity::field_name.eq("handoff"))
            .await?
            .expect("handoff activity recorded");
    assert_eq!(
        handoff_log.new_value.as_ref().unwrap()["inputs"],
        json!(["docs", "dev_links"])
    );

    // Verify GET /api/v1/issues/{key}/dev-links returns verified PR and linked Native Doc.
    let dev_links_res: Value = app
        .get(format!("/api/v1/issues/{issue_key}/dev-links"))
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(dev_links_res["dev_links"].as_array().unwrap().len(), 1);
    assert_eq!(dev_links_res["dev_links"][0]["external_id"], "pr-42");
    assert_eq!(dev_links_res["doc_links"].as_array().unwrap().len(), 1);
    assert_eq!(dev_links_res["doc_links"][0]["id"], doc_id);

    // Verify GET /api/v1/projects/{project}/apps/tools exposes enabled integrations without leaking secrets/config.
    create!(PluginInstallation {
        organization_id: org.id,
        project_id: Some(project.id),
        plugin_id: "slack-notifier",
        display_name: "Slack Notifier",
        category: "chat",
        enabled: true,
        config_json: json!({ "channel": "#ops", "internal_token": "never-leak" }),
        secrets_ciphertext: Some("ciphertext-secret"),
        ssrf_allowlist: DbJson(vec!["10.0.0.1".to_owned()]),
    })
    .await?;

    let tools_res: Value = app
        .get(format!("/api/v1/projects/{}/apps/tools", project.id))
        .token(&agent_token)
        .await
        .assert_ok()
        .json();
    let integrations = tools_res["integrations"].as_array().unwrap();
    assert_eq!(integrations.len(), 1);
    assert_eq!(integrations[0]["plugin_id"], "slack-notifier");
    assert!(!tools_res.to_string().contains("never-leak"));
    assert!(!tools_res.to_string().contains("ciphertext-secret"));

    // Verify Streamable HTTP /mcp dispatches the new parity tools for this agent's scoped project.
    let _env = crate::EnvRestore::set(&[
        ("COMPASIFY_MCP_HTTP_ENABLED", "true".to_owned()),
        ("COMPASIFY_MCP_LOOPBACK_HTTP", "true".to_owned()),
        ("COMPASIFY_MCP_ALLOWED_ORIGINS", "https://allowed.example".to_owned()),
    ])
    .await;

    let list_res: Value = app
        .post("/mcp")
        .token(&agent_token)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string())
        .await
        .assert_ok()
        .json();
    let tool_names: Vec<&str> = list_res["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for expected in [
        "project_workflows",
        "issue_dev_links",
        "project_app_tools",
        "schedule_evm",
    ] {
        assert!(tool_names.contains(&expected), "missing HTTP /mcp tool {expected}");
    }

    let wf_call: Value = app
        .post("/mcp")
        .token(&agent_token)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(
            json!({
                "jsonrpc":"2.0","id":2,"method":"tools/call",
                "params":{"name":"project_workflows","arguments":{"project_id":project.id}}
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .json();
    assert!(wf_call["result"].get("isError").is_none());
    assert!(
        wf_call["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("handoff")
    );

    let dev_call: Value = app
        .post("/mcp")
        .token(&agent_token)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(
            json!({
                "jsonrpc":"2.0","id":3,"method":"tools/call",
                "params":{"name":"issue_dev_links","arguments":{"key":issue_key}}
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .json();
    assert!(dev_call["result"].get("isError").is_none());
    assert!(
        dev_call["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("pr-42")
    );

    let app_call: Value = app
        .post("/mcp")
        .token(&agent_token)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(
            json!({
                "jsonrpc":"2.0","id":4,"method":"tools/call",
                "params":{"name":"project_app_tools","arguments":{"project_id":project.id}}
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .json();
    assert!(app_call["result"].get("isError").is_none());
    assert!(
        app_call["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("slack-notifier")
    );
    Ok(())
}
