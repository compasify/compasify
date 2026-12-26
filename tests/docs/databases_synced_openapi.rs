use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Issue, IssueType, OrgRole, Organization, OrganizationMember, Page, PageSyncedBlock, PersonalApiToken, Project,
    ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use app::services::tiptap;
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    stranger: User,
    pub_project: Project,
    sec_project: Project,
    owner_token: String,
    viewer_token: String,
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

async fn create_project(app: &Application, owner: &User, org: &Organization, key: &str) -> laravel::Result<Project> {
    app.post("/projects")
        .acting_as(owner)
        .json(json!({ "key": key, "name": format!("{key} Project"), "template": "scrum" }))
        .await
        .assert_redirect();
    Ok(
        Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
            .await?
            .expect("project created"),
    )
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
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Blocks Org", Some("blocks-org")).await?;
    create_organization_with_defaults(&stranger, "Stranger Blocks Org", Some("stranger-blocks-org")).await?;

    for user in [&dev, &viewer] {
        add_member(&org, user).await?;
    }

    let pub_project = create_project(app, &owner, &org, "PUB").await?;
    let sec_project = create_project(app, &owner, &org, "SEC").await?;
    assign_role(&org, &pub_project, &dev, "Developers").await?;
    assign_role(&org, &pub_project, &viewer, "Viewers").await?;
    assign_role(&org, &sec_project, &dev, "Developers").await?;

    let owner_token = create_api_token(&owner, "owner-tok").await?;
    let viewer_token = create_api_token(&viewer, "viewer-tok").await?;

    Ok(Fixture {
        org,
        owner,
        dev,
        viewer,
        stranger,
        pub_project,
        sec_project,
        owner_token,
        viewer_token,
    })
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

async fn create_page(app: &Application, user: &User, body: Value) -> Value {
    app.post("/docs")
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()
}

#[laravel::test]
async fn inline_databases_linked_views_row_expansion_issue_policy_and_permissions(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // Space ENG: dev can edit, viewer can only view, allow guests
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "key": "ENG",
            "name": "Engineering",
            "kind": "workspace",
            "settings": { "allow_guest_access": true }
        }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/ENG/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "create_edit_pages" },
                { "subject_type": "user", "subject_id": f.viewer.id, "permission": "view_space" }
            ]
        }))
        .await
        .assert_ok();

    let pub_issue = make_issue(&f, &f.pub_project, "Public DB linked issue").await?;
    let sec_issue = make_issue(&f, &f.sec_project, "Restricted SEC linked issue").await?;

    let page_1 = create_page(&app, &f.dev, json!({ "space_key": "ENG", "title": "Roadmap Page 1" })).await;
    let page_1_id = page_1["id"].as_u64().unwrap();

    let page_2 = create_page(&app, &f.dev, json!({ "space_key": "ENG", "title": "Triage Page 2" })).await;
    let page_2_id = page_2["id"].as_u64().unwrap();

    // 1. Create database with all 8 column types
    let columns_schema = json!([
        { "id": "title", "name": "Initiative", "type": "text" },
        { "id": "score", "name": "Score", "type": "number" },
        { "id": "area", "name": "Area", "type": "select", "options": ["Core", "Docs", "Infra"] },
        { "id": "status", "name": "Status", "type": "status", "options": ["Todo", "In Progress", "Done"] },
        { "id": "target_date", "name": "Target Date", "type": "date" },
        { "id": "lead", "name": "Lead", "type": "person" },
        { "id": "tracker", "name": "Issue", "type": "issue_link" },
        { "id": "approved", "name": "Approved", "type": "checkbox" }
    ]);

    let db_res: Value = app
        .post("/docs/spaces/ENG/databases")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Q1 Delivery Matrix",
            "source_page_id": page_1_id,
            "columns_schema": columns_schema,
            "initial_rows": [
                {
                    "title": "CRDT Engine",
                    "score": 95,
                    "area": "Docs",
                    "status": "In Progress",
                    "target_date": "2026-12-28",
                    "lead": f.dev.id,
                    "tracker": pub_issue.key,
                    "approved": false
                },
                {
                    "title": "Secret Hardening",
                    "score": 80,
                    "area": "Core",
                    "status": "Todo",
                    "target_date": "2026-12-30",
                    "lead": f.owner.id,
                    "tracker": sec_issue.key,
                    "approved": false
                }
            ]
        }))
        .await
        .assert_status(201)
        .json();

    let db_id = db_res["database"]["id"].as_u64().unwrap();
    let view_1_id = db_res["view"]["id"].as_u64().unwrap();
    let row_1_id = db_res["rows"][0]["id"].as_u64().unwrap();
    let row_2_id = db_res["rows"][1]["id"].as_u64().unwrap();

    // Configure View 1 (Table, sorted by score desc, filter status eq "In Progress")
    app.patch(format!("/docs/database-views/{view_1_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "name": "Active Docs Work",
            "layout": "table",
            "filters": [{ "column_id": "status", "op": "eq", "value": "In Progress" }],
            "sorts": [{ "column_id": "score", "direction": "desc" }]
        }))
        .await
        .assert_ok();

    // Create View 2 embedded on page_2 (Board grouped by status, filter approved eq false)
    let view_2_res: Value = app
        .post(format!("/docs/databases/{db_id}/views"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "name": "Unapproved Board",
            "layout": "board",
            "page_id": page_2_id,
            "group_by_column_id": "status",
            "filters": [{ "column_id": "approved", "op": "eq", "value": false }],
            "sorts": [{ "column_id": "score", "direction": "asc" }]
        }))
        .await
        .assert_status(201)
        .json();
    let view_2_id = view_2_res["view"]["id"].as_u64().unwrap();

    // Embed into both pages
    app.patch(format!("/docs/{page_1_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [{ "type": "inlineDatabase", "attrs": { "database_id": db_id, "view_id": view_1_id } }]
            }
        }))
        .await
        .assert_ok();
    app.patch(format!("/docs/{page_2_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [{ "type": "inlineDatabase", "attrs": { "database_id": db_id, "view_id": view_2_id } }]
            }
        }))
        .await
        .assert_ok();

    // View 1 shows only 1 row ("CRDT Engine"), View 2 shows both rows sorted by score asc
    let v1_show: Value = app
        .get(format!("/docs/databases/{db_id}?view_id={view_1_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(v1_show["view"]["layout"], "table");
    assert_eq!(v1_show["rows"].as_array().unwrap().len(), 1);
    assert_eq!(v1_show["rows"][0]["id"], row_1_id);
    assert_eq!(v1_show["can_edit"], false);

    let v2_show: Value = app
        .get(format!("/docs/databases/{db_id}?view_id={view_2_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(v2_show["view"]["layout"], "board");
    let v2_id = v2_show["view"]["id"].as_u64().unwrap();
    for layout in ["calendar", "gallery", "timeline"] {
        let updated: Value = app
            .patch(format!("/docs/database-views/{v2_id}"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "layout": layout }))
            .await
            .assert_ok()
            .json();
        assert_eq!(updated["view"]["layout"], layout);
    }
    app.patch(format!("/docs/database-views/{v2_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "layout": "map" }))
        .await
        .assert_status(422);
    assert_eq!(v2_show["rows"].as_array().unwrap().len(), 2);
    assert_eq!(v2_show["rows"][0]["id"], row_2_id); // score 80 < 95
    assert_eq!(v2_show["rows"][1]["id"], row_1_id);

    // IssuePolicy::view filtering on issue_link column
    assert_eq!(v2_show["issue_previews"][&pub_issue.key]["restricted"], false);
    assert_eq!(
        v2_show["issue_previews"][&pub_issue.key]["summary"],
        "Public DB linked issue"
    );
    assert_eq!(v2_show["issue_previews"][&sec_issue.key]["restricted"], true);
    assert!(v2_show["issue_previews"][&sec_issue.key]["summary"].is_null());

    // Update row_1 title & score -> reflects across both views immediately
    app.patch(format!("/docs/database-rows/{row_1_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "cells": { "title": "CRDT Engine v2", "score": 99 } }))
        .await
        .assert_ok();

    for vid in [view_1_id, view_2_id] {
        let fetched: Value = app
            .get(format!("/docs/databases/{db_id}?view_id={vid}"))
            .acting_as(&f.viewer)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json();
        let updated_row = fetched["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == row_1_id)
            .unwrap();
        assert_eq!(updated_row["cells"]["title"], "CRDT Engine v2");
        assert_eq!(updated_row["cells"]["score"], 99.0);
    }

    // 2. expand_row creates linked sub-page idempotently
    let exp1: Value = app
        .post(format!("/docs/database-rows/{row_1_id}/expand"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    let exp2: Value = app
        .post(format!("/docs/database-rows/{row_1_id}/expand"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    let expanded_page_id = exp1["page_id"].as_u64().unwrap();
    assert_eq!(expanded_page_id, exp2["page_id"].as_u64().unwrap());
    let expanded_page = Page::find_or_fail(expanded_page_id).await?;
    assert_eq!(expanded_page.parent_id, Some(page_1_id));
    assert_eq!(expanded_page.title, "CRDT Engine v2");

    // expand_row on a database whose source_page is a BlogPost falls back to parent_id = None cleanly
    let blog = create_page(
        &app,
        &f.dev,
        json!({
            "space_key": "ENG",
            "title": "Release Blog Post",
            "content_type": "blog_post"
        }),
    )
    .await;
    let blog_id = blog["id"].as_u64().unwrap();
    let blog_db: Value = app
        .post("/docs/spaces/ENG/databases")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Blog Action Items",
            "source_page_id": blog_id,
            "initial_rows": [{ "title": "Follow-up from blog" }]
        }))
        .await
        .assert_status(201)
        .json();
    let blog_row_id = blog_db["rows"][0]["id"].as_u64().unwrap();
    let blog_exp: Value = app
        .post(format!("/docs/database-rows/{blog_row_id}/expand"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    let blog_child = Page::find_or_fail(blog_exp["page_id"].as_u64().unwrap()).await?;
    assert_eq!(blog_child.parent_id, None, "must not nest under BlogPost");

    // 3. Permission enforcement: Viewer cannot mutate rows/views/db (403); stranger/non-space-member gets 404
    app.post(format!("/docs/databases/{db_id}/rows"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "cells": { "title": "Unauthorized" } }))
        .await
        .assert_status(403);
    app.patch(format!("/docs/database-rows/{row_1_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "cells": { "title": "Tampered" } }))
        .await
        .assert_status(403);
    app.post(format!("/docs/database-rows/{row_2_id}/expand"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(403);
    app.get(format!("/docs/databases/{db_id}"))
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    // Space Guest with viewer role gets 403 on write, 200 on read with owner email redacted in person_users
    let guest_invite: Value = app
        .post("/docs/spaces/ENG/guests")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "email": "db.guest@vendor.example",
            "name": "DB Guest",
            "role": "viewer"
        }))
        .await
        .assert_status(201)
        .json();
    let guest = User::find_or_fail(guest_invite["guest"]["user_id"].as_u64().unwrap()).await?;

    let guest_show: Value = app
        .get(format!("/docs/databases/{db_id}?view_id={view_2_id}"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(guest_show["person_users"][f.dev.id.to_string()]["email"].is_null());
    app.post(format!("/docs/databases/{db_id}/rows"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({ "cells": { "title": "Guest tamper" } }))
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test]
async fn synced_blocks_propagate_across_pages_redact_restricted_readers_and_block_tampering(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "KB", "name": "Knowledge Base", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/KB/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "create_edit_pages" },
                { "subject_type": "user", "subject_id": f.viewer.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.viewer.id, "permission": "create_edit_pages" }
            ]
        }))
        .await
        .assert_ok();

    // Page A is private to owner (viewer & dev cannot read/edit Page A)
    let page_a = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "KB",
            "title": "Page A Private Source",
            "access": "private"
        }),
    )
    .await;
    let page_a_id = page_a["id"].as_u64().unwrap();

    // Create synced block on Page A (also attempting nested syncedBlock, which must be stripped)
    let sb_res: Value = app
        .post(format!("/docs/{page_a_id}/synced-blocks"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Confidential Source Clause v1" }] },
                {
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": "nested_evil" },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Nested" }] }]
                }
            ]
        }))
        .await
        .assert_status(201)
        .json();
    let sync_group_id = sb_res["synced_block"]["sync_group_id"].as_str().unwrap().to_owned();
    assert!(
        !sb_res["synced_block"]["content_json"]
            .to_string()
            .contains("nested_evil"),
        "nested syncedBlock must be stripped"
    );

    // Save Page A with the syncedBlock node
    app.patch(format!("/docs/{page_a_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": sync_group_id },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Confidential Source Clause v1" }] }]
                }]
            }
        }))
        .await
        .assert_ok();

    // Page B is Public in KB and embeds the syncedBlock (viewer & dev can edit Page B)
    let page_b = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "KB",
            "title": "Page B Public Host",
            "access": "public",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Host intro" }] },
                    {
                        "type": "syncedBlock",
                        "attrs": { "sync_group_id": sync_group_id },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Stale copy" }] }]
                    }
                ]
            }
        }),
    )
    .await;
    let page_b_id = page_b["id"].as_u64().unwrap();

    // 1. Authorized owner sees hydrated live content on Page B; PATCH synced block updates Page B immediately
    app.patch(format!("/docs/synced-blocks/{sync_group_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Confidential Source Clause v2" }] }
            ]
        }))
        .await
        .assert_ok();

    let owner_page_b: Value = app
        .get(format!("/docs/{page_b_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        owner_page_b["content_json"]
            .to_string()
            .contains("Confidential Source Clause v2")
    );

    // Saving Page A directly also propagates to Page B
    app.patch(format!("/docs/{page_a_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 2,
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": sync_group_id },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Confidential Source Clause v3" }] }]
                }]
            }
        }))
        .await
        .assert_ok();

    let owner_api_b: Value = app
        .get(format!("/api/v1/docs/{page_b_id}"))
        .token(&f.owner_token)
        .await
        .assert_ok()
        .json();
    assert!(
        owner_api_b["content_json"]
            .to_string()
            .contains("Confidential Source Clause v3")
    );

    // 2. Unauthorized reader (viewer) of Page A gets [Restricted Block] & content_json: null everywhere
    let sb_get_viewer: Value = app
        .get(format!("/docs/synced-blocks/{sync_group_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(sb_get_viewer["restricted"], true);
    assert_eq!(sb_get_viewer["can_edit"], false);
    assert!(sb_get_viewer["content_json"].is_null());

    // pages::show (JSON) and api_v1/docs::show redact syncedBlock on Page B for viewer
    let viewer_page_b: Value = app
        .get(format!("/docs/{page_b_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let viewer_b_dump = viewer_page_b["content_json"].to_string();
    assert!(viewer_b_dump.contains("[Restricted Block]"));
    assert!(!viewer_b_dump.contains("Confidential Source Clause"));

    let viewer_api_b: Value = app
        .get(format!("/api/v1/docs/{page_b_id}"))
        .token(&f.viewer_token)
        .await
        .assert_ok()
        .json();
    let viewer_api_dump = viewer_api_b["content_json"].to_string();
    assert!(viewer_api_dump.contains("[Restricted Block]"));
    assert!(!viewer_api_dump.contains("Confidential Source Clause"));

    // Saved versions of Page B hide the block from the same reader
    let mut versions = app::models::PageVersion::query()
        .filter(app::models::PageVersion::page_id.eq(page_b_id))
        .get()
        .await?;
    assert!(!versions.is_empty());
    for version in &mut versions {
        laravel::model::update!(version {
            content_json: json!({
                "type": "doc",
                "content": [{
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": sync_group_id },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Confidential Source Clause v0" }] }]
                }]
            }),
            content_html: "<p>Confidential Source Clause v0</p>",
        })
        .await?;
    }
    let as_owner: Value = app
        .get(format!("/docs/{page_b_id}/versions/{}", versions[0].id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        as_owner["content_json"].to_string().contains("Clause v0"),
        "a version stays as it was saved"
    );
    for version in &versions {
        let web: Value = app
            .get(format!("/docs/{page_b_id}/versions/{}", version.id))
            .acting_as(&f.viewer)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json();
        let api: Value = app
            .get(format!("/api/v1/docs/{page_b_id}/versions/{}", version.id))
            .token(&f.viewer_token)
            .await
            .assert_ok()
            .json();
        assert!(!web.to_string().contains("Confidential Source Clause"));
        assert!(!api.to_string().contains("Confidential Source Clause"));
    }

    // Public link on Page B ALWAYS redacts syncedBlock (even if source page were public!)
    let pub_link: Value = app
        .post(format!("/docs/{page_b_id}/public-links"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "label": "Public Share" }))
        .await
        .assert_status(201)
        .json();
    let pub_token = pub_link["link"]["token"].as_str().unwrap();
    let pub_res: Value = app
        .get(format!("/public/docs/{pub_token}"))
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let pub_dump = pub_res["page"]["content_json"].to_string();
    assert!(pub_dump.contains("[Restricted Block]"));
    assert!(!pub_dump.contains("Confidential Source Clause"));

    // 3. Unauthorized editor (dev) gets 403 on PATCH /docs/synced-blocks/{id}, and saving Page B discards tampered syncedBlock edits
    app.patch(format!("/docs/synced-blocks/{sync_group_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": [{ "type": "paragraph", "content": [{ "type": "text", "text": "HIJACKED" }] }]
        }))
        .await
        .assert_status(403);

    app.patch(format!("/docs/{page_b_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Legit host edit" }] },
                    {
                        "type": "syncedBlock",
                        "attrs": { "sync_group_id": sync_group_id },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "TAMPERED INNER TEXT" }] }]
                    }
                ]
            }
        }))
        .await
        .assert_ok();

    let persisted_b = Page::find_or_fail(page_b_id).await?;
    assert!(!persisted_b.content_json.to_string().contains("TAMPERED INNER TEXT"));
    let persisted_sb = PageSyncedBlock::first_where(PageSyncedBlock::sync_group_id.eq(&sync_group_id))
        .await?
        .expect("synced block exists");
    assert!(
        persisted_sb
            .content_json
            .to_string()
            .contains("Confidential Source Clause v3")
    );

    Ok(())
}

#[laravel::test]
async fn openapi_block_parses_yaml_integer_keys_blocks_ssrf_and_external_refs_and_strips_xss(
    app: Application,
) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture(&app).await?;

    let page = create_page(
        &app,
        &f.dev,
        json!({
            "title": "API Reference Page",
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "openApiBlock",
                        "attrs": {
                            "source_type": "url",
                            "spec_url": "https://api.example.com/saved-spec.yaml",
                            "title": "Saved Spec"
                        }
                    }
                ]
            }
        }),
    )
    .await;
    let page_id = page["id"].as_u64().unwrap();
    app.patch(format!("/docs/{page_id}/access"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "access": "private" }))
        .await
        .assert_ok();
    app.post(format!("/docs/{page_id}/shares"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "subject_type": "user",
            "subject_id": f.viewer.id,
            "role": "viewer"
        }))
        .await
        .assert_ok();

    // 1. Valid YAML spec with integer status key (200:), XSS payloads in descriptions/summaries, and local + external $ref
    let yaml_spec = r##"
openapi: "3.0.3"
info:
  title: Orders API
  version: "2.1.0"
  description: '<p>Manage orders <script>alert(1)</script><img src="https://example.com/x.png" onerror="alert(2)"></p>'
servers:
  - url: https://api.orders.example/v2
paths:
  /orders/{orderId}:
    get:
      summary: 'Fetch <script>xss()</script> order'
      description: 'Read order <a href="javascript:alert(3)">click</a><svg onload="alert(4)"></svg>'
      parameters:
        - name: orderId
          in: path
          required: true
          schema:
            type: string
      responses:
        200:
          description: '<img src="https://example.com/y.png" onerror="steal()">Order returned'
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/Order"
  /external:
    post:
      responses:
        201:
          description: External ref test
          content:
            application/json:
              schema:
                $ref: "file:///etc/passwd"
components:
  schemas:
    Order:
      type: object
      description: '<script>bad()</script>Order schema'
      properties:
        id:
          type: string
"##;

    let inspected: Value = app
        .post(format!("/docs/{page_id}/openapi/inspect"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "source_type": "inline",
            "spec_text": yaml_spec
        }))
        .await
        .assert_ok()
        .json();

    assert_eq!(inspected["info"]["title"], "Orders API");
    assert_eq!(inspected["endpoints"][0]["responses"][0]["status"], "200");
    assert!(
        inspected["endpoints"][0]["curl_example"]
            .as_str()
            .unwrap()
            .contains("curl -X GET 'https://api.orders.example/v2/orders/{orderId}'")
    );
    // External $ref blocked
    assert_eq!(
        inspected["endpoints"][1]["responses"][0]["content"][0]["schema"]["external_ref_blocked"],
        "file:///etc/passwd"
    );

    // 100% XSS sanitization across all description/summary fields
    let serialized = inspected.to_string().to_ascii_lowercase();
    assert!(!serialized.contains("<script"));
    assert!(!serialized.contains("onerror="));
    assert!(!serialized.contains("javascript:"));
    assert!(!serialized.contains("<svg"));

    // 2. Asset source type: attach clean YAML PageAsset and inspect
    let clean_yaml_spec = r##"
openapi: "3.0.3"
info:
  title: Orders API
  version: "2.1.0"
paths:
  /orders:
    get:
      responses:
        200:
          description: OK
"##;
    let asset_res: Value = app
        .post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(clean_yaml_spec.as_bytes().to_vec(), "orders.yaml").mime("text/yaml"),
        )
        .await
        .assert_status(201)
        .json();
    let asset_id = asset_res["id"].as_u64().unwrap();

    let from_asset: Value = app
        .post(format!("/docs/{page_id}/openapi/inspect"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({
            "source_type": "asset",
            "asset_id": asset_id
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(from_asset["info"]["title"], "Orders API");

    // 3. SSRF URLs blocked for editor
    for ssrf_url in [
        "http://127.0.0.1/openapi.json",
        "http://169.254.169.254/latest/meta-data/",
        "http://localhost:8080/openapi.yaml",
    ] {
        app.post(format!("/docs/{page_id}/openapi/inspect"))
            .acting_as(&f.dev)
            .header("accept", "application/json")
            .json(json!({
                "source_type": "url",
                "spec_url": ssrf_url
            }))
            .await
            .assert_status(422);
    }

    // 4. Viewer SSRF amplification guard: non-editor supplying unsaved spec_url gets 403
    app.post(format!("/docs/{page_id}/openapi/inspect"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({
            "source_type": "url",
            "spec_url": "https://attacker.example.com/probe.yaml"
        }))
        .await
        .assert_status(403);

    // 5. Confirm zero Try-It-Out proxy endpoint exists
    for proxy_path in [
        format!("/docs/{page_id}/openapi/execute"),
        format!("/docs/{page_id}/openapi/proxy"),
        format!("/docs/{page_id}/openapi/try"),
    ] {
        let res = app
            .post(&proxy_path)
            .acting_as(&f.dev)
            .header("accept", "application/json")
            .json(json!({ "url": "http://127.0.0.1:8080" }))
            .await;
        assert!(
            matches!(res.status().as_u16(), 404 | 405),
            "unexpected proxy route {proxy_path}: {}",
            res.status()
        );
    }

    // 6. Verify public sanitization strips openApiBlock spec_url/asset_id
    let saved = Page::find_or_fail(page_id).await?;
    let pub_doc = tiptap::sanitize_doc_for_public(&saved.content_json, "tok", &std::collections::HashSet::new());
    assert!(!pub_doc.to_string().contains("saved-spec.yaml"));

    Ok(())
}

#[laravel::test]
async fn inline_database_delete_numeric_filters_non_org_person_and_concurrent_expand(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "NUMDB", "name": "Numeric DB Space", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/NUMDB/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "create_edit_pages" }
            ]
        }))
        .await
        .assert_ok();

    let host = create_page(
        &app,
        &f.dev,
        json!({ "title": "Numeric DB Host", "space_key": "NUMDB", "access": "public" }),
    )
    .await;
    let host_id = host["id"].as_u64().unwrap();

    let db_res: Value = app
        .post("/docs/spaces/NUMDB/databases")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Latency Budgets",
            "source_page_id": host_id,
            "columns_schema": [
                { "id": "title", "name": "Title", "type": "text", "width": 200 },
                { "id": "points", "name": "Points", "type": "number", "width": 100 },
                { "id": "assignee", "name": "Assignee", "type": "person", "width": 140 }
            ],
            "initial_rows": [
                { "title": "Two", "points": 2, "assignee": f.dev.id },
                { "title": "Ten", "points": 10, "assignee": f.owner.id }
            ]
        }))
        .await
        .assert_status(201)
        .json();

    let db_id = db_res["database"]["id"].as_u64().unwrap();
    let view_id = db_res["view"]["id"].as_u64().unwrap();
    let row_two_id = db_res["rows"][0]["id"].as_u64().unwrap();
    let row_ten_id = db_res["rows"][1]["id"].as_u64().unwrap();

    // 1. Non-org Person cell write must be rejected with 422
    app.patch(format!("/docs/database-rows/{row_two_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "cells": { "assignee": f.stranger.id } }))
        .await
        .assert_status(422);

    // 2. Numeric gt/lt filter must compare 2 < 10 numerically, NOT lexicographically ("2" > "10")
    app.patch(format!("/docs/database-views/{view_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "filters": [{ "column_id": "points", "op": "gt", "value": 5 }]
        }))
        .await
        .assert_ok();

    let gt_res: Value = app
        .get(format!("/docs/databases/{db_id}?view_id={view_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let gt_rows = gt_res["rows"].as_array().unwrap();
    assert_eq!(
        gt_rows.len(),
        1,
        "points > 5 should return only Ten (10), got {gt_rows:?}"
    );
    assert_eq!(gt_rows[0]["cells"]["title"], "Ten");

    app.patch(format!("/docs/database-views/{view_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "filters": [{ "column_id": "points", "op": "lt", "value": 5 }]
        }))
        .await
        .assert_ok();

    let lt_res: Value = app
        .get(format!("/docs/databases/{db_id}?view_id={view_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let lt_rows = lt_res["rows"].as_array().unwrap();
    assert_eq!(
        lt_rows.len(),
        1,
        "points < 5 should return only Two (2), got {lt_rows:?}"
    );
    assert_eq!(lt_rows[0]["cells"]["title"], "Two");

    // 3. Concurrent expand_row calls (FOR UPDATE) must return 200 and same single linked_page_id
    let (exp_a, exp_b) = tokio::join!(
        app.post(format!("/docs/database-rows/{row_two_id}/expand"))
            .acting_as(&f.dev)
            .header("accept", "application/json")
            .json(json!({ "content_type": "page" })),
        app.post(format!("/docs/database-rows/{row_two_id}/expand"))
            .acting_as(&f.dev)
            .header("accept", "application/json")
            .json(json!({ "content_type": "page" })),
    );
    exp_a.assert_ok();
    exp_b.assert_ok();
    let exp_a_json: Value = exp_a.json();
    let exp_b_json: Value = exp_b.json();
    let linked_a = exp_a_json["page_id"].as_u64().unwrap();
    let linked_b = exp_b_json["page_id"].as_u64().unwrap();
    assert_eq!(
        linked_a, linked_b,
        "concurrent expand_row created duplicate linked pages"
    );
    let linked_count = Page::query()
        .filter(Page::organization_id.eq(f.org.id) & Page::title.eq("Two"))
        .count()
        .await?;
    assert_eq!(linked_count, 1);

    // 4. DELETE /docs/database-rows/{row} returns 200 and removes row
    app.delete(format!("/docs/database-rows/{row_ten_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();

    app.patch(format!("/docs/database-views/{view_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "filters": [] }))
        .await
        .assert_ok();

    let after_del: Value = app
        .get(format!("/docs/databases/{db_id}?view_id={view_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let remaining_ids: Vec<u64> = after_del["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["id"].as_u64())
        .collect();
    assert_eq!(remaining_ids, vec![row_two_id]);

    Ok(())
}

#[laravel::test]
async fn synced_block_export_zip_headings_stats_redaction_and_openapi_depth_bomb_limits(
    app: Application,
) -> laravel::Result<()> {
    use app::services::docs_archive_export::{self, ArchiveFormat};
    use std::io::{Cursor, Read};
    use zip::ZipArchive;

    let f = fixture(&app).await?;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "SECBLK", "name": "Synced Export Space", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/SECBLK/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "create_edit_pages" },
                { "subject_type": "user", "subject_id": f.dev.id, "permission": "export_pages" },
                { "subject_type": "user", "subject_id": f.viewer.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.viewer.id, "permission": "export_pages" }
            ]
        }))
        .await
        .assert_ok();

    let src = create_page(
        &app,
        &f.owner,
        json!({ "title": "Secret Source", "space_key": "SECBLK", "access": "private" }),
    )
    .await;
    let src_id = src["id"].as_u64().unwrap();

    let host = create_page(
        &app,
        &f.dev,
        json!({ "title": "Public Host", "space_key": "SECBLK", "access": "public" }),
    )
    .await;
    let host_id = host["id"].as_u64().unwrap();

    let sb_res: Value = app
        .post(format!("/docs/{src_id}/synced-blocks"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": [
                { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Secret Synced Heading" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Confidential SLA nine nine nine nine." }] }
            ]
        }))
        .await
        .assert_status(201)
        .json();
    let sync_group_id = sb_res["synced_block"]["sync_group_id"].as_str().unwrap().to_owned();
    app.patch(format!("/docs/{src_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "syncedBlock",
                        "attrs": { "sync_group_id": &sync_group_id, "source_page_id": src_id },
                        "content": [
                            { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Secret Synced Heading" }] },
                            { "type": "paragraph", "content": [{ "type": "text", "text": "Confidential SLA nine nine nine nine." }] }
                        ]
                    }
                ]
            }
        }))
        .await
        .assert_ok();

    app.patch(format!("/docs/{host_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Public Overview" }] },
                    {
                        "type": "syncedBlock",
                        "attrs": { "sync_group_id": &sync_group_id, "source_page_id": src_id },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "stale embed" }] }]
                    }
                ]
            }
        }))
        .await
        .assert_ok();

    // Update source synced block and ensure host hydrates latest content for owner but redacts for viewer
    app.patch(format!("/docs/{src_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 2,
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "syncedBlock",
                        "attrs": { "sync_group_id": &sync_group_id, "source_page_id": src_id },
                        "content": [
                            { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Updated Secret Heading" }] },
                            { "type": "paragraph", "content": [{ "type": "text", "text": "Updated confidential SLA metric." }] }
                        ]
                    }
                ]
            }
        }))
        .await
        .assert_ok();

    // 1. GET /docs/{host_id} for viewer strips restricted headings & stats text
    let viewer_json: Value = app
        .get(format!("/docs/{host_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        !viewer_json["content_json"]
            .to_string()
            .contains("Updated confidential SLA")
    );
    assert!(viewer_json["content_json"].to_string().contains("[Restricted Block]"));
    let viewer_headings = tiptap::extract_headings(&viewer_json["content_json"]);
    assert_eq!(viewer_headings.len(), 1, "{viewer_headings:?}");
    assert_eq!(viewer_headings[0].text, "Public Overview");
    // Word count must exclude confidential SLA text (only "Public Overview" = 2 words)
    assert_eq!(tiptap::doc_stats(&viewer_json["content_json"]).words, 2);

    // Also verify Inertia SSR/HTML payload rendered by GET /docs/{host_id} strips restricted headings/stats
    let viewer_html = app
        .get(format!("/docs/{host_id}"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .text();
    assert!(viewer_html.contains("Public Overview"));
    assert!(!viewer_html.contains("Updated Secret Heading"));
    assert!(!viewer_html.contains("Updated confidential SLA"));
    assert!(viewer_html.contains("[Restricted Block]"));
    assert!(
        viewer_html.contains("&quot;words&quot;:2") || viewer_html.contains("\"words\":2"),
        "expected stats.words == 2 in Inertia page props"
    );

    // 2. export?format=zip for viewer returns 200 and redacts restricted syncedBlock in ZIP
    app.get(format!(
        "/docs/{host_id}/export?format=zip&scope=single&bundle_format=md"
    ))
    .acting_as(&f.viewer)
    .await
    .assert_ok()
    .assert_header("content-type", "application/zip");

    let host_page = Page::find_or_fail(host_id).await?;
    let viewer_zip =
        docs_archive_export::export_subtree_zip(&f.viewer, &host_page, ArchiveFormat::Markdown, false).await?;
    let mut viewer_archive = ZipArchive::new(Cursor::new(viewer_zip)).unwrap();
    let mut viewer_md = String::new();
    for i in 0..viewer_archive.len() {
        let mut entry = viewer_archive.by_index(i).unwrap();
        if entry.name().ends_with(".md") {
            entry.read_to_string(&mut viewer_md).unwrap();
        }
    }
    assert!(viewer_md.contains("[Restricted Block]"), "{viewer_md}");
    assert!(!viewer_md.contains("Updated Secret Heading"), "{viewer_md}");
    assert!(!viewer_md.contains("Updated confidential SLA"), "{viewer_md}");

    // Owner export?format=zip hydrates updated synced block
    let owner_zip =
        docs_archive_export::export_subtree_zip(&f.owner, &host_page, ArchiveFormat::Markdown, false).await?;
    let mut owner_archive = ZipArchive::new(Cursor::new(owner_zip)).unwrap();
    let mut owner_md = String::new();
    for i in 0..owner_archive.len() {
        let mut entry = owner_archive.by_index(i).unwrap();
        if entry.name().ends_with(".md") {
            entry.read_to_string(&mut owner_md).unwrap();
        }
    }
    assert!(owner_md.contains("Updated Secret Heading"), "{owner_md}");
    assert!(owner_md.contains("Updated confidential SLA metric."), "{owner_md}");

    // 3. OpenAPI: quoted `#` + `{&a1` YAML anchor bomb (>64 anchors/aliases) must return 422
    let mut bomb = String::from(
        "openapi: \"3.0.3\"\ninfo:\n  title: \"Item #1 Bomb\"\n  version: \"1.0.0\"\npaths: {}\nx-bomb:\n  base: {&a1 [1, 2]}\n",
    );
    for i in 2..=70 {
        bomb.push_str(&format!("  r{i}: *a1\n"));
    }
    let bomb_res = app
        .post(format!("/docs/{host_id}/openapi/inspect"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "source_type": "inline", "spec_text": bomb }))
        .await;
    bomb_res.assert_status(422);
    let bomb_err = bomb_res.text().to_ascii_lowercase();
    assert!(bomb_err.contains("anchor") || bomb_err.contains("alias"), "{bomb_err}");

    // 4. OpenAPI: JSON nesting depth > 64 must return 422
    let mut deep = json!("leaf");
    for _ in 0..70 {
        deep = json!({ "nested": deep });
    }
    let deep_spec = json!({
        "openapi": "3.0.3",
        "info": { "title": "Deep", "version": "1.0.0" },
        "paths": {},
        "x-deep": deep
    });
    let deep_res = app
        .post(format!("/docs/{host_id}/openapi/inspect"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "source_type": "inline", "spec_text": deep_spec.to_string() }))
        .await;
    deep_res.assert_status(422);
    let deep_err = deep_res.text().to_ascii_lowercase();
    assert!(deep_err.contains("depth"), "{deep_err}");

    // 5. OpenAPI: $ref chain depth > 16 must terminate safely at MAX_REF_DEPTH without recursion panic
    let mut schemas = serde_json::Map::new();
    for i in 0..20 {
        schemas.insert(
            format!("N{i}"),
            json!({ "$ref": format!("#/components/schemas/N{}", i + 1) }),
        );
    }
    schemas.insert("N20".to_owned(), json!({ "type": "string" }));
    let deep_ref_spec = json!({
        "openapi": "3.0.3",
        "info": { "title": "DeepRef", "version": "1.0.0" },
        "paths": {
            "/chain": {
                "get": {
                    "responses": {
                        "200": {
                            "description": "ok",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/N0" }
                                }
                            }
                        }
                    }
                }
            }
        },
        "components": { "schemas": Value::Object(schemas) }
    });
    app.post(format!("/docs/{host_id}/openapi/inspect"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "source_type": "inline", "spec_text": deep_ref_spec.to_string() }))
        .await
        .assert_ok();

    // 6. OpenAPI: IPv6 loopback [::1] SSRF blocked with 422
    app.post(format!("/docs/{host_id}/openapi/inspect"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "source_type": "url", "spec_url": "http://[::1]:8080/openapi.yaml" }))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn docs_whiteboards_save_by_version_and_other_property_edits_leave_them_alone(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let board = create_page(
        &app,
        &f.owner,
        json!({ "content_type": "whiteboard", "title": "Ideas" }),
    )
    .await;
    let board_id = board["id"].as_u64().unwrap();
    let url = format!("/docs/{board_id}/whiteboard");
    let save = |version: i32, text: &str| {
        app.patch(url.clone())
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "version": version, "elements_json": [
                { "id": "a", "type": "sticky", "x": -5, "y": 9, "text": text },
                { "id": "b", "type": "connector", "from": "a", "to": "a" }
            ] }))
    };
    save(1, "Launch checklist\nInvite the testers").await.assert_ok();
    let stale = save(1, "Lost").await;
    stale.assert_status(409);
    assert_eq!(
        stale.json()["whiteboard"]["elements_json"][0]["text"],
        "Launch checklist\nInvite the testers"
    );

    // Neither the page's own form nor the API drops the board with the other properties.
    app.patch(format!("/docs/{board_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "properties": { "summary": "Draft" } }))
        .await
        .assert_ok();
    app.patch(format!("/api/v1/docs/{board_id}"))
        .header("authorization", format!("Bearer {}", f.owner_token))
        .json(json!({ "properties": { "summary": "Brainstorm" } }))
        .await
        .assert_ok();
    let saved = Page::find_or_fail(board_id).await?;
    assert_eq!(saved.properties["summary"], "Brainstorm");
    assert_eq!(saved.properties["whiteboard"][1]["from"], "a");
    assert_eq!(saved.properties["whiteboard_version"], 2);
    assert_eq!(
        saved.content_stripped.as_deref(),
        Some("Launch checklist\nInvite the testers")
    );

    // Comments on the board follow who may see and comment on the page.
    let opened = app
        .get(url.clone())
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await;
    let room = format!("/whiteboard-rooms/{}", opened.json()["room"]["id"]);
    let comment = |user: &User| {
        app.post(format!("{room}/comments"))
            .acting_as(user)
            .header("accept", "application/json")
            .json(json!({ "body": "Who tests this?", "element_id": "a" }))
    };
    comment(&f.owner).await.assert_status(201);
    comment(&f.stranger).await.assert_status(404);

    let convert = |body: Value| {
        app.post(format!("{url}/sticky-to-issue"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(body)
    };
    let note = json!({ "sticky_id": "a", "text": "Launch checklist" });
    convert(note.clone()).await.assert_status(422);
    let mut in_project = note;
    in_project["project_id"] = json!(f.pub_project.id);
    let made = convert(in_project.clone()).await;
    made.assert_status(201);
    let made: Value = made.json();
    assert_eq!(made["issues"][0]["key"], made["issue"]["key"]);
    assert_eq!(
        made["whiteboard"]["elements_json"][0]["issue_key"],
        made["issue"]["key"]
    );
    convert(in_project).await.assert_status(409);

    let refused = app
        .get(url.clone())
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await;
    assert!([403, 404].contains(&refused.status().as_u16()));

    let link = create_page(
        &app,
        &f.owner,
        json!({ "content_type": "smart_link", "title": "Spec", "external_url": "https://example.test/a" }),
    )
    .await;
    let link_id = link["id"].as_u64().unwrap();
    app.patch(format!("/docs/{link_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "properties": { "external_url": "https://example.test/b" } }))
        .await
        .assert_ok();
    assert_eq!(
        Page::find_or_fail(link_id).await?.properties["external_url"],
        "https://example.test/b"
    );
    app.patch(format!("/docs/{link_id}/whiteboard"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "elements_json": [] }))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn database_relations_feed_rollups_and_formulas(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "REL", "name": "Relations", "kind": "workspace" }))
        .await
        .assert_status(201);
    let create_database = |body: Value| {
        let app = &app;
        let owner = &f.owner;
        async move {
            let created: Value = app
                .post("/docs/spaces/REL/databases")
                .acting_as(owner)
                .header("accept", "application/json")
                .json(body)
                .await
                .assert_status(201)
                .json();
            created["database"]["id"].as_u64().unwrap()
        }
    };

    let tasks = create_database(json!({
        "title": "Tasks",
        "columns_schema": [
            { "id": "name", "name": "Name", "type": "text" },
            { "id": "points", "name": "Points", "type": "number" }
        ],
        "initial_rows": [{ "name": "Design", "points": 3 }, { "name": "Build", "points": 5 }]
    }))
    .await;
    let shown: Value = app
        .get(format!("/docs/databases/{tasks}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let ids: Vec<u64> = shown["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_u64().unwrap())
        .collect();

    let epics = create_database(json!({
        "title": "Epics",
        "columns_schema": [
            { "id": "name", "name": "Name", "type": "text" },
            { "id": "tasks", "name": "Tasks", "type": "relation", "database_id": tasks },
            { "id": "total", "name": "Total", "type": "rollup", "relation_column_id": "tasks", "target_column_id": "points", "aggregate": "sum" },
            { "id": "double", "name": "Double", "type": "formula", "expression": "{Total} * 2" }
        ],
        "initial_rows": [{ "name": "Launch", "tasks": ids, "total": 999 }]
    }))
    .await;
    let shown: Value = app
        .get(format!("/docs/databases/{epics}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(shown["rows"][0]["cells"]["total"], 8.0);
    assert_eq!(shown["rows"][0]["cells"]["double"], 16.0);
    assert_eq!(shown["relations"]["tasks"]["rows"][1]["title"], "Build");

    app.patch(format!("/docs/databases/{epics}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "columns_schema": [{ "id": "bad", "name": "Bad", "type": "formula", "expression": "1 +" }] }))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn database_columns_and_views_can_be_renamed_and_deleted(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "TBL", "name": "Tables", "kind": "workspace" }))
        .await
        .assert_status(201);
    let page = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "TBL", "content_type": "database", "title": "Suppliers" }),
    )
    .await;
    let page_id = page["id"].as_u64().unwrap();
    let db_id = Page::find_or_fail(page_id).await?.properties["database_id"]
        .as_u64()
        .expect("database of the page");
    let show = |view: Option<u64>| {
        let app = &app;
        let owner = &f.owner;
        async move {
            let query = view.map(|id| format!("?view_id={id}")).unwrap_or_default();
            app.get(format!("/docs/databases/{db_id}{query}"))
                .acting_as(owner)
                .header("accept", "application/json")
                .await
                .assert_ok()
                .json()
        }
    };
    let save = |body: Value| {
        app.patch(format!("/docs/databases/{db_id}"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(body)
    };

    // A new page has no columns yet and goes by the page's title.
    let fresh = show(None).await;
    assert_eq!(fresh["database"]["columns_schema"], json!([]));
    app.patch(format!("/docs/{page_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "title": "Our suppliers" }))
        .await
        .assert_ok();
    assert_eq!(show(None).await["database"]["title"], "Our suppliers");

    let name = json!({ "id": "name", "name": "Name", "type": "text" });
    let note = json!({ "id": "note", "name": "Note", "type": "text" });
    let state = |options: Value| json!({ "id": "state", "name": "State", "type": "status", "options": options });
    save(json!({ "columns_schema": [name, state(json!(["Trial", "Active"])), note] }))
        .await
        .assert_ok();
    for cells in [
        json!({ "name": "Acme", "state": "Trial", "note": "private" }),
        json!({ "name": "Globex", "state": "Active" }),
    ] {
        app.post(format!("/docs/databases/{db_id}/rows"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "cells": cells }))
            .await
            .assert_status(201);
    }
    let first_view = fresh["view"]["id"].as_u64().unwrap();
    let view: Value = app
        .post(format!("/docs/databases/{db_id}/views"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Trials",
            "filters": [{ "column_id": "state", "op": "eq", "value": "Trial" }],
            "sorts": [{ "column_id": "note", "direction": "asc" }],
            "visible_column_ids": ["name", "note"]
        }))
        .await
        .assert_status(201)
        .json();
    let view_id = view["view"]["id"].as_u64().unwrap();

    let calculate = |calculations: Value| {
        app.patch(format!("/docs/database-views/{view_id}"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "calculations": calculations }))
    };
    calculate(json!({ "name": "filled", "note": "percent_empty", "gone": "sum" }))
        .await
        .assert_ok();
    assert_eq!(
        show(Some(view_id)).await["view"]["calculations"],
        json!({ "name": "filled", "note": "percent_empty" })
    );
    calculate(json!({ "name": "guess" })).await.assert_status(422);

    // The two options swap names, "Note" goes away and "Owner" is new.
    save(json!({
        "columns_schema": [name, state(json!(["Active", "Trial"])), { "id": "owner", "name": "Owner", "type": "person" }],
        "option_renames": { "state": { "Trial": "Active", "Active": "Trial" } }
    }))
    .await
    .assert_ok();
    let all = show(Some(first_view)).await;
    assert_eq!(all["rows"][0]["cells"], json!({ "name": "Acme", "state": "Active" }));
    assert_eq!(all["rows"][1]["cells"], json!({ "name": "Globex", "state": "Trial" }));
    let shown = show(Some(view_id)).await;
    assert_eq!(shown["view"]["visible_column_ids"], json!(["name", "owner"]));
    assert_eq!(shown["view"]["sorts"], json!([]));
    assert_eq!(shown["view"]["calculations"], json!({ "name": "filled" }));
    assert_eq!(shown["view"]["filters"][0]["value"], "Active");
    assert_eq!(shown["rows"].as_array().unwrap().len(), 1);

    // A deleted view gives way to the first one, and the last view stays.
    let delete_view = |id: u64, user: &User| {
        app.delete(format!("/docs/database-views/{id}"))
            .acting_as(user)
            .header("accept", "application/json")
    };
    assert!(delete_view(view_id, &f.stranger).await.status().is_client_error());
    delete_view(view_id, &f.owner).await.assert_ok();
    assert_eq!(show(Some(view_id)).await["view"]["id"], first_view);
    delete_view(first_view, &f.owner).await.assert_status(422);
    Ok(())
}

#[laravel::test]
async fn database_rows_move_copy_and_clear_and_columns_change_type(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "ROW", "name": "Rows", "kind": "workspace" }))
        .await
        .assert_status(201);
    let page = create_page(
        &app,
        &f.owner,
        json!({ "space_key": "ROW", "content_type": "database", "title": "Things" }),
    )
    .await;
    let db_id = Page::find_or_fail(page["id"].as_u64().unwrap()).await?.properties["database_id"]
        .as_u64()
        .expect("database of the page");
    let show = || async {
        let shown: Value = app
            .get(format!("/docs/databases/{db_id}"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json();
        shown
    };
    let names = |shown: &Value| -> Vec<String> {
        shown["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["cells"]["name"].as_str().unwrap_or("-").to_owned())
            .collect()
    };
    let save = |body: Value| {
        app.patch(format!("/docs/databases/{db_id}"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(body)
    };
    let batch = |user: &User, body: Value| {
        app.post(format!("/docs/databases/{db_id}/rows/batch"))
            .acting_as(user)
            .header("accept", "application/json")
            .json(body)
    };

    let name = json!({ "id": "name", "name": "Name", "type": "text" });
    let column = |id: &str, kind: &str| json!({ "id": id, "name": id, "type": kind });
    save(json!({ "columns_schema": [name, column("size", "text"), column("who", "person")] }))
        .await
        .assert_ok();
    let mut ids = Vec::new();
    for (label, size) in [("a", "12"), ("b", "big"), ("c", "1.5")] {
        let row: Value = app
            .post(format!("/docs/databases/{db_id}/rows"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "cells": { "name": label, "size": size, "who": f.owner.id } }))
            .await
            .assert_status(201)
            .json();
        ids.push(row["row"]["id"].as_u64().unwrap());
    }

    batch(
        &f.owner,
        json!({ "action": "move", "row_ids": [ids[2]], "anchor_id": ids[0], "place": "before" }),
    )
    .await
    .assert_ok();
    assert_eq!(names(&show().await), ["c", "a", "b"]);
    batch(
        &f.owner,
        json!({ "action": "insert", "anchor_id": ids[0], "place": "after" }),
    )
    .await
    .assert_ok();
    assert_eq!(names(&show().await), ["c", "a", "-", "b"]);
    batch(&f.owner, json!({ "action": "duplicate", "row_ids": [ids[0], ids[2]] }))
        .await
        .assert_ok();
    assert_eq!(names(&show().await), ["c", "a", "c", "a", "-", "b"]);

    // Swapping two rows again and again uses up the gaps between them; the order still holds.
    for _ in 0..40 {
        for (row, anchor) in [(ids[1], ids[2]), (ids[0], ids[2])] {
            batch(
                &f.owner,
                json!({ "action": "move", "row_ids": [row], "anchor_id": anchor, "place": "after" }),
            )
            .await
            .assert_ok();
        }
    }
    assert_eq!(names(&show().await), ["c", "a", "b", "c", "a", "-"]);

    // Values that fit the new type stay; the others go. A copied column keeps its own values.
    save(json!({
        "columns_schema": [name, column("size", "text"), column("copy", "text"), column("who", "person")],
        "column_copies": { "copy": "size" }
    }))
    .await
    .assert_ok();
    save(json!({
        "columns_schema": [name, column("size", "number"), column("copy", "select"), column("who", "text")]
    }))
    .await
    .assert_ok();
    let shown = show().await;
    assert_eq!(
        shown["rows"][0]["cells"],
        json!({ "name": "c", "size": 1.5, "copy": "1.5", "who": f.owner.name })
    );
    assert_eq!(shown["rows"][2]["cells"]["size"], Value::Null);
    assert_eq!(shown["rows"][2]["cells"]["copy"], "big");
    assert_eq!(
        shown["database"]["columns_schema"][2]["options"],
        json!(["1.5", "12", "big"])
    );

    let view_id = shown["view"]["id"].as_u64().unwrap();
    app.patch(format!("/docs/database-views/{view_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "frozen_column_id": "size" }))
        .await
        .assert_ok();
    assert_eq!(show().await["view"]["frozen_column_id"], "size");

    batch(&f.owner, json!({ "action": "clear", "column_id": "size" }))
        .await
        .assert_ok();
    batch(&f.owner, json!({ "action": "clear", "row_ids": [ids[1]] }))
        .await
        .assert_ok();
    let cleared = show().await;
    assert_eq!(names(&cleared), ["c", "a", "-", "c", "a", "-"]);
    assert_eq!(cleared["rows"][0]["cells"].get("size"), None);
    batch(&f.owner, json!({ "action": "delete", "row_ids": [ids[0], ids[1]] }))
        .await
        .assert_ok();
    assert_eq!(names(&show().await), ["c", "c", "a", "-"]);
    save(json!({ "columns_schema": [name] })).await.assert_ok();
    assert_eq!(show().await["view"]["frozen_column_id"], Value::Null);

    batch(
        &f.owner,
        json!({ "action": "move", "row_ids": [ids[2]], "anchor_id": ids[0] }),
    )
    .await
    .assert_status(422);
    batch(&f.owner, json!({ "action": "delete" })).await.assert_status(422);
    assert!(
        batch(&f.stranger, json!({ "action": "delete", "row_ids": [ids[2]] }))
            .await
            .status()
            .is_client_error()
    );
    assert_eq!(names(&show().await).len(), 4);
    Ok(())
}
