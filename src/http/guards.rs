use integration_sdk::hash_secret_sha256;
use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::http::{Method, Next, Request, Response, middleware};
use laravel::model::update;
use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::models::{OauthAccessToken, OauthApp, PersonalApiToken, User};

#[singleton]
pub struct ApiTokens;

pub fn required_oauth_scope_for_route(method: &Method, uri: &str) -> Option<&'static str> {
    let normalized = uri.strip_prefix("/api/v1").unwrap_or(uri);
    match (method, normalized) {
        (m, "/me") if *m == Method::GET || *m == Method::HEAD => Some("read:user"),
        (m, "/projects")
        | (m, "/projects/{project}")
        | (m, "/projects/{project}/sprints")
        | (m, "/boards/{board}")
        | (m, "/webhooks")
            if *m == Method::GET || *m == Method::HEAD =>
        {
            Some("read:projects")
        }
        (m, "/projects") | (m, "/projects/{project}/sprints") | (m, "/webhooks") if *m == Method::POST => {
            Some("write:projects")
        }
        (m, "/projects/{project}") if *m == Method::PATCH => Some("write:projects"),
        (m, "/projects/{project}") | (m, "/webhooks/{webhook}") if *m == Method::DELETE => Some("write:projects"),
        (m, "/issues/search")
        | (m, "/issues/{key}")
        | (m, "/issues/{key}/comments")
        | (m, "/issues/{key}/worklogs")
        | (m, "/filters")
        | (m, "/dashboards")
            if *m == Method::GET || *m == Method::HEAD =>
        {
            Some("read:issues")
        }
        (m, "/issues")
        | (m, "/issues/{key}/transitions")
        | (m, "/issues/{key}/comments")
        | (m, "/issues/{key}/worklogs")
        | (m, "/filters")
        | (m, "/dashboards")
            if *m == Method::POST =>
        {
            Some("write:issues")
        }
        (m, "/issues/{key}") if *m == Method::PATCH || *m == Method::DELETE => Some("write:issues"),
        _ => None,
    }
}

#[middleware]
pub async fn require_oauth_scope(request: Request, next: Next, scope: &'static str) -> laravel::Result<Response> {
    if let Some(token) = request.bearer_token()
        && token.starts_with("jco_")
    {
        let hash = hash_secret_sha256(token);
        let Some(record) = OauthAccessToken::first_where(OauthAccessToken::access_token_hash.eq(hash)).await? else {
            return Err(laravel::abort(401));
        };
        if record.revoked_at.is_some() || record.expires_at.is_past() {
            return Err(laravel::abort(401));
        }
        let Some(app) = OauthApp::find(record.oauth_app_id).await? else {
            return Err(laravel::abort(401));
        };
        if !app.is_active {
            return Err(laravel::abort(401));
        }
        if !record.scopes.0.iter().any(|s| s == scope) {
            return Err(laravel::abort_with(
                403,
                format!("Insufficient OAuth scope; requires '{scope}'."),
            ));
        }
    }

    Ok(next.run(request).await)
}

impl RequestGuard for ApiTokens {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return Ok(None);
        };

        if token.starts_with("jco_") {
            let hash = hash_secret_sha256(token);
            let Some(mut record) = OauthAccessToken::first_where(OauthAccessToken::access_token_hash.eq(hash)).await?
            else {
                return Ok(None);
            };

            if record.revoked_at.is_some() || record.expires_at.is_past() {
                return Ok(None);
            }

            let Some(app) = OauthApp::find(record.oauth_app_id).await? else {
                return Ok(None);
            };
            if !app.is_active {
                return Ok(None);
            }

            let Some(user) = User::find(record.user_id).await? else {
                return Ok(None);
            };
            if user.suspended_at.is_some() {
                return Ok(None);
            }

            if let Some(route) = request.current_route()
                && let Some(required_scope) = required_oauth_scope_for_route(request.method(), route.uri())
                && !record.scopes.0.iter().any(|s| s == required_scope)
            {
                return Err(laravel::abort_with(
                    403,
                    format!("Insufficient OAuth scope; requires '{required_scope}'."),
                ));
            }

            update!(record {
                last_used_at: laravel::now(),
            })
            .await?;

            return Ok(Some(user));
        }

        let hash = hex::encode(Sha256::digest(token.as_bytes()));

        let Some(mut record) = PersonalApiToken::first_where(PersonalApiToken::token_hash.eq(hash)).await? else {
            return Ok(None);
        };

        if let Some(expires_at) = record.expires_at
            && expires_at.is_past()
        {
            return Ok(None);
        }

        let Some(user) = User::find(record.user_id).await? else {
            return Ok(None);
        };

        if user.suspended_at.is_some() {
            return Ok(None);
        }

        update!(record {
            last_used_at: laravel::now(),
        })
        .await?;

        Ok(Some(user))
    }
}
