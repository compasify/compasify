use laravel::http::Response;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Page, PagePolicy, User};
use crate::services::docs_freshness;

pub async fn show(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    Ok(Json(json!({
        "signals": docs_freshness::signals(&user, &page).await?,
        "canReview": user.can(PagePolicy::update, &page).await?,
    }))
    .into_response()
    .with_header("cache-control", "private, no-store"))
}

/// Confirms the page is still accurate.
pub async fn store(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    docs_freshness::confirm(&user, &page).await?;

    Ok(Json(json!({ "signals": [] })).into_response())
}
