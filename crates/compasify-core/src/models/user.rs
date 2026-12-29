use laravel::auth::social::Provider;
use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken, TwoFactorAuthenticatable, TwoFactorCredentials};
use laravel::crypt::Encrypted;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::notification::ReceivesMail;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{GroupMember, Organization, OrganizationMember, PersonalApiToken, TeamMember};

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub avatar_path: Option<String>,
    pub job_title: Option<String>,
    pub department: Option<String>,
    #[default]
    pub timezone: String,
    #[default]
    pub locale: String,
    #[default]
    pub theme: String,
    #[default]
    pub ui_density: String,
    #[default]
    pub onboarding_state: Value,
    pub provider: Option<Provider>,
    pub provider_id: Option<String>,
    #[default]
    pub auth_source: String,
    #[default]
    pub is_super_admin: bool,
    pub suspended_at: Option<Timestamp>,
    pub active_organization_id: Option<u64>,
    #[serde(skip)]
    pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
    #[default]
    pub work_hours_config: Value,
    pub ooo_until: Option<Timestamp>,
    pub ooo_message: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "active_organization_id")]
    pub active_organization: BelongsTo<Option<Organization>>,
    #[has_many]
    pub personal_api_tokens: HasMany<PersonalApiToken>,
    #[has_many]
    pub organization_memberships: HasMany<OrganizationMember>,
    #[has_many]
    pub group_memberships: HasMany<GroupMember>,
    #[has_many]
    pub team_memberships: HasMany<TeamMember>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserSummary {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
    pub job_title: Option<String>,
    pub department: Option<String>,
    pub timezone: String,
    pub locale: String,
    pub theme: String,
    pub ui_density: String,
    pub email_verified_at: Option<Timestamp>,
    pub active_organization_id: Option<u64>,
    pub has_password: bool,
    pub provider: Option<Provider>,
    pub auth_source: String,
    pub is_super_admin: bool,
    #[serde(default)]
    pub is_suspended: bool,
    pub two_factor_enabled: bool,
    pub two_factor_confirmed_at: Option<Timestamp>,
    pub ooo_until: Option<Timestamp>,
    pub ooo_message: Option<String>,
}

impl User {
    pub fn is_agent(&self) -> bool {
        self.auth_source == "agent"
    }

    pub fn two_factor_confirmed_at(&self) -> Option<Timestamp> {
        self.two_factor.as_ref().map(|credentials| credentials.enabled_at())
    }

    pub fn avatar_url(&self) -> Option<String> {
        self.avatar_path
            .as_ref()
            .map(|_| format!("/profile/avatar/{}", self.id))
    }

    pub fn to_summary(&self) -> UserSummary {
        UserSummary {
            id: self.id,
            name: self.name.clone(),
            email: self.email.clone(),
            avatar_url: self.avatar_url(),
            job_title: self.job_title.clone(),
            department: self.department.clone(),
            timezone: self.timezone.clone(),
            locale: self.locale.clone(),
            theme: self.theme.clone(),
            ui_density: self.ui_density.clone(),
            email_verified_at: self.email_verified_at,
            active_organization_id: self.active_organization_id,
            has_password: self.password.is_some(),
            provider: self.provider.clone(),
            auth_source: self.auth_source.clone(),
            is_super_admin: self.is_super_admin,
            is_suspended: self.suspended_at.is_some(),
            two_factor_enabled: self.has_two_factor(),
            two_factor_confirmed_at: self.two_factor_confirmed_at(),
            ooo_until: self.ooo_until,
            ooo_message: self.ooo_message.clone(),
        }
    }
}

#[model]
pub struct UserSession {
    pub id: u64,
    pub session_id: String,
    pub user_id: u64,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    #[default]
    pub last_active_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

impl ReceivesMail for User {
    fn mail_address(&self) -> Option<Address> {
        (!self.is_agent()).then(|| Address::from(self))
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
            timezone: "UTC",
            locale: "en",
            theme: "system",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }

    pub fn locale(self, locale: impl Into<String>) -> Self {
        let locale = locale.into();
        self.state(move |user, _| user.locale(&locale))
    }

    pub fn theme(self, theme: impl Into<String>) -> Self {
        let theme = theme.into();
        self.state(move |user, _| user.theme(&theme))
    }

    pub fn super_admin(self) -> Self {
        self.state(|user, _| user.is_super_admin(true))
    }
}
