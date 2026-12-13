use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Issue, IssueKeyRedirect, IssueType, OrgRole, Organization, OrganizationMember, Page, PageLog, PageLogEntityType,
    Project, ProjectPage, ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    project: Project,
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
    let org = create_organization_with_defaults(&owner, "Docs Org", Some("docs-org")).await?;
    add_member(&org, &dev).await?;
    add_member(&org, &viewer).await?;
    let project = create_project(app, &owner, &org, "WIKI").await?;
    assign_role(&org, &project, &dev, "Developers").await?;
    assign_role(&org, &project, &viewer, "Viewers").await?;
    Ok(Fixture {
        org,
        owner,
        dev,
        viewer,
        project,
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

fn tree_ids(tree: &Value) -> Vec<u64> {
    tree["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect()
}

#[laravel::test]
async fn nested_tree_moves_reject_cycles_and_propagate_subtree_state(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let docs_url = format!("/projects/{}/docs", f.project.id);

    let parent = create_page(&app, &f.dev, &docs_url, json!({ "title": "Parent" })).await;
    let child = create_page(
        &app,
        &f.dev,
        &docs_url,
        json!({ "title": "Child", "parent_id": parent }),
    )
    .await;
    let grandchild = create_page(
        &app,
        &f.dev,
        &docs_url,
        json!({ "title": "Grandchild", "parent_id": child }),
    )
    .await;
    let sibling = create_page(&app, &f.dev, &docs_url, json!({ "title": "Sibling" })).await;

    // Parents must live in the same space.
    app.post("/docs")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "title": "Wrong space", "parent_id": parent }))
        .await
        .assert_status(422);

    // Cycle rejection: self and descendants.
    for target in [parent, grandchild] {
        app.patch(format!("/docs/{parent}/move"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "parent_id": target }))
            .await
            .assert_status(422);
    }

    // Reorder: put Sibling before Parent at the root.
    app.patch(format!("/docs/{sibling}/move"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "parent_id": null, "before_page_id": parent }))
        .await
        .assert_ok();
    let tree = app
        .get(&docs_url)
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let ids = tree_ids(&tree);
    let roots: Vec<u64> = ids
        .iter()
        .copied()
        .filter(|id| *id == parent || *id == sibling)
        .collect();
    assert_eq!(roots, vec![sibling, parent]);

    // Archive propagates down the subtree, restore brings it back.
    app.post(format!("/docs/{parent}/archive"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(Page::find_or_fail(grandchild).await?.archived_at.is_some());
    let tree = app
        .get(&docs_url)
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .json();
    assert_eq!(tree_ids(&tree), vec![sibling]);
    app.patch(format!("/docs/{child}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "content_json": { "type": "doc", "content": [] }, "expected_version": 1 }))
        .await
        .assert_status(403);
    app.delete(format!("/docs/{parent}/archive"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(Page::find_or_fail(grandchild).await?.archived_at.is_none());

    // Cross-project move carries the subtree and redirects old URLs only for viewers who can see the destination.
    let ops = create_project(&app, &f.owner, &f.org, "OPS").await?;
    app.patch(format!("/docs/{parent}/move"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "project_id": ops.id }))
        .await
        .assert_status(404);
    app.patch(format!("/docs/{parent}/move"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "project_id": ops.id }))
        .await
        .assert_ok()
        .assert_json_path("project_id", ops.id);
    for id in [parent, child, grandchild] {
        let link = ProjectPage::first_where(ProjectPage::page_id.eq(id)).await?.unwrap();
        assert_eq!(link.project_id, ops.id, "page {id} did not follow the move");
    }
    app.get(format!("/projects/{}/docs/{child}", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_redirect_to(format!("/projects/{}/docs/{child}", ops.id));
    app.get(format!("/projects/{}/docs/{child}", f.project.id))
        .acting_as(&f.viewer)
        .await
        .assert_status(404);

    // Moving to the workspace flips scope for the whole subtree.
    app.patch(format!("/docs/{parent}/move"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "scope": "workspace" }))
        .await
        .assert_ok()
        .assert_json_path("url", format!("/docs/{parent}"));
    let moved_child = Page::find_or_fail(child).await?;
    assert!(moved_child.is_global);
    assert!(
        ProjectPage::first_where(ProjectPage::page_id.eq(child))
            .await?
            .is_none()
    );

    // Deleting removes the subtree.
    app.delete(format!("/docs/{parent}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    for id in [parent, child, grandchild] {
        assert!(Page::find_or_fail(id).await?.deleted_at.is_some());
        app.get(format!("/docs/{id}"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .await
            .assert_status(404);
    }

    Ok(())
}

#[laravel::test]
async fn issue_embeds_build_backlinks_filtered_per_viewer(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let docs_url = format!("/projects/{}/docs", f.project.id);
    let issue = make_issue(&f, "Ship the knowledge base").await?;
    let old_issue = make_issue(&f, "Moved issue").await?;
    create!(IssueKeyRedirect {
        organization_id: f.org.id,
        old_key: "LEGACY-7",
        issue_id: old_issue.id,
    })
    .await?;

    let target = create_page(&app, &f.dev, &docs_url, json!({ "title": "Target doc" })).await;
    let source = create_page(&app, &f.dev, &docs_url, json!({ "title": "Spec" })).await;
    let content = json!({
        "type": "doc",
        "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "Tracks LEGACY-7 as well." }] },
            { "type": "issueEmbed", "attrs": { "issue_id": issue.id, "issue_key": issue.key, "summary": "cached leak", "status": "Done" } },
            { "type": "pageEmbed", "attrs": { "page_id": target, "title": "Target doc" } },
            { "type": "paragraph", "content": [{ "type": "text", "text": "Click", "marks": [{ "type": "link", "attrs": { "href": "javascript:alert(1)" } }] }] }
        ]
    });
    let saved = app
        .patch(format!("/docs/{source}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "title": "Spec", "content_json": content, "content_html": "<script>x</script>", "expected_version": 1 }))
        .await
        .assert_ok()
        .json();
    assert_eq!(saved["content_version"], 2);
    assert_eq!(saved["links"]["issues"].as_array().unwrap().len(), 2);
    assert_eq!(saved["links"]["forward_links"][0]["id"], target);

    let page = Page::find_or_fail(source).await?;
    let embed = &page.content_json["content"][1]["attrs"];
    assert_eq!(embed["issue_key"], issue.key.as_str());
    assert!(embed.get("summary").is_none(), "cached issue metadata must be stripped");
    assert!(!page.content_html.contains("<script"));
    assert!(!page.content_html.contains("javascript:"));
    assert!(!page.content_html.contains("Ship the knowledge base"));

    let issue_logs = PageLog::query()
        .filter(PageLog::page_id.eq(source) & PageLog::entity_type.eq(PageLogEntityType::Issue))
        .pluck(PageLog::target_issue_id)
        .await?;
    assert!(issue_logs.contains(&Some(issue.id)));
    assert!(issue_logs.contains(&Some(old_issue.id)), "redirected keys must resolve");
    assert!(
        PageLog::query()
            .filter(PageLog::page_id.eq(source) & PageLog::target_page_id.eq(target))
            .exists()
            .await?
    );

    let shown = app
        .get(format!("/docs/{target}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(shown["title"], "Target doc");
    assert_eq!(shown["links"]["backlinks"][0]["id"], source);
    let source_json = app
        .get(format!("/docs/{source}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(
        source_json["issuePreviews"][issue.key.as_str()]["summary"],
        "Ship the knowledge base"
    );

    app.get(format!("/browse/{}", issue.key))
        .acting_as(&f.viewer)
        .await
        .assert_inertia()
        .component("Issues/Show")
        .has_count("linkedDocs", 1);

    // A private page referencing the issue never leaks to other viewers.
    let private = create_page(
        &app,
        &f.dev,
        &docs_url,
        json!({ "title": "Private notes", "access": "private" }),
    )
    .await;
    app.patch(format!("/docs/{private}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "issueEmbed", "attrs": { "issue_id": issue.id, "issue_key": issue.key } }] },
            "expected_version": 1
        }))
        .await
        .assert_ok();
    app.get(format!("/browse/{}", issue.key))
        .acting_as(&f.viewer)
        .await
        .assert_inertia()
        .component("Issues/Show")
        .has_count("linkedDocs", 1);
    app.get(format!("/browse/{}", issue.key))
        .acting_as(&f.dev)
        .await
        .assert_inertia()
        .component("Issues/Show")
        .has_count("linkedDocs", 2);

    // Convert-to-issue creates a real issue and logs it against the page.
    let converted = app
        .post(format!("/docs/{source}/convert-to-issue"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "project_id": f.project.id, "summary": "Follow-up from spec" }))
        .await
        .assert_status(201)
        .json();
    let new_key = converted["issue_key"].as_str().unwrap().to_owned();
    assert_eq!(converted["issue"]["summary"], "Follow-up from spec");
    let new_issue = Issue::first_where(Issue::key.eq(&new_key)).await?.unwrap();
    assert!(
        PageLog::query()
            .filter(PageLog::page_id.eq(source) & PageLog::target_issue_id.eq(new_issue.id))
            .exists()
            .await?
    );
    app.post(format!("/docs/{source}/convert-to-issue"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "project_id": f.project.id, "summary": "Nope" }))
        .await
        .assert_status(403);

    let search = app
        .get("/docs/issue-search?q=knowledge")
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    assert_eq!(search["issues"][0]["key"], issue.key.as_str());

    let snapshot = app
        .post(format!("/docs/{source}/versions"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_created()
        .json();
    let snapshot_id = snapshot["version"]["id"].as_u64().unwrap();
    let cleared = app
        .patch(format!("/docs/{source}/content"))
        .acting_as(&f.dev)
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "paragraph" }] },
            "expected_version": 2,
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(cleared["links"]["issues"], json!([]));
    let stale = app
        .patch(format!("/docs/{source}/content"))
        .acting_as(&f.dev)
        .json(json!({
            "content_json": content, "expected_version": 2,
        }))
        .await
        .assert_status(409)
        .json();
    assert_eq!(stale["current_version"], cleared["content_version"]);
    let restored = app
        .post(format!("/docs/{source}/versions/{snapshot_id}/restore"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let refreshed = app
        .get(format!("/docs/{source}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(refreshed["content_version"], restored["content_version"]);
    assert_eq!(refreshed["links"]["forward_links"][0]["id"], target);
    assert!(
        refreshed["links"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["id"] == issue.id)
    );

    Ok(())
}
