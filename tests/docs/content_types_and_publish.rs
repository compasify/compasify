use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Notification, OrgRole, Organization, OrganizationMember, Page, PageDatabase, PageWatcher, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn setup_fixture(app: &Application) -> laravel::Result<(Organization, User, User, Project)> {
    let owner = User::factory().super_admin().create().await?;
    let watcher = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Docs Types Org", Some("docs-types-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: watcher.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "KB", "name": "Knowledge Base", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("KB"))
        .await?
        .expect("project created");
    let viewers = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
        .await?
        .expect("viewers role exists");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers.id,
        subject_type: SubjectType::User,
        subject_id: watcher.id,
    })
    .await?;

    Ok((org, owner, watcher, project))
}

#[laravel::test]
async fn test_multi_type_pages_tree_and_parent_rules(app: Application) -> laravel::Result<()> {
    let (_org, owner, _watcher, project) = setup_fixture(&app).await?;
    let base_url = format!("/projects/{}/docs", project.id);

    let folder: Value = app
        .post(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "title": "Architecture", "content_type": "folder" }))
        .await
        .assert_status(201)
        .json();
    let folder_id = folder["id"].as_u64().expect("folder id");
    assert_eq!(folder["content_type"], "folder");

    let db_page: Value = app
        .post(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "title": "API Registry", "content_type": "database", "parent_id": folder_id }))
        .await
        .assert_status(201)
        .json();
    let db_page_id = db_page["id"].as_u64().expect("db page id");
    assert_eq!(db_page["content_type"], "database");

    let db_record = Page::find_or_fail(db_page_id).await?;
    let linked_db_id = db_record.properties["database_id"]
        .as_u64()
        .expect("database_id stored on page properties");
    let linked_db = PageDatabase::find(linked_db_id).await?.expect("PageDatabase exists");
    assert_eq!(linked_db.source_page_id, Some(db_page_id));

    app.post(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "content_type": "smart_link", "external_url": "ftp://invalid.example.com" }))
        .await
        .assert_status(422);

    let smart_link: Value = app
        .post(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "content_type": "smart_link",
            "external_url": "https://example.com/design-system",
            "parent_id": folder_id
        }))
        .await
        .assert_status(201)
        .json();
    let link_page_id = smart_link["id"].as_u64().expect("smart link page id");
    assert_eq!(smart_link["content_type"], "smart_link");

    app.post(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "title": "Invalid Child", "content_type": "page", "parent_id": db_page_id }))
        .await
        .assert_status(422);

    app.post(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "title": "Invalid Child 2", "content_type": "page", "parent_id": link_page_id }))
        .await
        .assert_status(422);

    let index: Value = app
        .get(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_status(200)
        .json();
    let tree = index["tree"].as_array().expect("tree array");
    let tree_ids: Vec<u64> = tree.iter().filter_map(|n| n["id"].as_u64()).collect();
    assert!(tree_ids.contains(&folder_id));
    assert!(tree_ids.contains(&db_page_id));
    assert!(tree_ids.contains(&link_page_id));
    let link_item = tree.iter().find(|n| n["id"].as_u64() == Some(link_page_id)).unwrap();
    assert_eq!(link_item["external_url"], "https://example.com/design-system");

    Ok(())
}

#[laravel::test]
async fn test_set_as_space_home_and_publish_watcher_notification(app: Application) -> laravel::Result<()> {
    let (org, owner, watcher, project) = setup_fixture(&app).await?;
    let base_url = format!("/projects/{}/docs", project.id);

    let home: Value = app
        .post(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "KB Home",
            "content_type": "page",
            "set_as_space_home": true,
            "content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Welcome team" }] }]
            }
        }))
        .await
        .assert_status(201)
        .json();
    let home_id = home["id"].as_u64().expect("home page id");

    let index: Value = app
        .get(&base_url)
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(index["space"]["home_page_id"], home_id);
    assert_eq!(index["homePage"]["id"], home_id);

    create!(PageWatcher {
        organization_id: org.id,
        page_id: home_id,
        user_id: watcher.id,
        include_subpages: false,
    })
    .await?;

    let silent_res: Value = app
        .post(&format!("/docs/{home_id}/versions"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "version_name": "v0.9 quiet",
            "notify_watchers": false
        }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(silent_res["notify_watchers"], false);
    assert_eq!(silent_res["notified_watchers"], 0);

    let silent_notifs = Notification::query()
        .filter(Notification::user_id.eq(watcher.id))
        .get()
        .await?;
    assert!(silent_notifs.is_empty(), "silent update must not notify watchers");

    let notify_res: Value = app
        .post(&format!("/docs/{home_id}/versions"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "version_name": "v1.0 launch",
            "version_note": "Added onboarding overview",
            "notify_watchers": true
        }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(notify_res["notify_watchers"], true);
    assert_eq!(notify_res["notified_watchers"], 1);

    let sent_notifs = Notification::query()
        .filter(Notification::user_id.eq(watcher.id))
        .get()
        .await?;
    assert_eq!(sent_notifs.len(), 1);
    assert_eq!(sent_notifs[0].event_type, "page_updated");
    assert!(
        sent_notifs[0].title.contains("v1.0 launch"),
        "expected version name in title, got: {}",
        sent_notifs[0].title
    );

    let space_key = index["space"]["key"].as_str().expect("space key");
    let invalid_mode = app
        .patch(&format!("/docs/spaces/{space_key}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "settings": { "default_open_mode": "invalid" } }))
        .await;
    invalid_mode.assert_status(422);

    let updated_edit: Value = app
        .patch(&format!("/docs/spaces/{space_key}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "settings": { "default_open_mode": "edit" } }))
        .await
        .assert_status(200)
        .json();
    assert_eq!(updated_edit["space"]["settings"]["default_open_mode"], "edit");

    let updated_view: Value = app
        .patch(&format!("/docs/spaces/{space_key}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "settings": { "default_open_mode": "view" } }))
        .await
        .assert_status(200)
        .json();
    assert_eq!(updated_view["space"]["settings"]["default_open_mode"], "view");

    let patched_props: Value = app
        .patch(&format!("/docs/{home_id}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "cover_color": "grad:indigo",
            "view_props": {
                "page_width": "wide",
                "full_width": false,
                "title_align": "center",
                "banner_status": { "label": "In progress", "color": "blue" }
            }
        }))
        .await
        .assert_status(200)
        .json();
    assert_eq!(patched_props["cover_color"], "grad:indigo");
    assert_eq!(patched_props["view_props"]["page_width"], "wide");
    assert_eq!(patched_props["view_props"]["title_align"], "center");
    assert_eq!(patched_props["view_props"]["banner_status"]["label"], "In progress");
    assert_eq!(patched_props["view_props"]["banner_status"]["color"], "blue");

    let invalid_width: Value = app
        .patch(&format!("/docs/{home_id}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "view_props": { "page_width": "bogus" } }))
        .await
        .assert_status(200)
        .json();
    assert_eq!(invalid_width["view_props"]["page_width"], "wide");

    Ok(())
}
