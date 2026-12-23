use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    IssueType, OrgRole, Organization, OrganizationMember, PersonalApiToken, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
#[cfg(feature = "agent-runtime")]
use app::models::{Page, PageApprovalStatus, PageSpace, PageVerificationStatus};
#[cfg(feature = "agent-runtime")]
use laravel::db;
use laravel::db::Json as DbJson;
use laravel::model::create;
#[cfg(feature = "agent-runtime")]
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

async fn create_human_token(user: &User, name: &str, scopes: Vec<&str>) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &raw[..12],
        token_hash: &hash,
        scopes: DbJson(scopes.into_iter().map(str::to_owned).collect()),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

#[allow(dead_code)]
struct McpFixture {
    org: Organization,
    owner: User,
    dev: User,
    project: Project,
    other_project: Project,
    dev_role: ProjectRole,
    issue_type: IssueType,
    owner_token: String,
    agent_token: String,
    agent_user_id: u64,
    agent_account_id: u64,
}

async fn setup_fixture(app: &Application) -> laravel::Result<McpFixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "MCP Docs Org", Some("mcp-docs-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    for (key, name) in [("DOCS", "Docs Project"), ("OTHER", "Other Project")] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({ "key": key, "name": name, "template": "scrum" }))
            .await
            .assert_redirect();
    }

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DOCS"))
        .await?
        .unwrap();
    let other_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("OTHER"))
        .await?
        .unwrap();
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let owner_token = create_human_token(&owner, "owner-pat", vec!["read", "write", "read:docs", "write:docs"]).await?;

    let agent_res: Value = app
        .post(format!("/projects/{}/agents", project.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Docs Writer Agent",
            "project_role_id": dev_role.id,
            "skills": ["docs"],
            "expires_in_days": 30,
            "scopes": [
                "work:runs",
                "read:projects",
                "read:issues",
                "write:issues",
                "read:docs",
                "write:docs"
            ]
        }))
        .await
        .assert_status(201)
        .json();

    Ok(McpFixture {
        org,
        owner,
        dev,
        project,
        other_project,
        dev_role,
        issue_type,
        owner_token,
        agent_token: agent_res["plaintext_token"].as_str().unwrap().to_owned(),
        agent_user_id: agent_res["agent"]["user_id"].as_u64().unwrap(),
        agent_account_id: agent_res["agent"]["id"].as_u64().unwrap(),
    })
}

#[cfg(feature = "agent-runtime")]
struct EnvRestore {
    prev: Vec<(&'static str, Option<String>)>,
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

#[cfg(feature = "agent-runtime")]
impl EnvRestore {
    async fn set(vars: &[(&'static str, &str)]) -> Self {
        let guard = crate::MCP_ENV_LOCK.lock().await;
        let prev = vars.iter().map(|(k, _)| (*k, std::env::var(k).ok())).collect();
        for (k, v) in vars {
            // SAFETY: serialized via ENV_LOCK across tests in this binary.
            unsafe { std::env::set_var(k, v) };
        }
        Self { prev, _guard: guard }
    }
}

#[cfg(feature = "agent-runtime")]
impl Drop for EnvRestore {
    fn drop(&mut self) {
        for (k, prev) in &self.prev {
            // SAFETY: serialized via ENV_LOCK across tests in this binary.
            unsafe {
                match prev {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }
}

#[cfg(feature = "agent-runtime")]
async fn mcp_call(app: &Application, token: &str, id: u64, name: &str, arguments: Value) -> Value {
    let res: Value = app
        .post("/mcp")
        .token(token)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": { "name": name, "arguments": arguments }
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .json();
    res
}

#[cfg(feature = "agent-runtime")]
fn mcp_result_json(envelope: &Value) -> Value {
    assert_ne!(
        envelope["result"]["isError"],
        json!(true),
        "unexpected MCP tool error: {envelope}"
    );
    let text = envelope["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("missing MCP text content: {envelope}"));
    serde_json::from_str(text).expect("MCP JSON payload")
}

#[cfg(feature = "agent-runtime")]
#[derive(db::FromRow)]
struct ProvenanceRow {
    actor_type: String,
    correlation_id: Option<String>,
}

#[cfg(feature = "agent-runtime")]
#[derive(db::FromRow)]
struct PageActorRow {
    last_actor_type: String,
    last_correlation_id: Option<String>,
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = app::testing::create)]
async fn mcp_read_tools_enforce_permissions_and_docs_update_section_preserves_concurrent_edits(
    app: Application,
) -> laravel::Result<()> {
    let _env = EnvRestore::set(&[
        ("COMPASIFY_MCP_HTTP_ENABLED", "1"),
        ("COMPASIFY_MCP_LOOPBACK_HTTP", "1"),
        ("COMPASIFY_MCP_ALLOWED_ORIGINS", "https://allowed.example"),
    ])
    .await;

    let f = setup_fixture(&app).await?;

    // Start an active AgentRun bound to an assigned issue + lease
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&f.owner_token)
        .json(json!({
            "project_id": f.project.id,
            "issue_type_id": f.issue_type.id,
            "summary": "Update docs for v2",
            "assignee_id": f.agent_user_id
        }))
        .await
        .assert_status(201)
        .json();
    let lease: Value = app
        .post(format!("/api/v1/issues/{}/lease", issue["key"].as_str().unwrap()))
        .token(&f.agent_token)
        .json(json!({ "lease_ttl": 3600 }))
        .await
        .assert_ok()
        .json();
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(&f.agent_token)
        .json(json!({ "issue_id": issue["id"], "lease_id": lease["id"] }))
        .await
        .assert_ok()
        .json();
    let run_id = run["id"].as_u64().unwrap();

    // Create a visible project doc with two sections + an unauthorized Private doc
    let doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Service Spec",
            "content_markdown": "# Service Spec\n\n## Architecture\n\nLegacy monolith notes.\n\n## Operations\n\nInitial ops notes.\n"
        }))
        .await
        .assert_status(201)
        .json();
    let doc_id = doc["id"].as_u64().unwrap();

    let private_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Executive Private Memo",
            "access": "private",
            "content_markdown": "# Executive Private Memo\n\nConfidential roadmap."
        }))
        .await
        .assert_status(201)
        .json();
    let private_doc_id = private_doc["id"].as_u64().unwrap();

    let other_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.other_project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Other Project Doc",
            "content_markdown": "# Other\n\nNot visible to DOCS agent."
        }))
        .await
        .assert_status(201)
        .json();
    let other_doc_id = other_doc["id"].as_u64().unwrap();

    // 1. Read tools via /mcp + REST respect permissions (404 on unauthorized Private page)
    let list_res: Value = app
        .post("/mcp")
        .token(&f.agent_token)
        .header("host", "localhost")
        .header("origin", "https://allowed.example")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .header("content-type", "application/json")
        .body(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }).to_string())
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
        "agent_run_doc",
        "agent_run_memory",
        "docs_search",
        "docs_tree",
        "docs_read",
        "docs_comments",
        "docs_versions",
        "docs_diff",
        "docs_create",
        "docs_update_section",
        "docs_comment",
        "docs_propose_change_request",
    ] {
        assert!(tool_names.contains(&expected), "missing MCP tool {expected}");
    }

    // Read visible doc in markdown format via MCP
    let read_md = mcp_result_json(
        &mcp_call(
            &app,
            &f.agent_token,
            2,
            "docs_read",
            json!({ "page_id": doc_id, "format": "markdown" }),
        )
        .await,
    );
    let md_text = read_md["content_markdown"].as_str().unwrap();
    assert!(md_text.contains("Legacy monolith notes."));
    assert!(md_text.contains("Initial ops notes."));

    // Read private doc -> 404 via REST and error via MCP (and agent_run_doc)
    app.get(format!("/api/v1/docs/{private_doc_id}"))
        .token(&f.agent_token)
        .await
        .assert_status(404);
    app.get(format!("/api/v1/agent-runs/{run_id}/docs/{private_doc_id}"))
        .token(&f.agent_token)
        .await
        .assert_status(404);
    let priv_mcp = mcp_call(
        &app,
        &f.agent_token,
        3,
        "docs_read",
        json!({ "page_id": private_doc_id, "format": "markdown" }),
    )
    .await;
    assert_eq!(priv_mcp["result"]["isError"], json!(true));
    assert_eq!(priv_mcp["result"]["content"][0]["text"], "Not found");

    // Cross-project doc is denied
    let other_mcp = mcp_call(&app, &f.agent_token, 4, "docs_read", json!({ "page_id": other_doc_id })).await;
    assert_eq!(other_mcp["result"]["isError"], json!(true));

    // docs_search & docs_tree exclude Private & other-project pages
    let search_res = mcp_result_json(&mcp_call(&app, &f.agent_token, 5, "docs_search", json!({ "q": "Memo" })).await);
    assert!(search_res["pages"].as_array().unwrap().is_empty());

    let tree_res = mcp_result_json(
        &mcp_call(
            &app,
            &f.agent_token,
            6,
            "docs_tree",
            json!({ "project_id": f.project.id }),
        )
        .await,
    );
    let tree_ids: Vec<u64> = tree_res["pages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_u64())
        .collect();
    assert!(tree_ids.contains(&doc_id));
    assert!(!tree_ids.contains(&private_doc_id));

    // agent_run_doc & context still work for visible doc
    app.get(format!("/api/v1/agent-runs/{run_id}/docs/{doc_id}"))
        .token(&f.agent_token)
        .await
        .assert_ok();
    app.get(format!("/api/v1/projects/{}/context", f.project.id))
        .token(&f.agent_token)
        .await
        .assert_ok();
    mcp_result_json(
        &mcp_call(
            &app,
            &f.agent_token,
            7,
            "agent_run_doc",
            json!({ "run_id": run_id, "doc_id": doc_id }),
        )
        .await,
    );

    // 2. Concurrent human edit to Operations section + agent docs_update_section on Architecture section
    let current_page = Page::find_or_fail(doc_id).await?;
    let mut updated_doc = current_page.content_json.clone();
    // Simulate concurrent human edit to Operations section via web save_content
    let content_arr = updated_doc["content"].as_array_mut().unwrap();
    for node in content_arr.iter_mut() {
        if node.get("type").and_then(Value::as_str) == Some("paragraph")
            && node.to_string().contains("Initial ops notes.")
        {
            *node = json!({
                "type": "paragraph",
                "content": [{ "type": "text", "text": "Human concurrent ops edit preserved!" }]
            });
        }
    }
    app.patch(format!("/docs/{doc_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": updated_doc,
            "expected_version": current_page.content_version
        }))
        .await
        .assert_ok();

    // Agent patches ONLY `## Architecture` via MCP `docs_update_section`
    let patch_env = mcp_call(
        &app,
        &f.agent_token,
        8,
        "docs_update_section",
        json!({
            "page_id": doc_id,
            "heading": "Architecture",
            "content_markdown": "Event-driven microservices with CQRS.",
            "agent_run_id": run_id,
            "correlation_id": "corr-agent-sec-01"
        }),
    )
    .await;
    let patch_res = mcp_result_json(&patch_env);
    assert_eq!(patch_res["queued_for_approval"], json!(false));
    assert_eq!(patch_res["mode"], "direct");
    assert_eq!(patch_res["page"]["last_actor_type"], "agent");
    assert_eq!(patch_res["page"]["last_correlation_id"], "corr-agent-sec-01");

    // Verify both edits coexist (no clobber!)
    let after_page = Page::find_or_fail(doc_id).await?;
    let stripped = after_page.content_stripped.as_deref().unwrap_or("");
    assert!(stripped.contains("Event-driven microservices with CQRS."));
    assert!(
        stripped.contains("Human concurrent ops edit preserved!"),
        "concurrent edit in Operations section was clobbered: {stripped}"
    );

    // Verify Page & PageVersion provenance in DB
    let pid = doc_id as i64;
    let page_actor = db::query!("SELECT last_actor_type, last_correlation_id FROM pages WHERE id = {pid}")
        .select_one_as::<PageActorRow>()
        .await?
        .unwrap();
    assert_eq!(page_actor.last_actor_type, "agent");
    assert_eq!(page_actor.last_correlation_id.as_deref(), Some("corr-agent-sec-01"));

    let ver_prov = db::query!(
        "SELECT actor_type, correlation_id FROM page_versions WHERE page_id = {pid} ORDER BY version_number DESC, id DESC LIMIT 1"
    )
    .select_one_as::<ProvenanceRow>()
    .await?
    .unwrap();
    assert_eq!(ver_prov.actor_type, "agent");
    assert_eq!(ver_prov.correlation_id.as_deref(), Some("corr-agent-sec-01"));

    // Verify docs_versions, docs_diff, docs_comment, docs_comments via MCP
    let versions_res =
        mcp_result_json(&mcp_call(&app, &f.agent_token, 9, "docs_versions", json!({ "page_id": doc_id })).await);
    let versions = versions_res["versions"].as_array().unwrap();
    assert!(versions.len() >= 2);
    let v_to = versions[0]["id"].as_u64().unwrap();
    let v_from = versions[1]["id"].as_u64().unwrap();
    let diff_res = mcp_result_json(
        &mcp_call(
            &app,
            &f.agent_token,
            10,
            "docs_diff",
            json!({ "page_id": doc_id, "from_version": v_from, "to_version": v_to }),
        )
        .await,
    );
    assert!(diff_res["blocks"].is_array());

    mcp_result_json(
        &mcp_call(
            &app,
            &f.agent_token,
            11,
            "docs_comment",
            json!({
                "page_id": doc_id,
                "body_markdown": "Updated Architecture section per run.",
                "agent_run_id": run_id,
                "correlation_id": "corr-agent-cmt-01"
            }),
        )
        .await,
    );
    let comments_res =
        mcp_result_json(&mcp_call(&app, &f.agent_token, 12, "docs_comments", json!({ "page_id": doc_id })).await);
    assert_eq!(comments_res["comments"].as_array().unwrap().len(), 1);

    Ok(())
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = app::testing::create)]
async fn hitl_approval_gate_and_runtime_toggle_enforced_for_docs_writes(app: Application) -> laravel::Result<()> {
    let _env = EnvRestore::set(&[
        ("COMPASIFY_MCP_HTTP_ENABLED", "1"),
        ("COMPASIFY_MCP_LOOPBACK_HTTP", "1"),
        ("COMPASIFY_MCP_ALLOWED_ORIGINS", "https://allowed.example"),
    ])
    .await;

    let f = setup_fixture(&app).await?;

    let issue: Value = app
        .post("/api/v1/issues")
        .token(&f.owner_token)
        .json(json!({
            "project_id": f.project.id,
            "issue_type_id": f.issue_type.id,
            "summary": "HITL test",
            "assignee_id": f.agent_user_id
        }))
        .await
        .assert_status(201)
        .json();
    let lease: Value = app
        .post(format!("/api/v1/issues/{}/lease", issue["key"].as_str().unwrap()))
        .token(&f.agent_token)
        .json(json!({ "lease_ttl": 3600 }))
        .await
        .assert_ok()
        .json();
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(&f.agent_token)
        .json(json!({ "issue_id": issue["id"], "lease_id": lease["id"] }))
        .await
        .assert_ok()
        .json();
    let run_id = run["id"].as_u64().unwrap();

    // Create 3 pages: Approved, Verified, and CR-required space
    let approved_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Approved Policy",
            "content_markdown": "# Approved Policy\n\n## Rules\n\nOriginal approved rules.\n"
        }))
        .await
        .assert_status(201)
        .json();
    let approved_id = approved_doc["id"].as_u64().unwrap();
    let mut approved_model = Page::find_or_fail(approved_id).await?;
    update!(approved_model {
        approval_status: PageApprovalStatus::Approved
    })
    .await?;

    let verified_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Verified Runbook",
            "content_markdown": "# Verified Runbook\n\n## Steps\n\nOriginal verified steps.\n"
        }))
        .await
        .assert_status(201)
        .json();
    let verified_id = verified_doc["id"].as_u64().unwrap();
    let mut verified_model = Page::find_or_fail(verified_id).await?;
    update!(verified_model {
        verification_status: PageVerificationStatus::Verified
    })
    .await?;

    // 1. Approved page -> POST /api/v1/docs/{id}/sections returns 202 Accepted + ChangeRequest, main content untouched
    let hitl_approved: Value = app
        .post(format!("/api/v1/docs/{approved_id}/sections"))
        .token(&f.agent_token)
        .json(json!({
            "heading": "Rules",
            "content_markdown": "Proposed new rules by agent.",
            "agent_run_id": run_id,
            "correlation_id": "corr-hitl-1"
        }))
        .await
        .assert_status(202)
        .json();
    assert_eq!(hitl_approved["queued_for_approval"], json!(true));
    assert_eq!(hitl_approved["mode"], "change_request");
    let cr_id = hitl_approved["change_request"]["id"].as_u64().unwrap();

    // Main content MUST remain unchanged until approved and merged
    let unchanged = Page::find_or_fail(approved_id).await?;
    assert!(
        unchanged
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Original approved rules.")
    );
    assert!(
        !unchanged
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Proposed new rules by agent.")
    );

    // Approve and merge CR -> main content updates
    app.post(format!("/api/v1/docs/{approved_id}/change-requests/{cr_id}/approve"))
        .token(&f.owner_token)
        .json(json!({}))
        .await
        .assert_ok();
    app.post(format!("/api/v1/docs/{approved_id}/change-requests/{cr_id}/merge"))
        .token(&f.owner_token)
        .json(json!({}))
        .await
        .assert_ok();
    let after_merge = Page::find_or_fail(approved_id).await?;
    assert!(
        after_merge
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Proposed new rules by agent.")
    );

    // 2. Verified page -> MCP docs_update_section returns queued_for_approval: true
    let hitl_verified = mcp_result_json(
        &mcp_call(
            &app,
            &f.agent_token,
            20,
            "docs_update_section",
            json!({
                "page_id": verified_id,
                "heading": "Steps",
                "content_markdown": "Agent proposed step update.",
                "agent_run_id": run_id
            }),
        )
        .await,
    );
    assert_eq!(hitl_verified["queued_for_approval"], json!(true));
    assert_eq!(hitl_verified["mode"], "change_request");
    assert!(
        Page::find_or_fail(verified_id)
            .await?
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Original verified steps.")
    );

    // 3. Space with require_change_requests = true -> also queues CR
    let mut space = PageSpace::find_or_fail(verified_model.space_id.unwrap()).await?;
    update!(space {
        settings: json!({ "require_change_requests": true })
    })
    .await?;
    let draft_in_cr_space: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Draft In Gated Space",
            "content_markdown": "# Draft\n\n## Intro\n\nBase intro.\n"
        }))
        .await
        .assert_status(201)
        .json();
    let gated_id = draft_in_cr_space["id"].as_u64().unwrap();
    app.post(format!("/api/v1/docs/{gated_id}/sections"))
        .token(&f.agent_token)
        .json(json!({
            "heading": "Intro",
            "content_markdown": "Proposed intro.",
            "agent_run_id": run_id
        }))
        .await
        .assert_status(202);
    update!(space { settings: json!({}) }).await?;

    // 4. Runtime toggle disabled (Project setting) -> rejects 100% of write tools
    app.patch(format!("/projects/{}/settings/agent-runtime", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled": false }))
        .await
        .assert_redirect();

    // REST writes rejected (403)
    app.post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.agent_token)
        .json(json!({
            "title": "Blocked Agent Create",
            "content_markdown": "# Blocked",
            "agent_run_id": run_id
        }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{gated_id}/sections"))
        .token(&f.agent_token)
        .json(json!({
            "heading": "Intro",
            "content_markdown": "Blocked patch.",
            "agent_run_id": run_id
        }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{gated_id}/change-requests"))
        .token(&f.agent_token)
        .json(json!({
            "title": "Blocked CR",
            "content_markdown": "# Blocked CR",
            "agent_run_id": run_id
        }))
        .await
        .assert_status(403);

    // MCP writes rejected (isError: true)
    for (idx, (tool, args)) in [
        (
            "docs_create",
            json!({ "project_id": f.project.id, "title": "Blocked", "content_markdown": "# No", "agent_run_id": run_id }),
        ),
        (
            "docs_update_section",
            json!({ "page_id": gated_id, "heading": "Intro", "content_markdown": "No", "agent_run_id": run_id }),
        ),
        (
            "docs_propose_change_request",
            json!({ "page_id": gated_id, "title": "Blocked", "content_markdown": "# No", "agent_run_id": run_id }),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let res = mcp_call(&app, &f.agent_token, 30 + idx as u64, tool, args).await;
        assert_eq!(res["result"]["isError"], json!(true), "expected {tool} rejected");
    }

    // Re-enable project runtime, disable sponsor user runtime -> still rejects 100% of write tools!
    app.patch(format!("/projects/{}/settings/agent-runtime", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled": true }))
        .await
        .assert_redirect();
    app.patch("/profile/agent-runtime")
        .acting_as(&f.owner)
        .json(json!({ "enabled": false }))
        .await
        .assert_redirect();

    app.post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.agent_token)
        .json(json!({
            "title": "Blocked By User Toggle",
            "content_markdown": "# Blocked",
            "agent_run_id": run_id
        }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{gated_id}/sections"))
        .token(&f.agent_token)
        .json(json!({
            "heading": "Intro",
            "content_markdown": "Blocked by user toggle.",
            "agent_run_id": run_id
        }))
        .await
        .assert_status(403);
    let user_off_cr = mcp_call(
        &app,
        &f.agent_token,
        40,
        "docs_propose_change_request",
        json!({ "page_id": gated_id, "title": "Blocked", "content_markdown": "# No", "agent_run_id": run_id }),
    )
    .await;
    assert_eq!(user_off_cr["result"]["isError"], json!(true));

    // Read tools remain functional while runtime toggle is off!
    app.get(format!("/api/v1/docs/{gated_id}"))
        .token(&f.agent_token)
        .await
        .assert_ok();

    // Human PAT R1 endpoints remain 100% operational regardless of runtime toggle
    app.post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({ "title": "Human PAT Still Works", "content_markdown": "# Human" }))
        .await
        .assert_status(201);

    Ok(())
}

#[cfg(not(feature = "agent-runtime"))]
#[laravel::test(app = app::testing::create)]
async fn no_default_features_rejects_agent_writes_while_preserving_reads_and_human_pat_r1(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;

    // 1. /mcp and /api/v1/docs/{page}/sections are unmounted (404/405)
    app.post("/mcp")
        .token(&f.agent_token)
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }))
        .await
        .assert_status(404);

    // 2. Human PAT R1 endpoints keep working cleanly under --no-default-features
    let created: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Human R1 Page",
            "content_markdown": "# Human R1\n\n## Details\n\nWorks without agent-runtime."
        }))
        .await
        .assert_status(201)
        .json();
    let page_id = created["id"].as_u64().unwrap();

    app.post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({ "title": "Human Workspace R1", "content_markdown": "# Workspace" }))
        .await
        .assert_status(201);
    app.post(format!("/api/v1/docs/{page_id}/comments"))
        .token(&f.owner_token)
        .json(json!({ "body_markdown": "Human comment works" }))
        .await
        .assert_status(201);
    app.post(format!("/api/v1/docs/{page_id}/change-requests"))
        .token(&f.owner_token)
        .json(json!({ "title": "Human CR works", "content_markdown": "# CR" }))
        .await
        .assert_status(201);

    // 3. Agent reads still work (document/tree/search/read)
    app.get(format!("/api/v1/docs/{page_id}"))
        .token(&f.agent_token)
        .await
        .assert_ok();
    app.get(format!("/api/v1/projects/{}/docs/tree", f.project.id))
        .token(&f.agent_token)
        .await
        .assert_ok();
    app.get("/api/v1/docs/search?q=Human")
        .token(&f.agent_token)
        .await
        .assert_ok();

    // 4. All agent write attempts are rejected (403 / 404 / 405)
    app.post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.agent_token)
        .json(json!({ "title": "Agent Write Blocked", "content_markdown": "# No" }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{page_id}/comments"))
        .token(&f.agent_token)
        .json(json!({ "body_markdown": "Agent comment blocked" }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{page_id}/change-requests"))
        .token(&f.agent_token)
        .json(json!({ "title": "Agent CR blocked", "content_markdown": "# No" }))
        .await
        .assert_status(403);
    let sec_status = app
        .post(format!("/api/v1/docs/{page_id}/sections"))
        .token(&f.agent_token)
        .json(json!({ "heading": "Details", "content_markdown": "Blocked" }))
        .await
        .status()
        .as_u16();
    assert!(
        matches!(sec_status, 403 | 404 | 405),
        "expected 403/404/405 for sections route under --no-default-features, got {sec_status}"
    );

    Ok(())
}

#[cfg(feature = "agent-runtime")]
static RELAY_PORT: std::sync::LazyLock<u16> = std::sync::LazyLock::new(|| {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port()
});

#[cfg(feature = "agent-runtime")]
fn listening_app() -> Application {
    app::testing::configure()
        .with_env("SERVER_PORT", RELAY_PORT.to_string())
        .create()
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = listening_app)]
async fn a_personal_key_works_over_mcp_within_its_scopes_and_projects(app: Application) -> laravel::Result<()> {
    let _env = EnvRestore::set(&[
        ("COMPASIFY_MCP_HTTP_ENABLED", "1"),
        ("COMPASIFY_MCP_LOOPBACK_HTTP", "1"),
        ("COMPASIFY_MCP_ALLOWED_ORIGINS", "https://allowed.example"),
    ])
    .await;
    let f = setup_fixture(&app).await?;
    let server = tokio::spawn(app.clone().serve(("127.0.0.1", *RELAY_PORT)));
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(("127.0.0.1", *RELAY_PORT)).await.is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    let initialized: Value = app
        .post("/mcp")
        .token(&f.owner_token)
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "2025-11-25" }
            })
            .to_string(),
        )
        .await
        .assert_ok()
        .json();
    assert_eq!(initialized["result"]["protocolVersion"], "2025-06-18");

    let created = mcp_result_json(
        &mcp_call(
            &app,
            &f.owner_token,
            2,
            "create_issue",
            json!({ "project_id": f.project.id, "summary": "Sign-in fails" }),
        )
        .await,
    );
    let key = created["key"].as_str().expect("issue key").to_owned();
    mcp_result_json(
        &mcp_call(
            &app,
            &f.owner_token,
            3,
            "update_issue",
            json!({ "key": key, "summary": "Sign-in fails after reset" }),
        )
        .await,
    );
    mcp_result_json(
        &mcp_call(
            &app,
            &f.owner_token,
            4,
            "log_work",
            json!({ "key": key, "time_spent": "1h 30m" }),
        )
        .await,
    );
    let read = mcp_result_json(&mcp_call(&app, &f.owner_token, 5, "issue", json!({ "key": key })).await);
    assert_eq!(read["summary"], "Sign-in fails after reset");

    let reader = create_human_token(&f.owner, "reader", vec!["read:issues"]).await?;
    let refused = mcp_call(
        &app,
        &reader,
        6,
        "create_issue",
        json!({ "project_id": f.project.id, "summary": "Not allowed" }),
    )
    .await;
    assert_eq!(refused["error"]["message"], "Tool unavailable");

    let raw = create_human_token(&f.owner, "one project", vec!["read", "write"]).await?;
    let mut limited =
        PersonalApiToken::first_where(PersonalApiToken::token_hash.eq(hex::encode(Sha256::digest(raw.as_bytes()))))
            .await?
            .unwrap();
    update!(limited {
        project_ids: Some(DbJson(vec![f.other_project.id]))
    })
    .await?;
    let hidden = mcp_call(&app, &raw, 7, "issue", json!({ "key": key })).await;
    assert_eq!(hidden["result"]["isError"], json!(true));
    let agent_only = mcp_call(&app, &raw, 8, "agent_run_status", json!({ "run_id": 1 })).await;
    assert_eq!(agent_only["error"]["message"], "Tool unavailable");

    server.abort();
    Ok(())
}
