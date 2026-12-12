use laravel::auth::Auth;
use laravel::config::Section;
use laravel::http::middleware::Throttle;
use laravel::http::{Method, Next, middleware};
use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::config::services::ApiSafetyConfig;
use crate::models::User;

fn token_key(token: &str) -> String {
    let digest = hex::encode(Sha256::digest(token.as_bytes()));
    format!("token:{}", &digest[..24])
}

#[middleware]
pub async fn enforce_api_rate_limit(
    auth: Auth<User>,
    config: Section<ApiSafetyConfig>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let is_write = matches!(
        *request.method(),
        Method::POST | Method::PATCH | Method::PUT | Method::DELETE
    );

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
