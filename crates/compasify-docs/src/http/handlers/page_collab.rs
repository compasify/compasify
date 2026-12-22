use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use laravel::broadcast;
use laravel::http::{Request, Response};
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::{Value, json};

use crate::events::PageAwarenessBroadcast;
use crate::models::{Page, PagePolicy, User};
use crate::services::docs;
use crate::services::docs_collab::{self, CollabError, SuggestionDecision};

const MAX_AWARENESS_BYTES: usize = 4096;

#[laravel::input]
#[validate(authenticated)]
pub struct ApplyCrdtDeltaInput {
    #[validate(required, max_length(1_048_576))]
    pub update_b64: String,
    #[validate(max_length(120))]
    pub client_id: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AwarenessInput {
    #[validate(required, max_length(8192))]
    pub awareness_b64: String,
}

#[derive(serde::Deserialize)]
pub struct ProposeSuggestionInput {
    pub expected_version: Option<i32>,
    pub proposed_content_json: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DecideSuggestionInput {
    #[validate(required, max_length(64))]
    pub suggestion_id: String,
    #[validate(required, max_length(16))]
    pub decision: String,
}

pub fn collab_error_response(err: CollabError) -> Response {
    match err {
        CollabError::NotFound => (StatusCode::NOT_FOUND, Json(json!({ "message": "Not found." }))).into_response(),
        CollabError::Forbidden(message) => (StatusCode::FORBIDDEN, Json(json!({ "message": message }))).into_response(),
        CollabError::ChangeRequestRequired => (
            StatusCode::CONFLICT,
            Json(json!({
                "change_request_required": true,
                "message": "Direct edits are disabled; use a Change Request.",
            })),
        )
            .into_response(),
        CollabError::Conflict(payload) => (StatusCode::CONFLICT, Json(payload)).into_response(),
        CollabError::StaleHistory => (
            StatusCode::CONFLICT,
            Json(json!({
                "resync_required": true,
                "message": "The page was replaced. Reload its latest state and merge again.",
            })),
        )
            .into_response(),
        CollabError::InvalidDelta(message) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message }))).into_response()
        }
        CollabError::PayloadTooLarge(message) => {
            (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "message": message }))).into_response()
        }
    }
}

pub async fn state(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let payload = docs_collab::get_collab_state_for_viewer(&page, &user).await?;
    Ok(Json(payload).into_response())
}

pub async fn apply_delta(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<ApplyCrdtDeltaInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    let _ = &input.client_id;
    let prev_doc = page.content_json.clone();
    let prev_title = page.title.clone();

    match docs_collab::apply_page_delta(&page, &user, &input.update_b64).await? {
        Ok(outcome) => {
            if let Some(updated_page) = Page::find(page.id).await?
                && (updated_page.content_json != prev_doc || updated_page.title != prev_title)
            {
                docs::dispatch_page_updated_event(&updated_page, user.id, vec!["content".to_owned()]).await;
            }
            Ok(Json(outcome).into_response())
        }
        Err(err) => Ok(collab_error_response(err)),
    }
}

pub async fn awareness(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<AwarenessInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let decoded = match BASE64.decode(input.awareness_b64.trim()) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        _ => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": "awareness_b64 must be non-empty base64." })),
            )
                .into_response());
        }
    };
    if decoded.len() > MAX_AWARENESS_BYTES {
        return Ok((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "message": "Awareness payload exceeds 4096 bytes." })),
        )
            .into_response());
    }

    let _ = broadcast::event(PageAwarenessBroadcast {
        page_id: page.id,
        actor_id: user.id,
        awareness_b64: input.awareness_b64.trim().to_owned(),
    })
    .to_others()
    .await;

    Ok(Json(json!({ "ok": true })).into_response())
}

pub async fn propose_suggestion(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let raw_body = match request.content().filter(|bytes| !bytes.is_empty()) {
        Some(bytes) => bytes,
        None => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": "Invalid suggestion payload." })),
            )
                .into_response());
        }
    };
    let input = match serde_json::from_slice::<ProposeSuggestionInput>(raw_body) {
        Ok(payload) => payload,
        Err(_) => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": "Invalid suggestion payload." })),
            )
                .into_response());
        }
    };
    let Some(expected_version) = input.expected_version.filter(|v| *v >= 0) else {
        invalid!(expected_version => "expected_version must be a non-negative integer.");
    };

    match docs_collab::propose_suggestion(&page, &user, expected_version, &input.proposed_content_json).await? {
        Ok(outcome) => Ok(Json(outcome).into_response()),
        Err(err) => Ok(collab_error_response(err)),
    }
}

pub async fn decide_suggestion(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<DecideSuggestionInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;

    let Some(decision) = SuggestionDecision::parse(&input.decision) else {
        invalid!(decision => "Decision must be 'accept' or 'reject'.");
    };

    match docs_collab::decide_suggestion(&page, &user, &input.suggestion_id, decision).await? {
        Ok(outcome) => Ok(Json(outcome).into_response()),
        Err(err) => Ok(collab_error_response(err)),
    }
}
