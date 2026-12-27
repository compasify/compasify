use std::io::Write;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Page, PageContentType, User};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nsmall";

fn design_file(drawing: &str) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, content) in [("canvas.fig", drawing.as_bytes()), ("thumbnail.png", PICTURE)] {
        archive.start_file(name, options).unwrap();
        archive.write_all(content).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

async fn new_interface(app: &Application, owner: &User) -> u64 {
    let page = app
        .post("/docs")
        .acting_as(owner)
        .header("Accept", "application/json")
        .json(json!({ "content_type": "interface", "title": "Checkout" }))
        .await;
    page.assert_status(201);
    let page: Value = page.json();
    assert_eq!(page["content_type"], "interface");
    page["id"].as_u64().unwrap()
}

#[laravel::test(app = app::testing::create)]
async fn an_interface_design_keeps_its_file_versions_and_picture(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Interface Org", None).await?;
    let id = new_interface(&app, &owner).await;
    let url = format!("/docs/{id}/interface");
    let open = |url: String| app.get(url).acting_as(&owner).header("Accept", "application/json");
    let save = |version: i32, file: Vec<u8>| {
        app.post(url.clone())
            .acting_as(&owner)
            .header("Accept", "application/json")
            .form(&[("version", version.to_string()), ("text", "Pay now".to_owned())])
            .attach("file", Attachment::from_data(file, "design.fig"))
    };

    let empty: Value = open(url.clone()).await.assert_status(200).json();
    assert_eq!(empty["version"], 0);
    assert!(empty["file_url"].is_null());

    save(0, b"not a design".to_vec()).await.assert_status(422);
    let first: Value = save(0, design_file("one")).await.assert_status(200).json();
    assert_eq!(first["version"], 1);
    let page = Page::find_or_fail(id).await?;
    assert_eq!(page.content_stripped.as_deref(), Some("Pay now"));

    // Work done on an older version never replaces a newer one.
    let stale: Value = save(0, design_file("lost")).await.assert_status(409).json();
    assert_eq!(stale["version"], 1);

    save(1, design_file("two")).await.assert_status(200);
    let current: Value = open(url.clone()).await.json();
    let file = open(current["file_url"].as_str().unwrap().to_owned()).await;
    file.assert_status(200);
    assert_eq!(file.text(), String::from_utf8_lossy(&design_file("two")));
    let picture = open(format!("{url}/thumbnail")).await;
    picture.assert_status(200);
    assert_eq!(picture.text(), String::from_utf8_lossy(PICTURE));

    // A quick second save keeps the first state, and a third one replaces the second.
    save(2, design_file("three")).await.assert_status(200);
    let listed: Value = open(format!("{url}/versions")).await.json();
    let states = |listed: &Value| -> Vec<i64> {
        let versions = listed["versions"].as_array().unwrap();
        versions
            .iter()
            .map(|state| state["version"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(states(&listed), [3, 1]);

    let first_id = listed["versions"][1]["id"].as_u64().unwrap();
    app.post(format!("{url}/versions/{first_id}/restore"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200);
    let current: Value = open(url.clone()).await.json();
    let file = open(current["file_url"].as_str().unwrap().to_owned()).await;
    assert_eq!(file.text(), String::from_utf8_lossy(&design_file("one")));

    // The restored design took the place of a state saved moments before, which stays in the list.
    assert_eq!(states(&open(format!("{url}/versions")).await.json()), [4, 3, 1]);

    // So does one that an imported file replaces, even after more work.
    save(4, design_file("drawn")).await.assert_status(200);
    app.post(url.clone())
        .acting_as(&owner)
        .header("Accept", "application/json")
        .form(&[("version", "5"), ("replaces", "true")])
        .attach("file", Attachment::from_data(design_file("imported"), "design.fig"))
        .await
        .assert_status(200);
    save(6, design_file("more")).await.assert_status(200);
    assert_eq!(states(&open(format!("{url}/versions")).await.json()), [7, 5, 3, 1]);

    let designs: Value = open("/designs".to_owned()).await.json();
    assert_eq!(designs["designs"][0]["kind"], "interface");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_people_who_can_see_the_page_open_its_interface(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Interface Org", None).await?;
    let id = new_interface(&app, &owner).await;
    let stranger = User::factory().create().await?;
    create_organization_with_defaults(&stranger, "Other Org", None).await?;
    for path in ["", "/thumbnail", "/versions"] {
        let status = app
            .get(format!("/docs/{id}/interface{path}"))
            .acting_as(&stranger)
            .header("Accept", "application/json")
            .await
            .status()
            .as_u16();
        assert!(matches!(status, 403 | 404), "{path} answered {status}");
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_new_design_is_made_for_print_or_for_screens(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Kinds Org", None).await?;
    let create = |body: Value| {
        app.post("/designs")
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(body)
    };

    let screens: Value = create(json!({ "title": "Checkout", "kind": "interface" }))
        .await
        .assert_status(201)
        .json();
    let page = Page::find_or_fail(screens["page_id"].as_u64().unwrap()).await?;
    assert_eq!(page.content_type, PageContentType::Interface);
    assert!(screens["url"].as_str().unwrap().contains("/designs/"));

    let poster: Value = create(json!({ "title": "Poster" })).await.assert_status(201).json();
    let page = Page::find_or_fail(poster["page_id"].as_u64().unwrap()).await?;
    assert_eq!(page.content_type, PageContentType::Design);

    create(json!({ "title": "Odd", "kind": "odd" }))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_public_link_opens_an_interface_design_but_nothing_else(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Shared Interface Org", None).await?;
    let id = new_interface(&app, &owner).await;
    let other = new_interface(&app, &owner).await;
    for page in [id, other] {
        app.post(format!("/docs/{page}/interface"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .form(&[("version", "0"), ("text", "Pay now")])
            .attach("file", Attachment::from_data(design_file("shared"), "design.fig"))
            .await
            .assert_status(200);
    }
    let share = |password: Option<&str>| {
        app.post(format!("/docs/{id}/public-links"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({ "password": password }))
    };
    let link: Value = share(None).await.assert_status(201).json();
    let token = link["link"]["token"].as_str().unwrap().to_owned();

    let shown: Value = app
        .get(format!("/public/docs/{token}"))
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    let file = shown["interface"]["file_url"].as_str().unwrap().to_owned();
    assert!(!shown["interface"]["fonts"].as_array().unwrap().is_empty());
    let answer = app.get(file).await;
    answer.assert_status(200);
    answer.assert_header("x-content-type-options", "nosniff");

    app.get(format!("/public/docs/{token}/interface/{other}/file"))
        .await
        .assert_status(404);
    app.get(format!("/public/docs/{token}/interface/{id}/fonts/999999"))
        .await
        .assert_status(404);

    let locked: Value = share(Some("open sesame")).await.assert_status(201).json();
    let locked = locked["link"]["token"].as_str().unwrap();
    app.get(format!("/public/docs/{locked}/interface/{id}/file"))
        .header("Accept", "application/json")
        .await
        .assert_status(401);

    app.delete(format!("/docs/{id}/public-links/{}", link["link"]["id"]))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200);
    app.get(format!("/public/docs/{token}/interface/{id}/file"))
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn people_who_edit_an_interface_design_together_hear_one_another(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Room Org", None).await?;
    let stranger = User::factory().create().await?;
    let id = new_interface(&app, &owner).await;
    let room_url = format!("/docs/{id}/interface/room");
    let join = |user: &User, sender: &str, fresh: bool| {
        app.post(room_url.clone())
            .acting_as(user)
            .header("Accept", "application/json")
            .json(json!({ "sender": sender, "edits": true, "fresh": fresh }))
    };
    let send = |user: &User, room: &str, sender: &str, messages: Value| {
        app.post(format!("{room_url}/messages"))
            .acting_as(user)
            .header("Accept", "application/json")
            .json(json!({ "room": room, "sender": sender, "messages": messages }))
    };
    let read = |room: &str, reader: &str, after: &Value| {
        app.get(format!("{room_url}/messages?room={room}&reader={reader}&after={after}"))
            .acting_as(&owner)
            .header("Accept", "application/json")
    };

    let refused = join(&stranger, "x", false).await.status().as_u16();
    assert!(matches!(refused, 403 | 404), "a stranger got {refused}");

    let first: Value = join(&owner, "one", false).await.assert_status(200).json();
    let room = first["room"].as_str().unwrap().to_owned();
    assert_eq!(first["editors"], json!([]));
    let second: Value = join(&owner, "two", false).await.assert_status(200).json();
    assert_eq!(second["room"], json!(room));
    assert_eq!(second["editors"], json!(["one"]));

    let said = json!([
        { "kind": "yjs-update", "body": "AAA=" },
        { "kind": "sync-reply", "body": "BBB=", "to": "three" },
    ]);
    send(&owner, &room, "two", said).await.assert_status(200);
    send(&owner, &room, "two", json!([{ "kind": "replaced" }]))
        .await
        .assert_status(422);
    let heard: Value = read(&room, "one", &first["after"]).await.assert_status(200).json();
    let kinds: Vec<&str> = heard["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["join", "yjs-update"]);
    let own: Value = read(&room, "two", &second["after"]).await.assert_status(200).json();
    assert_eq!(own["messages"], json!([]));
    let behind: Value = read(&room, "one", &json!(0)).await.assert_status(200).json();
    assert_eq!(behind["is_behind"], true);

    // Replacing the design moves everyone to a new room, and says so in the old one.
    let next: Value = join(&owner, "two", true).await.assert_status(200).json();
    assert_ne!(next["room"], json!(room));
    let heard: Value = read(&room, "one", &first["after"]).await.assert_status(200).json();
    assert_eq!(
        heard["messages"].as_array().unwrap().last().unwrap()["kind"],
        "replaced"
    );

    send(
        &owner,
        next["room"].as_str().unwrap(),
        "two",
        json!([{ "kind": "leave" }]),
    )
    .await
    .assert_status(200);
    let alone: Value = join(&owner, "one", false).await.assert_status(200).json();
    assert_eq!(alone["editors"], json!([]));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_design_that_publishes_a_library_is_listed_as_one(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Library Org", None).await?;
    let id = new_interface(&app, &owner).await;
    let listed = || async {
        let list: Value = app
            .get("/designs")
            .acting_as(&owner)
            .header("Accept", "application/json")
            .await
            .assert_status(200)
            .json();
        let designs = list["designs"].as_array().unwrap();
        let own = designs.iter().find(|design| design["id"] == json!(id)).unwrap();
        own["library_revision"].clone()
    };
    for (version, library, expected) in [("0", None, Value::Null), ("1", Some("rev-1"), json!("rev-1"))] {
        let mut fields = vec![("version", version), ("text", "")];
        fields.extend(library.map(|revision| ("library", revision)));
        app.post(format!("/docs/{id}/interface"))
            .acting_as(&owner)
            .header("Accept", "application/json")
            .form(&fields)
            .attach("file", Attachment::from_data(design_file(version), "design.fig"))
            .await
            .assert_status(200);
        assert_eq!(listed().await, expected);
    }
    Ok(())
}
