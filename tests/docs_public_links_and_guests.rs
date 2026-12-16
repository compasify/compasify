#![recursion_limit = "256"]

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Issue, IssueType, OrgRole, Organization, OrganizationMember, PersonalApiToken, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use laravel::db::{self, Json as DbJson};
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

struct Fixture {
    org: Organization,
    owner: User,
    member: User,
    project: Project,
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
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Public & Guest Org", Some("pub-guest-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "PROJ", "name": "Internal Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PROJ"))
        .await?
        .expect("project created");

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    Ok(Fixture {
        org,
        owner,
        member,
        project,
    })
}

async fn create_page(app: &Application, user: &User, body: Value) -> u64 {
    app.post("/docs")
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
}

async fn upload_png(app: &Application, user: &User, page_id: u64, filename: &str) -> u64 {
    app.post(format!("/docs/{page_id}/assets"))
        .acting_as(user)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(VALID_PNG.to_vec(), filename))
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
}

async fn make_issue(f: &Fixture, summary: &str) -> laravel::Result<Issue> {
    let task = IssueType::first_where(IssueType::organization_id.eq(f.org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    create_issue(CreateIssueParams {
        project: f.project.clone(),
        reporter: f.owner.clone(),
        issue_type_id: task.id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id: Some(f.member.id),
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

#[laravel::test]
async fn public_links_anonymous_access_subtree_filtering_assets_and_leakage_guard(
    app: Application,
) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture(&app).await?;

    let secret_issue = make_issue(&f, "Top secret internal security vulnerability #99").await?;

    let root_id = create_page(&app, &f.owner, json!({ "title": "Public API Handbook" })).await;
    let pub_child_id = create_page(
        &app,
        &f.owner,
        json!({ "title": "Getting Started Guide", "parent_id": root_id }),
    )
    .await;
    let priv_child_id = create_page(
        &app,
        &f.owner,
        json!({ "title": "Private Incident Keys", "parent_id": root_id, "access": "private" }),
    )
    .await;
    let pub_grandchild_under_priv_id = create_page(
        &app,
        &f.owner,
        json!({ "title": "Public Grandchild Hidden By Private Parent", "parent_id": priv_child_id, "access": "public" }),
    )
    .await;

    let root_asset_id = upload_png(&app, &f.owner, root_id, "diagram.png").await;
    let pub_child_asset_id = upload_png(&app, &f.owner, pub_child_id, "child.png").await;
    let priv_child_asset_id = upload_png(&app, &f.owner, priv_child_id, "secret.png").await;
    let grandchild_asset_id = upload_png(&app, &f.owner, pub_grandchild_under_priv_id, "grandchild.png").await;

    // Embed internal issue (with cached leak fields) + private pageEmbed + root asset image
    app.patch(format!("/docs/{root_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Welcome external developers." }] },
                    { "type": "image", "attrs": { "src": format!("/docs/{root_id}/assets/{root_asset_id}"), "alt": "Arch" } },
                    {
                        "type": "issueEmbed",
                        "attrs": {
                            "issue_id": secret_issue.id,
                            "issue_key": secret_issue.key,
                            "summary": "LEAKED SUMMARY SHOULD NOT APPEAR",
                            "status": "In Progress",
                            "assignee": f.member.email
                        }
                    },
                    {
                        "type": "pageEmbed",
                        "attrs": { "page_id": priv_child_id, "title": "Private Incident Keys" }
                    }
                ]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    let created_link: Value = app
        .post(format!("/docs/{root_id}/public-links"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "label": "External Docs",
            "include_subpages": true,
            "allow_search_index": false
        }))
        .await
        .assert_status(201)
        .json();
    let token = created_link["link"]["token"].as_str().unwrap().to_owned();
    assert!(token.len() >= 43, "token must be >= 32 random bytes base64url");

    // 1. Anonymous GET /public/docs/{token} (JSON and Inertia HTML) with strict headers & leakage guard
    let anon_json_res = app
        .get(format!("/public/docs/{token}"))
        .header("accept", "application/json")
        .await;
    anon_json_res
        .assert_ok()
        .assert_header("referrer-policy", "no-referrer")
        .assert_header_contains("x-robots-tag", "noindex");

    let payload = anon_json_res.json();
    let payload_dump = serde_json::to_string(&payload).unwrap();
    assert!(payload_dump.contains(&secret_issue.key));
    assert!(!payload_dump.contains("Top secret internal security vulnerability"));
    assert!(!payload_dump.contains("LEAKED SUMMARY"));
    assert!(!payload_dump.contains(&f.member.email));
    assert!(!payload_dump.contains("Private Incident Keys"));
    assert!(!payload_dump.contains("Public Grandchild Hidden By Private Parent"));
    assert!(
        payload_dump.contains(&format!("/public/docs/{token}/assets/{root_asset_id}")),
        "asset URL must be rewritten to public token path"
    );
    assert!(payload["issuePreviews"].is_null());

    let tree_ids: Vec<u64> = payload["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_u64().unwrap())
        .collect();
    assert_eq!(tree_ids, vec![root_id, pub_child_id]);

    let anon_html_res = app.get(format!("/public/docs/{token}")).await;
    anon_html_res
        .assert_ok()
        .assert_header("referrer-policy", "no-referrer")
        .assert_header_contains("x-robots-tag", "noindex");
    assert!(
        !anon_html_res
            .text()
            .contains("Top secret internal security vulnerability")
    );
    assert!(!anon_html_res.text().contains("Private Incident Keys"));

    // 2. Public subpage and allowed assets return 200 with headers
    app.get(format!("/public/docs/{token}/pages/{pub_child_id}"))
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_header("referrer-policy", "no-referrer")
        .assert_header_contains("x-robots-tag", "noindex");

    for allowed_asset in [root_asset_id, pub_child_asset_id] {
        app.get(format!("/public/docs/{token}/assets/{allowed_asset}"))
            .await
            .assert_ok()
            .assert_header("referrer-policy", "no-referrer")
            .assert_header_contains("x-robots-tag", "noindex");
    }

    // 3. Private child, its public grandchild, and their assets all return 404
    for blocked_page in [priv_child_id, pub_grandchild_under_priv_id] {
        app.get(format!("/public/docs/{token}/pages/{blocked_page}"))
            .header("accept", "application/json")
            .await
            .assert_status(404)
            .assert_header("referrer-policy", "no-referrer");
    }
    for blocked_asset in [priv_child_asset_id, grandchild_asset_id] {
        app.get(format!("/public/docs/{token}/assets/{blocked_asset}"))
            .await
            .assert_status(404)
            .assert_header("referrer-policy", "no-referrer");
    }

    Ok(())
}

#[laravel::test]
async fn public_link_password_rate_limit_signed_cookie_expiry_and_revocation(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let page_id = create_page(&app, &f.owner, json!({ "title": "Protected Partner Portal" })).await;

    let link_a: Value = app
        .post(format!("/docs/{page_id}/public-links"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "label": "Rate Limit Link", "password": "CorrectHorseBattery99" }))
        .await
        .assert_status(201)
        .json();
    let token_a = link_a["link"]["token"].as_str().unwrap().to_owned();

    // Locked GET returns 401 JSON with requiresPassword: true & security headers
    let locked_res = app
        .get(format!("/public/docs/{token_a}"))
        .header("accept", "application/json")
        .await;
    locked_res
        .assert_status(401)
        .assert_header("referrer-policy", "no-referrer")
        .assert_header_contains("x-robots-tag", "noindex")
        .assert_json_path("requiresPassword", true);

    // 5+ wrong password attempts -> 429 Too Many Requests with Retry-After
    for attempt in 1..=4 {
        app.post(format!("/public/docs/{token_a}/unlock"))
            .header("accept", "application/json")
            .json(json!({ "password": format!("wrong-{attempt}") }))
            .await
            .assert_status(422);
    }
    let locked_out = app
        .post(format!("/public/docs/{token_a}/unlock"))
        .header("accept", "application/json")
        .json(json!({ "password": "wrong-5" }))
        .await;
    locked_out
        .assert_status(429)
        .assert_header("referrer-policy", "no-referrer");
    assert!(locked_out.header("retry-after").is_some());

    // Even the right password is blocked while rate-limited on token_a
    app.post(format!("/public/docs/{token_a}/unlock"))
        .header("accept", "application/json")
        .json(json!({ "password": "CorrectHorseBattery99" }))
        .await
        .assert_status(429);

    // Create a second link to verify valid unlock -> signed HttpOnly cookie scoped to /public/docs/{token}
    let link_b: Value = app
        .post(format!("/docs/{page_id}/public-links"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "label": "Valid Unlock Link", "password": "CorrectHorseBattery99" }))
        .await
        .assert_status(201)
        .json();
    let link_b_id = link_b["link"]["id"].as_u64().unwrap();
    let token_b = link_b["link"]["token"].as_str().unwrap().to_owned();

    let unlock_ok = app
        .post(format!("/public/docs/{token_b}/unlock"))
        .header("accept", "application/json")
        .json(json!({ "password": "CorrectHorseBattery99" }))
        .await;
    unlock_ok.assert_ok();
    let set_cookie = unlock_ok.header("set-cookie").expect("unlock cookie must be set");
    let lower_cookie = set_cookie.to_ascii_lowercase();
    assert!(
        lower_cookie.contains("httponly"),
        "cookie must be HttpOnly: {set_cookie}"
    );
    assert!(
        set_cookie.contains(&format!("/public/docs/{token_b}")),
        "cookie must be scoped to /public/docs/{token_b}: {set_cookie}"
    );

    // Subsequent GET with unlock cookie returns 200 with page content
    app.get(format!("/public/docs/{token_b}"))
        .header("accept", "application/json")
        .with_cookies_from(&unlock_ok)
        .await
        .assert_ok()
        .assert_json_path("requiresPassword", false)
        .assert_json_path("page.title", "Protected Partner Portal");

    // Revoking link_b immediately causes 404
    app.delete(format!("/docs/{page_id}/public-links/{link_b_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("/public/docs/{token_b}"))
        .header("accept", "application/json")
        .with_cookies_from(&unlock_ok)
        .await
        .assert_status(404);

    // Expired link returns 404
    let link_c: Value = app
        .post(format!("/docs/{page_id}/public-links"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "label": "Soon Expired", "expires_in_days": 1 }))
        .await
        .assert_status(201)
        .json();
    let link_c_id = link_c["link"]["id"].as_u64().unwrap() as i64;
    let token_c = link_c["link"]["token"].as_str().unwrap().to_owned();

    db::query!("UPDATE page_public_links SET expires_at = NOW() - interval '1 hour' WHERE id = {link_c_id}")
        .update()
        .await?;
    app.get(format!("/public/docs/{token_c}"))
        .header("accept", "application/json")
        .await
        .assert_status(404);

    Ok(())
}

#[laravel::test]
async fn sandboxed_external_guest_isolation_and_page_scoping(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // Create PARTNER and INTERNAL spaces
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "PARTNER", "name": "Partner Portal", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "INTERNAL", "name": "Internal Only", "kind": "workspace" }))
        .await
        .assert_status(201);

    let root_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "PARTNER", "title": "Partner Root Ancestor" }),
    )
    .await;
    let shared_page_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "PARTNER", "parent_id": root_id, "title": "Partner Deliverable Alpha" }),
    )
    .await;
    let child_of_shared_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "PARTNER", "parent_id": shared_page_id, "title": "Partner Deliverable Child" }),
    )
    .await;
    let sibling_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "PARTNER", "parent_id": root_id, "title": "Other Partner Deliverable" }),
    )
    .await;
    let internal_page_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "INTERNAL", "title": "Internal Payroll Plan" }),
    )
    .await;

    // Invite external guest scoped strictly to `shared_page_id`
    let invite_res: Value = app
        .post("/docs/spaces/PARTNER/guests")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "email": "external.partner@vendor.example",
            "name": "Vendor Guest",
            "page_id": shared_page_id,
            "role": "viewer"
        }))
        .await
        .assert_status(201)
        .json();
    let guest_user_id = invite_res["guest"]["user_id"].as_u64().unwrap();
    let guest = User::find_or_fail(guest_user_id).await?;
    let guest_token = create_api_token(&guest, "guest-token").await?;

    let membership = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(f.org.id) & OrganizationMember::user_id.eq(guest.id),
    )
    .await?
    .expect("guest org membership exists");
    assert_eq!(membership.role, OrgRole::Guest);

    // 1. Page-scoped guest can view shared_page and its child, NEVER root ancestor, sibling, or INTERNAL space
    app.get(format!("/docs/{shared_page_id}"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("title", "Partner Deliverable Alpha");
    app.get(format!("/docs/{child_of_shared_id}"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_ok();

    for forbidden_page in [root_id, sibling_id, internal_page_id] {
        app.get(format!("/docs/{forbidden_page}"))
            .acting_as(&guest)
            .header("accept", "application/json")
            .await
            .assert_status(404);
    }
    app.get("/docs/spaces/INTERNAL")
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    // Partner space tree for guest includes ONLY shared_page & child_of_shared
    let partner_index: Value = app
        .get("/docs/spaces/PARTNER")
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let guest_tree_ids: Vec<u64> = partner_index["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert_eq!(guest_tree_ids, vec![shared_page_id, child_of_shared_id]);

    // 2. Strict Guest Isolation on Org Directory, Projects, Issues, Labels, Mentions, and API v1
    app.get("/api/v1/me")
        .token(&guest_token)
        .await
        .assert_ok()
        .assert_json_path("is_guest", true);
    app.get("/api/v1/users").token(&guest_token).await.assert_status(403);
    app.get("/api/v1/projects").token(&guest_token).await.assert_status(403);
    app.get("/api/v1/pages").token(&guest_token).await.assert_status(403);

    for guarded_web in [
        "/organizations/members",
        "/mentions/search?q=a",
        "/projects",
        "/docs/labels",
    ] {
        app.get(guarded_web)
            .acting_as(&guest)
            .header("accept", "application/json")
            .await
            .assert_status(403);
    }

    // Quick search returns ONLY granted Docs pages, zero projects/teams/people/issues
    let quick: Value = app
        .get("/search/quick?q=Partner")
        .acting_as(&guest)
        .await
        .assert_ok()
        .json();
    assert!(quick["projects"].as_array().unwrap().is_empty());
    assert!(quick["teams"].as_array().unwrap().is_empty());
    assert!(quick["people"].as_array().unwrap().is_empty());
    assert!(quick["issues"].as_array().unwrap().is_empty());
    let quick_page_ids: Vec<u64> = quick["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert!(quick_page_ids.contains(&shared_page_id));
    assert!(!quick_page_ids.contains(&root_id));
    assert!(!quick_page_ids.contains(&sibling_id));

    Ok(())
}

#[laravel::test]
async fn editor_guest_cannot_escalate_via_created_page_and_project_space_guest_access(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "GSPACE", "name": "Guest Space", "kind": "workspace" }))
        .await
        .assert_status(201);

    let shared_root_id = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "GSPACE", "title": "Shared Partner Root" }),
    )
    .await;

    // Invite an editor guest scoped to shared_root_id
    let invite_res: Value = app
        .post("/docs/spaces/GSPACE/guests")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "email": "editor.guest@vendor.example",
            "name": "Editor Guest",
            "page_id": shared_root_id,
            "role": "editor"
        }))
        .await
        .assert_status(201)
        .json();
    let guest = User::find_or_fail(invite_res["guest"]["user_id"].as_u64().unwrap()).await?;
    let guest_token = create_api_token(&guest, "editor-guest-tok").await?;

    // Verify owner.email is redacted in JSON page_dto for Guest
    let root_dto: Value = app
        .get(format!("/docs/{shared_root_id}"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(root_dto["owner"]["email"].is_null());

    // Editor guest creates a child page under shared_root_id
    let guest_child_id = create_page(
        &app,
        &guest,
        json!({ "space_key": "GSPACE", "parent_id": shared_root_id, "title": "Guest Draft Child" }),
    )
    .await;

    // Guest is_owner escalation MUST be blocked (403) across all governance/sharing/move/chat-link endpoints
    app.post(format!("/docs/{guest_child_id}/public-links"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({ "label": "Escalate Link" }))
        .await
        .assert_status(403);
    app.post(format!("/docs/{guest_child_id}/shares"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "user", "subject_id": f.member.id, "role": "viewer" }))
        .await
        .assert_status(403);
    app.post(format!("/docs/{guest_child_id}/watchers"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(403);
    app.get(format!("/docs/{guest_child_id}/watchers"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.post(format!("/docs/{guest_child_id}/approvals"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": [f.owner.id] }))
        .await
        .assert_status(403);
    app.get(format!("/docs/{guest_child_id}/approvals"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.post(format!("/docs/{guest_child_id}/verify"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({ "ttl_days": 30 }))
        .await
        .assert_status(403);
    app.delete(format!("/docs/{guest_child_id}"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.patch(format!("/docs/{guest_child_id}/move"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({ "parent_id": null }))
        .await
        .assert_status(403);
    app.get("/profile/chat-link")
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(403);

    // Project-space Guest access & API v1 project_index PageSpacePolicy::view
    let proj_page_id: u64 = app
        .post(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "title": "Project Guest Visible Doc" }))
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap();

    // Before guest grant: guest cannot view project doc (404) and is blocked from /api/v1/projects/{id}/docs (403)
    app.get(format!("/docs/{proj_page_id}"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    app.get(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&guest_token)
        .await
        .assert_status(403);

    // Non-guest org member lacking ViewSpace on PROJ gets 404 on GET /api/v1/projects/{project}/docs
    let outsider = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: f.org.id,
        user_id: outsider.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let outsider_token = create_api_token(&outsider, "outsider-tok").await?;
    app.get(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&outsider_token)
        .await
        .assert_status(404);

    // Grant guest access to PROJ space -> guest can open /docs/{proj_page_id} (200)
    app.post("/docs/spaces/PROJ/guests")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "user_id": guest.id,
            "role": "viewer"
        }))
        .await
        .assert_status(201);

    app.get(format!("/docs/{proj_page_id}"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("title", "Project Guest Visible Doc");

    Ok(())
}
