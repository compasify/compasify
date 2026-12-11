use laravel::db;
use laravel::http::{Created, Response};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::pages::{versions_for, wants_json};
use crate::models::{Page, PagePolicy, PageVersion, PageVersionReason, User};
use crate::services::docs;

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "versions": versions_for(&page).await? })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    let page_id = page.id;
    let mut version = db::transaction(async |_| {
        let current = Page::find_or_fail(page_id).await?;
        docs::snapshot(&current, user.id, PageVersionReason::Manual).await
    })
    .await?;
    version.load(PageVersion::author).await?;

    if wants_json(&request) {
        return Ok(
            Created(json!({ "version": crate::http::handlers::pages::version_summary(&version) })).into_response(),
        );
    }
    Ok(Redirect::back().into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_version: PageVersion,
) -> laravel::Result<Response> {
    if page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    page_version.load(PageVersion::author).await?;

    let mut payload = crate::http::handlers::pages::version_summary(&page_version);
    payload["content_json"] = page_version.content_json.clone();
    payload["content_html"] = json!(page_version.content_html);
    Ok(Json(payload).into_response())
}

pub async fn restore(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_version: PageVersion,
    request: Request,
) -> laravel::Result<Response> {
    if page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let restored = docs::restore_version(&page, &page_version, &user).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "id": restored.id,
            "title": restored.title,
            "content_version": restored.content_version,
            "content_json": restored.content_json,
            "updated_at": restored.updated_at,
            "restored_from": page_version.version_number,
        }))
        .into_response());
    }
    let project_id = restored.project_id().await?;
    Ok(Redirect::to(restored.url_for(project_id)).into_response())
}
