use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    FilterShareScope, Issue, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole,
    Organization, OrganizationMember, Page, Project, ProjectRole, ProjectRoleAssignment, SavedFilter,
    SecurityMemberType, SubjectType, User,
};
use app::services::{docs_collab, tiptap};
use laravel::db;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    stranger: User,
    pub_project: Project,
    sec_project: Project,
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

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "CQL Preview Org", Some("cql-preview-org")).await?;
    create_organization_with_defaults(&stranger, "Stranger CQL Org", Some("stranger-cql-org")).await?;

    for user in [&dev, &viewer] {
        add_member(&org, user).await?;
    }

    let pub_project = create_project(app, &owner, &org, "PUB").await?;
    let sec_project = create_project(app, &owner, &org, "SEC").await?;

    assign_role(&org, &pub_project, &dev, "Developers").await?;
    assign_role(&org, &pub_project, &viewer, "Viewers").await?;
    assign_role(&org, &sec_project, &dev, "Developers").await?;

    Ok(Fixture {
        org,
        owner,
        dev,
        viewer,
        stranger,
        pub_project,
        sec_project,
    })
}

async fn make_issue(
    f: &Fixture,
    project: &Project,
    summary: &str,
    assignee_id: Option<u64>,
    story_points: Option<f64>,
    due_date: Option<&str>,
) -> laravel::Result<Issue> {
    let task = IssueType::first_where(IssueType::organization_id.eq(f.org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let parsed_due = due_date.map(|s| s.parse().expect("valid date"));
    create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: f.owner.clone(),
        issue_type_id: task.id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points,
        original_estimate_minutes: None,
        start_date: None,
        due_date: parsed_due,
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
async fn cql_macro_executes_with_columns_saved_filters_and_enforces_issue_policy(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let pub_issue = make_issue(
        &f,
        &f.pub_project,
        "Public API rollout tracker",
        Some(f.dev.id),
        Some(5.0),
        Some("2026-12-30"),
    )
    .await?;
    let sec_issue = make_issue(
        &f,
        &f.sec_project,
        "Secret security audit tracker",
        Some(f.owner.id),
        Some(8.0),
        Some("2026-12-31"),
    )
    .await?;

    // Confidential issue inside PUB gated by IssueSecurityScheme (owner-only)
    let sec_scheme = create!(IssueSecurityScheme {
        organization_id: f.org.id,
        name: "PUB Strict Security",
    })
    .await?;
    let sec_level = create!(IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Owner Only",
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: sec_level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(f.owner.id),
    })
    .await?;
    let mut pub_proj = f.pub_project.clone();
    update!(pub_proj {
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;
    let mut confidential_pub_issue = make_issue(
        &f,
        &pub_proj,
        "Confidential PUB tracker",
        Some(f.owner.id),
        Some(13.0),
        None,
    )
    .await?;
    update!(confidential_pub_issue {
        security_level_id: Some(sec_level.id),
    })
    .await?;

    // 1. Direct CQL query via GET /docs/macros/cql-issues with all 7 columns
    let all_cols = "key,summary,status,priority,assignee,story_points,due_date";
    let viewer_res: Value = app
        .get(format!(
            "/docs/macros/cql-issues?cql={}&columns={all_cols}",
            url::form_urlencoded::byte_serialize(b"summary ~ \"tracker\"").collect::<String>()
        ))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();

    assert_eq!(
        viewer_res["columns"],
        json!([
            "key",
            "summary",
            "status",
            "priority",
            "assignee",
            "story_points",
            "due_date"
        ])
    );
    let viewer_issues = viewer_res["issues"].as_array().unwrap();
    assert_eq!(
        viewer_issues.len(),
        1,
        "viewer must only see non-confidential PUB issue"
    );
    let item = &viewer_issues[0];
    assert_eq!(item["key"], pub_issue.key);
    assert_eq!(item["summary"], "Public API rollout tracker");
    assert!(item["status"]["name"].as_str().is_some());
    assert!(item["priority"]["name"].as_str().is_some());
    assert_eq!(item["assignee"]["id"], f.dev.id);
    assert_eq!(item["story_points"], 5.0);
    assert_eq!(item["due_date"], "2026-12-30");

    // Zero leakage from SEC or confidential PUB issue
    let viewer_dump = viewer_res.to_string();
    assert!(!viewer_dump.contains(&sec_issue.key));
    assert!(!viewer_dump.contains(&confidential_pub_issue.key));
    assert!(!viewer_dump.contains("Secret security audit tracker"));
    assert!(!viewer_dump.contains("Confidential PUB tracker"));

    // Cross-project CQL targeting unauthorized SEC returns 0 issues for viewer
    let sec_only_viewer: Value = app
        .get(format!(
            "/docs/macros/cql-issues?cql={}",
            url::form_urlencoded::byte_serialize(b"project = SEC").collect::<String>()
        ))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(sec_only_viewer["issues"].as_array().unwrap().len(), 0);
    assert_eq!(sec_only_viewer["total"], 0);

    // Owner sees all 3 issues (PUB public, PUB confidential, SEC)
    let owner_res: Value = app
        .get(format!(
            "/docs/macros/cql-issues?cql={}",
            url::form_urlencoded::byte_serialize(b"summary ~ \"tracker\"").collect::<String>()
        ))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_res["issues"].as_array().unwrap().len(), 3);

    // Invalid CQL returns 422 with cql_error
    let bad_cql: Value = app
        .get("/docs/macros/cql-issues?cql=status%20%3D%3D%3D%20invalid")
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_status(422)
        .json();
    assert!(bad_cql["cql_error"].as_str().is_some());

    // 2. Saved Filters: private vs org-shared
    let private_filter = create!(SavedFilter {
        organization_id: f.org.id,
        owner_id: f.owner.id,
        name: "Owner Secret SEC Filter",
        cql: "project = SEC AND summary ~ \"Secret\"",
        columns: json!(["key", "summary", "status"]),
        share_scope: FilterShareScope::Private,
    })
    .await?;

    let org_filter = create!(SavedFilter {
        organization_id: f.org.id,
        owner_id: f.owner.id,
        name: "Org Shared Tracker Filter",
        cql: "summary ~ \"tracker\"",
        columns: json!(["key", "summary", "priority", "story_points"]),
        share_scope: FilterShareScope::Organization,
    })
    .await?;

    // Saved filter list for viewer omits private filter owned by owner
    let viewer_filters: Value = app
        .get("/docs/macros/saved-filters")
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let filter_ids: Vec<u64> = viewer_filters["filters"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["id"].as_u64())
        .collect();
    assert!(filter_ids.contains(&org_filter.id));
    assert!(!filter_ids.contains(&private_filter.id));

    // Executing owner's private Saved Filter as viewer returns 404 and leaks zero CQL/issues
    let priv_exec = app
        .get(format!("/docs/macros/cql-issues?saved_filter_id={}", private_filter.id))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await;
    priv_exec.assert_status(404);

    // Cross-org user executing org_filter also gets 404
    app.get(format!("/docs/macros/cql-issues?saved_filter_id={}", org_filter.id))
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    // Executing shared Saved Filter as viewer runs its CQL with IssuePolicy::view filtering
    let shared_exec: Value = app
        .get(format!("/docs/macros/cql-issues?saved_filter_id={}", org_filter.id))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(shared_exec["saved_filter_id"], org_filter.id);
    assert_eq!(
        shared_exec["columns"],
        json!(["key", "summary", "priority", "story_points"])
    );
    let shared_issues = shared_exec["issues"].as_array().unwrap();
    assert_eq!(shared_issues.len(), 1);
    assert_eq!(shared_issues[0]["key"], pub_issue.key);

    // 3. Page containing cqlIssuesBlock sanitizes & serializes safely without cached rows
    let cql_page = create_page(
        &app,
        &f.dev,
        json!({
            "title": "Sprint Tracking Hub",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "cqlIssuesBlock",
                    "attrs": {
                        "cql": "project = PUB",
                        "view_mode": "board",
                        "columns": ["key", "summary", "status", "bogus_col"],
                        "limit": 999
                    }
                }]
            }
        }),
    )
    .await;
    let saved_page = Page::find_or_fail(cql_page["id"].as_u64().unwrap()).await?;
    let block = &saved_page.content_json["content"][0];
    assert_eq!(block["type"], "cqlIssuesBlock");
    assert_eq!(block["attrs"]["view_mode"], "board");
    assert_eq!(block["attrs"]["limit"], 100);
    assert_eq!(block["attrs"]["columns"], json!(["key", "summary", "status"]));
    let agent_doc = tiptap::agent_document(&saved_page.content_json);
    assert!(agent_doc.to_string().contains("[Restricted]"));
    assert!(!agent_doc.to_string().contains("project = PUB"));
    assert!(tiptap::extract_text(&saved_page.content_json).contains("project = PUB"));

    Ok(())
}

#[laravel::test]
async fn hover_link_preview_returns_badge_metadata_redacts_guest_email_and_hides_restricted_pages(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // Create Workspace Space ENG with guest access enabled
    crate::docs_project(
        &app,
        &f.owner,
        json!({
            "key": "ENG",
            "name": "Engineering",
            "kind": "workspace",
            "icon_emoji": "⚙️",
            "settings": { "allow_guest_access": true }
        }),
    )
    .await;

    let verified_page = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "ENG",
            "title": "Production Runbook",
            "icon_emoji": "📘",
            "content_markdown": "Step 1: Verify database health and cluster readiness before failover."
        }),
    )
    .await;
    let verified_id = verified_page["id"].as_u64().unwrap();

    // Verify page
    app.post(format!("/docs/{verified_id}/verify"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "days": 90 }))
        .await
        .assert_ok();

    // Private page + Public child under Private parent
    let private_page = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "ENG",
            "title": "Top Secret M&A Plan",
            "access": "private",
            "content_markdown": "Classified acquisition target details."
        }),
    )
    .await;
    let private_id = private_page["id"].as_u64().unwrap();

    let restricted_child = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "ENG",
            "parent_id": private_id,
            "title": "Public Child Under Private Parent",
            "access": "public",
            "content_markdown": "Inherited restriction body."
        }),
    )
    .await;
    let child_id = restricted_child["id"].as_u64().unwrap();

    // Cross-org page
    let cross_org_page = create_page(
        &app,
        &f.stranger,
        json!({
            "title": "Cross Org Secret Page",
            "content_markdown": "Another org body."
        }),
    )
    .await;
    let cross_org_id = cross_org_page["id"].as_u64().unwrap();

    // 1. Authorized viewer gets full preview with Space badge, Owner, Verified status, excerpt
    let preview: Value = app
        .get(format!("/docs/{verified_id}/preview"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();

    assert_eq!(preview["id"], verified_id);
    assert_eq!(preview["title"], "Production Runbook");
    assert_eq!(preview["icon_emoji"], "📘");
    assert_eq!(preview["space"]["key"], "ENG");
    assert_eq!(preview["space"]["name"], "Engineering");
    assert_eq!(preview["owner"]["id"], f.owner.id);
    assert_eq!(preview["owner"]["name"], f.owner.name);
    assert_eq!(preview["verification_status"], "verified");
    assert!(preview["verified_until"].as_str().is_some());
    assert!(preview["excerpt"].as_str().unwrap().contains("Verify database health"));

    // 2. Private, restricted-ancestor, and cross-org pages return 404 with zero leakage
    for forbidden_id in [private_id, child_id, cross_org_id] {
        let res = app
            .get(format!("/docs/{forbidden_id}/preview"))
            .acting_as(&f.viewer)
            .header("accept", "application/json")
            .await;
        res.assert_status(404);
        let body = res.text();
        assert!(!body.contains("Top Secret"));
        assert!(!body.contains("Inherited restriction"));
        assert!(!body.contains("Cross Org"));
    }

    // 3. External Guest scoped to verified_id gets preview with owner.email redacted
    let invite: Value = app
        .post("/docs/projects/ENG/guests")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "email": "guest.preview@vendor.example",
            "name": "Preview Guest",
            "page_id": verified_id,
            "role": "viewer"
        }))
        .await
        .assert_status(201)
        .json();
    let guest = User::find_or_fail(invite["guest"]["user_id"].as_u64().unwrap()).await?;

    let guest_preview: Value = app
        .get(format!("/docs/{verified_id}/preview"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(guest_preview["title"], "Production Runbook");
    assert!(
        guest_preview["owner"]["email"].is_null(),
        "owner.email must be redacted/absent for external guests"
    );
    assert!(!guest_preview.to_string().contains(&f.owner.email));

    // Guest cannot preview unshared private page
    app.get(format!("/docs/{private_id}/preview"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    Ok(())
}

#[path = "../../database/migrations/2026_12_27_002000_rename_jql_to_cql.rs"]
mod rename_migration;

#[laravel::test]
async fn saved_pages_and_rules_keep_working_after_the_query_language_was_renamed(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let page = create_page(
        &app,
        &f.owner,
        json!({ "title": "Old names", "project_id": f.pub_project.id }),
    )
    .await;
    let page_id = page["id"].as_i64().or(page["page"]["id"].as_i64()).expect("page id");

    let old = json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [{ "type": "text", "text": "We used \"jql\": before" }] },
        { "type": "jqlIssuesBlock", "attrs": { "jql": "project = PUB", "view_mode": "table", "limit": 20 } }
    ]});
    let crdt = docs_collab::tiptap_json_to_yrs_bytes(&old).expect("encode");
    let size = crdt.len();
    let owner_id = f.owner.id;
    let (row, state) = db::transaction(async |tx| {
        for statement in [
            "ALTER TABLE board_quick_filters RENAME COLUMN cql TO jql",
            "ALTER TABLE saved_filters RENAME COLUMN cql TO jql",
            "ALTER TABLE boards RENAME COLUMN filter_cql TO filter_jql",
            "ALTER TABLE custom_field_state_machines RENAME COLUMN guard_cql TO guard_jql",
            "ALTER TABLE service_queues RENAME COLUMN cql_filter TO jql_filter",
        ] {
            tx.query(statement).statement().await?;
        }
        tx.query("UPDATE pages SET content_json = $1::jsonb, content_crdt = $2 WHERE id = $3")
            .bind(old.to_string())
            .bind(crdt.clone())
            .bind(page_id)
            .update()
            .await?;
        tx.query("UPDATE users SET onboarding_state = $1::jsonb WHERE id = $2")
            .bind(json!({ "conditions": [{ "type": "jql", "jql": "key = 1" }], "note": "jql" }).to_string())
            .bind(owner_id)
            .update()
            .await?;
        rename_migration::migrate(tx).await?;
        let row = tx
            .query("SELECT content_json, content_crdt FROM pages WHERE id = $1")
            .bind(page_id)
            .select()
            .await?;
        let state = tx
            .query("SELECT onboarding_state FROM users WHERE id = $1")
            .bind(owner_id)
            .select()
            .await?;
        Ok((row, state))
    })
    .await?;

    let expected = json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [{ "type": "text", "text": "We used \"jql\": before" }] },
        { "type": "cqlIssuesBlock", "attrs": { "cql": "project = PUB", "view_mode": "table", "limit": 20 } }
    ]});
    assert_eq!(row[0].try_get::<Value>("content_json")?, expected);
    let crdt: Vec<u8> = row[0].try_get("content_crdt")?;
    assert_eq!(crdt.len(), size);
    let decoded = docs_collab::yrs_bytes_to_tiptap_json(&crdt).expect("decode");
    assert_eq!(decoded["content"][0], expected["content"][0]);
    assert_eq!(decoded["content"][1]["type"], "cqlIssuesBlock");
    assert_eq!(decoded["content"][1]["attrs"]["cql"], "project = PUB");
    assert!(decoded["content"][1]["attrs"].get("jql").is_none());

    assert_eq!(
        state[0].try_get::<Value>("onboarding_state")?,
        json!({ "conditions": [{ "type": "cql", "cql": "key = 1" }], "note": "jql" })
    );
    Ok(())
}
