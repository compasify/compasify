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
    for author in [&diff_res["from_version"]["author"], &versions[0]["author"]] {
        let keys: Vec<_> = author.as_object().expect("author").keys().collect();
        assert_eq!(keys, ["id", "name"]);
    }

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
        .with_env("API_WRITE_RATE_LIMIT_PER_MINUTE", "600")
        .with_env("API_RATE_LIMIT_PER_MINUTE", "600")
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
    assert_eq!(read["reporter"], json!({ "id": f.owner.id, "name": f.owner.name }));

    let version = read["description_version"].as_i64().expect("description version");
    let described = mcp_result_json(
        &mcp_call(
            &app,
            &f.owner_token,
            9,
            "update_issue",
            json!({ "key": key, "description": "Steps to reproduce", "expected_description_version": version }),
        )
        .await,
    );
    assert_eq!(described["description_text"], "Steps to reproduce");
    let stale = mcp_call(
        &app,
        &f.owner_token,
        10,
        "update_issue",
        json!({
            "key": key, "summary": "Must not be saved",
            "description": "Overwrites a newer edit", "expected_description_version": version
        }),
    )
    .await;
    assert_eq!(stale["result"]["isError"], json!(true));
    assert!(stale.to_string().contains("Read the issue again"), "{stale}");
    let refused_field = mcp_call(
        &app,
        &f.owner_token,
        11,
        "update_issue",
        json!({ "key": key, "description": "Must not be saved", "priority_id": 999_999_999 }),
    )
    .await;
    assert_eq!(refused_field["result"]["isError"], json!(true), "{refused_field}");
    let kept = mcp_result_json(&mcp_call(&app, &f.owner_token, 12, "issue", json!({ "key": key })).await);
    assert_eq!(kept["summary"], "Sign-in fails after reset");
    assert_eq!(kept["description_text"], "Steps to reproduce");

    let call = async |id: u64, name: &str, arguments: Value| mcp_call(&app, &f.owner_token, id, name, arguments).await;
    let members = mcp_result_json(&call(20, "users", json!({})).await);
    assert!(
        members
            .as_array()
            .expect("members")
            .contains(&json!({ "id": f.owner.id, "name": f.owner.name }))
    );
    let setup = mcp_result_json(&call(21, "project_workflows", json!({ "project_id": f.project.id })).await);
    let priority = setup["priorities"][0]["id"].as_u64().expect("priority id");
    assert!(setup["issue_types"][0]["id"].is_u64(), "{setup}");
    let assigned = mcp_result_json(
        &call(
            22,
            "update_issue",
            json!({ "key": key, "assignee_id": f.owner.id, "priority_id": priority, "due_date": "2026-12-31" }),
        )
        .await,
    );
    assert_eq!(assigned["assignee_id"], f.owner.id);
    let cleared = mcp_result_json(
        &call(
            23,
            "update_issue",
            json!({ "key": key, "assignee_id": null, "due_date": null }),
        )
        .await,
    );
    assert!(
        cleared["assignee_id"].is_null() && cleared["due_date"].is_null(),
        "{cleared}"
    );
    let blocked = mcp_result_json(
        &call(
            24,
            "create_issue",
            json!({ "project_id": f.project.id, "summary": "Release", "labels": ["release"] }),
        )
        .await,
    );
    let link = mcp_result_json(
        &call(
            25,
            "link_issue",
            json!({ "key": key, "target_key": blocked["key"], "link_type": "blocks" }),
        )
        .await,
    );
    let links = mcp_result_json(&call(26, "issue_links", json!({ "key": key })).await);
    assert_eq!(links["outward"][0]["target_key"], blocked["key"]);
    mcp_result_json(&call(27, "unlink_issue", json!({ "key": key, "link_id": link["id"] })).await);
    let links = mcp_result_json(&call(28, "issue_links", json!({ "key": key })).await);
    assert_eq!(links["outward"], json!([]));
    let worklogs = mcp_result_json(&call(29, "issue_worklogs", json!({ "key": key })).await);
    assert_eq!(worklogs[0]["time_spent_minutes"], 90, "{worklogs}");
    let sprints = mcp_result_json(&call(30, "sprints", json!({ "project_id": f.project.id })).await);
    assert!(sprints.is_array());
    let spaces = mcp_result_json(&call(31, "docs_spaces", json!({})).await);
    assert!(spaces.is_object() || spaces.is_array());

    let unexplained = mcp_call(
        &app,
        &f.owner_token,
        13,
        "log_work",
        json!({ "key": key, "time_spent": "soon" }),
    )
    .await;
    let reason = unexplained["result"]["content"][0]["text"].as_str().unwrap_or_default();
    assert!(reason.starts_with("Validation failed: {"), "{unexplained}");
    let agent_queue = mcp_call(&app, &f.owner_token, 14, "work_queue", json!({})).await;
    assert_eq!(agent_queue["error"]["message"], "Tool unavailable");

    let writer = create_human_token(&f.owner, "docs writer", vec!["write:docs"]).await?;
    let page = mcp_result_json(
        &mcp_call(
            &app,
            &writer,
            15,
            "docs_create",
            json!({ "project_id": f.project.id, "title": "Sign-in notes", "content_markdown": "Reset flow" }),
        )
        .await,
    );
    assert_eq!(page["project_id"], f.project.id);
    let edit = json!({ "page": page["id"], "title": "Reset notes", "content_markdown": "New flow", "expected_version": page["content_version"] });
    let renamed = mcp_result_json(&mcp_call(&app, &writer, 32, "update_doc", edit.clone()).await);
    assert_eq!(renamed["title"], "Reset notes");
    let outdated = mcp_call(&app, &writer, 33, "update_doc", edit).await;
    assert_eq!(outdated["result"]["isError"], json!(true));
    assert!(outdated.to_string().contains("current_version"), "{outdated}");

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

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = listening_app)]
async fn a_key_offers_the_tools_its_owner_turned_on(app: Application) -> laravel::Result<()> {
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

    let created: Value = app
        .post("/profile/api-tokens")
        .acting_as(&f.owner)
        .json(json!({ "name": "Assistant", "scopes": ["read", "write"] }))
        .await
        .assert_status(201)
        .json();
    let key = created["plaintext_token"].as_str().unwrap().to_owned();
    let settings = format!("/profile/api-tokens/{}", created["token"]["id"]);
    let call = async |id: u64, name: &str, arguments: Value| mcp_call(&app, &key, id, name, arguments).await;

    let issue = mcp_result_json(
        &call(
            1,
            "create_issue",
            json!({
                "project_id": f.project.id, "summary": "Plan the launch",
                "description": "## Goal\n\n- **Fast**\n\n```mermaid\ngraph TD; A-->B\n```"
            }),
        )
        .await,
    );
    let issue_key = issue["key"].as_str().unwrap().to_owned();
    let document = issue["description_json"].to_string();
    assert!(
        document.contains("\"heading\"") && document.contains("\"bold\""),
        "{document}"
    );
    assert!(
        document.contains("\"codeBlock\"") && !document.contains("mermaidBlock"),
        "{document}"
    );

    let off = call(2, "delete_issue", json!({ "key": issue_key })).await;
    assert!(
        off["error"]["message"]
            .as_str()
            .unwrap()
            .contains("turned off for this key"),
        "{off}"
    );

    app.patch(&settings)
        .acting_as(&f.dev)
        .json(json!({ "mcp_tools": ["delete_issue"] }))
        .await
        .assert_status(404);
    app.patch(&settings)
        .acting_as(&f.owner)
        .json(json!({ "mcp_tools": ["no_such_tool"] }))
        .await
        .assert_status(422);
    let everything: Vec<Value> = offered_tool_names(&app, &f.owner).await;
    app.patch(&settings)
        .acting_as(&f.owner)
        .json(json!({ "mcp_tools": everything }))
        .await
        .assert_ok();

    let comment = mcp_result_json(&call(3, "comment_issue", json!({ "key": issue_key, "body": "First" })).await);
    let edited = mcp_result_json(
        &call(
            4,
            "edit_comment",
            json!({ "key": issue_key, "comment_id": comment["id"], "body": "**Second**" }),
        )
        .await,
    );
    assert_eq!(edited["body_text"], "Second");
    mcp_result_json(
        &call(
            5,
            "resolve_comment",
            json!({ "key": issue_key, "comment_id": comment["id"] }),
        )
        .await,
    );
    mcp_result_json(
        &call(
            6,
            "delete_comment",
            json!({ "key": issue_key, "comment_id": comment["id"] }),
        )
        .await,
    );

    mcp_result_json(
        &call(
            7,
            "log_work",
            json!({ "key": issue_key, "time_spent": "2h", "started_at": "2026-01-05T09:00:00+07:00" }),
        )
        .await,
    );
    let logs = mcp_result_json(&call(8, "issue_worklogs", json!({ "key": issue_key })).await);
    assert!(
        logs[0]["started_at"].as_str().unwrap().starts_with("2026-01-05T02:00"),
        "{logs}"
    );
    mcp_result_json(
        &call(
            9,
            "delete_worklog",
            json!({ "key": issue_key, "worklog_id": logs[0]["id"] }),
        )
        .await,
    );
    let logs = mcp_result_json(&call(10, "issue_worklogs", json!({ "key": issue_key })).await);
    assert_eq!(logs, json!([]));

    mcp_result_json(
        &call(
            11,
            "add_checklist_item",
            json!({ "key": issue_key, "title": "Book room" }),
        )
        .await,
    );
    let list = mcp_result_json(&call(12, "issue_checklist", json!({ "key": issue_key })).await);
    let item = list["items"][0]["id"].clone();
    assert!(item.is_u64(), "{list}");
    mcp_result_json(
        &call(
            13,
            "update_checklist_item",
            json!({ "key": issue_key, "item_id": item, "is_completed": true }),
        )
        .await,
    );
    mcp_result_json(
        &call(
            14,
            "delete_checklist_item",
            json!({ "key": issue_key, "item_id": item }),
        )
        .await,
    );

    let release = mcp_result_json(
        &call(
            15,
            "create_release",
            json!({ "project_id": f.project.id, "name": "1.0" }),
        )
        .await,
    );
    let component = mcp_result_json(
        &call(
            16,
            "create_component",
            json!({ "project_id": f.project.id, "name": "API" }),
        )
        .await,
    );
    let sprint = mcp_result_json(
        &call(
            17,
            "create_sprint",
            json!({ "project_id": f.project.id, "name": "Sprint A" }),
        )
        .await,
    );
    let planned = mcp_result_json(
        &call(
            18,
            "update_issue",
            json!({
                "key": issue_key, "sprint_id": sprint["id"], "original_estimate_minutes": 240,
                "fix_version_ids": [release["id"]], "component_ids": [component["id"]]
            }),
        )
        .await,
    );
    assert_eq!(planned["original_estimate_minutes"], 240);
    assert_eq!(planned["sprint_id"], sprint["id"]);
    mcp_result_json(&call(19, "start_sprint", json!({ "sprint_id": sprint["id"] })).await);
    let completed = mcp_result_json(&call(20, "complete_sprint", json!({ "sprint_id": sprint["id"] })).await);
    assert_eq!(completed["rolled_over_count"], 1, "{completed}");
    for (id, name, field, value) in [
        (21, "delete_release", "release_id", &release["id"]),
        (22, "delete_component", "component_id", &component["id"]),
    ] {
        let mut arguments = json!({ "project_id": f.project.id });
        arguments[field] = value.clone();
        mcp_result_json(&call(id, name, arguments).await);
    }

    mcp_result_json(&call(23, "flag_issue", json!({ "key": issue_key })).await);
    mcp_result_json(&call(24, "unflag_issue", json!({ "key": issue_key })).await);
    let link = mcp_result_json(
        &call(
            25,
            "add_web_link",
            json!({ "key": issue_key, "url": "https://example.org/plan" }),
        )
        .await,
    );
    mcp_result_json(
        &call(
            26,
            "delete_web_link",
            json!({ "key": issue_key, "link_id": link["id"] }),
        )
        .await,
    );
    let copy = mcp_result_json(&call(27, "clone_issue", json!({ "key": issue_key })).await);
    let moved = mcp_result_json(
        &call(
            28,
            "move_issue",
            json!({ "key": copy["key"], "target_project_id": f.other_project.id }),
        )
        .await,
    );
    assert!(moved["key"].as_str().unwrap().starts_with("OTHER-"), "{moved}");
    mcp_result_json(&call(29, "archive_issue", json!({ "key": moved["key"] })).await);
    mcp_result_json(&call(30, "unarchive_issue", json!({ "key": moved["key"] })).await);
    mcp_result_json(&call(31, "delete_issue", json!({ "key": moved["key"] })).await);

    let page = mcp_result_json(
        &call(
            40,
            "docs_create",
            json!({ "project_id": f.project.id, "title": "Launch", "content_markdown": "Plan" }),
        )
        .await,
    );
    let goal = mcp_result_json(&call(41, "create_goal", json!({ "title": "Launch on time" })).await);
    let goal_id = goal["id"]
        .as_u64()
        .or_else(|| goal["goal"]["id"].as_u64())
        .expect("goal id");
    let boards = mcp_result_json(&call(42, "boards", json!({ "project_id": f.project.id })).await);
    let reads = [
        ("issue_activity", json!({ "key": issue_key })),
        ("issue_attachments", json!({ "key": issue_key })),
        ("issue_watchers", json!({ "key": issue_key })),
        ("issue_web_links", json!({ "key": issue_key })),
        ("saved_filters", json!({})),
        ("dashboards", json!({})),
        ("board", json!({ "board_id": boards["boards"][0]["id"] })),
        ("releases", json!({ "project_id": f.project.id })),
        ("components", json!({ "project_id": f.project.id })),
        ("calendar", json!({ "project_id": f.project.id })),
        ("timeline", json!({ "project_id": f.project.id })),
        ("plans", json!({ "project_id": f.project.id })),
        ("baselines", json!({ "project_id": f.project.id })),
        ("capacity", json!({ "project_id": f.project.id })),
        ("schedule_evm", json!({ "project_id": f.project.id })),
        ("project", json!({ "project_id": f.project.id })),
        ("forms", json!({ "project_id": f.project.id })),
        ("webhooks", json!({})),
        ("docs_labels", json!({})),
        ("docs_page_labels", json!({ "page_id": page["id"] })),
        ("docs_links", json!({ "page_id": page["id"] })),
        ("docs_watchers", json!({ "page_id": page["id"] })),
        ("docs_assets", json!({ "page_id": page["id"] })),
        ("docs_templates", json!({})),
        ("docs_approvals", json!({ "page_id": page["id"] })),
        ("docs_change_requests", json!({ "page_id": page["id"] })),
        ("docs_shares", json!({ "page_id": page["id"] })),
        ("docs_public_links", json!({ "page_id": page["id"] })),
        ("approval_inbox", json!({})),
        ("goals", json!({})),
        ("goal", json!({ "goal_id": goal_id })),
    ];
    for (id, (name, arguments)) in reads.into_iter().enumerate() {
        let answer = call(100 + id as u64, name, arguments).await;
        assert_eq!(answer["result"]["isError"], json!(false), "{name}: {answer}");
    }
    for (id, name, arguments) in [
        (50, "docs_add_label", json!({ "page_id": page["id"], "name": "launch" })),
        (
            51,
            "docs_save_version",
            json!({ "page_id": page["id"], "version_name": "Draft" }),
        ),
        (52, "docs_duplicate", json!({ "page_id": page["id"] })),
        (53, "docs_lock", json!({ "page_id": page["id"] })),
        (54, "docs_unlock", json!({ "page_id": page["id"] })),
        (55, "docs_archive", json!({ "page_id": page["id"] })),
        (56, "docs_restore", json!({ "page_id": page["id"] })),
        (57, "docs_verify", json!({ "page_id": page["id"] })),
        (58, "docs_unverify", json!({ "page_id": page["id"] })),
        (
            59,
            "docs_set_access",
            json!({ "page_id": page["id"], "access": "private" }),
        ),
        (60, "docs_delete", json!({ "page_id": page["id"] })),
        (61, "update_goal", json!({ "goal_id": goal_id, "status": "at_risk" })),
        (62, "create_key_result", json!({ "goal_id": goal_id, "title": "Ship" })),
        (63, "delete_goal", json!({ "goal_id": goal_id })),
    ] {
        let answer = call(id, name, arguments).await;
        assert_eq!(answer["result"]["isError"], json!(false), "{name}: {answer}");
    }

    app.patch(&settings)
        .acting_as(&f.owner)
        .json(json!({ "mcp_tools": ["issue"] }))
        .await
        .assert_ok();
    let off = call(200, "search", json!({ "jql": "project = DOCS" })).await;
    assert!(
        off["error"]["message"]
            .as_str()
            .unwrap()
            .contains("turned off for this key"),
        "{off}"
    );
    mcp_result_json(&call(201, "issue", json!({ "key": issue_key })).await);

    server.abort();
    Ok(())
}

/// The names the profile page offers, as a browser receives them.
#[cfg(feature = "agent-runtime")]
async fn offered_tool_names(app: &Application, user: &User) -> Vec<Value> {
    let page = app.get("/profile").acting_as(user).await.assert_inertia();
    page.page().props["assistantTools"]
        .as_array()
        .expect("assistant tools")
        .iter()
        .map(|tool| tool["name"].clone())
        .collect()
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = listening_app)]
async fn a_personal_key_reads_project_memory_and_proposes_entries_for_review(app: Application) -> laravel::Result<()> {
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

    let key = create_human_token(&f.dev, "assistant", vec!["read", "write"]).await?;
    let call = async |id: u64, name: &str, arguments: Value| mcp_call(&app, &key, id, name, arguments).await;
    let project = f.project.id;
    let issue = mcp_result_json(
        &call(
            1,
            "create_issue",
            json!({ "project_id": project, "summary": "Choose a queue" }),
        )
        .await,
    );
    let source = format!("issue:{}", issue["key"].as_str().unwrap());
    let decision = json!({
        "project": project, "category": "decision", "confidence": 90, "source_ref": source,
        "content": "Dùng PostgreSQL làm hàng đợi. ".repeat(250).trim_end()
    });

    let proposed = mcp_result_json(&call(2, "propose_memory", decision.clone()).await);
    assert_eq!(proposed["state"], "pending", "{proposed}");
    assert_eq!(proposed["author_id"], f.dev.id);
    assert_eq!(
        mcp_result_json(&call(3, "memories", json!({ "project": project })).await),
        json!([])
    );

    let mut unsourced = decision.clone();
    unsourced["source_ref"] = json!("a chat with the team");
    let refused = call(4, "propose_memory", unsourced).await;
    assert_eq!(refused["result"]["isError"], json!(true), "{refused}");

    for (version, action) in [(1, "approve"), (2, "pin")] {
        app.patch(format!("/projects/{project}/memory"))
            .acting_as(&f.owner)
            .json(json!({ "memory_id": proposed["id"], "expected_version": version, "action": action }))
            .await
            .assert_redirect();
    }
    let published = mcp_result_json(&call(5, "memories", json!({ "project": project, "q": "PostgreSQL" })).await);
    assert_eq!(published[0]["id"], proposed["id"], "{published}");
    let context = mcp_result_json(&call(6, "context", json!({ "project": project })).await);
    assert_eq!(context["memories"][0]["id"], proposed["id"], "{context}");

    let reader = create_human_token(&f.dev, "reader", vec!["read"]).await?;
    let readable = mcp_result_json(&mcp_call(&app, &reader, 7, "memories", json!({ "project": project })).await);
    assert_eq!(readable[0]["id"], proposed["id"]);
    let denied = mcp_call(&app, &reader, 8, "propose_memory", decision.clone()).await;
    assert_eq!(denied["error"]["message"], "Tool unavailable");

    let raw = create_human_token(&f.owner, "one project", vec!["read", "write"]).await?;
    let mut limited =
        PersonalApiToken::first_where(PersonalApiToken::token_hash.eq(hex::encode(Sha256::digest(raw.as_bytes()))))
            .await?
            .unwrap();
    let entry =
        json!({ "project_id": project, "memory_id": proposed["id"], "content": "Shorter", "expected_version": 3 });
    let forbidden = call(12, "update_memory", entry.clone()).await;
    assert_eq!(forbidden["result"]["isError"], json!(true), "{forbidden}");
    let off = mcp_call(&app, &raw, 13, "approve_memory", entry.clone()).await;
    assert!(off.to_string().contains("turned off for this key"), "{off}");
    update!(limited {
        mcp_tools: Some(DbJson(
            [
                "update_memory",
                "approve_memory",
                "delete_memory",
                "memories",
                "context",
                "propose_memory"
            ]
            .map(str::to_owned)
            .to_vec()
        ))
    })
    .await?;
    let edited = mcp_result_json(&mcp_call(&app, &raw, 14, "update_memory", entry).await);
    assert_eq!(edited["state"], "pending", "{edited}");
    let current = json!({ "project_id": project, "memory_id": proposed["id"], "expected_version": 4 });
    let approved = mcp_result_json(&mcp_call(&app, &raw, 15, "approve_memory", current).await);
    assert_eq!(approved["state"], "approved", "{approved}");
    let target = json!({ "project_id": project, "memory_id": proposed["id"] });
    mcp_result_json(&mcp_call(&app, &raw, 16, "delete_memory", target).await);
    let left = mcp_result_json(&call(17, "memories", json!({ "project": project })).await);
    assert_eq!(left, json!([]));
    update!(limited {
        project_ids: Some(DbJson(vec![f.other_project.id]))
    })
    .await?;
    for (id, name, arguments) in [
        (9, "memories", json!({ "project": project })),
        (10, "context", json!({ "project": project })),
        (11, "propose_memory", decision),
    ] {
        let hidden = mcp_call(&app, &raw, id, name, arguments).await;
        assert_eq!(hidden["result"]["isError"], json!(true), "{name}: {hidden}");
        assert!(
            hidden.to_string().contains("not authorized for this project"),
            "{hidden}"
        );
    }

    server.abort();
    Ok(())
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = listening_app)]
async fn an_assistant_designs_looks_and_corrects_over_mcp(app: Application) -> laravel::Result<()> {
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
    let call = async |name: &str, arguments: Value| mcp_call(&app, &f.owner_token, 1, name, arguments).await;

    let guide = mcp_result_json(&call("design_guide", json!({})).await);
    assert!(guide["guide"].as_str().unwrap().contains("\"op\""), "{guide}");

    let made = mcp_result_json(
        &call(
            "design_create",
            json!({
                "project_id": f.project.id, "title": "Ngày hội việc làm", "width": 210, "height": 297, "unit": "mm",
                "ops": [
                    { "op": "add", "page": 1, "elements": [
                        { "id": "title", "type": "text", "text": "Ngày hội việc làm", "x": 60, "y": 80, "w": 670, "size": 72, "weight": 800 },
                        { "id": "pale", "type": "text", "text": "Khó đọc", "x": 60, "y": 400, "color": "#f0f0f0" }
                    ] }
                ]
            }),
        )
        .await,
    );
    let page_id = &made["page_id"];
    // 210 x 297 mm is a page of 794 x 1123 pixels, so both texts lie on it.
    assert_eq!(made["problem_count"], 1, "{made}");
    assert_eq!(made["problems"][0]["kind"], "contrast");

    let seen = call("design_preview", json!({ "page_id": page_id, "width": 400 })).await;
    let picture = &seen["result"]["content"][0];
    assert_eq!(
        (&picture["type"], &picture["mimeType"]),
        (&json!("image"), &json!("image/png")),
        "{picture}"
    );
    assert!(picture["data"].as_str().unwrap().starts_with("iVBOR"));

    let missing = json!({ "page_id": page_id, "ops": [{ "op": "remove", "ids": ["ghost"] }] });
    let refused = call("design_edit", missing).await;
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused.to_string().contains("ghost"), "{refused}");

    let fix =
        json!({ "page_id": page_id, "ops": [{ "op": "update", "ids": ["pale"], "set": { "color": "#111827" } }] });
    assert_eq!(mcp_result_json(&call("design_edit", fix).await)["problem_count"], 0);
    let checked = mcp_result_json(&call("design_check", json!({ "page_id": page_id })).await);
    assert_eq!(checked["problems"], json!([]));
    server.abort();
    Ok(())
}
