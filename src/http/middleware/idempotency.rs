use laravel::auth::Auth;
use laravel::axum::body::{Body, to_bytes};
use laravel::config::Section;
use laravel::http::{HeaderValue, Method, Next, header, middleware};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::config::services::ApiSafetyConfig;
use crate::models::{ApiIdempotencyKey, User};

const MAX_REPLAY_BODY_BYTES: usize = 2 * 1024 * 1024;
const STATE_IN_PROGRESS: &str = "in_progress";
const STATE_COMPLETED: &str = "completed";

fn compute_request_hash(method: &str, path: &str, query: &str, body: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(method.as_bytes());
    hasher.update(b"\n");
    hasher.update(path.as_bytes());
    hasher.update(b"\n");
    hasher.update(query.as_bytes());
    hasher.update(b"\n");
    hasher.update(body);
    hex::encode(hasher.finalize())
}

fn validate_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return None;
    }
    if trimmed.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn replay_response(record: &ApiIdempotencyKey, key: &str) -> Response {
    let status = record
        .status_code
        .and_then(|code| u16::try_from(code).ok())
        .and_then(|code| StatusCode::from_u16(code).ok())
        .unwrap_or(StatusCode::OK);
    let content_type = record.response_content_type.as_deref().unwrap_or("application/json");
    let body = record.response_body.clone().unwrap_or_default();

    Response::new(body)
        .with_status(status)
        .with_header(header::CONTENT_TYPE, content_type)
        .with_header("idempotency-key", key)
        .with_header("idempotency-replayed", "true")
}

#[middleware]
pub async fn enforce_idempotency(
    auth: Auth<User>,
    config: Section<ApiSafetyConfig>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if !matches!(*request.method(), Method::POST | Method::PATCH | Method::PUT) {
        return Ok(next.run(request).await);
    }

    let Some(raw_key) = request.header("idempotency-key").map(str::to_owned) else {
        return Ok(next.run(request).await);
    };

    let Some(key) = validate_key(&raw_key) else {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "Invalid Idempotency-Key header (must be 1-128 printable characters)." })),
        )
            .into_response());
    };

    if request
        .header(header::CONTENT_TYPE)
        .is_some_and(|ct| ct.trim().to_ascii_lowercase().starts_with("multipart/form-data"))
    {
        return Ok((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(json!({ "message": "Use JSON or URL-encoded form data with an Idempotency-Key." })),
        )
            .into_response());
    }

    request.load_input().await?;

    let Some(raw_body) = request.content().map(|s| s.as_ref().to_vec()) else {
        return Ok((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(json!({ "message": "Use JSON or URL-encoded form data with an Idempotency-Key." })),
        )
            .into_response());
    };

    let method = request.method().as_str().to_owned();
    let path = request.path().to_owned();
    let query = request
        .full_url()
        .split_once('?')
        .map(|(_, q)| q.to_owned())
        .unwrap_or_default();
    let request_hash = compute_request_hash(&method, &path, &query, &raw_body);

    let actor_scope = if let Some(token) = request.bearer_token() {
        let digest = hex::encode(Sha256::digest(token.as_bytes()));
        format!("token:{}", &digest[..32])
    } else if let Some(user) = auth.user().await? {
        format!("user:{}", user.id)
    } else {
        format!("ip:{}", request.ip())
    };

    let existing = ApiIdempotencyKey::first_where(
        ApiIdempotencyKey::actor_scope.eq(&actor_scope)
            & ApiIdempotencyKey::idempotency_key.eq(&key)
            & ApiIdempotencyKey::method.eq(&method)
            & ApiIdempotencyKey::path.eq(&path),
    )
    .await?;

    if let Some(record) = existing {
        if record.expires_at.is_past() {
            record.delete().await?;
        } else if record.request_hash != request_hash {
            return Ok((
                StatusCode::CONFLICT,
                Json(json!({
                    "message": "Idempotency-Key was already used with a different request payload."
                })),
            )
                .into_response());
        } else if record.state == STATE_COMPLETED {
            return Ok(replay_response(&record, &key));
        } else {
            return Ok((
                StatusCode::CONFLICT,
                Json(json!({
                    "message": "A request with this Idempotency-Key is currently in progress."
                })),
            )
                .into_response());
        }
    }

    let ttl_hours = config.idempotency_ttl_hours.clamp(1, 168);
    let expires_at = laravel::now() + ttl_hours.hours();

    let created_res = create!(ApiIdempotencyKey {
        actor_scope: &actor_scope,
        idempotency_key: &key,
        method: &method,
        path: &path,
        request_hash: &request_hash,
        state: STATE_IN_PROGRESS,
        status_code: None::<i32>,
        response_content_type: None::<String>,
        response_body: None::<String>,
        expires_at,
    })
    .await;

    let mut record = match created_res {
        Ok(rec) => rec,
        Err(_) => {
            if let Some(race) = ApiIdempotencyKey::first_where(
                ApiIdempotencyKey::actor_scope.eq(&actor_scope)
                    & ApiIdempotencyKey::idempotency_key.eq(&key)
                    & ApiIdempotencyKey::method.eq(&method)
                    & ApiIdempotencyKey::path.eq(&path),
            )
            .await?
            {
                if race.request_hash != request_hash {
                    return Ok((
                        StatusCode::CONFLICT,
                        Json(json!({
                            "message": "Idempotency-Key was already used with a different request payload."
                        })),
                    )
                        .into_response());
                }
                if race.state == STATE_COMPLETED {
                    return Ok(replay_response(&race, &key));
                }
                return Ok((
                    StatusCode::CONFLICT,
                    Json(json!({
                        "message": "A request with this Idempotency-Key is currently in progress."
                    })),
                )
                    .into_response());
            }
            return Err(laravel::abort(500));
        }
    };

    let response = next.run(request).await;
    let status = response.status();

    if status.is_server_error() {
        let _ = record.delete().await;
        return Ok(response);
    }

    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    let (mut parts, body) = response.into_http().into_parts();
    let Ok(bytes) = to_bytes(body, MAX_REPLAY_BODY_BYTES).await else {
        let _ = record.delete().await;
        return Err(laravel::abort(500));
    };

    let body_text = String::from_utf8(bytes.to_vec()).ok();
    let status_code = i32::from(status.as_u16());

    let _ = update!(record {
        state: STATE_COMPLETED,
        status_code: Some(status_code),
        response_content_type: content_type,
        response_body: body_text,
    })
    .await;

    if let Ok(val) = HeaderValue::try_from(key.as_str()) {
        parts.headers.insert("idempotency-key", val);
    }
    parts
        .headers
        .insert("idempotency-replayed", HeaderValue::from_static("false"));

    Ok(Response::from_http(laravel::axum::http::Response::from_parts(
        parts,
        Body::from(bytes),
    )))
}
