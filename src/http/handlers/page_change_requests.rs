use laravel::http::{Created, Response};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest};
use serde_json::{Value, json};

use crate::http::handlers::page_collab::collab_error_response;
use crate::http::handlers::pages::wants_json;
use crate::models::{Page, PageChangeRequest, User};
use crate::services::docs_change_requests::{self, MergeOutcome};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChangeRequestInput {
    #[validate(required, max_length(240))]
    pub title: String,
    #[validate(max_length(5000))]
    pub description: Option<String>,
    #[validate(max_length(500))]
    pub draft_title: Option<String>,
    pub draft_content_json: Option<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateChangeRequestInput {
    #[validate(max_length(240))]
    pub title: Sometimes<String>,
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub draft_title: Sometimes<String>,
    pub draft_content_json: Sometimes<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChangeRequestCommentInput {
    #[validate(required, max_length(5000))]
    pub body: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangeRequestDeltaInput {
    #[validate(required)]
    pub update_b64: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct MergeChangeRequestInput {
    pub force_overwrite: Option<bool>,
    pub rebase: Option<bool>,
}

fn sometimes_opt<T>(val: Sometimes<T>) -> Option<T> {
    match val {
        Sometimes::Present(v) => Some(v),
        Sometimes::Missing => None,
    }
}

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let items = docs_change_requests::list_for_page(&user, &page).await?;
    Ok(Json(json!({ "change_requests": items })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StoreChangeRequestInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    let cr = docs_change_requests::create_change_request(
        &user,
        &page,
        form.title,
        form.description,
        form.draft_title,
        form.draft_content_json,
        Some(&request),
    )
    .await?;

    let detail = docs_change_requests::get_detail(&user, &page, &cr).await?;
    if wants_json(&request) {
        return Ok(Created(json!({ "change_request": detail })).into_response());
    }
    Ok(Created(json!({ "change_request": detail })).into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_change_request: PageChangeRequest,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let detail = docs_change_requests::get_detail(&user, &page, &page_change_request).await?;
    Ok(Json(json!({ "change_request": detail })).into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_change_request: PageChangeRequest,
    input: ValidRequest<UpdateChangeRequestInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let (form, _request) = input.into_parts();
    let updated = docs_change_requests::update_change_request(
        &user,
        &page,
        &mut page_change_request,
        sometimes_opt(form.title),
        sometimes_opt(form.description),
        sometimes_opt(form.draft_title),
        sometimes_opt(form.draft_content_json),
    )
    .await?;

    let detail = docs_change_requests::get_detail(&user, &page, &updated).await?;
    Ok(Json(json!({ "change_request": detail })).into_response())
}

pub async fn collab_state(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_change_request: PageChangeRequest,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let state = docs_change_requests::get_collab_state(&user, &page, &page_change_request).await?;
    Ok(Json(state).into_response())
}

pub async fn collab_delta(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_change_request: PageChangeRequest,
    Valid(input): Valid<ChangeRequestDeltaInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    match docs_change_requests::apply_collab_delta(&user, &page, &page_change_request, &input.update_b64).await? {
        Ok(outcome) => Ok(Json(outcome).into_response()),
        Err(err) => Ok(collab_error_response(err)),
    }
}

pub async fn store_comment(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_change_request: PageChangeRequest,
    Valid(input): Valid<StoreChangeRequestCommentInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let comment = docs_change_requests::add_comment(&user, &page, &page_change_request, input.body).await?;
    Ok(Created(json!({ "comment": docs_change_requests::comment_dto(&comment) })).into_response())
}

pub async fn approve(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_change_request: PageChangeRequest,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let approved =
        docs_change_requests::approve_change_request(&user, &page, &mut page_change_request, Some(&request)).await?;
    let detail = docs_change_requests::get_detail(&user, &page, &approved).await?;
    Ok(Json(json!({ "change_request": detail })).into_response())
}

pub async fn merge(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_change_request: PageChangeRequest,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let force_overwrite = if request.content().is_some_and(|b| !b.trim_ascii().is_empty()) {
        let form: MergeChangeRequestInput = request.validate().await?;
        form.force_overwrite.unwrap_or(false) || form.rebase.unwrap_or(false)
    } else {
        false
    };

    match docs_change_requests::merge_change_request(
        &user,
        &page,
        &page_change_request,
        force_overwrite,
        Some(&request),
    )
    .await?
    {
        MergeOutcome::StaleBase(conflict) => Ok((StatusCode::CONFLICT, Json(conflict)).into_response()),
        MergeOutcome::Merged {
            change_request,
            page: updated_page,
            version,
        } => {
            let detail = docs_change_requests::get_detail(&user, &updated_page, &change_request).await?;
            Ok(Json(json!({
                "change_request": detail,
                "page": {
                    "id": updated_page.id,
                    "title": updated_page.title,
                    "content_version": updated_page.content_version,
                    "content_json": updated_page.content_json,
                    "updated_at": updated_page.updated_at,
                },
                "merged_version_id": version.id,
                "merged_version_number": version.version_number,
            }))
            .into_response())
        }
    }
}

pub async fn close(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_change_request: PageChangeRequest,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    let closed =
        docs_change_requests::close_change_request(&user, &page, &mut page_change_request, Some(&request)).await?;
    let detail = docs_change_requests::get_detail(&user, &page, &closed).await?;
    Ok(Json(json!({ "change_request": detail })).into_response())
}
