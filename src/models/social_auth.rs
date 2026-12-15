use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::User;

#[model]
pub struct SocialAuthProvider {
    pub id: u64,
    pub provider: String,
    #[default]
    pub enabled: bool,
    pub client_id: Option<String>,
    #[serde(skip)]
    pub client_secret_encrypted: Option<String>,
    pub redirect_uri: Option<String>,
    pub tenant: Option<String>,
    #[default]
    pub allowed_domains: Json<Vec<String>>,
    #[default]
    pub allowed_tenants: Json<Vec<String>>,
    #[default]
    pub trusted_tenants: Json<Vec<String>>,
    pub enterprise_url: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct UserSocialAccount {
    pub id: u64,
    pub user_id: u64,
    pub provider: String,
    pub provider_user_id: String,
    pub tenant_id: Option<String>,
    pub account_type: Option<String>,
    pub email: Option<String>,
    #[default]
    pub email_verified: bool,
    pub nickname: Option<String>,
    pub avatar_url: Option<String>,
    #[serde(skip)]
    pub raw_profile: Value,
    pub last_login_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
