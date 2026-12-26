use laravel::db;
use laravel::http::{Response, StatusCode};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{Page, PageContentType, PagePolicy, PageSpreadsheet, User};
use crate::services::{docs, docs_spreadsheets};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSpreadsheetInput {
    pub workbook_json: Value,
    /// The version the edits were made on; 0 for a page that was never saved.
    pub version: i32,
}

fn ensure_spreadsheet(page: &Page) -> laravel::Result<()> {
    if page.content_type != PageContentType::Spreadsheet {
        invalid!(spreadsheet => "This page is not a spreadsheet.");
    }
    Ok(())
}

fn page_state(page: &Page) -> Value {
    json!({
        "approval_status": page.approval_status,
        "edited_after_approval": page.edited_after_approval,
        "updated_at": page.updated_at,
    })
}

pub async fn show(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    user.authorize(PagePolicy::view, &page).await?;
    ensure_spreadsheet(&page)?;
    let found = docs_spreadsheets::of_page(&page).await?;
    Ok(Json(json!({
        "version": found.as_ref().map_or(0, |sheet| sheet.version),
        "workbook_json": found.map(|sheet| sheet.workbook),
    })))
}

/// Replaces the workbook, unless someone saved another version in the meantime.
pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<UpdateSpreadsheetInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    ensure_spreadsheet(&page)?;
    if !input.workbook_json["sheets"].is_object() || !input.workbook_json["sheetOrder"].is_array() {
        invalid!(workbook_json => "A spreadsheet must have sheets.");
    }

    let text = docs_spreadsheets::text(&input.workbook_json);
    let saved = db::transaction(async |_| {
        // The page is locked, not the workbook, as there is none before the first save.
        let mut page = Page::query()
            .filter(Page::id.eq(page.id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let found = docs_spreadsheets::of_page(&page).await?;
        let current = found.as_ref().map_or(0, |sheet| sheet.version);
        if current != input.version {
            return Ok(Err(current));
        }
        let version = current + 1;
        let workbook = input.workbook_json.clone();
        match found {
            Some(mut sheet) => {
                update!(sheet {
                    workbook,
                    version,
                    updated_by_id: Some(user.id)
                })
                .await?;
            }
            None => {
                create!(PageSpreadsheet {
                    organization_id: page.organization_id,
                    page_id: page.id,
                    workbook,
                    version,
                    updated_by_id: Some(user.id),
                })
                .await?;
            }
        }
        update!(page {
            content_stripped: Some(text.as_str()),
            updated_by_id: Some(user.id),
        })
        .await?;
        Ok(Ok((page, version)))
    })
    .await?;

    match saved {
        Ok((mut page, version)) => {
            docs::on_page_content_or_title_changed(&mut page, user.id).await?;
            Ok(Json(json!({ "version": version, "page": page_state(&page) })).into_response())
        }
        Err(version) => Ok((
            StatusCode::CONFLICT,
            Json(json!({
                "version": version,
                "message": "Someone else changed this spreadsheet. Open the newer version before you go on.",
            })),
        )
            .into_response()),
    }
}
