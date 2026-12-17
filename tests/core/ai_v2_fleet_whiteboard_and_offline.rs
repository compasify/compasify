use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{Comment, DefaultAssignee, IssueType, Organization, ProjectTemplate, User};
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = app::testing::create)]
async fn ai_v2_semantic_budget_guardrail_agent_fleet_ssrf_whiteboard_and_offline_sync_work(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "AI Ubiquity Org", None).await?;
    let org_loaded = Organization::find_or_fail(org.id).await?;
    let project = create_project(CreateProjectParams {
        organization: &org_loaded,
        creator: &owner,
        key: "AIX",
        name: "AI Platform",
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;

    let issue_type = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id) & IssueType::is_subtask.eq(false))
        .first()
        .await?
        .expect("issue type");

    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: issue_type.id,
        status_id: None,
        priority_id: None,
        summary: "PostgreSQL connection pool exhaustion during peak checkout".to_owned(),
        description_json: None,
        assignee_id: Some(owner.id),
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: Some(5.0),
        original_estimate_minutes: Some(480),
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    // 1. Workspace Semantic Index + Cross-Entity Search + Real-Time Duplicate Detection (Air-gapped Local/Ollama)
    app.post("/ai/semantic/index")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "project_id": project.id,
            "entity_type": "issue",
            "entity_id": issue.id,
            "title": issue.summary,
            "content_text": "Checkout API hits database pool saturation under flash sale traffic"
        }))
        .await
        .assert_status(201);

    let search_res = app
        .post("/ai/semantic/search")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "query": "database connection pool checkout saturation" }))
        .await;
    search_res.assert_status(200);
    assert_eq!(search_res.json()["results"][0]["entity_id"], issue.id);

    let dup_res = app
        .post(format!("/projects/{}/ai/duplicates", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "PostgreSQL connection pool exhaustion in checkout" }))
        .await;
    dup_res.assert_status(200);
    assert_eq!(dup_res.json()["duplicates"][0]["id"], issue.id);

    // 2. Project AI Token Budget Guardrail + AI Automation Evaluate + AI Autofill + Inline Writing Assist
    app.put(format!("/projects/{}/ai/budget", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "monthly_token_limit": 250,
            "max_requests_per_hour": 10,
            "provider": "ollama",
            "model_name": "llama3.2",
            "is_enabled": true
        }))
        .await
        .assert_status(200);

    let eval_ok = app
        .post(format!("/projects/{}/ai/evaluate", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "prompt": "Classify outage severity", "estimated_tokens": 100 }))
        .await;
    eval_ok.assert_status(200);
    assert_eq!(eval_ok.json()["structured_output"]["severity"], "critical");

    // Autofill uses 120 tokens (total 220 <= 250) -> succeeds!
    app.post(format!("/issues/{}/ai/autofill", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "field_key": "root_cause_summary", "prompt_template": "Summarize root cause" }))
        .await
        .assert_status(201);

    // Next AI step asks for 100 tokens (220 + 100 = 320 > 250) -> blocked by budget guardrail (429)!
    app.post(format!("/projects/{}/ai/evaluate", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "prompt": "Exceed budget", "estimated_tokens": 100 }))
        .await
        .assert_status(429);

    let write_res = app
        .post("/ai/writing-assist")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "mode": "acceptance_criteria", "text": "Support offline comment queue" }))
        .await;
    write_res.assert_status(200);
    assert!(write_res.json()["result"].as_str().unwrap().contains("Given"));

    // 3. Live AgentSession + External MCP SSRF Guard + Org Fleet Console + Safe Markdown Agentic Workflow
    let sess = app
        .post(format!("/issues/{}/agent-sessions", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "status": "reading_docs", "current_step": "Reading database architecture ADR" }))
        .await;
    sess.assert_status(201);
    let sess_id = sess.json()["session"]["id"].as_u64().unwrap();

    let sess_up = app
        .patch(format!("/agent-sessions/{sess_id}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(
            json!({ "status": "waiting_approval", "current_step": "Proposing pool limit patch", "tokens_delta": 450 }),
        )
        .await;
    sess_up.assert_status(200);
    assert_eq!(sess_up.json()["session"]["status"], "waiting_approval");
    assert_eq!(sess_up.json()["session"]["tokens_used"], 450);

    // SSRF guard MUST block localhost, IPv6-mapped loopback, & AWS metadata IP (422)
    app.post("/admin/mcp-servers")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "name": "Bad Loopback", "endpoint_url": "http://127.0.0.1:8080/mcp" }))
        .await
        .assert_status(422);
    app.post("/admin/mcp-servers")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "name": "Bad IPv6 Loopback", "endpoint_url": "http://[::ffff:127.0.0.1]:8080/mcp" }))
        .await
        .assert_status(422);
    app.post("/admin/mcp-servers")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "name": "Bad Metadata", "endpoint_url": "http://169.254.169.254/latest/meta-data" }))
        .await
        .assert_status(422);

    // Public HTTPS MCP Server passes SSRF check!
    app.post("/admin/mcp-servers")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Sentry MCP",
            "endpoint_url": "https://mcp.sentry.example.com/v1",
            "allowed_tools": ["list_issues"],
            "require_approval": true
        }))
        .await
        .assert_status(201);

    app.post(format!("/projects/{}/agentic-workflows", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Safe Triage Protocol",
            "markdown_spec": "# Triage\n- Read issue\n- Propose labels (approval required)",
            "read_only_default": true,
            "require_approval_for_writes": true
        }))
        .await
        .assert_status(201);

    let fleet = app
        .get("/admin/agent-fleet")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    fleet.assert_status(200);
    assert_eq!(fleet.json()["mcp_servers"].as_array().unwrap().len(), 1);
    assert_eq!(fleet.json()["total_tokens_used"], 670); // 450 session + 220 project budget

    // 4. Visual Whiteboard + 1-Click Sticky Note -> Issue
    let wb = app
        .post(format!("/projects/{}/whiteboards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "title": "Q4 Architecture Retro",
            "elements_json": [{ "id": "sticky-1", "type": "sticky", "x": 120, "y": 80, "text": "Add PgBouncer pooling" }]
        }))
        .await;
    wb.assert_status(201);
    let wb_id = wb.json()["whiteboard"]["id"].as_u64().unwrap();

    let conv = app
        .post(format!("/whiteboards/{wb_id}/sticky-to-issue"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "sticky_id": "sticky-1", "text": "Add PgBouncer pooling" }))
        .await;
    conv.assert_status(201);
    let created_issue_id = conv.json()["issue"]["id"].as_u64().unwrap();
    assert_eq!(
        conv.json()["whiteboard"]["elements_json"][0]["linked_issue_id"],
        created_issue_id
    );

    // 5. PWA Offline-First Sync Queue with strict Idempotency-Key deduplication (replay twice -> 1 comment!)
    let batch = json!({
        "mutations": [{
            "idempotency_key": "offline-comment-uuid-991",
            "operation_kind": "comment_issue",
            "issue_id": issue.id,
            "body": "Drafted while offline on flight"
        }]
    });
    let sync1 = app
        .post("/offline/sync")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(batch.clone())
        .await;
    sync1.assert_status(200);
    assert_eq!(sync1.json()["receipts"][0]["replayed"], false);

    let sync2 = app
        .post("/offline/sync")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(batch)
        .await;
    sync2.assert_status(200);
    assert_eq!(sync2.json()["receipts"][0]["replayed"], true);

    let comments = Comment::query().filter(Comment::issue_id.eq(issue.id)).get().await?;
    assert_eq!(comments.len(), 1);

    Ok(())
}
