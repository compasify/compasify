use laravel::http::{Created, Response};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, Validate};
use serde::Deserialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::handlers::pages::wants_json;
use crate::models::{Page, User};
use crate::services::docs::{self, DuplicatePageOptions};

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
    #[validate(max_length(16))]
    pub scope: Option<String>,
    pub project_id: Option<u64>,
    pub parent_id: Option<u64>,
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
    let ids = docs::bulk_move(
        &user,
        org.id,
        &form.page_ids,
        form.scope.as_deref(),
        form.project_id,
        form.parent_id,
    )
    .await?;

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
