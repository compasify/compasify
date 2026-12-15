use laravel::auth::Auth;
use laravel::config::Section;
use laravel::http::middleware::Throttle;
use laravel::http::{Method, Next, middleware};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use sha2::{Digest, Sha256};

use crate::config::services::ApiSafetyConfig;
use crate::models::User;

fn token_key(token: &str) -> String {
    let digest = hex::encode(Sha256::digest(token.as_bytes()));
    format!("token:{}", &digest[..24])
}

#[cfg(feature = "agent-runtime")]
#[derive(Clone, Copy)]
pub(crate) struct McpOperationClass(pub(crate) bool);

/// JSON-RPC tool failures travel in a successful HTTP envelope. Preserve
/// their denial status for the same audit/limiter middleware used by REST.
#[cfg(feature = "agent-runtime")]
#[derive(Clone, Copy)]
pub(crate) struct McpDenial(pub(crate) u16);

pub(crate) fn operation_status(response: &Response) -> u16 {
    let status = response.status();
    #[cfg(feature = "agent-runtime")]
    if status.is_success()
        && let Some(denial) = response.extensions().get::<McpDenial>()
    {
        return denial.0;
    }
    status.as_u16()
}

fn is_write(request: &Request) -> bool {
    #[cfg(feature = "agent-runtime")]
    if let Some(class) = request.extension::<McpOperationClass>() {
        return class.0;
    }
    matches!(
        *request.method(),
        Method::POST | Method::PATCH | Method::PUT | Method::DELETE
    )
}

/// Reject repeated denials before the guard does any database work. A key is
/// never proof of identity; only the inner authentication guard can establish it.
#[middleware]
pub async fn limit_bearer_denials(
    config: Section<ApiSafetyConfig>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(token) = request.bearer_token() else {
        return Ok(next.run(request).await);
    };
    let (class, quota) = if is_write(&request) {
        ("write", config.write_rate_limit_per_minute)
    } else {
        ("read", config.rate_limit_per_minute)
    };
    let key = format!("api-v1-denials:{class}:{}", token_key(token));
    let limit = Limit::per_minute(quota.max(1));
    rate_limit::check(&key, limit).await.map_err(|_| {
        tracing::warn!("Could not check API denial counter");
        laravel::abort(503)
    })??;
    let response = next.run(request).await;
    // Include downstream 429 retries, but never allocate counters for arbitrary
    // invalid credentials (401), nor clear a denial window on successful calls.
    if matches!(operation_status(&response), 403 | 429) && rate_limit::hit(&key, limit).await.is_err() {
        tracing::warn!("Could not update API denial counter");
    }
    Ok(response)
}

/// Incoming automation authenticates with the webhook token in its handler.
/// It has no session guard and must use the anonymous quota even with a bearer header.
#[middleware]
pub async fn limit_incoming_webhook(
    config: Section<ApiSafetyConfig>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    Throttle::per_minute(config.unauth_rate_limit_per_minute.max(1))
        .bucket("api-v1-unauth")
        .by(format!("ip:{}", request.ip()))
        .handle(request, next)
        .await
}

#[middleware]
pub async fn enforce_api_rate_limit(
    auth: Auth<User>,
    config: Section<ApiSafetyConfig>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let is_write = is_write(&request);

    let bearer = request.bearer_token().map(str::to_owned);
    let user = auth.user().await?;

    let (key, bucket, limit) = if let Some(token) = bearer {
        let limit = if is_write {
            config.write_rate_limit_per_minute.max(1)
        } else {
            config.rate_limit_per_minute.max(1)
        };
        let bucket = if is_write { "api-v1-write" } else { "api-v1-read" };
        (token_key(&token), bucket, limit)
    } else if let Some(user) = user {
        let limit = if is_write {
            config.write_rate_limit_per_minute.max(1)
        } else {
            config.rate_limit_per_minute.max(1)
        };
        let bucket = if is_write { "api-v1-write" } else { "api-v1-read" };
        (format!("actor:{}", user.id), bucket, limit)
    } else {
        let limit = config.unauth_rate_limit_per_minute.max(1);
        (format!("ip:{}", request.ip()), "api-v1-unauth", limit)
    };

    Throttle::per_minute(limit)
        .bucket(bucket)
        .by(key)
        .handle(request, next)
        .await
}
