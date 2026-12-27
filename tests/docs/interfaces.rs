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
