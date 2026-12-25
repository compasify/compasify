use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::models::{PersonalApiToken, User};

/// Locks the key: requests that use it are refused until its owner unlocks it.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(token_id): Params<u64>,
    request: Request,
) -> laravel::Result<Response> {
    set_disabled_at(&user, token_id, Some(laravel::now().timestamp()), &request).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(token_id): Params<u64>,
    request: Request,
) -> laravel::Result<Response> {
    set_disabled_at(&user, token_id, None, &request).await
}

async fn set_disabled_at(
    user: &User,
    token_id: u64,
    disabled_at: Option<Timestamp>,
    request: &Request,
) -> laravel::Result<Response> {
    let mut token = PersonalApiToken::find_or_fail(token_id).await?;
    laravel::abort_unless(token.user_id == user.id, 404)?;

    update!(token { disabled_at }).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(token).into_response());
    }

    let message = if disabled_at.is_some() {
        "API token locked."
    } else {
        "API token unlocked."
    };
    inertia::flash("toast", message)?;
    Ok(Redirect::back().into_response())
}
