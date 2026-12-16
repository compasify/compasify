use laravel::auth::Access;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::{Validate, invalid};
use serde::Deserialize;
use serde_json::json;

use crate::http::handlers::pages::{wants_json, watchers_for};
use crate::models::{OrganizationMember, Page, PageMute, PagePolicy, PageWatcher, User};

#[derive(Default, Deserialize, Validate)]
pub struct PageWatcherStoreInput {
    pub user_id: Option<u64>,
    pub include_subpages: Option<bool>,
}

#[derive(Default, Deserialize, Validate)]
pub struct PageWatcherDestroyBody {
    pub user_id: Option<u64>,
}

#[laravel::query]
pub struct PageWatcherDestroyQuery {
    pub user_id: Option<u64>,
}

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    if PagePolicy::membership(&user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest())
    {
        return Err(laravel::abort_with(403, "External guests cannot view page watchers."));
    }
    Ok(Json(json!({
        "watchers": watchers_for(&page).await?,
        "watching": PageWatcher::is_watching(page.id, user.id).await?,
        "muted": PageMute::is_muted(user.id, page.id).await?,
    }))
    .into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    if PagePolicy::membership(&user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest())
    {
        return Err(laravel::abort_with(403, "External guests cannot manage page watchers."));
    }
    let body = request.json::<PageWatcherStoreInput>().unwrap_or_default();
    let target_id = body.user_id.unwrap_or(user.id);
    let include_subpages = body.include_subpages.unwrap_or(false);

    if target_id == user.id {
        user.authorize(PagePolicy::view, &page).await?;
    } else {
        user.authorize(PagePolicy::manage_access, &page).await?;
        let in_org = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(page.organization_id)
                    & OrganizationMember::user_id.eq(target_id),
            )
            .exists()
            .await?;
        if !in_org {
            invalid!(user_id => "Watcher must be a member of this organization.");
        }
        let Some(target_user) = User::find(target_id).await? else {
            invalid!(user_id => "The selected user does not exist.");
        };
        if PagePolicy::view(&target_user, &page).await? != Access::allow() {
            invalid!(user_id => "The selected user does not have permission to view this page.");
        }
    }

    PageWatcher::watch(page.organization_id, page.id, target_id, include_subpages).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "watching": true,
            "include_subpages": include_subpages,
            "watchers": watchers_for(&page).await?,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<PageWatcherDestroyQuery>,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    if PagePolicy::membership(&user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest())
    {
        return Err(laravel::abort_with(403, "External guests cannot manage page watchers."));
    }
    let body_uid = request.json::<PageWatcherDestroyBody>().ok().and_then(|v| v.user_id);
    let target_id = body_uid.or(query.user_id).unwrap_or(user.id);

    if target_id == user.id {
        user.authorize(PagePolicy::view, &page).await?;
    } else {
        user.authorize(PagePolicy::manage_access, &page).await?;
    }

    PageWatcher::unwatch(page.id, target_id).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "watching": false,
            "watchers": watchers_for(&page).await?,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn mute(Authenticated(user): Authenticated<User>, page: Page, request: Request) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    PageMute::mute(page.organization_id, page.id, user.id).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "muted": true,
            "page_id": page.id,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn unmute(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    PageMute::unmute(page.id, user.id).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "muted": false,
            "page_id": page.id,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}
