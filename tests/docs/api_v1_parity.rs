use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Group, GroupMember, IssueType, OrgRole, Organization, OrganizationMember, Page, PersonalApiToken, Project,
    ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::create;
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
struct Fixture {
    org: Organization,
    owner: User,
    editor: User,
    viewer: User,
    project: Project,
    other_project: Project,
    dev_role: ProjectRole,
    owner_token: String,
    editor_read_docs_token: String,
    editor_write_docs_token: String,
    viewer_read_docs_token: String,
    scoped_project_token: String,
    issues_only_token: String,
}

async fn create_scoped_token(
    user: &User,
    name: &str,
    scopes: Vec<&str>,
    project_ids: Option<Vec<u64>>,
) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(scopes.into_iter().map(str::to_owned).collect()),
        project_ids: project_ids.map(DbJson),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let editor = User::factory().create().await?;
    let viewer = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "API Parity Org", Some("api-parity-org")).await?;
    for u in [&editor, &viewer] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    for (key, name) in [("ALPHA", "Alpha Project"), ("BETA", "Beta Project")] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({ "key": key, "name": name, "template": "scrum" }))
            .await
            .assert_redirect();
    }

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("ALPHA"))
        .await?
        .expect("ALPHA created");
    let other_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("BETA"))
        .await?
        .expect("BETA created");

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("Developers role");
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .expect("Viewers role");

    for pid in [project.id, other_project.id] {
        create!(ProjectRoleAssignment {
            project_id: pid,
            project_role_id: dev_role.id,
            subject_type: SubjectType::User,
            subject_id: editor.id,
        })
        .await?;
    }
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    let owner_token = create_scoped_token(&owner, "owner", vec!["read", "write"], None).await?;
    let editor_read_docs_token = create_scoped_token(&editor, "ed-r", vec!["read:docs"], None).await?;
    let editor_write_docs_token = create_scoped_token(&editor, "ed-rw", vec!["read:docs", "write:docs"], None).await?;
    let viewer_read_docs_token = create_scoped_token(&viewer, "vw-r", vec!["read:docs"], None).await?;
    let scoped_project_token = create_scoped_token(
        &editor,
        "proj-scoped",
        vec!["read:docs", "write:docs"],
        Some(vec![project.id]),
    )
    .await?;
    let issues_only_token =
        create_scoped_token(&editor, "issues-only", vec!["read:issues", "write:issues"], None).await?;

    Ok(Fixture {
        org,
        owner,
        editor,
        viewer,
        project,
        other_project,
        dev_role,
        owner_token,
        editor_read_docs_token,
        editor_write_docs_token,
        viewer_read_docs_token,
        scoped_project_token,
        issues_only_token,
    })
}

#[laravel::test]
async fn api_v1_openapi_route_ordering_and_full_docs_parity(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture(&app).await?;

    // 1. GET /api/v1/docs still returns OpenAPI UI (200 HTML) and /openapi.json covers new routes
    app.get("/api/v1/docs")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/html")
        .assert_see("Compasify REST API v1");

    let spec: Value = app.get("/api/v1/openapi.json").await.assert_ok().json();
    let paths = spec["paths"].as_object().expect("openapi paths");
    for required_path in [
        "/docs/{page}/move",
        "/docs/{page}/lock",
        "/docs/{page}/unlock",
        "/docs/{page}/archive",
        "/docs/{page}/restore",
        "/docs/{page}/shares",
        "/docs/{page}/access",
        "/docs/{page}/labels",
        "/docs/{page}/assets",
        "/docs/templates",
        "/docs/templates/{page_template}",
        "/docs/{page}/save-as-template",
        "/docs/{page}/change-requests",
        "/docs/{page}/change-requests/{page_change_request}/approve",
        "/docs/{page}/change-requests/{page_change_request}/merge",
        "/docs/{page}/change-requests/{page_change_request}/close",
        "/docs/spaces/{space}/tree",
        "/projects/{project}/docs/tree",
    ] {
        assert!(
            paths.contains_key(required_path),
            "OpenAPI spec missing {required_path}"
        );
    }

    // Create two workspace spaces (ENG, ARCH) so move/tree/CQL can be verified
    app.post("/api/v1/docs/spaces")
        .token(&f.owner_token)
        .json(json!({ "key": "ENG", "name": "Engineering", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.post("/api/v1/docs/spaces")
        .token(&f.owner_token)
        .json(json!({ "key": "ARCH", "name": "Architecture", "kind": "workspace" }))
        .await
        .assert_status(201);

    // 2. Scope checks: issues-only token cannot read/write docs; read:docs cannot write; write:docs works
    app.get("/api/v1/docs/templates")
        .token(&f.issues_only_token)
        .await
        .assert_status(403);
    app.post("/api/v1/docs/templates")
        .token(&f.editor_read_docs_token)
        .json(json!({ "name": "Blocked Read Scope", "content_markdown": "# No" }))
        .await
        .assert_status(403);

    // 3. Route ordering & Templates CRUD + save-as-template + instantiate
    let tpl_list: Value = app
        .get("/api/v1/docs/templates")
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .json();
    assert!(tpl_list["templates"].is_array());

    let created_tpl: Value = app
        .post("/api/v1/docs/templates")
        .token(&f.editor_write_docs_token)
        .json(json!({
            "name": "RFC {{input:service}} Spec",
            "description": "Service RFC template",
            "category": "engineering",
            "content_markdown": "# RFC {{input:service}}\n\n## Context\n\nTarget service: {{input:service}}\n"
        }))
        .await
        .assert_status(201)
        .json();
    let tpl_id = created_tpl["id"].as_u64().unwrap();

    app.get(format!("/api/v1/docs/templates/{tpl_id}"))
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .assert_json_path("id", tpl_id);

    // Instantiate template into ENG space
    let page_from_tpl: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.editor_write_docs_token)
        .json(json!({
            "space_key": "ENG",
            "template_id": tpl_id,
            "template_inputs": { "service": "BillingGateway" }
        }))
        .await
        .assert_status(201)
        .json();
    let page_id = page_from_tpl["id"].as_u64().unwrap();
    assert_eq!(page_from_tpl["title"], "RFC BillingGateway Spec");

    // Save existing page as template & delete custom template
    let saved_tpl: Value = app
        .post(format!("/api/v1/docs/{page_id}/save-as-template"))
        .token(&f.editor_write_docs_token)
        .json(json!({ "name": "Cloned RFC Template", "category": "custom" }))
        .await
        .assert_status(201)
        .json();
    let saved_tpl_id = saved_tpl["id"].as_u64().unwrap();

    // Project-scoped token cannot delete organization template (403)
    app.delete(format!("/api/v1/docs/templates/{saved_tpl_id}"))
        .token(&f.scoped_project_token)
        .await
        .assert_status(403);
    app.delete(format!("/api/v1/docs/templates/{saved_tpl_id}"))
        .token(&f.editor_write_docs_token)
        .await
        .assert_ok()
        .assert_json_path("deleted", true);

    // 4. Tree endpoints (static routes not shadowed by /docs/{page})
    let eng_tree: Value = app
        .get("/api/v1/docs/spaces/ENG/tree")
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .json();
    assert!(eng_tree["tree"].as_array().unwrap().iter().any(|p| p["id"] == page_id));
    app.get("/api/v1/docs/spaces/ENG/tree")
        .token(&f.scoped_project_token)
        .await
        .assert_status(403);

    for (project, token) in [
        (&f.project, &f.editor_read_docs_token),
        (&f.other_project, &f.scoped_project_token),
    ] {
        app.post(format!("/api/v1/projects/{}/docs", project.id))
            .token(token)
            .json(json!({ "title": "Outside the key's reach", "content_markdown": "Denied" }))
            .await
            .assert_status(403);
    }

    let proj_page: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Alpha Service Runbook",
            "content_markdown": "# Runbook\n\nRestart worker safely."
        }))
        .await
        .assert_status(201)
        .json();
    let proj_page_id = proj_page["id"].as_u64().unwrap();

    let proj_tree: Value = app
        .get(format!("/api/v1/projects/{}/docs/tree", f.project.id))
        .token(&f.scoped_project_token)
        .await
        .assert_ok()
        .json();
    assert!(
        proj_tree["tree"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == proj_page_id)
    );
    app.get(format!("/api/v1/projects/{}/docs/tree", f.other_project.id))
        .token(&f.scoped_project_token)
        .await
        .assert_status(403);

    // 5. Move, Lock/Unlock, Archive/Restore
    app.post(format!("/api/v1/docs/{page_id}/move"))
        .token(&f.editor_write_docs_token)
        .json(json!({ "space_key": "ARCH" }))
        .await
        .assert_ok()
        .assert_json_path("id", page_id);

    let arch_tree: Value = app
        .get("/api/v1/docs/spaces/ARCH/tree")
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .json();
    assert!(arch_tree["tree"].as_array().unwrap().iter().any(|p| p["id"] == page_id));

    app.post(format!("/api/v1/docs/{page_id}/lock"))
        .token(&f.editor_write_docs_token)
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_path("is_locked", true);
    app.post(format!("/api/v1/docs/{page_id}/unlock"))
        .token(&f.editor_write_docs_token)
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_path("is_locked", false);
    app.post(format!("/api/v1/docs/{page_id}/lock"))
        .token(&f.editor_write_docs_token)
        .json(json!({}))
        .await
        .assert_ok();
    app.delete(format!("/api/v1/docs/{page_id}/lock"))
        .token(&f.editor_write_docs_token)
        .await
        .assert_ok()
        .assert_json_path("is_locked", false);

    app.post(format!("/api/v1/docs/{page_id}/archive"))
        .token(&f.editor_write_docs_token)
        .json(json!({}))
        .await
        .assert_ok();
    assert!(Page::find_or_fail(page_id).await?.archived_at.is_some());
    app.post(format!("/api/v1/docs/{page_id}/restore"))
        .token(&f.editor_write_docs_token)
        .json(json!({}))
        .await
        .assert_ok();
    assert!(Page::find_or_fail(page_id).await?.archived_at.is_none());

    // 6. Labels CRUD + CQL search
    let attached_labels: Value = app
        .post(format!("/api/v1/docs/{page_id}/labels"))
        .token(&f.editor_write_docs_token)
        .json(json!({ "name": "architecture", "color": "#0C66E4" }))
        .await
        .assert_status(201)
        .json();
    let label_id = attached_labels["labels"][0]["id"].as_u64().unwrap();
    app.get(format!("/api/v1/docs/{page_id}/labels"))
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .assert_json_count_at("labels", 1);

    let cql_res: Value = app
        .get("/api/v1/docs/search?cql=space+%3D+%22ARCH%22+AND+label+%3D+%22architecture%22")
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .json();
    assert_eq!(cql_res["pages"].as_array().unwrap().len(), 1);
    assert_eq!(cql_res["pages"][0]["id"], page_id);

    app.delete(format!("/api/v1/docs/{page_id}/labels/{label_id}"))
        .token(&f.editor_write_docs_token)
        .await
        .assert_ok()
        .assert_json_count_at("labels", 0);

    // 7. Shares CRUD + PATCH /access + inherited PagePolicy permissions
    let group = create!(Group {
        organization_id: f.org.id,
        name: "Platform Eng",
        slug: "platform-eng",
        description: Some("Platform"),
        is_system: false,
    })
    .await?;
    create!(GroupMember {
        group_id: group.id,
        user_id: f.viewer.id,
        created_at: laravel::now(),
    })
    .await?;

    // Set page private -> viewer loses access until shared to group
    app.patch(format!("/api/v1/docs/{page_id}/access"))
        .token(&f.editor_write_docs_token)
        .json(json!({ "access": "private" }))
        .await
        .assert_ok()
        .assert_json_path("access", "private");

    // Public child under Private parent inherits restriction
    let child_under_private: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.editor_write_docs_token)
        .json(json!({
            "space_key": "ARCH",
            "parent_id": page_id,
            "title": "Public Child Under Private",
            "access": "public",
            "content_markdown": "# Child\n\nInherited private."
        }))
        .await
        .assert_status(201)
        .json();
    let child_id = child_under_private["id"].as_u64().unwrap();

    // Remove viewer from group temporarily -> 404 on child_id
    let gm = GroupMember::first_where(GroupMember::group_id.eq(group.id) & GroupMember::user_id.eq(f.viewer.id))
        .await?
        .unwrap();
    gm.delete().await?;
    app.get(format!("/api/v1/docs/{child_id}"))
        .token(&f.viewer_read_docs_token)
        .await
        .assert_status(404);

    // Share parent with Group and add viewer back -> immediate 200
    let shares_res: Value = app
        .post(format!("/api/v1/docs/{page_id}/shares"))
        .token(&f.editor_write_docs_token)
        .json(json!({ "subject_type": "group", "subject_id": group.id, "role": "viewer" }))
        .await
        .assert_status(201)
        .json();
    let share_id = shares_res["shares"][0]["id"].as_u64().unwrap();
    create!(GroupMember {
        group_id: group.id,
        user_id: f.viewer.id,
        created_at: laravel::now(),
    })
    .await?;
    app.get(format!("/api/v1/docs/{child_id}"))
        .token(&f.viewer_read_docs_token)
        .await
        .assert_ok();
    app.get(format!("/api/v1/docs/{page_id}/shares"))
        .token(&f.viewer_read_docs_token)
        .await
        .assert_ok()
        .assert_json_count_at("shares", 1);

    // Project role share on project doc (non-owner gets 403; owner succeeds 201)
    app.post(format!("/api/v1/docs/{proj_page_id}/shares"))
        .token(&f.scoped_project_token)
        .json(json!({ "subject_type": "project_role", "subject_id": f.dev_role.id, "role": "editor" }))
        .await
        .assert_status(403);
    app.post(format!("/api/v1/docs/{proj_page_id}/shares"))
        .token(&f.owner_token)
        .json(json!({ "subject_type": "project_role", "subject_id": f.dev_role.id, "role": "editor" }))
        .await
        .assert_status(201);

    // Delete share -> viewer loses access again (404)
    app.delete(format!("/api/v1/docs/{page_id}/shares/{share_id}"))
        .token(&f.editor_write_docs_token)
        .await
        .assert_ok()
        .assert_json_count_at("shares", 0);
    app.get(format!("/api/v1/docs/{child_id}"))
        .token(&f.viewer_read_docs_token)
        .await
        .assert_status(404);

    // Restore public access for further tests
    app.patch(format!("/api/v1/docs/{page_id}/access"))
        .token(&f.editor_write_docs_token)
        .json(json!({ "access": "public" }))
        .await
        .assert_ok();

    // 8. Assets CRUD + 415 when Idempotency-Key sent on multipart
    app.post(format!("/api/v1/docs/{page_id}/assets"))
        .token(&f.editor_write_docs_token)
        .header("idempotency-key", "asset-multipart-1")
        .attach("file", Attachment::from_data(VALID_PNG.to_vec(), "arch.png"))
        .await
        .assert_status(415);

    let asset: Value = app
        .post(format!("/api/v1/docs/{page_id}/assets"))
        .token(&f.editor_write_docs_token)
        .attach("file", Attachment::from_data(VALID_PNG.to_vec(), "arch.png"))
        .await
        .assert_status(201)
        .json();
    let asset_id = asset["id"].as_u64().unwrap();
    app.get(format!("/api/v1/docs/{page_id}/assets"))
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .assert_json_count_at("assets", 1);
    app.get(format!("/api/v1/docs/{page_id}/assets/{asset_id}"))
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .assert_header_contains("content-type", "image/png");
    app.delete(format!("/api/v1/docs/{page_id}/assets/{asset_id}"))
        .token(&f.editor_write_docs_token)
        .await
        .assert_ok()
        .assert_json_path("deleted", true);

    // 9. Change Requests CRUD + approve + merge + close
    let cr_res: Value = app
        .post(format!("/api/v1/docs/{page_id}/change-requests"))
        .token(&f.editor_write_docs_token)
        .json(json!({
            "title": "Add Security Section",
            "description": "Adds security posture details",
            "content_markdown": "# RFC BillingGateway Spec\n\n## Security\n\nEnforce mTLS everywhere.\n"
        }))
        .await
        .assert_status(201)
        .json();
    let cr_id = cr_res["change_request"]["id"].as_u64().unwrap();

    app.get(format!("/api/v1/docs/{page_id}/change-requests"))
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok()
        .assert_json_count_at("change_requests", 1);
    app.get(format!("/api/v1/docs/{page_id}/change-requests/{cr_id}"))
        .token(&f.editor_read_docs_token)
        .await
        .assert_ok();
    app.post(format!("/api/v1/docs/{page_id}/change-requests/{cr_id}/approve"))
        .token(&f.owner_token)
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_path("change_request.status", "approved");
    app.post(format!("/api/v1/docs/{page_id}/change-requests/{cr_id}/merge"))
        .token(&f.owner_token)
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_path("change_request.status", "merged");
    let merged_page = Page::find_or_fail(page_id).await?;
    assert!(
        merged_page
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Enforce mTLS everywhere")
    );

    let cr_to_close: Value = app
        .post(format!("/api/v1/docs/{page_id}/change-requests"))
        .token(&f.editor_write_docs_token)
        .json(json!({ "title": "Draft To Close", "content_markdown": "# Draft" }))
        .await
        .assert_status(201)
        .json();
    let cr_close_id = cr_to_close["change_request"]["id"].as_u64().unwrap();
    app.post(format!("/api/v1/docs/{page_id}/change-requests/{cr_close_id}/close"))
        .token(&f.editor_write_docs_token)
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_path("change_request.status", "closed");

    // 10. Idempotency-Key replay & payload mismatch conflict (409)
    let idem_body = json!({
        "space_key": "ARCH",
        "title": "Idempotent API Page",
        "content_markdown": "# Idempotent\n\nCreated once."
    });
    let first_idem = app
        .post("/api/v1/docs/pages")
        .token(&f.editor_write_docs_token)
        .header("idempotency-key", "docs-idem-key-1")
        .json(idem_body.clone())
        .await;
    first_idem
        .assert_status(201)
        .assert_header("idempotency-replayed", "false");
    let first_id = first_idem.json()["id"].as_u64().unwrap();

    let replay_idem = app
        .post("/api/v1/docs/pages")
        .token(&f.editor_write_docs_token)
        .header("idempotency-key", "docs-idem-key-1")
        .json(idem_body)
        .await;
    replay_idem
        .assert_status(201)
        .assert_header("idempotency-replayed", "true");
    assert_eq!(replay_idem.json()["id"].as_u64().unwrap(), first_id);

    app.post("/api/v1/docs/pages")
        .token(&f.editor_write_docs_token)
        .header("idempotency-key", "docs-idem-key-1")
        .json(json!({ "space_key": "ARCH", "title": "Different Title" }))
        .await
        .assert_status(409);

    Ok(())
}

#[laravel::test]
async fn markdown_content_negotiation_and_zero_leakage_across_api_and_public_links(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // Create a secret issue and a private page that must never leak in .md responses
    let task_type = IssueType::first_where(IssueType::organization_id.eq(f.org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let secret_issue = create_issue(CreateIssueParams {
        project: f.other_project.clone(),
        reporter: f.owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "SECRET-ISSUE-SUMMARY-DO-NOT-LEAK".to_owned(),
        description_json: None,
        assignee_id: Some(f.owner.id),
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await?;

    let priv_page: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({
            "title": "Secret Embedded Vault",
            "access": "private",
            "content_markdown": "# Vault\n\nUltra confidential secret."
        }))
        .await
        .assert_status(201)
        .json();
    let priv_page_id = priv_page["id"].as_u64().unwrap();

    // Public project doc embedding the private page and secret issue
    let pub_proj_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "External Release Guide",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Overview" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Public developer documentation." }] },
                    { "type": "pageEmbed", "attrs": { "page_id": priv_page_id, "title": "Secret Embedded Vault" } },
                    {
                        "type": "issueEmbed",
                        "attrs": {
                            "issue_id": secret_issue.id,
                            "issue_key": secret_issue.key,
                            "summary": "LEAKED-CACHED-ISSUE-SUMMARY",
                            "assignee": f.owner.email
                        }
                    }
                ]
            }
        }))
        .await
        .assert_status(201)
        .json();
    let pub_doc_id = pub_proj_doc["id"].as_u64().unwrap();

    let pub_child: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "parent_id": pub_doc_id,
            "title": "Public Subpage Guide",
            "content_markdown": "# Subpage\n\nSubpage markdown body."
        }))
        .await
        .assert_status(201)
        .json();
    let pub_child_id = pub_child["id"].as_u64().unwrap();

    // 1. API v1 .md negotiation via Accept, ?format=markdown, and .md suffix
    for (path, accept) in [
        (format!("/api/v1/docs/{pub_doc_id}"), Some("text/markdown")),
        (format!("/api/v1/docs/{pub_doc_id}?format=markdown"), None),
        (format!("/api/v1/docs/{pub_doc_id}.md"), None),
    ] {
        let mut req = app.get(path).token(&f.viewer_read_docs_token);
        if let Some(acc) = accept {
            req = req.header("accept", acc);
        }
        let res = req.await;
        res.assert_ok()
            .assert_header("content-type", "text/markdown; charset=utf-8")
            .assert_header("vary", "Accept");
        let body = res.text();
        assert!(body.starts_with("---\n"), "expected YAML frontmatter: {body}");
        assert!(body.contains("title: External Release Guide") || body.contains("title: \"External Release Guide\""));
        assert!(body.contains("verification_status:"));
        assert!(body.contains("updated_at:"));
        assert!(body.contains("Public developer documentation."));
        assert!(!body.contains("Secret Embedded Vault"));
        assert!(!body.contains("Ultra confidential secret."));
        assert!(!body.contains("SECRET-ISSUE-SUMMARY-DO-NOT-LEAK"));
        assert!(!body.contains("LEAKED-CACHED-ISSUE-SUMMARY"));
        assert!(!body.contains(&f.owner.email));
    }

    // Project-scoped token cannot bypass scope check via .md suffix on another project's doc
    let other_proj_doc: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.other_project.id))
        .token(&f.owner_token)
        .json(json!({ "title": "Beta Secret", "content_markdown": "# Beta" }))
        .await
        .assert_status(201)
        .json();
    let other_id = other_proj_doc["id"].as_u64().unwrap();
    app.get(format!("/api/v1/docs/{other_id}.md"))
        .token(&f.scoped_project_token)
        .await
        .assert_status(403);

    // 2. Public Link Markdown Negotiation (open + password locked)
    let open_link: Value = app
        .post(format!("/api/v1/docs/{pub_doc_id}/public-links"))
        .token(&f.owner_token)
        .json(json!({ "label": "Open MD Link", "include_subpages": true, "allow_search_index": false }))
        .await
        .assert_status(201)
        .json();
    let open_token = open_link["link"]["token"].as_str().unwrap();

    for path in [
        format!("/public/docs/{open_token}?format=markdown"),
        format!("/public/docs/{open_token}"),
    ] {
        let mut req = app.get(&path);
        if !path.contains("format=") {
            req = req.header("accept", "text/markdown");
        }
        let res = req.await;
        res.assert_ok()
            .assert_header("content-type", "text/markdown; charset=utf-8")
            .assert_header("vary", "Accept")
            .assert_header("referrer-policy", "no-referrer")
            .assert_header_contains("x-robots-tag", "noindex");
        let text = res.text();
        assert!(text.starts_with("---\n"));
        assert!(text.contains("Public developer documentation."));
        assert!(!text.contains("space_key:"));
        assert!(!text.contains("organization_id"));
        assert!(!text.contains("Secret Embedded Vault"));
        assert!(!text.contains("LEAKED-CACHED-ISSUE-SUMMARY"));
        assert!(!text.contains(&f.owner.email));
    }

    let subpage_md = app
        .get(format!("/public/docs/{open_token}/pages/{pub_child_id}.md"))
        .await;
    subpage_md
        .assert_ok()
        .assert_header("content-type", "text/markdown; charset=utf-8")
        .assert_header("referrer-policy", "no-referrer");
    assert!(subpage_md.text().contains("Subpage markdown body."));

    // Password-locked public link MUST still return 401 and leak ZERO markdown
    let locked_link: Value = app
        .post(format!("/api/v1/docs/{pub_doc_id}/public-links"))
        .token(&f.owner_token)
        .json(json!({ "label": "Locked MD Link", "include_subpages": true, "password": "SecretPassword99" }))
        .await
        .assert_status(201)
        .json();
    let locked_token = locked_link["link"]["token"].as_str().unwrap();

    let locked_res = app
        .get(format!("/public/docs/{locked_token}?format=markdown"))
        .header("accept", "text/markdown")
        .await;
    locked_res
        .assert_status(401)
        .assert_header("referrer-policy", "no-referrer");
    assert!(!locked_res.text().contains("Public developer documentation."));

    app.get(format!("/public/docs/{locked_token}/pages/{pub_child_id}.md"))
        .await
        .assert_status(401)
        .assert_header("referrer-policy", "no-referrer");

    Ok(())
}

fn app_with_tight_rate_limit() -> Application {
    app::testing::configure()
        .with_env("API_RATE_LIMIT_PER_MINUTE", "3")
        .with_env("API_WRITE_RATE_LIMIT_PER_MINUTE", "2")
        .create()
}

#[laravel::test(app = app_with_tight_rate_limit)]
async fn api_v1_docs_endpoints_enforce_rate_limiting(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // Write rate limit = 2/min -> 3rd write hits 429 Too Many Requests
    for idx in 1..=2 {
        app.post("/api/v1/docs/templates")
            .token(&f.editor_write_docs_token)
            .json(json!({ "name": format!("Rate Limit Tpl {idx}"), "content_markdown": "# Tpl" }))
            .await
            .assert_status(201);
    }
    app.post("/api/v1/docs/templates")
        .token(&f.editor_write_docs_token)
        .json(json!({ "name": "Rate Limit Tpl 3", "content_markdown": "# Tpl" }))
        .await
        .assert_status(429);

    // Read rate limit = 3/min -> 4th read hits 429 Too Many Requests
    for _ in 0..3 {
        app.get("/api/v1/docs/templates")
            .token(&f.viewer_read_docs_token)
            .await
            .assert_ok();
    }
    app.get("/api/v1/docs/templates")
        .token(&f.viewer_read_docs_token)
        .await
        .assert_status(429);

    Ok(())
}
