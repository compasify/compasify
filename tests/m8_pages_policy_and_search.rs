use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    OrgRole, Organization, OrganizationMember, Page, PageLabel, PageTemplate, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    outsider: User,
    stranger: User,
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

async fn assign_role(org: &Organization, project: &Project, user: &User, role_name: &str) -> laravel::Result<u64> {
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
    Ok(role.id)
}

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Docs Org", Some("docs-org")).await?;
    create_organization_with_defaults(&stranger, "Other Org", Some("other-org")).await?;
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
        stranger,
        project,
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

#[laravel::test]
async fn workspace_private_pages_are_isolated_from_admins_and_other_tenants(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let public = create_page(&app, &f.owner, "/docs", json!({ "title": "Engineering Handbook" })).await;
    let public_id = public["id"].as_u64().unwrap();
    assert_eq!(public["scope"], "workspace");

    app.get(format!("/docs/{public_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("title", "Engineering Handbook");
    app.get(format!("/docs/{public_id}"))
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    let private = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({ "title": "Secret roadmap", "access": "private" }),
    )
    .await;
    let private_id = private["id"].as_u64().unwrap();

    // Org admins do not bypass private isolation.
    app.get(format!("/docs/{private_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    app.patch(format!("/docs/{private_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "content_json": { "type": "doc", "content": [] }, "expected_version": 1 }))
        .await
        .assert_status(404);

    let search = app
        .get("/search/quick?q=Secret")
        .acting_as(&f.owner)
        .await
        .assert_ok()
        .json();
    assert!(
        search["pages"].as_array().unwrap().is_empty(),
        "private page leaked into search"
    );
    let search = app
        .get("/search/quick?q=Secret")
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    assert_eq!(search["pages"][0]["id"], private_id);
    assert_eq!(search["pages"][0]["access"], "private");

    // A viewer share grants read access but never edit rights.
    app.post(format!("/docs/{private_id}/shares"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "user", "subject_id": f.owner.id, "role": "viewer" }))
        .await
        .assert_ok();
    app.get(format!("/docs/{private_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.patch(format!("/docs/{private_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "content_json": { "type": "doc", "content": [] }, "expected_version": 1 }))
        .await
        .assert_status(403);
    app.post(format!("/docs/{private_id}/save-as-template"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "name": "Leaked" }))
        .await
        .assert_status(403);
    app.patch(format!("/docs/{private_id}/access"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "access": "public" }))
        .await
        .assert_status(403);

    // Shares and labels are validated against the page's organization.
    app.post(format!("/docs/{private_id}/shares"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "user", "subject_id": f.stranger.id }))
        .await
        .assert_status(422);
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(f.org.id))
        .await?
        .unwrap();
    app.post(format!("/docs/{private_id}/shares"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "project_role", "subject_id": role.id }))
        .await
        .assert_status(422);

    let foreign_org = Organization::first_where(Organization::slug.eq("other-org"))
        .await?
        .unwrap();
    let foreign_label = create!(PageLabel {
        organization_id: foreign_org.id,
        name: "foreign",
        color: "#000000",
    })
    .await?;
    app.post(format!("/docs/{public_id}/labels"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "page_label_id": foreign_label.id }))
        .await
        .assert_status(422);
    app.post(format!("/docs/{public_id}/labels"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "name": "handbook" }))
        .await
        .assert_ok()
        .assert_json_path("labels.0.name", "handbook");

    // Soft-deleted pages disappear with a 404.
    app.delete(format!("/docs/{private_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("/docs/{private_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    let search = app
        .get("/search/quick?q=Secret")
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    assert!(search["pages"].as_array().unwrap().is_empty());

    Ok(())
}

#[laravel::test]
async fn project_docs_follow_project_permissions_and_role_shares(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let docs_url = format!("/projects/{}/docs", f.project.id);

    let page = create_page(&app, &f.dev, &docs_url, json!({ "title": "Sprint Architecture" })).await;
    let page_id = page["id"].as_u64().unwrap();
    assert_eq!(page["scope"], "project");
    assert_eq!(page["project_id"], f.project.id);

    app.get(format!("/docs/{page_id}"))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    app.get(format!("/projects/{}/docs/{page_id}", f.project.id))
        .acting_as(&f.outsider)
        .await
        .assert_status(404);
    app.get(format!("/docs/{page_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(format!("/docs/{page_id}"))
        .acting_as(&f.viewer)
        .await
        .assert_redirect_to(format!("/projects/{}/docs/{page_id}", f.project.id));

    app.post(&docs_url)
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .json(json!({ "title": "Nope" }))
        .await
        .assert_status(404);
    app.post(&docs_url)
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "title": "Nope" }))
        .await
        .assert_status(403);
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "content_json": { "type": "doc", "content": [] }, "expected_version": 1 }))
        .await
        .assert_status(403);

    // Private project page shared to the Viewers role as editor.
    let private = create_page(
        &app,
        &f.dev,
        &docs_url,
        json!({ "title": "Role Shared Notes", "access": "private" }),
    )
    .await;
    let private_id = private["id"].as_u64().unwrap();
    app.get(format!("/docs/{private_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(f.org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    app.post(format!("/docs/{private_id}/shares"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "subject_type": "project_role", "subject_id": viewers_role.id, "role": "editor" }))
        .await
        .assert_ok()
        .assert_json_path("shares.0.subject_type", "project_role");
    app.patch(format!("/docs/{private_id}/content"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Edited by viewer role" }] }] },
            "expected_version": 1
        }))
        .await
        .assert_ok()
        .assert_json_path("content_version", 2);

    // Tree for the outsider is empty, for the dev it lists both pages.
    let tree = app
        .get(&docs_url)
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(tree["tree"].as_array().unwrap().len(), 2);
    app.get(&docs_url)
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .await
        .assert_status(404);

    // Lock blocks edits even for the owner until unlocked.
    app.post(format!("/docs/{page_id}/lock"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("is_locked", true);
    app.patch(format!("/docs/{page_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "title": "Renamed" }))
        .await
        .assert_status(403);
    app.delete(format!("/docs/{page_id}/lock"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.patch(format!("/docs/{page_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "title": "Renamed", "view_props": { "full_width": true, "evil": "x" } }))
        .await
        .assert_ok()
        .assert_json_path("title", "Renamed")
        .assert_json_path("view_props.full_width", true)
        .assert_json_missing_path("view_props.evil");

    Ok(())
}

#[laravel::test]
async fn templates_are_seeded_and_protected(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let templates = app.get("/docs/templates").acting_as(&f.dev).await.assert_ok().json();
    let list = templates["templates"].as_array().unwrap();
    assert_eq!(list.iter().filter(|t| t["is_system"] == true).count(), 7);
    for slug in [
        "prd",
        "technical-rfc",
        "adr",
        "sprint-retrospective",
        "release-notes",
        "meeting-notes",
        "incident-postmortem",
    ] {
        assert!(list.iter().any(|t| t["slug"] == slug), "missing template {slug}");
    }

    let prd = PageTemplate::first_where(PageTemplate::slug.eq("prd")).await?.unwrap();
    app.delete(format!("/docs/templates/{}", prd.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_status(403);

    let from_template = create_page(&app, &f.dev, "/docs", json!({ "template_id": prd.id })).await;
    let page = Page::find_or_fail(from_template["id"].as_u64().unwrap()).await?;
    assert_eq!(page.title, prd.name);
    assert!(page.content_stripped.unwrap_or_default().contains("Problem"));

    let custom = app
        .post(format!("/docs/{}/save-as-template", page.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "name": "Team PRD" }))
        .await
        .assert_status(201)
        .json();
    let custom_id = custom["id"].as_u64().unwrap();
    app.delete(format!("/docs/templates/{custom_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.delete(format!("/docs/templates/{custom_id}"))
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    app.delete(format!("/docs/templates/{custom_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();

    Ok(())
}
