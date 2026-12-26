use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    DefaultAssignee, Issue, OrgRole, Organization, OrganizationMember, Project, ProjectTemplate, User, Whiteboard,
};
use laravel::model::{create, update};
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

#[laravel::test(app = app::testing::create)]
async fn people_comment_vote_and_time_on_a_whiteboard(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let project = project_for(&owner).await?;
    let created = app
        .post(format!("/projects/{}/whiteboards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "Ideas", "elements_json": [
            { "id": "a", "type": "sticky", "x": 0, "y": 0, "text": "One" },
            { "id": "b", "type": "sticky", "x": 0, "y": 0, "text": "Two" }
        ] }))
        .await;
    let id = created.json()["whiteboard"]["id"].as_u64().unwrap();
    let board = app
        .get(format!("/whiteboards/{id}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    let room = format!("/whiteboard-rooms/{}", board.json()["room"]["id"]);
    app.get(room.clone())
        .acting_as(&stranger)
        .header("Accept", "application/json")
        .await
        .assert_status(404);

    let post = |path: &str, body: Value| {
        app.post(format!("{room}{path}"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(body)
    };
    let put = |path: &str, body: Value| {
        app.put(format!("{room}{path}"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(body)
    };

    let first = post(
        "/comments",
        json!({ "body": "Why?", "element_id": "a", "x": 5, "y": 6 }),
    )
    .await;
    first.assert_status(201);
    let thread = first.json()["comments"][0]["id"].as_u64().unwrap();
    let reply = post("/comments", json!({ "body": "Because.", "parent_id": thread })).await;
    let reply_id = reply.json()["comments"][1]["id"].as_u64().unwrap();
    post("/comments", json!({ "body": "Deeper", "parent_id": reply_id }))
        .await
        .assert_status(422);
    let resolved = app
        .patch(format!("{room}/comments/{thread}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "resolved": true }))
        .await;
    assert_eq!(resolved.json()["comments"][0]["resolved"], true);
    let removed = app
        .delete(format!("{room}/comments/{thread}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    assert_eq!(removed.json()["comments"], json!([]));

    let voting = post("/votings", json!({ "title": "Best idea", "votes_each": 2 })).await;
    voting.assert_status(201);
    let voting = voting.json()["voting"]["id"].as_u64().unwrap();
    post("/votings", json!({ "title": "Another", "votes_each": 2 }))
        .await
        .assert_status(409);
    let votes = format!("/votings/{voting}/votes");
    let voted = put(&votes, json!({ "element_id": "a", "count": 2 })).await;
    assert_eq!(voted.json()["voting"]["mine"]["a"], 2);
    // Nobody sees how it stands before the end.
    assert_eq!(voted.json()["voting"]["results"], json!({}));
    put(&votes, json!({ "element_id": "b", "count": 1 }))
        .await
        .assert_status(422);
    put(&votes, json!({ "element_id": "gone", "count": 0 }))
        .await
        .assert_status(422);
    let ended = post(&format!("/votings/{voting}/end"), json!({})).await;
    assert_eq!(ended.json()["voting"]["results"]["a"]["count"], 2);
    put(&votes, json!({ "element_id": "a", "count": 0 }))
        .await
        .assert_status(409);

    let running = put("/timer", json!({ "seconds": 300, "running": true })).await;
    assert_eq!(running.json()["timer"]["running"], true);
    assert!(running.json()["timer"]["seconds"].as_i64().unwrap() > 290);
    let paused = put("/timer", json!({ "seconds": 120, "running": false })).await;
    assert_eq!(paused.json()["timer"], json!({ "running": false, "seconds": 120 }));
    let removed = put("/timer", json!({ "seconds": null })).await;
    assert_eq!(removed.json()["timer"], Value::Null);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_private_round_hides_new_notes_until_it_ends(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let mut mate = User::factory().create().await?;
    let project = project_for(&owner).await?;
    create!(OrganizationMember {
        organization_id: project.organization_id,
        user_id: mate.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    update!(mate {
        active_organization_id: Some(project.organization_id),
    })
    .await?;
    let created = app
        .post(format!("/projects/{}/whiteboards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "Retro", "elements_json": [
            { "id": "old", "type": "sticky", "x": 0, "y": 0, "text": "Shared" }
        ] }))
        .await;
    let id = created.json()["whiteboard"]["id"].as_u64().unwrap();
    let load = |user: &User| {
        app.get(format!("/whiteboards/{id}"))
            .acting_as(user)
            .header("Accept", "application/json")
    };
    let save = |user: &User, version: i64, elements: Value| {
        app.patch(format!("/whiteboards/{id}"))
            .acting_as(user)
            .header("Accept", "application/json")
            .json(json!({ "version": version, "elements_json": elements }))
    };
    let room = load(&owner).await.json()["room"]["id"].as_u64().unwrap();
    let set_private = |is_private: bool| {
        app.put(format!("/whiteboard-rooms/{room}/private"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({ "is_private": is_private }))
    };
    let version = |payload: Value| payload["whiteboard"]["version"].as_i64().unwrap();

    let started = version(set_private(true).await.json());
    let old = json!({ "id": "old", "type": "sticky", "x": 0, "y": 0, "text": "Shared" });
    let secret = json!({ "id": "new", "type": "sticky", "x": 9, "y": 9, "text": "Secret" });
    let mine = save(&owner, started, json!([old, secret])).await;
    mine.assert_status(200);
    assert_eq!(mine.json()["whiteboard"]["elements_json"][1]["text"], "Secret");

    // Neither the stored board nor anyone else shows what it says.
    let stored = Whiteboard::find_or_fail(id).await?;
    assert!(!stored.elements_json.to_string().contains("Secret"));
    let theirs: Value = load(&mate).await.json();
    assert_eq!(theirs["whiteboard"]["elements_json"][1]["hidden"], true);
    assert!(!theirs.to_string().contains("Secret"));

    // Someone else can neither overwrite nor delete it.
    let saved = save(&mate, version(theirs), json!([old])).await;
    saved.assert_status(200);
    let mine: Value = load(&owner).await.json();
    assert_eq!(mine["whiteboard"]["elements_json"][1]["text"], "Secret");

    set_private(false).await.assert_status(200);
    let theirs: Value = load(&mate).await.json();
    let shown = &theirs["whiteboard"]["elements_json"][1];
    assert_eq!(shown["text"], "Secret");
    assert_eq!(shown["by"], owner.id);
    assert_eq!(shown["private"], Value::Null);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn an_earlier_version_of_a_whiteboard_can_be_restored(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let project = project_for(&owner).await?;
    let created = app
        .post(format!("/projects/{}/whiteboards", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "title": "Plan", "elements_json": [
            { "id": "a", "type": "sticky", "x": 0, "y": 0, "text": "First" }
        ] }))
        .await;
    let id = created.json()["whiteboard"]["id"].as_u64().unwrap();
    let saved = app
        .patch(format!("/whiteboards/{id}"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "version": 1, "elements_json": [] }))
        .await;
    let versions = format!("/whiteboard-rooms/{}/versions", saved.json()["room"]["id"]);
    let list = app
        .get(versions.clone())
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    let list: Value = list.json();
    assert_eq!(list["versions"].as_array().unwrap().len(), 2);
    assert_eq!(list["versions"][1]["items"], 1);
    let first = list["versions"][1]["id"].as_u64().unwrap();
    let restored = app
        .post(format!("{versions}/{first}/restore"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    restored.assert_status(200);
    assert_eq!(restored.json()["whiteboard"]["elements_json"][0]["text"], "First");
    assert_eq!(restored.json()["whiteboard"]["version"], 3);
    Ok(())
}
