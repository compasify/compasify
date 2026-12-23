use laravel::http::{Created, Response};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, Validate};
use serde::Deserialize;
use serde_json::json;

use crate::http::handlers::pages::wants_json;
use crate::models::{Page, PageSpace, User};
use crate::services::docs::{self, DuplicatePageOptions};
use crate::services::{docs_publishing, docs_spaces};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::input]
#[validate(authenticated)]
pub struct BulkArchivePagesInput {
    pub page_ids: Vec<u64>,
    pub archived: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BulkMovePagesInput {
    pub page_ids: Vec<u64>,
    pub space_id: Option<u64>,
    #[validate(max_length(32))]
    pub space_key: Option<String>,
    #[validate(max_length(16))]
    pub scope: Option<String>,
    pub project_id: Option<u64>,
    pub parent_id: Option<u64>,
    /// See `MovePageInput::confirm_public_links`.
    #[serde(default)]
    pub confirm_public_links: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BulkDeletePagesInput {
    pub page_ids: Vec<u64>,
}

#[derive(Default, Deserialize, Validate)]
pub struct DuplicatePageInput {
    pub include_subpages: Option<bool>,
    pub parent_id: Option<u64>,
    pub title: Option<String>,
}

pub async fn bulk_archive(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<BulkArchivePagesInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    let ids = docs::bulk_archive(&user, org.id, &form.page_ids, form.archived).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "ok": true,
            "archived": form.archived,
            "page_ids": ids,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn bulk_move(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<BulkMovePagesInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    let target_space_id = if let Some(sid) = form.space_id {
        let space = PageSpace::find(sid).await?.or_abort(404)?;
        if space.organization_id != org.id || space.is_archived() {
            return Err(laravel::abort(404));
        }
        Some(space.id)
    } else if let Some(ref key) = form.space_key {
        let space = docs_spaces::resolve_space(org.id, key).await?.or_abort(404)?;
        if space.is_archived() {
            return Err(laravel::abort(404));
        }
        Some(space.id)
    } else {
        None
    };

    let moved = docs::bulk_move_to_space(
        &user,
        org.id,
        &form.page_ids,
        target_space_id,
        form.scope.as_deref(),
        form.project_id,
        form.parent_id,
        form.confirm_public_links,
    )
    .await;
    let ids = match moved {
        Ok(ids) => ids,
        Err(error) => return docs_publishing::move_confirmation_response(error),
    };

    if wants_json(&request) {
        return Ok(Json(json!({
            "ok": true,
            "page_ids": ids,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn bulk_delete(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<BulkDeletePagesInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    let ids = docs::bulk_delete(&user, org.id, &form.page_ids).await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "ok": true,
            "page_ids": ids,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn duplicate(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let body = request.json::<DuplicatePageInput>().unwrap_or_default();
    let duplicated = docs::duplicate_page(
        &user,
        &page,
        DuplicatePageOptions {
            include_subpages: body.include_subpages.unwrap_or(false),
            parent_id: body.parent_id,
            title: body.title,
        },
    )
    .await?;

    let project = duplicated.project().await?;
    if wants_json(&request) {
        return Ok(Created(docs::page_dto(&duplicated, &user, project.as_ref()).await?).into_response());
    }
    Ok(Redirect::to(duplicated.url_for(project.as_ref().map(|p| p.id))).into_response())
}
