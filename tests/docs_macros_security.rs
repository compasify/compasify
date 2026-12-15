#![recursion_limit = "256"]

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Issue, IssueType, OrgRole, Organization, OrganizationMember, Page, PageLabel, PageLabelAssignment, Project,
    ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use app::services::{docs, docs_macros, tiptap};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    outsider: User,
    stranger: User,
    p1: Project,
    p2: Project,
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
    let outsider = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Macros Org", Some("macros-org")).await?;
    create_organization_with_defaults(&stranger, "Stranger Org", Some("stranger-org")).await?;

    for user in [&dev, &viewer, &outsider] {
        add_member(&org, user).await?;
    }

    let p1 = create_project(app, &owner, &org, "PUB").await?;
    let p2 = create_project(app, &owner, &org, "SEC").await?;
    assign_role(&org, &p1, &dev, "Developers").await?;
    assign_role(&org, &p1, &viewer, "Viewers").await?;
    assign_role(&org, &p2, &dev, "Developers").await?;

    Ok(Fixture {
        org,
        owner,
        dev,
        viewer,
        outsider,
        stranger,
        p1,
        p2,
    })
}

async fn create_page(app: &Application, user: &User, url: &str, body: Value) -> u64 {
    app.post(url)
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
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

fn normalized_restricted_shape(mut payload: Value) -> Value {
    if let Some(obj) = payload.as_object_mut() {
        obj.remove("page_id");
    }
    payload
}

#[laravel::test]
async fn excerpt_include_anti_oracle_depth1_and_issue_policy_filtering(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // 1. Private target page owned by dev
    let private_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Secret Roadmap",
            "access": "private",
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "excerpt",
                        "attrs": { "name": "Secret", "hidden": false },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "TOP SECRET EXCERPT" }] }]
                    }
                ]
            }
        }),
    )
    .await;

    // 2. Soft-deleted public page
    let deleted_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Deleted Excerpt Page",
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "excerpt",
                        "attrs": { "name": "Secret", "hidden": false },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Deleted secret" }] }]
                    }
                ]
            }
        }),
    )
    .await;
    app.delete(format!("/docs/{deleted_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // 3. Cross-org public page
    let cross_org_id = create_page(
        &app,
        &f.stranger,
        "/docs",
        json!({
            "title": "Cross Org Page",
            "content_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "excerpt",
                        "attrs": { "name": "Secret", "hidden": false },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Cross org secret" }] }]
                    }
                ]
            }
        }),
    )
    .await;

    // Anti-oracle: unauthorized, soft-deleted, cross-org, and non-existent targets all return the exact same uniform restricted response.
    let res_priv = app
        .get(format!("/docs/macros/excerpt?page_id={private_id}&name=Secret"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let res_del = app
        .get(format!("/docs/macros/excerpt?page_id={deleted_id}&name=Secret"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let res_cross = app
        .get(format!("/docs/macros/excerpt?page_id={cross_org_id}&name=Secret"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let res_missing = app
        .get("/docs/macros/excerpt?page_id=999999999&name=Secret")
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();

    for res in [&res_priv, &res_del, &res_cross, &res_missing] {
        assert_eq!(res["restricted"], true);
        assert!(res["page_title"].is_null());
        assert!(res["page_url"].is_null());
        assert!(res["content_doc"].is_null());
        let dump = serde_json::to_string(res).unwrap();
        assert!(!dump.contains("TOP SECRET"));
        assert!(!dump.contains("Deleted secret"));
        assert!(!dump.contains("Cross org secret"));
        assert!(!dump.contains("Secret Roadmap"));
    }
    assert_eq!(
        normalized_restricted_shape(res_priv.clone()),
        normalized_restricted_shape(res_missing.clone())
    );
    assert_eq!(
        normalized_restricted_shape(res_del),
        normalized_restricted_shape(res_missing.clone())
    );
    assert_eq!(
        normalized_restricted_shape(res_cross),
        normalized_restricted_shape(res_missing)
    );

    // 4. Depth = 1 non-recursion: nested excerptInclude inside an excerpt is stripped and never expanded
    let page_b = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Page B",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "excerpt",
                    "attrs": { "name": "inner", "hidden": false },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Inner deep text" }] }]
                }]
            }
        }),
    )
    .await;
    let page_a = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Page A",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "excerpt",
                    "attrs": { "name": "outer", "hidden": false },
                    "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "Outer line" }] },
                        { "type": "excerptInclude", "attrs": { "page_id": page_b, "excerpt_name": "inner" } }
                    ]
                }]
            }
        }),
    )
    .await;
    let page_c = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Page C",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "excerptInclude", "attrs": { "page_id": page_a, "excerpt_name": "outer" } }
                ]
            }
        }),
    )
    .await;

    let resolved_a = app
        .get(format!("/docs/macros/excerpt?page_id={page_a}&name=outer"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    assert_eq!(resolved_a["restricted"], false);
    let resolved_str = serde_json::to_string(&resolved_a).unwrap();
    assert!(resolved_str.contains("Outer line"));
    assert!(!resolved_str.contains("Inner deep text"));
    assert!(!resolved_str.contains("excerptInclude"));

    let page_c_model = Page::find_or_fail(page_c).await?;
    let macro_ctx = docs_macros::resolve_for_document(&f.viewer, &page_c_model, &page_c_model.content_json).await?;
    let rendered_html = tiptap::to_clean_html_with_macros(
        &page_c_model.title,
        &page_c_model.content_json,
        true,
        &Default::default(),
        &macro_ctx,
    );
    assert!(rendered_html.contains("Outer line"));
    assert!(!rendered_html.contains("Inner deep text"));

    // 5. IssuePolicy::view filtering inside excerpt
    let visible_issue = make_issue(&f, &f.p1, "Public milestone").await?;
    let secret_issue = make_issue(&f, &f.p2, "Confidential security defect").await?;
    let issue_excerpt_page = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Mixed Issues Excerpt",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "excerpt",
                    "attrs": { "name": "issues", "hidden": false },
                    "content": [
                        { "type": "issueEmbed", "attrs": { "issue_id": visible_issue.id, "issue_key": visible_issue.key } },
                        { "type": "issueEmbed", "attrs": { "issue_id": secret_issue.id, "issue_key": secret_issue.key } }
                    ]
                }]
            }
        }),
    )
    .await;

    let viewer_ex = app
        .get(format!("/docs/macros/excerpt?page_id={issue_excerpt_page}&name=issues"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let viewer_dump = serde_json::to_string(&viewer_ex["content_doc"]).unwrap();
    assert!(viewer_dump.contains(&visible_issue.key));
    assert!(!viewer_dump.contains(&secret_issue.key));
    assert!(!viewer_dump.contains(&secret_issue.id.to_string()));

    let owner_ex = app
        .get(format!("/docs/macros/excerpt?page_id={issue_excerpt_page}&name=issues"))
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .json();
    let owner_dump = serde_json::to_string(&owner_ex["content_doc"]).unwrap();
    assert!(owner_dump.contains(&visible_issue.key));
    assert!(owner_dump.contains(&secret_issue.key));

    Ok(())
}

#[laravel::test]
async fn content_by_label_and_properties_report_exclude_private_and_unauthorized_pages(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let label = create!(PageLabel {
        organization_id: f.org.id,
        name: "architecture",
        color: "#0C66E4",
    })
    .await?;

    let pub_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Public Arch",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "excerpt",
                    "attrs": { "hidden": false },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Public excerpt text" }] }]
                }]
            }
        }),
    )
    .await;
    let priv_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Secret Private Arch",
            "access": "private",
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Classified" }] }] }
        }),
    )
    .await;
    let proj_restricted_id = create_page(
        &app,
        &f.dev,
        &format!("/projects/{}/docs", f.p2.id),
        json!({
            "title": "Restricted Project Arch",
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Restricted proj" }] }] }
        }),
    )
    .await;

    for (pid, summary, owner_name) in [
        (pub_id, "Public summary", "Alice"),
        (priv_id, "Secret summary", "Bob"),
        (proj_restricted_id, "Restricted proj summary", "Carol"),
    ] {
        let mut p = Page::find_or_fail(pid).await?;
        update!(p {
            properties: json!({ "summary": summary, "owner": owner_name })
        })
        .await?;
        create!(PageLabelAssignment {
            organization_id: f.org.id,
            page_id: pid,
            page_label_id: label.id,
            created_at: laravel::now(),
        })
        .await?;
    }

    // Viewer sees ONLY Public Arch in content-by-label
    let cbl = app
        .get("/docs/macros/content-by-label?labels=architecture&scope=all&show_excerpt=true")
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let cbl_pages = cbl["pages"].as_array().unwrap();
    assert_eq!(cbl_pages.len(), 1);
    assert_eq!(cbl_pages[0]["id"], pub_id);
    assert_eq!(cbl_pages[0]["title"], "Public Arch");
    assert_eq!(cbl_pages[0]["excerpt_text"], "Public excerpt text");

    // Viewer sees ONLY Public Arch in properties-report
    let ppr = app
        .get("/docs/macros/properties-report?labels=architecture&columns=summary,owner")
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let ppr_rows = ppr["rows"].as_array().unwrap();
    assert_eq!(ppr_rows.len(), 1);
    assert_eq!(ppr_rows[0]["id"], pub_id);
    assert_eq!(ppr_rows[0]["properties"]["summary"], "Public summary");
    assert_eq!(ppr_rows[0]["properties"]["owner"], "Alice");

    // Dev (who owns priv_id and has access to p2) sees all 3
    let dev_cbl = app
        .get("/docs/macros/content-by-label?labels=architecture&scope=all")
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    assert_eq!(dev_cbl["pages"].as_array().unwrap().len(), 3);

    // Outsider cannot view p2 but can view Public Arch
    let outsider_ppr = app
        .get("/docs/macros/properties-report?labels=architecture")
        .acting_as(&f.outsider)
        .await
        .assert_ok()
        .json();
    assert_eq!(outsider_ppr["rows"].as_array().unwrap().len(), 1);
    assert_eq!(outsider_ppr["rows"][0]["id"], pub_id);

    Ok(())
}

#[laravel::test]
async fn inline_tasks_report_filters_by_docs_visibility(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let pub_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Public Checklist",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "taskList",
                    "content": [{
                        "type": "taskItem",
                        "attrs": { "checked": false, "assignee_id": f.viewer.id, "due_date": "2026-12-20" },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Public task item" }] }]
                    }]
                }]
            }
        }),
    )
    .await;

    let priv_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({
            "title": "Private Checklist",
            "access": "private",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "taskList",
                    "content": [{
                        "type": "taskItem",
                        "attrs": { "checked": false, "assignee_id": f.viewer.id, "due_date": "2026-12-21" },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Secret private task" }] }]
                    }]
                }]
            }
        }),
    )
    .await;

    let viewer_tasks = app
        .get("/docs/macros/inline-tasks?scope=mine&status=pending")
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let list = viewer_tasks["tasks"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["page_id"], pub_id);
    assert_eq!(list[0]["body_text"], "Public task item");

    // Direct page scope on private page returns empty
    let priv_tasks = app
        .get(format!(
            "/docs/macros/inline-tasks?scope=page&page_id={priv_id}&status=all"
        ))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    assert_eq!(priv_tasks["tasks"].as_array().unwrap().len(), 0);

    // Dev sees both tasks
    let dev_tasks = app
        .get("/docs/macros/inline-tasks?scope=all&status=pending")
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    assert_eq!(dev_tasks["tasks"].as_array().unwrap().len(), 2);

    // Ensure non-members don't leak
    let _ = docs::visible_pages(&f.stranger, f.org.id, &[pub_id, priv_id]).await?;
    let stranger_tasks = app
        .get("/docs/macros/inline-tasks?scope=all&status=all")
        .acting_as(&f.stranger)
        .await
        .assert_ok()
        .json();
    assert_eq!(stranger_tasks["tasks"].as_array().unwrap().len(), 0);

    // Regression: > limit * 4 newer tasks in restricted/other spaces must NOT truncate visible tasks in target space
    let mut overflow_items = Vec::new();
    for i in 0..10 {
        overflow_items.push(json!({
            "type": "taskItem",
            "attrs": { "checked": false, "assignee_id": f.viewer.id },
            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": format!("Other space task {i}") }] }]
        }));
    }
    let _newer_priv = create_page(
        &app,
        &f.dev,
        &format!("/projects/{}/docs", f.p2.id),
        json!({
            "title": "Newer Restricted Space Checklist",
            "content_json": {
                "type": "doc",
                "content": [{ "type": "taskList", "content": overflow_items }]
            }
        }),
    )
    .await;

    let target_proj_page = create_page(
        &app,
        &f.dev,
        &format!("/projects/{}/docs", f.p1.id),
        json!({
            "title": "P1 Checklist",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "taskList",
                    "content": [{
                        "type": "taskItem",
                        "attrs": { "checked": false, "assignee_id": f.viewer.id },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Target P1 task" }] }]
                    }]
                }]
            }
        }),
    )
    .await;

    let space_scoped = app
        .get(format!(
            "/docs/macros/inline-tasks?scope=space&page_id={target_proj_page}&status=pending&limit=1"
        ))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let space_tasks = space_scoped["tasks"].as_array().unwrap();
    assert_eq!(space_tasks.len(), 1);
    assert_eq!(space_tasks[0]["page_id"], target_proj_page);
    assert_eq!(space_tasks[0]["body_text"], "Target P1 task");

    let all_scoped = app
        .get("/docs/macros/inline-tasks?scope=all&status=pending&limit=2")
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let all_tasks = all_scoped["tasks"].as_array().unwrap();
    assert_eq!(all_tasks.len(), 2);

    Ok(())
}
