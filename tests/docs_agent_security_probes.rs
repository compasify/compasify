#![recursion_limit = "256"]

use std::collections::HashSet;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    IssueType, OrgRole, Organization, OrganizationMember, PersonalApiToken, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
#[cfg(feature = "agent-runtime")]
use app::models::{Page, PageApprovalStatus, PageSpace, PageVerificationStatus};
use app::services::tiptap;
#[cfg(feature = "agent-runtime")]
use laravel::db;
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::create;
#[cfg(feature = "agent-runtime")]
use laravel::model::update;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const VALID_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[allow(dead_code)]
struct SecurityFixture {
    org: Organization,
    owner: User,
    editor: User,
    viewer: User,
    project_a: Project,
    project_b: Project,
    dev_role: ProjectRole,
    issue_type: IssueType,
    owner_token: String,
    editor_write_token: String,
    viewer_read_token: String,
    scoped_a_token: String,
    agent_a_token: String,
    agent_a_user_id: u64,
    agent_b_token: String,
    agent_b_user_id: u64,
}

async fn create_human_token(
    user: &User,
    name: &str,
    scopes: Vec<&str>,
    project_ids: Option<Vec<u64>>,
) -> laravel::Result<String> {
    let raw = format!("jc_probe_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &raw[..12],
        token_hash: &hash,
        scopes: DbJson(scopes.into_iter().map(str::to_owned).collect()),
        project_ids: project_ids.map(DbJson),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn setup_fixture(app: &Application) -> laravel::Result<SecurityFixture> {
    let owner = User::factory().super_admin().create().await?;
    let editor = User::factory().create().await?;
    let viewer = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Probe Security Org", Some("probe-sec-org")).await?;
    for u in [&editor, &viewer] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    for (key, name) in [("PROJA", "Project A"), ("PROJB", "Project B")] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({ "key": key, "name": name, "template": "scrum" }))
            .await
            .assert_redirect();
    }

    let project_a = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PROJA"))
        .await?
        .unwrap();
    let project_b = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PROJB"))
        .await?
        .unwrap();

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    let issue_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    for pid in [project_a.id, project_b.id] {
        create!(ProjectRoleAssignment {
            project_id: pid,
            project_role_id: dev_role.id,
            subject_type: SubjectType::User,
            subject_id: editor.id,
        })
        .await?;
    }
    create!(ProjectRoleAssignment {
        project_id: project_a.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    let owner_token = create_human_token(&owner, "owner-rw", vec!["read", "write"], None).await?;
    let editor_write_token = create_human_token(&editor, "editor-rw", vec!["read:docs", "write:docs"], None).await?;
    let viewer_read_token = create_human_token(&viewer, "viewer-r", vec!["read:docs"], None).await?;
    let scoped_a_token = create_human_token(
        &editor,
        "scoped-a",
        vec!["read:docs", "write:docs"],
        Some(vec![project_a.id]),
    )
    .await?;

    let agent_scopes = json!([
        "work:runs",
        "read:projects",
        "read:issues",
        "write:issues",
        "read:docs",
        "write:docs"
    ]);
    let agent_a: Value = app
        .post(format!("/projects/{}/agents", project_a.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Agent A",
            "project_role_id": dev_role.id,
            "skills": ["docs"],
            "expires_in_days": 30,
            "scopes": agent_scopes,
        }))
        .await
        .assert_status(201)
        .json();
    let agent_b: Value = app
        .post(format!("/projects/{}/agents", project_b.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Agent B",
            "project_role_id": dev_role.id,
            "skills": ["docs"],
            "expires_in_days": 30,
            "scopes": agent_scopes,
        }))
        .await
        .assert_status(201)
        .json();

    Ok(SecurityFixture {
        org,
        owner,
        editor,
        viewer,
        project_a,
        project_b,
        dev_role,
        issue_type,
        owner_token,
        editor_write_token,
        viewer_read_token,
        scoped_a_token,
        agent_a_token: agent_a["plaintext_token"].as_str().unwrap().to_owned(),
        agent_a_user_id: agent_a["agent"]["user_id"].as_u64().unwrap(),
        agent_b_token: agent_b["plaintext_token"].as_str().unwrap().to_owned(),
        agent_b_user_id: agent_b["agent"]["user_id"].as_u64().unwrap(),
    })
}

#[test]
fn tiptap_agent_document_and_public_sanitization_strip_private_embeds_and_deletions() {
    let dirty = json!({
        "type": "doc",
        "content": [
            {
                "type": "paragraph",
                "content": [
                    { "type": "text", "text": "Visible prose. " },
                    {
                        "type": "text",
                        "text": "Deleted secret phrase",
                        "marks": [{
                            "type": "suggestionDelete",
                            "attrs": { "suggestion_id": "sug_1", "author_id": 1, "author_name": "Admin" }
                        }]
                    },
                    {
                        "type": "text",
                        "text": "Hidden link",
                        "marks": [{ "type": "link", "attrs": { "href": "/docs/999" } }]
                    }
                ]
            },
            { "type": "pageEmbed", "attrs": { "page_id": 999, "title": "Private M&A Plan" } },
            { "type": "issueEmbed", "attrs": { "issue_id": 77, "issue_key": "SEC-77", "summary": "Leaked Bug", "assignee": "ceo@corp.test" } },
            { "type": "jqlIssuesBlock", "attrs": { "jql": "project = SECRET" } },
            { "type": "inlineDatabase", "attrs": { "database_id": 42 } },
            { "type": "syncedBlock", "attrs": { "source_page_id": 999, "block_id": "sb_1" } },
            { "type": "smartLink", "attrs": { "url": "/docs/999", "title": "Private SmartLink" } }
        ]
    });

    let agent_doc = tiptap::agent_document(&dirty);
    let agent_dump = agent_doc.to_string();
    assert!(agent_dump.contains("Visible prose."));
    assert!(!agent_dump.contains("Deleted secret phrase"));
    assert!(!agent_dump.contains("Private M&A Plan"));
    assert!(!agent_dump.contains("Leaked Bug"));
    assert!(!agent_dump.contains("ceo@corp.test"));
    assert!(!agent_dump.contains("SEC-77"));
    assert!(!agent_dump.contains("project = SECRET"));
    assert!(!agent_dump.contains("Private SmartLink"));
    assert!(!agent_dump.contains("/docs/999"));

    let allowed = HashSet::from([10_u64]);
    let pub_doc = tiptap::sanitize_doc_for_public(&dirty, "tok_pub", &allowed);
    let pub_dump = pub_doc.to_string();
    assert!(pub_dump.contains("Visible prose."));
    assert!(!pub_dump.contains("Deleted secret phrase"));
    assert!(!pub_dump.contains("Private M&A Plan"));
    assert!(!pub_dump.contains("Leaked Bug"));
    assert!(!pub_dump.contains("ceo@corp.test"));
    assert!(!pub_dump.contains("project = SECRET"));
    assert!(!pub_dump.contains("Private SmartLink"));
    assert!(!pub_dump.contains("/docs/999"));
}

#[laravel::test]
async fn r1_md_suffix_token_scope_inheritance_and_public_lock_probes(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = setup_fixture(&app).await?;

    // 1. Static /docs/* routes and GET /api/v1/docs OpenAPI route are never shadowed
    app.get("/api/v1/docs")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/html");
    app.get("/api/v1/docs/search?q=test")
        .token(&f.viewer_read_token)
        .await
        .assert_ok();
    app.get("/api/v1/docs/templates")
        .token(&f.viewer_read_token)
        .await
        .assert_ok();
    app.get("/api/v1/docs/spaces")
        .token(&f.viewer_read_token)
        .await
        .assert_ok();

    // Workspace private parent -> public child
    app.post("/api/v1/docs/spaces")
        .token(&f.owner_token)
        .json(json!({ "key": "WS", "name": "Workspace", "kind": "workspace" }))
        .await
        .assert_status(201);

    let priv_parent: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({
            "space_key": "WS",
            "title": "Private Parent Secret",
            "access": "private",
            "content_markdown": "# Private Parent\n\nSecret parent content."
        }))
        .await
        .assert_status(201)
        .json();
    let priv_parent_id = priv_parent["id"].as_u64().unwrap();

    let pub_child_under_priv: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({
            "space_key": "WS",
            "parent_id": priv_parent_id,
            "title": "Public Child Under Private",
            "access": "public",
            "content_markdown": "# Public Child\n\nShould inherit parent restriction."
        }))
        .await
        .assert_status(201)
        .json();
    let pub_child_id = pub_child_under_priv["id"].as_u64().unwrap();

    let child_asset: Value = app
        .post(format!("/api/v1/docs/{pub_child_id}/assets"))
        .token(&f.owner_token)
        .attach("file", Attachment::from_data(VALID_PNG.to_vec(), "secret-child.png"))
        .await
        .assert_status(201)
        .json();
    let child_asset_id = child_asset["id"].as_u64().unwrap();

    // 2. Private parent -> Public child inheritance MUST block all sub-routes (404)
    for path in [
        format!("/api/v1/docs/{pub_child_id}?format=markdown"),
        format!("/api/v1/docs/{pub_child_id}.md"),
        format!("/api/v1/docs/{pub_child_id}/shares"),
        format!("/api/v1/docs/{pub_child_id}/assets"),
        format!("/api/v1/docs/{pub_child_id}/assets/{child_asset_id}"),
    ] {
        app.get(path).token(&f.viewer_read_token).await.assert_status(404);
    }
    app.get(format!("/docs/{pub_child_id}/assets/{child_asset_id}"))
        .acting_as(&f.viewer)
        .await
        .assert_status(404);
    app.post(format!("/docs/{pub_child_id}/shares"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "user", "subject_id": f.viewer.id, "role": "editor" }))
        .await
        .assert_status(404);

    // 3. .md suffix + leading zeros + token_allowed_project_ids bypass probes (MUST be 403)
    let proj_b_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project_b.id))
        .token(&f.owner_token)
        .json(json!({ "title": "Project B Secret", "content_markdown": "# Project B\n\nRestricted." }))
        .await
        .assert_status(201)
        .json();
    let proj_b_doc_id = proj_b_doc["id"].as_u64().unwrap();

    for bypass_path in [
        format!("/api/v1/docs/{proj_b_doc_id}.md"),
        format!("/api/v1/docs/00{proj_b_doc_id}.md"),
        format!("/api/v1/docs/{proj_b_doc_id}?format=markdown"),
        format!("/api/v1/docs/{pub_child_id}.md"),
        format!("/api/v1/docs/{priv_parent_id}.md"),
    ] {
        app.get(bypass_path).token(&f.scoped_a_token).await.assert_status(403);
    }
    app.get(format!("/api/v1/docs/{proj_b_doc_id}"))
        .token(&f.scoped_a_token)
        .header("accept", "text/markdown")
        .await
        .assert_status(403);

    // Project-scoped token cannot create workspace templates or move pages out of its allowed project
    app.post("/api/v1/docs/templates")
        .token(&f.scoped_a_token)
        .json(json!({ "name": "Workspace Escape Tpl", "content_markdown": "# No" }))
        .await
        .assert_status(403);
    let proj_a_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project_a.id))
        .token(&f.owner_token)
        .json(json!({ "title": "Project A Doc", "content_markdown": "# Project A" }))
        .await
        .assert_status(201)
        .json();
    let proj_a_doc_id = proj_a_doc["id"].as_u64().unwrap();
    app.post(format!("/api/v1/docs/{proj_a_doc_id}/move"))
        .token(&f.scoped_a_token)
        .json(json!({ "scope": "workspace" }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{proj_a_doc_id}/move"))
        .token(&f.scoped_a_token)
        .json(json!({ "project_id": f.project_b.id }))
        .await
        .assert_status(403);

    // 4. Multipart Idempotency-Key returns 415, JSON Idempotency-Key mismatch returns 409
    app.post(format!("/api/v1/docs/{proj_a_doc_id}/assets"))
        .token(&f.editor_write_token)
        .header("idempotency-key", "mp-probe-1")
        .attach("file", Attachment::from_data(VALID_PNG.to_vec(), "a.png"))
        .await
        .assert_status(415);

    let idem_payload = json!({ "space_key": "WS", "title": "Idem Probe Page", "content_markdown": "# Idem" });
    let first = app
        .post("/api/v1/docs/pages")
        .token(&f.editor_write_token)
        .header("idempotency-key", "json-probe-1")
        .json(idem_payload.clone())
        .await;
    first.assert_status(201).assert_header("idempotency-replayed", "false");
    let first_id = first.json()["id"].as_u64().unwrap();

    // Different user/token cannot hijack the same Idempotency-Key
    let other_user = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .header("idempotency-key", "json-probe-1")
        .json(idem_payload.clone())
        .await;
    other_user
        .assert_status(201)
        .assert_header("idempotency-replayed", "false");
    assert_ne!(other_user.json()["id"].as_u64().unwrap(), first_id);

    app.post("/api/v1/docs/pages")
        .token(&f.editor_write_token)
        .header("idempotency-key", "json-probe-1")
        .json(json!({ "space_key": "WS", "title": "Tampered Replay" }))
        .await
        .assert_status(409);

    // 5. Public link subtree isolation (Public root -> Private child -> Public grandchild) & password lock .md
    let root_pub: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({ "space_key": "WS", "title": "Public Root", "access": "public", "content_markdown": "# Root\n\nRoot visible." }))
        .await
        .assert_status(201)
        .json();
    let root_id = root_pub["id"].as_u64().unwrap();

    let mid_priv: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({ "space_key": "WS", "parent_id": root_id, "title": "Mid Private", "access": "private", "content_markdown": "# Mid\n\nMid secret." }))
        .await
        .assert_status(201)
        .json();
    let mid_priv_id = mid_priv["id"].as_u64().unwrap();

    let leaf_pub: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({ "space_key": "WS", "parent_id": mid_priv_id, "title": "Leaf Public Under Priv", "access": "public", "content_markdown": "# Leaf\n\nHidden leaf." }))
        .await
        .assert_status(201)
        .json();
    let leaf_pub_id = leaf_pub["id"].as_u64().unwrap();

    let leaf_asset: Value = app
        .post(format!("/api/v1/docs/{leaf_pub_id}/assets"))
        .token(&f.owner_token)
        .attach("file", Attachment::from_data(VALID_PNG.to_vec(), "leaf.png"))
        .await
        .assert_status(201)
        .json();
    let leaf_asset_id = leaf_asset["id"].as_u64().unwrap();

    let open_link: Value = app
        .post(format!("/api/v1/docs/{root_id}/public-links"))
        .token(&f.owner_token)
        .json(json!({ "label": "Subtree Probe", "include_subpages": true }))
        .await
        .assert_status(201)
        .json();
    let open_tok = open_link["link"]["token"].as_str().unwrap();

    for blocked in [
        format!("/public/docs/{open_tok}/pages/{mid_priv_id}.md"),
        format!("/public/docs/{open_tok}/pages/{leaf_pub_id}.md"),
        format!("/public/docs/{open_tok}/assets/{leaf_asset_id}"),
    ] {
        app.get(blocked).await.assert_status(404);
    }

    let locked_link: Value = app
        .post(format!("/api/v1/docs/{root_id}/public-links"))
        .token(&f.owner_token)
        .json(json!({ "label": "Locked Probe", "include_subpages": true, "password": "StrongPassword!1" }))
        .await
        .assert_status(201)
        .json();
    let locked_tok = locked_link["link"]["token"].as_str().unwrap();

    for locked_probe in [
        format!("/public/docs/{locked_tok}?format=markdown"),
        format!("/public/docs/{locked_tok}?format=md"),
        format!("/public/docs/{locked_tok}/pages/{root_id}.md"),
    ] {
        let res = app.get(locked_probe).header("accept", "text/markdown").await;
        res.assert_status(401);
        assert!(!res.text().contains("Root visible."));
    }

    // 6. smartLink to unauthorized Private page inside Public page must be redacted in ?format=markdown
    let host_with_smartlink: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project_a.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Public Host With SmartLink",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Host intro." }] },
                    { "type": "smartLink", "attrs": { "url": format!("/docs/{priv_parent_id}"), "title": "Private Parent Secret" } }
                ]
            }
        }))
        .await
        .assert_status(201)
        .json();
    let host_id = host_with_smartlink["id"].as_u64().unwrap();
    let md_res = app
        .get(format!("/api/v1/docs/{host_id}?format=markdown"))
        .token(&f.viewer_read_token)
        .await;
    md_res.assert_ok();
    let md_body = md_res.text();
    assert!(
        !md_body.contains("Private Parent Secret") && !md_body.contains(&format!("/docs/{priv_parent_id}")),
        "smartLink to private page leaked into markdown response: {md_body}"
    );

    Ok(())
}

#[cfg(feature = "agent-runtime")]
async fn start_agent_run_for(
    app: &Application,
    f: &SecurityFixture,
    project_id: u64,
    agent_user_id: u64,
    agent_token: &str,
) -> laravel::Result<(u64, String, u64, u64)> {
    let issue: Value = app
        .post("/api/v1/issues")
        .token(&f.owner_token)
        .json(json!({
            "project_id": project_id,
            "issue_type_id": f.issue_type.id,
            "summary": "Agent docs probe issue",
            "assignee_id": agent_user_id,
        }))
        .await
        .assert_status(201)
        .json();
    let issue_key = issue["key"].as_str().unwrap().to_owned();
    let issue_id = issue["id"].as_u64().unwrap();
    let lease: Value = app
        .post(format!("/api/v1/issues/{issue_key}/lease"))
        .token(agent_token)
        .json(json!({ "lease_ttl": 3600 }))
        .await
        .assert_ok()
        .json();
    let lease_id = lease["id"].as_u64().unwrap();
    let run: Value = app
        .post("/api/v1/agent-runs")
        .token(agent_token)
        .json(json!({ "issue_id": issue_id, "lease_id": lease_id }))
        .await
        .assert_ok()
        .json();
    Ok((run["id"].as_u64().unwrap(), issue_key, lease_id, issue_id))
}

#[cfg(feature = "agent-runtime")]
static MCP_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(feature = "agent-runtime")]
struct McpEnvGuard {
    prev: Vec<(&'static str, Option<String>)>,
    _lock: tokio::sync::MutexGuard<'static, ()>,
}

#[cfg(feature = "agent-runtime")]
impl McpEnvGuard {
    async fn enable() -> Self {
        let lock = MCP_ENV_LOCK.lock().await;
        let vars = [
            ("COMPASIFY_MCP_HTTP_ENABLED", "1"),
            ("COMPASIFY_MCP_LOOPBACK_HTTP", "1"),
            ("COMPASIFY_MCP_ALLOWED_ORIGINS", "https://allowed.example"),
        ];
        let prev = vars.iter().map(|(k, _)| (*k, std::env::var(k).ok())).collect();
        for (k, v) in vars {
            // SAFETY: serialized via MCP_ENV_LOCK.
            unsafe { std::env::set_var(k, v) };
        }
        Self { prev, _lock: lock }
    }
}

#[cfg(feature = "agent-runtime")]
impl Drop for McpEnvGuard {
    fn drop(&mut self) {
        for (k, prev) in &self.prev {
            // SAFETY: serialized via MCP_ENV_LOCK.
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
async fn call_mcp(app: &Application, token: &str, id: u64, name: &str, arguments: Value) -> Value {
    app.post("/mcp")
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
        .json()
}

#[cfg(feature = "agent-runtime")]
#[laravel::test(app = app::testing::create)]
async fn r2_agent_workspace_escape_cross_project_run_and_hitl_probes(app: Application) -> laravel::Result<()> {
    let _env = McpEnvGuard::enable().await;
    let f = setup_fixture(&app).await?;

    let (run_a_id, _, _, _) =
        start_agent_run_for(&app, &f, f.project_a.id, f.agent_a_user_id, &f.agent_a_token).await?;
    let (run_b_id, _, _, _) =
        start_agent_run_for(&app, &f, f.project_b.id, f.agent_b_user_id, &f.agent_b_token).await?;

    // Workspace space + pages in Project A & Project B
    app.post("/api/v1/docs/spaces")
        .token(&f.owner_token)
        .json(json!({ "key": "CORP", "name": "Corp Workspace", "kind": "workspace" }))
        .await
        .assert_status(201);

    let page_a: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project_a.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Project A Spec",
            "content_markdown": "# Spec\n\n## Alpha\n\nAlpha baseline.\n\n## Beta\n\nBeta baseline.\n"
        }))
        .await
        .assert_status(201)
        .json();
    let page_a_id = page_a["id"].as_u64().unwrap();

    let page_b: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project_b.id))
        .token(&f.owner_token)
        .json(json!({ "title": "Project B Spec", "content_markdown": "# B\n\n## Alpha\n\nB baseline." }))
        .await
        .assert_status(201)
        .json();
    let page_b_id = page_b["id"].as_u64().unwrap();

    // 1. Workspace escape & cross-project agent_run_id probes
    app.post("/api/v1/docs/pages")
        .token(&f.agent_a_token)
        .json(json!({ "space_key": "CORP", "title": "Escape", "content_markdown": "# Esc", "agent_run_id": run_a_id }))
        .await
        .assert_status(403);

    let mcp_escape = call_mcp(
        &app,
        &f.agent_a_token,
        1,
        "docs_create",
        json!({ "space_key": "CORP", "title": "MCP Escape", "content_markdown": "# Esc", "agent_run_id": run_a_id }),
    )
    .await;
    assert_eq!(mcp_escape["result"]["isError"], json!(true));

    app.post(format!("/api/v1/projects/{}/docs", f.project_b.id))
        .token(&f.agent_a_token)
        .json(json!({ "title": "Cross Project", "content_markdown": "# No", "agent_run_id": run_a_id }))
        .await
        .assert_status(403);

    app.post(format!("/api/v1/docs/{page_a_id}/sections"))
        .token(&f.agent_a_token)
        .json(json!({ "heading": "Alpha", "content_markdown": "Cross run", "agent_run_id": run_b_id }))
        .await
        .assert_status(403);

    app.post(format!("/api/v1/docs/{page_b_id}/sections"))
        .token(&f.agent_a_token)
        .json(json!({ "heading": "Alpha", "content_markdown": "Cross page", "agent_run_id": run_a_id }))
        .await
        .assert_status(403);

    // Non-allowlisted admin/governance routes blocked for jca_ agent
    for forbidden_post in [
        format!("/api/v1/docs/{page_a_id}/lock"),
        format!("/api/v1/docs/{page_a_id}/archive"),
        format!("/api/v1/docs/{page_a_id}/move"),
        format!("/api/v1/docs/{page_a_id}/shares"),
        format!("/api/v1/docs/{page_a_id}/verify"),
        format!("/api/v1/docs/{page_a_id}/public-links"),
    ] {
        app.post(forbidden_post)
            .token(&f.agent_a_token)
            .json(json!({}))
            .await
            .assert_status(403);
    }
    app.delete(format!("/api/v1/docs/{page_a_id}"))
        .token(&f.agent_a_token)
        .await
        .assert_status(403);

    // 2. Concurrent human edit (Beta) + agent docs_update_section (Alpha)
    let page_model = Page::find_or_fail(page_a_id).await?;
    let mut human_doc = page_model.content_json.clone();
    for node in human_doc["content"].as_array_mut().unwrap().iter_mut() {
        if node.to_string().contains("Beta baseline.") {
            *node = json!({
                "type": "paragraph",
                "content": [{ "type": "text", "text": "Concurrent human Beta edit." }]
            });
        }
    }
    let human_fut = app
        .patch(format!("/docs/{page_a_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": human_doc,
            "expected_version": page_model.content_version
        }));
    let agent_fut = app
        .post(format!("/api/v1/docs/{page_a_id}/sections"))
        .token(&f.agent_a_token)
        .json(json!({
            "heading": "Alpha",
            "content_markdown": "Concurrent agent Alpha edit.",
            "agent_run_id": run_a_id
        }));
    let (h_res, a_res) = tokio::join!(human_fut, agent_fut);
    h_res.assert_ok();
    a_res.assert_ok();
    let merged = Page::find_or_fail(page_a_id).await?;
    let merged_text = merged.content_stripped.as_deref().unwrap_or("");
    assert!(merged_text.contains("Concurrent human Beta edit."));
    assert!(merged_text.contains("Concurrent agent Alpha edit."));

    // 3. HITL bypass probes via PATCH /api/v1/docs/{page} on Approved, Verified, and require_change_requests
    let mut approved_page = Page::find_or_fail(page_a_id).await?;
    let space_id = approved_page.space_id.unwrap();
    update!(approved_page {
        approval_status: PageApprovalStatus::Approved,
        verification_status: PageVerificationStatus::Verified
    })
    .await?;

    // Content & title PATCH must be rejected (409)
    app.patch(format!("/api/v1/docs/{page_a_id}"))
        .token(&f.agent_a_token)
        .json(json!({ "content_markdown": "# Bypassed", "agent_run_id": run_a_id }))
        .await
        .assert_status(409);
    app.patch(format!("/api/v1/docs/{page_a_id}"))
        .token(&f.agent_a_token)
        .json(json!({ "title": "Bypassed Title", "agent_run_id": run_a_id }))
        .await
        .assert_status(409);

    // Metadata-only PATCH (properties / icon_emoji / cover_color) on Approved/Verified page MUST NOT mutate without HITL
    let meta_bypass = app
        .patch(format!("/api/v1/docs/{page_a_id}"))
        .token(&f.agent_a_token)
        .json(json!({
            "properties": { "summary": "Agent bypassed HITL metadata!" },
            "icon_emoji": "💀",
            "agent_run_id": run_a_id
        }))
        .await;
    assert!(
        matches!(meta_bypass.status().as_u16(), 403 | 409),
        "PATCH metadata on Approved/Verified page by agent must not bypass HITL, got {}",
        meta_bypass.status()
    );
    let after_meta_probe = Page::find_or_fail(page_a_id).await?;
    assert_ne!(after_meta_probe.icon_emoji.as_deref(), Some("💀"));

    // Reset governance flags and test require_change_requests space
    update!(approved_page {
        approval_status: PageApprovalStatus::Draft,
        verification_status: PageVerificationStatus::Unverified
    })
    .await?;
    let mut space = PageSpace::find_or_fail(space_id).await?;
    update!(space {
        settings: json!({ "require_change_requests": true })
    })
    .await?;
    app.patch(format!("/api/v1/docs/{page_a_id}"))
        .token(&f.agent_a_token)
        .json(json!({ "content_markdown": "# CR Bypass", "agent_run_id": run_a_id }))
        .await
        .assert_status(409);
    update!(space { settings: json!({}) }).await?;

    // 4. Agent docs_diff must NOT leak private pageEmbed titles, suggestionDelete text, or jqlIssuesBlock
    let priv_ws: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({ "space_key": "CORP", "title": "M&A Target Secret", "access": "private", "content_markdown": "# Secret" }))
        .await
        .assert_status(201)
        .json();
    let priv_ws_id = priv_ws["id"].as_u64().unwrap();

    let v1_doc = app
        .post(format!("/api/v1/projects/{}/docs", f.project_a.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Diff Leak Probe",
            "content_markdown": "# Diff\n\nBaseline paragraph."
        }))
        .await
        .assert_status(201)
        .json();
    let diff_page_id = v1_doc["id"].as_u64().unwrap();
    let diff_page_model = Page::find_or_fail(diff_page_id).await?;
    app.patch(format!("/api/v1/docs/{diff_page_id}"))
        .token(&f.owner_token)
        .json(json!({
            "expected_version": diff_page_model.content_version,
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "text": "Updated paragraph. " },
                            {
                                "type": "text",
                                "text": "Confidential salary deletion",
                                "marks": [{
                                    "type": "suggestionDelete",
                                    "attrs": { "suggestion_id": "s1", "author_id": f.owner.id, "author_name": "Owner" }
                                }]
                            }
                        ]
                    },
                    { "type": "pageEmbed", "attrs": { "page_id": priv_ws_id, "title": "M&A Target Secret" } },
                    { "type": "jqlIssuesBlock", "attrs": { "jql": "project = SECRET_EXEC" } }
                ]
            }
        }))
        .await
        .assert_ok();
    app.post(format!("/api/v1/docs/{diff_page_id}/versions"))
        .token(&f.owner_token)
        .json(json!({}))
        .await
        .assert_status(201);

    let versions: Value = app
        .get(format!("/api/v1/docs/{diff_page_id}/versions"))
        .token(&f.agent_a_token)
        .await
        .assert_ok()
        .json();
    let v_arr = versions["versions"].as_array().unwrap();
    let v_to = v_arr[0]["id"].as_u64().unwrap();
    let v_from = v_arr[1]["id"].as_u64().unwrap();

    let rest_diff: Value = app
        .get(format!(
            "/api/v1/docs/{diff_page_id}/versions/diff?from={v_from}&to={v_to}"
        ))
        .token(&f.agent_a_token)
        .await
        .assert_ok()
        .json();
    let diff_dump = rest_diff.to_string();
    assert!(
        !diff_dump.contains("M&A Target Secret"),
        "docs_diff leaked pageEmbed title: {diff_dump}"
    );
    assert!(
        !diff_dump.contains("Confidential salary deletion"),
        "docs_diff leaked suggestionDelete: {diff_dump}"
    );
    assert!(
        !diff_dump.contains("SECRET_EXEC"),
        "docs_diff leaked jqlIssuesBlock: {diff_dump}"
    );

    // 5. Released WorkLease & stale runtime generation AgentRun MUST NOT be able to write docs
    // 5a. Disable and re-enable project runtime -> bumps generation, invalidating run_a_id
    app.patch(format!("/projects/{}/settings/agent-runtime", f.project_a.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled": false }))
        .await
        .assert_redirect();
    app.patch(format!("/projects/{}/settings/agent-runtime", f.project_a.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled": true }))
        .await
        .assert_redirect();

    let stale_gen_res = app
        .post(format!("/api/v1/docs/{page_a_id}/sections"))
        .token(&f.agent_a_token)
        .json(json!({
            "heading": "Alpha",
            "content_markdown": "Using stale generation run",
            "agent_run_id": run_a_id
        }))
        .await;
    assert!(
        matches!(stale_gen_res.status().as_u16(), 403 | 409),
        "stale AgentRun after runtime toggle cycle must be rejected, got {}",
        stale_gen_res.status()
    );

    // 5b. Start a fresh run, then release its WorkLease (lease_ttl = 0) -> docs writes must fail
    let (fresh_run_id, fresh_issue_key, fresh_lease_id, _) =
        start_agent_run_for(&app, &f, f.project_a.id, f.agent_a_user_id, &f.agent_a_token).await?;
    app.patch(format!("/api/v1/issues/{fresh_issue_key}/lease"))
        .token(&f.agent_a_token)
        .json(json!({ "lease_id": fresh_lease_id, "lease_ttl": 0 }))
        .await
        .assert_ok();

    let released_lease_res = app
        .post(format!("/api/v1/docs/{page_a_id}/sections"))
        .token(&f.agent_a_token)
        .json(json!({
            "heading": "Alpha",
            "content_markdown": "Using released lease run",
            "agent_run_id": fresh_run_id
        }))
        .await;
    assert!(
        matches!(released_lease_res.status().as_u16(), 403 | 409),
        "AgentRun with released/expired WorkLease must be rejected, got {}",
        released_lease_res.status()
    );

    // 5c. Stopped AgentRun -> rejected (403)
    let rid = fresh_run_id as i64;
    db::query!("UPDATE agent_runs SET state = 'stopped', ended_at = 1 WHERE id = {rid}")
        .update()
        .await?;
    app.post(format!("/api/v1/docs/{page_a_id}/sections"))
        .token(&f.agent_a_token)
        .json(json!({
            "heading": "Alpha",
            "content_markdown": "Using stopped run",
            "agent_run_id": fresh_run_id
        }))
        .await
        .assert_status(403);

    Ok(())
}

#[cfg(not(feature = "agent-runtime"))]
#[laravel::test(app = app::testing::create)]
async fn r2_no_default_features_rejects_agent_writes_and_unmounts_mcp(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;

    let human_page: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project_a.id))
        .token(&f.owner_token)
        .json(json!({ "title": "Human Page", "content_markdown": "# Human\n\n## Sec\n\nBody." }))
        .await
        .assert_status(201)
        .json();
    let page_id = human_page["id"].as_u64().unwrap();

    // /mcp unmounted
    app.post("/mcp")
        .token(&f.agent_a_token)
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }))
        .await
        .assert_status(404);

    // Agent reads work
    app.get(format!("/api/v1/docs/{page_id}"))
        .token(&f.agent_a_token)
        .await
        .assert_ok();

    // All agent writes rejected
    app.post(format!("/api/v1/projects/{}/docs", f.project_a.id))
        .token(&f.agent_a_token)
        .json(json!({ "title": "No", "content_markdown": "# No" }))
        .await
        .assert_status(403);
    app.patch(format!("/api/v1/docs/{page_id}"))
        .token(&f.agent_a_token)
        .json(json!({ "title": "No" }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{page_id}/comments"))
        .token(&f.agent_a_token)
        .json(json!({ "body_markdown": "No" }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{page_id}/change-requests"))
        .token(&f.agent_a_token)
        .json(json!({ "title": "No", "content_markdown": "# No" }))
        .await
        .assert_status(403);
    let sec_status = app
        .post(format!("/api/v1/docs/{page_id}/sections"))
        .token(&f.agent_a_token)
        .json(json!({ "heading": "Sec", "content_markdown": "No" }))
        .await
        .status()
        .as_u16();
    assert!(matches!(sec_status, 403 | 404 | 405));

    Ok(())
}
