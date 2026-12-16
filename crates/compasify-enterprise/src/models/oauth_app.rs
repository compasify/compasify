use laravel::auth::{Access, policy};
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Organization, OrganizationMember, User};

#[model]
pub struct OauthApp {
    pub id: u64,
    pub organization_id: u64,
    pub created_by: u64,
    pub name: String,
    pub description: Option<String>,
    pub client_id: String,
    #[serde(skip)]
    pub client_secret_hash: String,
    #[default]
    pub redirect_uris: Json<Vec<String>>,
    #[default]
    pub allowed_scopes: Json<Vec<String>>,
    #[default]
    pub is_confidential: bool,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
    #[has_many]
    pub authorization_codes: HasMany<OauthAuthorizationCode>,
    #[has_many]
    pub access_tokens: HasMany<OauthAccessToken>,
}

#[model]
pub struct OauthAuthorizationCode {
    pub id: u64,
    pub oauth_app_id: u64,
    pub user_id: u64,
    #[serde(skip)]
    pub code_hash: String,
    pub redirect_uri: String,
    #[default]
    pub scopes: Json<Vec<String>>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub oauth_app: BelongsTo<OauthApp>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct OauthAccessToken {
    pub id: u64,
    pub oauth_app_id: u64,
    pub user_id: u64,
    #[serde(skip)]
    pub access_token_hash: String,
    #[serde(skip)]
    pub refresh_token_hash: Option<String>,
    #[default]
    pub scopes: Json<Vec<String>>,
    pub expires_at: Timestamp,
    pub refresh_expires_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub oauth_app: BelongsTo<OauthApp>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

pub struct OauthAppPolicy;

#[policy]
impl OauthAppPolicy {
    pub async fn view(user: &User, oauth_app: &OauthApp) -> laravel::Result<Access> {
        let is_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(oauth_app.organization_id)
                    & OrganizationMember::user_id.eq(user.id),
            )
            .exists()
            .await?;

        if is_member {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn manage(user: &User, oauth_app: &OauthApp) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(oauth_app.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization administrators can manage OAuth applications.",
            ))
        }
    }
}

#[factory(OauthApp)]
pub struct OauthAppFactory;

impl OauthAppFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<OauthApp> {
        create!(OauthApp {
            organization: Organization::factory(),
            creator: User::factory(),
            name: fake.words(2),
            client_id: format!("jc_app_{}", fake.unique().alphanumeric(16).to_lowercase()),
            client_secret_hash: fake.unique().alphanumeric(64),
            redirect_uris: Json(vec!["https://app.example.com/callback".to_owned()]),
            allowed_scopes: Json(vec!["read:user".to_owned(), "read:issues".to_owned()]),
        })
    }
}

#[factory(OauthAuthorizationCode)]
pub struct OauthAuthorizationCodeFactory;

impl OauthAuthorizationCodeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<OauthAuthorizationCode> {
        create!(OauthAuthorizationCode {
            oauth_app: OauthApp::factory(),
            user: User::factory(),
            code_hash: fake.unique().alphanumeric(64),
            redirect_uri: "https://app.example.com/callback",
            scopes: Json(vec!["read:user".to_owned()]),
            expires_at: laravel::now().plus(10.minutes()).timestamp(),
            created_at: laravel::now(),
        })
    }
}

#[factory(OauthAccessToken)]
pub struct OauthAccessTokenFactory;

impl OauthAccessTokenFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<OauthAccessToken> {
        create!(OauthAccessToken {
            oauth_app: OauthApp::factory(),
            user: User::factory(),
            access_token_hash: fake.unique().alphanumeric(64),
            scopes: Json(vec!["read:user".to_owned()]),
            expires_at: laravel::now().plus(1.hour()).timestamp(),
        })
    }
}
