use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::model::update;
use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::models::{PersonalApiToken, User};

#[singleton]
pub struct ApiTokens;

impl RequestGuard for ApiTokens {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return Ok(None);
        };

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
