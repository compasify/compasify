use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Issue, IssueType, Notification, OrgRole, Organization, OrganizationMember, Page, PageAsset, PageVersion,
    PageVersionReason, Project, ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    outsider: User,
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

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Docs Org", Some("docs-org")).await?;
    for user in [&dev, &viewer, &outsider] {
        add_member(&org, user).await?;
    }
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "WIKI", "name": "Wiki Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WIKI"))
        .await?
        .expect("project created");
    assign_role(&org, &project, &dev, "Developers").await?;
    assign_role(&org, &project, &viewer, "Viewers").await?;
    Ok(Fixture {
        org,
        owner,
        dev,
        viewer,
        outsider,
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

fn paragraph_doc(text: &str) -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }] })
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

async fn reasons(page_id: u64) -> laravel::Result<Vec<PageVersionReason>> {
    Ok(PageVersion::query()
        .filter(PageVersion::page_id.eq(page_id))
        .order_by(PageVersion::version_number.asc())
        .get()
        .await?
        .into_iter()
        .map(|v| v.snapshot_reason)
        .collect())
}

#[laravel::test]
async fn autosave_conflicts_snapshots_and_restore(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let docs_url = format!("/projects/{}/docs", f.project.id);
    let page_id = create_page(&app, &f.dev, &docs_url, json!({ "title": "Runbook" })).await;
    let before = reasons(page_id).await?.len();

    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "content_json": paragraph_doc("First draft"), "expected_version": 1 }))
        .await
        .assert_ok()
        .assert_json_path("content_version", 2)
        .assert_json_path("stats.words", 2);

    let conflict = app
        .patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "content_json": paragraph_doc("Stale edit"), "expected_version": 1 }))
        .await
        .assert_status(409)
        .json();
    assert_eq!(conflict["conflict"], true);
    assert_eq!(conflict["current_version"], 2);
    assert_eq!(conflict["current_content_json"], paragraph_doc("First draft"));

    let long_text = "Major rewrite ".repeat(30);
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "content_json": paragraph_doc(&long_text), "expected_version": 2 }))
        .await
        .assert_ok()
        .assert_json_path("content_version", 3);
    let after_major = reasons(page_id).await?;
    assert!(after_major.len() > before);
    assert_eq!(after_major.last(), Some(&PageVersionReason::PreMajorEdit));
    let pre_major = PageVersion::query()
        .filter(PageVersion::page_id.eq(page_id))
        .order_by(PageVersion::version_number.desc())
        .first()
        .await?
        .unwrap();
    assert_eq!(pre_major.content_json, paragraph_doc("First draft"));

    let manual = app
        .post(format!("/docs/{page_id}/versions"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_status(201)
        .json();
    assert_eq!(manual["version"]["snapshot_reason"], "manual");
    assert_eq!(
        manual["version"]["version_number"].as_i64().unwrap(),
        pre_major.version_number as i64 + 1
    );

    app.get(format!("/docs/{page_id}/versions/{}", pre_major.id))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .assert_json_path("content_json", paragraph_doc("First draft"));
    app.post(format!("/docs/{page_id}/versions/{}/restore", pre_major.id))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_status(403);

    let restored = app
        .post(format!("/docs/{page_id}/versions/{}/restore", pre_major.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(restored["content_version"], 4);
    assert_eq!(restored["content_json"], paragraph_doc("First draft"));
    assert_eq!(reasons(page_id).await?.last(), Some(&PageVersionReason::PreRestore));
    let page = Page::find_or_fail(page_id).await?;
    assert_eq!(page.content_stripped.as_deref().map(str::trim), Some("First draft"));

    let other = create_page(&app, &f.dev, &docs_url, json!({ "title": "Other" })).await;
    app.get(format!("/docs/{other}/versions/{}", pre_major.id))
        .acting_as(&f.dev)
        .await
        .assert_status(404);

    Ok(())
}

#[laravel::test]
async fn comments_mentions_reactions_and_assets(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let docs_url = format!("/projects/{}/docs", f.project.id);
    let page_id = create_page(&app, &f.dev, &docs_url, json!({ "title": "Design review" })).await;
    app.post(format!("/docs/{page_id}/lock"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // Viewers can anchor inline comments on locked pages; mentions only notify people who can see the page.
    let body = json!({
        "type": "doc",
        "content": [{ "type": "paragraph", "content": [
            { "type": "mention", "attrs": { "id": f.dev.id.to_string(), "label": "Dev" } },
            { "type": "text", "text": " and " },
            { "type": "mention", "attrs": { "id": f.outsider.id.to_string(), "label": "Outsider" } },
            { "type": "text", "text": " please check this." }
        ] }]
    });
    let comment = app
        .post(format!("/docs/{page_id}/comments"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "body_json": body, "anchor_id": "anchor-1", "anchor_quote": "the API" }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(comment["anchor_id"], "anchor-1");
    let comment_id = comment["id"].as_u64().unwrap();

    let dev_notes = Notification::query()
        .filter(Notification::user_id.eq(f.dev.id) & Notification::event_type.eq("page_mentioned"))
        .get()
        .await?;
    assert_eq!(dev_notes.len(), 1);
    assert!(dev_notes[0].issue_id.is_none());
    assert_eq!(dev_notes[0].url, format!("/projects/{}/docs/{page_id}", f.project.id));
    assert!(
        !Notification::query()
            .filter(Notification::user_id.eq(f.outsider.id) & Notification::event_type.eq("page_mentioned"))
            .exists()
            .await?
    );

    let reply = app
        .post(format!("/docs/{page_id}/comments"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "body_text": "On it", "parent_comment_id": comment_id }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(reply["anchor_id"], "anchor-1");

    app.post(format!("/docs/comments/{comment_id}/reactions"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "emoji": "👍" }))
        .await
        .assert_ok()
        .assert_json_path("reactions.0.count", 1)
        .assert_json_path("reacted", true);
    app.post(format!("/docs/comments/{comment_id}/reactions"))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .json(json!({ "emoji": "👍" }))
        .await
        .assert_status(404);

    app.patch(format!("/docs/{page_id}/comments/{comment_id}"))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .json(json!({ "body_text": "hijack" }))
        .await
        .assert_status(404);
    app.patch(format!("/docs/{page_id}/comments/{}", reply["id"]))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "body_text": "hijack" }))
        .await
        .assert_status(403);
    app.post(format!("/docs/{page_id}/comments/{comment_id}/resolve"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path_where("resolved_at", |v: Value| !v.is_null());
    app.delete(format!("/docs/{page_id}/comments/{comment_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // Assets: locked pages and viewers cannot upload; uploads are scoped to their page.
    app.post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("diagram.png", 8, 8))
        .await
        .assert_status(403);
    app.delete(format!("/docs/{page_id}/lock"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("diagram.png", 8, 8))
        .await
        .assert_status(403);
    let asset = app
        .post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("diagram.png", 8, 8))
        .await
        .assert_status(201)
        .json();
    let asset_id = asset["id"].as_u64().unwrap();
    assert_eq!(asset["kind"], "image");
    assert_eq!(asset["url"], format!("/docs/{page_id}/assets/{asset_id}"));
    let stored = PageAsset::find_or_fail(asset_id).await?;
    assert!(stored.storage_path.starts_with(&format!("pages/{page_id}/")));

    app.get(format!("/docs/{page_id}/assets/{asset_id}"))
        .acting_as(&f.viewer)
        .await
        .assert_ok();
    app.get(format!("/docs/{page_id}/assets/{asset_id}?download=1"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "attachment");
    app.get(format!("/docs/{page_id}/assets/{asset_id}"))
        .acting_as(&f.outsider)
        .await
        .assert_status(404);
    let other = create_page(&app, &f.dev, &docs_url, json!({ "title": "Other" })).await;
    app.get(format!("/docs/{other}/assets/{asset_id}"))
        .acting_as(&f.dev)
        .await
        .assert_status(404);
    app.get(format!("/docs/{page_id}/assets"))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .assert_json_count_at("assets", 1);
    app.delete(format!("/docs/{page_id}/assets/{asset_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(PageAsset::find(asset_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn exports_hydrate_issue_summaries_per_viewer(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let issue = make_issue(&f, "Ship the knowledge base").await?;
    let page_id = create_page(&app, &f.dev, "/docs", json!({ "title": "Tài liệu Đặc tả" })).await;
    let asset = app
        .post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("diagram.png", 8, 8))
        .await
        .assert_status(201)
        .json();
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Scope" }] },
                    { "type": "image", "attrs": { "src": asset["url"], "alt": "Sơ đồ" } },
                    { "type": "issueEmbed", "attrs": { "issue_id": issue.id, "issue_key": issue.key } },
                    { "type": "taskList", "content": [{ "type": "taskItem", "attrs": { "checked": true }, "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Write docs" }] }] }] }
                ]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    let md = app
        .get(format!("/docs/{page_id}/export?format=md"))
        .acting_as(&f.dev)
        .await;
    md.assert_ok()
        .assert_header_contains("content-type", "text/markdown")
        .assert_header_contains("content-disposition", "tai-lieu-dac-ta.md");
    let md_text = md.text();
    assert!(md_text.contains("## Scope"));
    assert!(
        md_text.contains(&format!("[{}] Ship the knowledge base", issue.key)),
        "{md_text}"
    );
    assert!(md_text.contains("- [x] Write docs"));

    // The outsider sees the workspace page but not the project issue.
    let restricted = app
        .get(format!("/docs/{page_id}/export?format=md"))
        .acting_as(&f.outsider)
        .await;
    restricted.assert_ok();
    let restricted_text = restricted.text();
    assert!(restricted_text.contains(&format!("[{}] (Restricted)", issue.key)));
    assert!(!restricted_text.contains("Ship the knowledge base"));
    let preview_url = format!("/issues/preview/{}?page_id={page_id}", issue.key);
    app.get(&preview_url)
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .assert_json_path("id", issue.id);
    app.get(&preview_url).acting_as(&f.outsider).await.assert_not_found();

    let html = app
        .get(format!("/docs/{page_id}/export?format=html"))
        .acting_as(&f.outsider)
        .await;
    html.assert_ok()
        .assert_header_contains("content-type", "text/html")
        .assert_see("<!DOCTYPE html>")
        .assert_dont_see("Ship the knowledge base");

    let pdf = app
        .get(format!("/docs/{page_id}/export?format=pdf"))
        .acting_as(&f.dev)
        .await;
    pdf.assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header_contains("content-disposition", ".pdf");
    let pdf_text = pdf.text();
    assert!(pdf_text.starts_with("%PDF-"));
    assert!(pdf_text.contains("/ToUnicode"));
    assert!(pdf_text.contains("/Subtype/Image"));

    let without_assets = app
        .get(format!("/docs/{page_id}/export?format=pdf&include_assets=false"))
        .acting_as(&f.dev)
        .await;
    without_assets.assert_ok();
    assert!(!without_assets.text().contains("/Subtype/Image"));

    app.get(format!("/docs/{page_id}/export?format=docx"))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .assert_header(
            "content-type",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        )
        .assert_header_contains("content-disposition", ".docx");

    app.get(format!("/docs/{page_id}/export?format=rtf"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_status(422);
    app.get(format!("/docs/{page_id}/print"))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .assert_see("@media print");

    let stranger = User::factory().create().await?;
    app.get(format!("/docs/{page_id}/export?format=md"))
        .acting_as(&stranger)
        .await
        .assert_status(404);

    Ok(())
}
