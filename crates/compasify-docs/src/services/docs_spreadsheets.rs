//! Workbooks of spreadsheet pages: how they are kept and copied.

pub use compasify_sheets::{sheets, text};
use laravel::model::create;

use crate::models::{Page, PageSpreadsheet};

pub async fn of_page(page: &Page) -> laravel::Result<Option<PageSpreadsheet>> {
    PageSpreadsheet::query()
        .filter(PageSpreadsheet::page_id.eq(page.id))
        .first()
        .await
}

/// Gives `target` its own copy of the workbook of `source`, and returns the text of it.
pub async fn copy(source: &Page, target: &Page) -> laravel::Result<Option<String>> {
    let Some(found) = of_page(source).await? else {
        return Ok(None);
    };
    let text = text(&found.workbook);
    create!(PageSpreadsheet {
        organization_id: target.organization_id,
        page_id: target.id,
        workbook: found.workbook,
        version: 1,
        updated_by_id: Some(target.owned_by_id),
    })
    .await?;
    Ok(Some(text))
}
