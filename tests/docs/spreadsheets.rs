use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Page, User};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn workbook(text: &str) -> Value {
    json!({
        "id": "book",
        "sheetOrder": ["one"],
        "sheets": { "one": { "id": "one", "name": " Budget ", "cellData": {
            "0": { "0": { "v": text }, "1": { "v": 3, "f": "=1+2" } }
        } } }
    })
}

async fn new_spreadsheet(app: &Application, owner: &User) -> u64 {
    let page = app
        .post("/docs")
        .acting_as(owner)
        .header("Accept", "application/json")
        .json(json!({ "content_type": "spreadsheet" }))
        .await;
    page.assert_status(201);
    let page: Value = page.json();
    assert_eq!(page["content_type"], "spreadsheet");
    assert_eq!(page["title"], "Untitled spreadsheet");
    page["id"].as_u64().unwrap()
}

#[laravel::test(app = app::testing::create)]
async fn a_spreadsheet_is_saved_searched_and_copied(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Sheet Org", None).await?;
    let id = new_spreadsheet(&app, &owner).await;
    let url = format!("/docs/{id}/spreadsheet");
    let open = |url: String| app.get(url).acting_as(&owner).header("Accept", "application/json");
    let save = |version: i32, workbook: Value| {
        app.patch(url.clone())
            .acting_as(&owner)
            .header("Accept", "application/json")
            .json(json!({ "version": version, "workbook_json": workbook }))
    };

    let empty: Value = open(url.clone()).await.assert_status(200).json();
    assert_eq!(empty["version"], 0);
    assert!(empty["workbook_json"].is_null());

    let saved: Value = save(0, workbook("Rent")).await.assert_status(200).json();
    assert_eq!(saved["version"], 1);
    let stored: Value = open(url.clone()).await.json();
    assert_eq!(stored["workbook_json"], workbook("Rent"));
    let page = Page::find_or_fail(id).await?;
    assert!(page.content_stripped.as_deref().unwrap_or_default().contains("Rent 3"));

    // Edits made on an older version never replace a newer one.
    let stale: Value = save(0, workbook("Lost")).await.assert_status(409).json();
    assert_eq!(stale["version"], 1);
    assert_eq!(open(url.clone()).await.json()["workbook_json"], workbook("Rent"));
    save(1, json!({ "cells": [] })).await.assert_status(422);

    let copy: Value = app
        .post(format!("/docs/{id}/duplicate"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .json();
    let copy_id = copy["id"]
        .as_u64()
        .or_else(|| copy["page"]["id"].as_u64())
        .expect("copied page");
    save(1, workbook("Changed")).await.assert_status(200);
    let copied: Value = open(format!("/docs/{copy_id}/spreadsheet"))
        .await
        .assert_status(200)
        .json();
    assert_eq!(copied["workbook_json"], workbook("Rent"));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn only_people_who_can_see_the_page_open_its_spreadsheet(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Sheet Org", None).await?;
    let id = new_spreadsheet(&app, &owner).await;
    let stranger = User::factory().create().await?;
    create_organization_with_defaults(&stranger, "Other Org", None).await?;
    let status = app
        .get(format!("/docs/{id}/spreadsheet"))
        .acting_as(&stranger)
        .header("Accept", "application/json")
        .await
        .status();
    assert!(status == 403 || status == 404, "{status}");
    Ok(())
}
