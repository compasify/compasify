use laravel::http::{Created, NoContent};
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::models::{PersonalApiToken, User};

#[laravel::input]
#[validate(authenticated)]
pub struct CreateApiTokenInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[validate(min_value(1), max_value(3650))]
    pub expires_in_days: Option<i64>,
}

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let tokens = PersonalApiToken::query()
        .filter(PersonalApiToken::user_id.eq(user.id))
        .order_by(PersonalApiToken::created_at.desc())
        .get()
        .await?;

    if request.wants_json() {
        return Ok(Json(json!({ "tokens": tokens })).into_response());
    }

    Ok(Redirect::to("/profile").into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: laravel::validation::ValidRequest<CreateApiTokenInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    let plaintext = format!("jc_{}", laravel::str::random(40));
    let prefix: String = plaintext.chars().take(12).collect();
    let hash = hex::encode(Sha256::digest(plaintext.as_bytes()));
    let expires_at = form
        .expires_in_days
        .map(|days| laravel::now().plus(days.days()).timestamp());
    let scopes = if form.scopes.is_empty() {
        vec!["read".to_owned(), "write".to_owned()]
    } else {
        form.scopes
    };

    let token = create!(PersonalApiToken {
        user_id: user.id,
        name: form.name.trim(),
        token_prefix: prefix,
        token_hash: hash,
        scopes: laravel::db::Json(scopes),
        expires_at,
    })
    .await?;

    if request.wants_json() {
        return Ok(Created(json!({
            "plaintext_token": plaintext,
            "token": token,
        }))
        .into_response());
    }

    inertia::flash("new_api_token", plaintext)?;
    inertia::flash("toast", "API token created.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(token_id): Params<u64>,
    request: Request,
) -> laravel::Result<Response> {
    let token = PersonalApiToken::find_or_fail(token_id).await?;
    laravel::abort_unless(token.user_id == user.id, 404)?;

    token.delete().await?;

    if request.wants_json() {
        return Ok(NoContent.into_response());
    }

    inertia::flash("toast", "API token revoked.")?;
    Ok(Redirect::back().into_response())
}
