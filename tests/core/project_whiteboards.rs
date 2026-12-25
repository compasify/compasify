use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{DefaultAssignee, Issue, Organization, Project, ProjectTemplate, User, Whiteboard};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

async fn project_for(owner: &User) -> laravel::Result<Project> {
    let org = create_organization_with_defaults(owner, "Whiteboard Org", None).await?;
    let org = Organization::find_or_fail(org.id).await?;
    create_project(CreateProjectParams {
        organization: &org,
        creator: owner,
        key: "WBD",
        name: "Whiteboards",
        description: None,
        template: ProjectTemplate::Kanban,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await
}

#[laravel::test(app = app::testing::create)]
async fn saving_over_a_newer_whiteboard_is_refused(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let project = project_for(&owner).await?;
    let created = app
        .post(format!("/projects/{}/whiteboards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "Retro", "elements_json": [{ "id": "a", "type": "sticky", "x": 0, "y": 0, "text": "One" }] }))
        .await;
    created.assert_status(201);
    let id = created.json()["whiteboard"]["id"].as_u64().unwrap();
    let url = format!("/whiteboards/{id}");
    let save = |version: i32, text: &str| {
        app.patch(url.clone())
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({ "version": version, "elements_json": [{ "id": "a", "type": "sticky", "x": 0, "y": 0, "text": text }] }))
    };

    let saved = save(1, "Two").await;
    saved.assert_status(200);
    assert_eq!(saved.json()["whiteboard"]["version"], 2);

    let stale = save(1, "Lost").await;
    stale.assert_status(409);
    assert_eq!(stale.json()["whiteboard"]["version"], 2);
    assert_eq!(stale.json()["whiteboard"]["elements_json"][0]["text"], "Two");

    // Renaming leaves the elements and their version alone.
    let renamed = app
        .patch(url.clone())
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "Sprint retro" }))
        .await;
    renamed.assert_status(200);
    assert_eq!(renamed.json()["whiteboard"]["title"], "Sprint retro");
    assert_eq!(renamed.json()["whiteboard"]["version"], 2);
    assert_eq!(renamed.json()["whiteboard"]["elements_json"][0]["text"], "Two");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_note_becomes_one_issue_and_shows_its_live_state(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let project = project_for(&owner).await?;
    let created = app
        .post(format!("/projects/{}/whiteboards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "Ideas", "elements_json": [
            { "id": "a", "type": "sticky", "x": 0, "y": 0, "text": "Pool connections\nUse PgBouncer" }
        ] }))
        .await;
    let id = created.json()["whiteboard"]["id"].as_u64().unwrap();
    let convert = || {
        app.post(format!("/whiteboards/{id}/sticky-to-issue"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({ "sticky_id": "a", "text": "Pool connections" }))
    };
    let converted = convert().await;
    converted.assert_status(201);
    let body: Value = converted.json();
    assert_eq!(body["issues"][0]["summary"], "Pool connections");
    assert_eq!(
        body["whiteboard"]["elements_json"][0]["issue_key"],
        body["issue"]["key"]
    );
    let issue = Issue::find_or_fail(body["issue"]["id"].as_u64().unwrap()).await?;
    assert!(
        serde_json::to_string(&issue.description_json)
            .unwrap()
            .contains("Use PgBouncer")
    );

    convert().await.assert_status(409);
    assert_eq!(
        Issue::query().filter(Issue::project_id.eq(project.id)).count().await?,
        1
    );

    let shown = app
        .get(format!("/whiteboards/{id}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    shown.assert_status(200);
    assert_eq!(shown.json()["issues"][0]["id"], issue.id);

    // In the trash it leaves the board's cards and the issue picker alike.
    let picker = || {
        app.get("/docs/issue-search?q=pool")
            .acting_as(&owner)
            .header("Accept", "application/json")
    };
    assert_eq!(picker().await.json()["issues"][0]["id"], issue.id);
    let mut issue = issue;
    let trashed_at: Option<Timestamp> = Some(laravel::now().into());
    update!(issue { deleted_at: trashed_at }).await?;
    assert_eq!(picker().await.json()["issues"], json!([]));
    let shown = app
        .get(format!("/whiteboards/{id}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    assert_eq!(shown.json()["issues"], json!([]));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn people_outside_the_organization_cannot_open_or_delete_a_whiteboard(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let project = project_for(&owner).await?;
    let created = app
        .post(format!("/projects/{}/whiteboards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "Private" }))
        .await;
    let id = created.json()["whiteboard"]["id"].as_u64().unwrap();
    let url = format!("/whiteboards/{id}");

    let outsider = User::factory().create().await?;
    create_organization_with_defaults(&outsider, "Other Org", None).await?;
    app.get(url.clone())
        .acting_as(&outsider)
        .header("Accept", "application/json")
        .await
        .assert_status(404);
    app.delete(url.clone())
        .acting_as(&outsider)
        .header("Accept", "application/json")
        .await
        .assert_status(404);

    app.delete(url)
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200);
    assert!(Whiteboard::find(id).await?.is_none());
    Ok(())
}
