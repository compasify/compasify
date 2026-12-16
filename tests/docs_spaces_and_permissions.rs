#![recursion_limit = "256"]

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AuditLog, DefaultAssignee, GranteeType, Group, GroupMember, Issue, IssueType, OrgRole, Organization,
    OrganizationMember, Page, PageLabel, PageLabelAssignment, PageSpace, PermissionScheme, PermissionSchemeGrant,
    PersonalApiToken, Project, ProjectPermission, ProjectRole, ProjectRoleAssignment, ProjectTemplate, SubjectType,
    User,
};
use app::services::{docs, page_search::PageSearchService};
use laravel::db::Json as DbJson;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

struct Fixture {
    org: Organization,
    owner: User,
    alice: User,
    bob: User,
    carol: User,
    stranger: User,
    project: Project,
    owner_token: String,
    alice_token: String,
    bob_token: String,
    carol_token: String,
}

async fn add_member(org: &Organization, user: &User) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn assign_role(org: &Organization, project: &Project, user: &User, role_name: &str) -> laravel::Result<()> {
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq(role_name))
        .await?
        .expect("role exists");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: user.id,
    })
    .await?;
    Ok(())
}

async fn create_api_token(user: &User, name: &str) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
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

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    let carol = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Spaces Org", Some("spaces-org")).await?;
    create_organization_with_defaults(&stranger, "Stranger Org", Some("stranger-org")).await?;
    for user in [&alice, &bob, &carol] {
        add_member(&org, user).await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CORE", "name": "Core Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CORE"))
        .await?
        .expect("project created");
    assign_role(&org, &project, &alice, "Developers").await?;
    assign_role(&org, &project, &bob, "Viewers").await?;

    let owner_token = create_api_token(&owner, "owner-tok").await?;
    let alice_token = create_api_token(&alice, "alice-tok").await?;
    let bob_token = create_api_token(&bob, "bob-tok").await?;
    let carol_token = create_api_token(&carol, "carol-tok").await?;

    Ok(Fixture {
        org,
        owner,
        alice,
        bob,
        carol,
        stranger,
        project,
        owner_token,
        alice_token,
        bob_token,
        carol_token,
    })
}

async fn create_page(app: &Application, user: &User, url: &str, body: Value) -> Value {
    app.post(url)
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()
}

async fn make_issue(f: &Fixture, project: &Project, summary: &str) -> laravel::Result<Issue> {
    let task = IssueType::first_where(IssueType::organization_id.eq(f.org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: f.owner.clone(),
        issue_type_id: task.id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id: None,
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
    .await
}

fn tree_ids(payload: &Value) -> Vec<u64> {
    payload["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect()
}

#[laravel::test]
async fn multi_workspace_spaces_home_links_blog_posts_and_legacy_compatibility(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // 1. Create three independent Workspace Spaces: ENG, HR, SEC
    for (key, name, emoji) in [
        ("ENG", "Engineering Handbook", "🛠️"),
        ("HR", "People Operations", "👥"),
        ("SEC", "Security & Compliance", "🛡️"),
    ] {
        let res: Value = app
            .post("/docs/spaces")
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({
                "key": key,
                "name": name,
                "description": format!("{name} space"),
                "kind": "workspace",
                "icon_emoji": emoji,
                "create_home_page": true,
                "sidebar_links": [
                    { "id": "runbooks", "label": format!("{key} Runbooks"), "url": format!("/docs/spaces/{key}") }
                ]
            }))
            .await
            .assert_status(201)
            .json();
        assert_eq!(res["space"]["key"], key);
        assert!(res["space"]["home_page_id"].as_u64().is_some());
    }

    // List visible spaces includes default WORKSPACE, CORE project space, and ENG/HR/SEC
    let spaces_res: Value = app
        .get("/docs/spaces")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let keys: Vec<&str> = spaces_res["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["key"].as_str())
        .collect();
    for expected in ["WORKSPACE", "CORE", "ENG", "HR", "SEC"] {
        assert!(keys.contains(&expected), "missing space {expected} in {keys:?}");
    }

    // Update ENG space settings & sidebar links
    let eng_page = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "space_key": "ENG", "title": "ENG Architecture Overview" }),
    )
    .await;
    let eng_page_id = eng_page["id"].as_u64().unwrap();

    let hr_page = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "space_key": "HR", "title": "HR Onboarding Policy" }),
    )
    .await;
    let hr_page_id = hr_page["id"].as_u64().unwrap();

    let updated_eng: Value = app
        .patch("/docs/spaces/ENG")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "home_page_id": eng_page_id,
            "sidebar_links": [
                { "id": "rfc", "label": "RFC Index", "url": format!("/docs/{eng_page_id}") }
            ]
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated_eng["space"]["home_page_id"], eng_page_id);
    assert_eq!(updated_eng["space"]["sidebar_links"][0]["label"], "RFC Index");

    // 2. Publish Blog Posts in ENG and HR -> published_at populated, isolated from tree, cannot nest
    let eng_blog = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({
            "space_key": "ENG",
            "title": "Q4 Architecture Kickoff",
            "content_type": "blog_post",
            "content_markdown": "# Q4 Architecture Kickoff\n\nWelcome to the Q4 roadmap."
        }),
    )
    .await;
    let eng_blog_id = eng_blog["id"].as_u64().unwrap();
    assert_eq!(eng_blog["content_type"], "blog_post");
    let blog_model = Page::find_or_fail(eng_blog_id).await?;
    assert!(blog_model.published_at.is_some());

    // Blog post cannot be nested under a parent, nor can a page be parented under a blog post
    app.post("/docs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "space_key": "ENG",
            "title": "Nested Blog",
            "content_type": "blog_post",
            "parent_id": eng_page_id
        }))
        .await
        .assert_status(422);
    app.post("/docs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "space_key": "ENG",
            "title": "Child Under Blog",
            "parent_id": eng_blog_id
        }))
        .await
        .assert_status(422);

    // ENG overview contains ENG pages + ENG blogPosts + homePage, and ZERO HR pages/blogs
    let eng_overview: Value = app
        .get("/docs/spaces/ENG")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let eng_tree = tree_ids(&eng_overview);
    assert!(eng_tree.contains(&eng_page_id));
    assert!(!eng_tree.contains(&hr_page_id));
    assert!(
        !eng_tree.contains(&eng_blog_id),
        "blog post must not appear in page tree"
    );
    assert_eq!(eng_overview["homePage"]["id"], eng_page_id);
    assert_eq!(eng_overview["blogPosts"][0]["id"], eng_blog_id);

    let eng_blog_feed: Value = app
        .get("/docs/spaces/ENG/blog")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(eng_blog_feed["blog_posts"][0]["id"], eng_blog_id);

    // Cross-org isolation: stranger gets 404 on ENG space and pages
    app.get("/docs/spaces/ENG")
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    app.get(format!("/docs/{eng_page_id}"))
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    // 3. Backward compatibility: legacy /docs, /docs/{id}, /projects/{p}/docs, /projects/{p}/docs/{id}, and /api/v1/*
    let legacy_ws = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Legacy Default Workspace Doc" }),
    )
    .await;
    let legacy_ws_id = legacy_ws["id"].as_u64().unwrap();
    app.get("/docs")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("/docs/{legacy_ws_id}"))
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("title", "Legacy Default Workspace Doc");

    let legacy_proj = create_page(
        &app,
        &f.alice,
        &format!("/projects/{}/docs", f.project.id),
        json!({ "title": "Legacy Project Doc" }),
    )
    .await;
    let legacy_proj_id = legacy_proj["id"].as_u64().unwrap();
    app.get(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("/projects/{}/docs/{legacy_proj_id}", f.project.id))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // Legacy API v1 routes
    let api_ws: Value = app
        .post("/api/v1/pages")
        .token(&f.owner_token)
        .json(json!({ "title": "API v1 Legacy Workspace Page" }))
        .await
        .assert_status(201)
        .json();
    let api_ws_id = api_ws["id"].as_u64().unwrap();
    app.get(format!("/api/v1/docs/{api_ws_id}"))
        .token(&f.alice_token)
        .await
        .assert_ok();
    app.get("/api/v1/pages").token(&f.alice_token).await.assert_ok();
    app.get(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.bob_token)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn tree_inherited_restrictions_group_shares_live_membership_and_viewer_cap(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // Create ENG space (grant all org_members view/create/export/comment so space permissions don't block alice/bob)
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "ENG", "name": "Engineering", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/ENG/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "org_members", "subject_id": 0, "permission": "view_space" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "create_edit_pages" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "comment_pages" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "export_pages" }
            ]
        }))
        .await
        .assert_ok();

    let security_group = create!(Group {
        organization_id: f.org.id,
        name: "Security",
        slug: "security",
        description: Some("Security reviewers"),
        is_system: false,
    })
    .await?;

    let issue = make_issue(&f, &f.project, "Zero-day hardening tracker").await?;
    let label = create!(PageLabel {
        organization_id: f.org.id,
        name: "sec-review",
        color: "#D93F0B",
    })
    .await?;

    // Private parent shared to Group Security (editor)
    let parent_res = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({
            "space_key": "ENG",
            "title": "Security Vault Root",
            "access": "private"
        }),
    )
    .await;
    let parent_id = parent_res["id"].as_u64().unwrap();

    app.post(format!("/docs/{parent_id}/shares"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "subject_type": "group",
            "subject_id": security_group.id,
            "role": "editor"
        }))
        .await
        .assert_ok()
        .assert_json_path("shares.0.subject_type", "group");

    // Public child under Private parent (with excerpt, properties, label, and issue link)
    let child_res = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({
            "space_key": "ENG",
            "parent_id": parent_id,
            "title": "Public Child Under Vault",
            "access": "public",
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "excerpt",
                        "attrs": { "name": "vault-ex", "hidden": false },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Inherited vault secret" }] }]
                    },
                    { "type": "issueEmbed", "attrs": { "issue_id": issue.id, "issue_key": issue.key } }
                ]
            }
        }),
    )
    .await;
    let child_id = child_res["id"].as_u64().unwrap();

    // Grandchild (Public) under Public child
    let grandchild_res = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({
            "space_key": "ENG",
            "parent_id": child_id,
            "title": "Inherited Grandchild",
            "access": "public"
        }),
    )
    .await;
    let grandchild_id = grandchild_res["id"].as_u64().unwrap();

    let mut child_model = Page::find_or_fail(child_id).await?;
    update!(child_model {
        properties: json!({ "summary": "Vault child summary", "owner": "Security" })
    })
    .await?;
    create!(PageLabelAssignment {
        organization_id: f.org.id,
        page_id: child_id,
        page_label_id: label.id,
        created_at: laravel::now(),
    })
    .await?;

    // 1. Alice (not in Security group) gets 404 / omitted everywhere for child & grandchild
    for hidden_id in [child_id, grandchild_id] {
        app.get(format!("/docs/{hidden_id}"))
            .acting_as(&f.alice)
            .header("accept", "application/json")
            .await
            .assert_status(404);
        app.get(format!("/api/v1/docs/{hidden_id}"))
            .token(&f.alice_token)
            .await
            .assert_status(404);
    }

    let eng_tree_alice: Value = app
        .get("/docs/spaces/ENG")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(!tree_ids(&eng_tree_alice).contains(&child_id));
    assert!(!tree_ids(&eng_tree_alice).contains(&grandchild_id));

    let service_hits = PageSearchService::search(&f.alice, f.org.id, "Vault", 20, false).await?;
    assert!(service_hits.is_empty());

    let page_search_alice: Value = app
        .get("/docs/page-search?q=Vault")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(page_search_alice["pages"].as_array().unwrap().is_empty());

    let excerpt_alice: Value = app
        .get(format!("/docs/macros/excerpt?page_id={child_id}&name=vault-ex"))
        .acting_as(&f.alice)
        .await
        .assert_ok()
        .json();
    assert_eq!(excerpt_alice["restricted"], true);
    assert!(!excerpt_alice.to_string().contains("Inherited vault secret"));

    let cbl_alice: Value = app
        .get("/docs/macros/content-by-label?labels=sec-review&scope=all")
        .acting_as(&f.alice)
        .await
        .assert_ok()
        .json();
    assert!(cbl_alice["pages"].as_array().unwrap().is_empty());

    let ppr_alice: Value = app
        .get("/docs/macros/properties-report?labels=sec-review&columns=summary")
        .acting_as(&f.alice)
        .await
        .assert_ok()
        .json();
    assert!(ppr_alice["rows"].as_array().unwrap().is_empty());

    assert!(docs::linked_docs_for_issue(&f.alice, &issue).await?.is_empty());
    app.get(format!("/browse/{}", issue.key))
        .acting_as(&f.alice)
        .await
        .assert_inertia()
        .component("Issues/Show")
        .has_count("linkedDocs", 0);

    // 2. Live Group Membership: add Alice to Security group -> immediate 200 across all surfaces
    let membership = create!(GroupMember {
        group_id: security_group.id,
        user_id: f.alice.id,
        created_at: laravel::now(),
    })
    .await?;

    app.get(format!("/docs/{child_id}"))
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("has_restricted_ancestor", true);
    app.get(format!("/docs/{grandchild_id}"))
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("/api/v1/docs/{child_id}"))
        .token(&f.alice_token)
        .await
        .assert_ok();

    let eng_tree_alice_now: Value = app
        .get("/docs/spaces/ENG")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(tree_ids(&eng_tree_alice_now).contains(&child_id));
    assert!(tree_ids(&eng_tree_alice_now).contains(&grandchild_id));

    let page_search_alice_now: Value = app
        .get("/docs/page-search?q=Vault")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(!page_search_alice_now["pages"].as_array().unwrap().is_empty());

    let excerpt_alice_now: Value = app
        .get(format!("/docs/macros/excerpt?page_id={child_id}&name=vault-ex"))
        .acting_as(&f.alice)
        .await
        .assert_ok()
        .json();
    assert_eq!(excerpt_alice_now["restricted"], false);
    assert!(excerpt_alice_now.to_string().contains("Inherited vault secret"));

    assert_eq!(docs::linked_docs_for_issue(&f.alice, &issue).await?.len(), 1);

    // Remove Alice from GroupMember -> immediate 404
    membership.delete().await?;
    app.get(format!("/docs/{child_id}"))
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    assert!(docs::linked_docs_for_issue(&f.alice, &issue).await?.is_empty());

    // 3. Viewer cap on Private parent blocks editing Public child even with explicit Editor share on child
    app.post(format!("/docs/{parent_id}/shares"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "user", "subject_id": f.bob.id, "role": "viewer" }))
        .await
        .assert_ok();
    app.post(format!("/docs/{child_id}/shares"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "user", "subject_id": f.bob.id, "role": "editor" }))
        .await
        .assert_ok();

    app.get(format!("/docs/{child_id}"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.patch(format!("/docs/{child_id}/content"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .json(json!({ "content_json": { "type": "doc", "content": [] }, "expected_version": 1 }))
        .await
        .assert_status(403);
    app.patch(format!("/docs/{child_id}"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .json(json!({ "title": "Escalated" }))
        .await
        .assert_status(403);
    app.delete(format!("/docs/{child_id}"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test]
async fn export_pages_permission_and_project_docs_matrix_decoupled_from_edit_issues(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // 1. ExportPages permission check (Web + API v1 + Audit Log)
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "SEC", "name": "Security Docs", "kind": "workspace" }))
        .await
        .assert_status(201);

    app.put("/docs/spaces/SEC/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.bob.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.bob.id, "permission": "comment_pages" },
                { "subject_type": "user", "subject_id": f.carol.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.carol.id, "permission": "export_pages" }
            ]
        }))
        .await
        .assert_ok();

    let sec_page = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({
            "space_key": "SEC",
            "title": "SOC2 Evidence Policy",
            "content_markdown": "# SOC2 Policy\n\nControl matrix."
        }),
    )
    .await;
    let sec_page_id = sec_page["id"].as_u64().unwrap();

    // Bob can view and comment, but CANNOT export (Web, Print, or API v1) -> 403
    app.get(format!("/docs/{sec_page_id}"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.post(format!("/docs/{sec_page_id}/comments"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .json(json!({ "body_text": "Looks accurate." }))
        .await
        .assert_status(201);
    app.get(format!("/docs/{sec_page_id}/export?format=md"))
        .acting_as(&f.bob)
        .await
        .assert_status(403);
    app.get(format!("/docs/{sec_page_id}/print"))
        .acting_as(&f.bob)
        .await
        .assert_status(403);
    app.get(format!("/api/v1/docs/{sec_page_id}/export?format=md"))
        .token(&f.bob_token)
        .await
        .assert_status(403);

    // Carol has ExportPages -> 200 on both Web & API v1 + Audit Log recorded
    app.get(format!("/docs/{sec_page_id}/export?format=md"))
        .acting_as(&f.carol)
        .await
        .assert_ok();
    app.get(format!("/api/v1/docs/{sec_page_id}/export?format=md"))
        .token(&f.carol_token)
        .await
        .assert_ok();
    assert!(
        AuditLog::query()
            .filter(
                AuditLog::organization_id.eq(f.org.id)
                    & AuditLog::actor_id.eq(f.carol.id)
                    & AuditLog::action.eq("page.exported")
            )
            .exists()
            .await?
    );

    // 2. Project Docs Permission Matrix decoupled from ProjectPermission::EditIssues
    let scheme = create!(PermissionScheme {
        organization_id: f.org.id,
        name: "Decoupled Docs Scheme",
        is_default: false,
    })
    .await?;

    let docs_writers_role = create!(ProjectRole {
        organization_id: f.org.id,
        name: "Docs Writers",
        description: Some("Can edit Docs without EditIssues"),
        is_system: false,
    })
    .await?;
    let issue_editors_role = create!(ProjectRole {
        organization_id: f.org.id,
        name: "Issue Editors Only",
        description: Some("Can edit Issues without CreateEditPages"),
        is_system: false,
    })
    .await?;

    // Docs Writers: BrowseProjects ONLY (NO CreateIssues, NO EditIssues)
    create!(PermissionSchemeGrant {
        permission_scheme_id: scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(docs_writers_role.id),
    })
    .await?;

    // Issue Editors Only: BrowseProjects + CreateIssues + EditIssues
    for perm in [
        ProjectPermission::BrowseProjects,
        ProjectPermission::CreateIssues,
        ProjectPermission::EditIssues,
    ] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: perm,
            grantee_type: GranteeType::ProjectRole,
            grantee_id: Some(issue_editors_role.id),
        })
        .await?;
    }

    let decoupled_project = create!(Project {
        organization_id: f.org.id,
        key: "DECOUP",
        name: "Decoupled Project",
        template: ProjectTemplate::Scrum,
        lead_id: Some(f.owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: scheme.id,
    })
    .await?;

    create!(ProjectRoleAssignment {
        project_id: decoupled_project.id,
        project_role_id: docs_writers_role.id,
        subject_type: SubjectType::User,
        subject_id: f.bob.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: decoupled_project.id,
        project_role_id: issue_editors_role.id,
        subject_type: SubjectType::User,
        subject_id: f.carol.id,
    })
    .await?;

    // Ensure project space exists, then set matrix: Docs Writers gets CreateEditPages, Issue Editors gets ViewSpace only
    app.get(format!("/projects/{}/docs", decoupled_project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let proj_space = PageSpace::first_where(PageSpace::project_id.eq(decoupled_project.id))
        .await?
        .expect("project space created");

    app.put(format!("/docs/spaces/{}/permissions", proj_space.key))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "project_role", "subject_id": docs_writers_role.id, "permission": "view_space" },
                { "subject_type": "project_role", "subject_id": docs_writers_role.id, "permission": "create_edit_pages" },
                { "subject_type": "project_role", "subject_id": issue_editors_role.id, "permission": "view_space" }
            ]
        }))
        .await
        .assert_ok();

    // Bob (Docs Writers, NO EditIssues) CAN create and edit project Docs
    let created_by_bob = create_page(
        &app,
        &f.bob,
        &format!("/projects/{}/docs", decoupled_project.id),
        json!({ "title": "Written Without EditIssues" }),
    )
    .await;
    let bob_page_id = created_by_bob["id"].as_u64().unwrap();

    app.patch(format!("/docs/{bob_page_id}/content"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Updated" }] }] },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    // Carol (Issue Editors Only, HAS EditIssues, NO CreateEditPages) CANNOT create or edit project Docs (403)
    app.get(format!("/docs/{bob_page_id}"))
        .acting_as(&f.carol)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.post(format!("/projects/{}/docs", decoupled_project.id))
        .acting_as(&f.carol)
        .header("accept", "application/json")
        .json(json!({ "title": "Should Fail 403" }))
        .await
        .assert_status(403);
    app.patch(format!("/docs/{bob_page_id}/content"))
        .acting_as(&f.carol)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [] },
            "expected_version": 2
        }))
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test]
async fn trash_private_ancestor_isolation_and_viewspace_only_project_search_parity(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // 1. Trash Private ancestor isolation & Org-Admin non-bypass
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "TRASH", "name": "Trash Isolation", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/TRASH/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "org_members", "subject_id": 0, "permission": "view_space" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "create_edit_pages" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "delete_pages" }
            ]
        }))
        .await
        .assert_ok();

    let priv_parent_id = create_page(
        &app,
        &f.alice,
        "/docs",
        json!({ "space_key": "TRASH", "title": "Alice Secret Parent", "access": "private" }),
    )
    .await["id"]
        .as_u64()
        .unwrap();
    let pub_child_id = create_page(
        &app,
        &f.alice,
        "/docs",
        json!({
            "space_key": "TRASH",
            "parent_id": priv_parent_id,
            "title": "Child Under Deleted Private",
            "access": "public"
        }),
    )
    .await["id"]
        .as_u64()
        .unwrap();

    // Soft-delete the Private parent (cascades soft-delete to subtree)
    app.delete(format!("/docs/{priv_parent_id}"))
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // Non-owner Org Admin (`owner`) and outsider (`bob`) do NOT see child or `Alice Secret Parent` in trash
    for non_owner in [&f.owner, &f.bob] {
        let trash_json: Value = app
            .get("/docs/trash?space=TRASH")
            .acting_as(non_owner)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json();
        let dump = serde_json::to_string(&trash_json).unwrap();
        assert!(!dump.contains("Alice Secret Parent"), "private parent title leaked");
        assert!(
            !trash_json["docs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["id"] == pub_child_id || d["id"] == priv_parent_id),
            "non-owner must not see private-parent subtree in trash"
        );

        let restore_status = app
            .post("/docs/trash/restore")
            .acting_as(non_owner)
            .header("accept", "application/json")
            .json(json!({ "id": pub_child_id }))
            .await
            .status();
        assert!(restore_status == 403 || restore_status == 404);

        let purge_status = app
            .delete(format!("/docs/trash/purge?id={pub_child_id}"))
            .acting_as(non_owner)
            .header("accept", "application/json")
            .await
            .status();
        assert!(purge_status == 403 || purge_status == 404);
    }

    // Owner (`alice`) sees child in trash, and restoring child while Private parent is still deleted -> 422
    let alice_trash: Value = app
        .get("/docs/trash?space=TRASH")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        alice_trash["docs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == pub_child_id && d["parent_title"] == "Alice Secret Parent")
    );
    app.post("/docs/trash/restore")
        .acting_as(&f.alice)
        .header("accept", "application/json")
        .json(json!({ "id": pub_child_id }))
        .await
        .assert_status(422);

    // 2. ViewSpace-only Project Space search parity (no ProjectPermission::BrowseProjects)
    let strict_scheme = create!(PermissionScheme {
        organization_id: f.org.id,
        name: "No Browse Scheme",
        is_default: false,
    })
    .await?;
    let strict_project = create!(Project {
        organization_id: f.org.id,
        key: "VSONLY",
        name: "ViewSpace Only Project",
        template: ProjectTemplate::Scrum,
        lead_id: Some(f.owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: strict_scheme.id,
    })
    .await?;

    app.get(format!("/projects/{}/docs", strict_project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let vs_space = PageSpace::first_where(PageSpace::project_id.eq(strict_project.id))
        .await?
        .expect("project space exists");

    app.put(format!("/docs/spaces/{}/permissions", vs_space.key))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.bob.id, "permission": "view_space" }
            ]
        }))
        .await
        .assert_ok();

    let proj_doc_id = create_page(
        &app,
        &f.owner,
        &format!("/projects/{}/docs", strict_project.id),
        json!({
            "title": "ViewSpace Searchable Runbook",
            "content_markdown": "UniqueSearchToken9911"
        }),
    )
    .await["id"]
        .as_u64()
        .unwrap();

    let search_res: Value = app
        .get("/docs/page-search?q=UniqueSearchToken9911")
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        search_res["pages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == proj_doc_id),
        "ViewSpace-only user must find project space doc in page-search"
    );

    let cql = format!("space = {} AND text ~ \"UniqueSearchToken9911\"", vs_space.key);
    let encoded: String = url::form_urlencoded::byte_serialize(cql.as_bytes()).collect();
    let cql_res: Value = app
        .get(format!("/docs/page-search?cql={encoded}"))
        .acting_as(&f.bob)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        cql_res["pages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == proj_doc_id),
        "ViewSpace-only user must find project space doc in CQL search"
    );

    Ok(())
}
