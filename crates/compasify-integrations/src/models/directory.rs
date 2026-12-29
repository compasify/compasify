use laravel::auth::{Access, policy};
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{Organization, OrganizationMember, PluginSyncLog, User};

#[model]
pub struct DirectoryConfig {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    #[default]
    pub provider_type: String,
    pub ldap_url: String,
    #[default]
    pub tls_mode: String,
    pub custom_ca_pem: Option<String>,
    #[default]
    pub allow_insecure_tls: bool,
    #[default]
    pub ssrf_allowlist: Json<Vec<String>>,
    #[default]
    pub bind_dn: String,
    #[serde(skip)]
    pub bind_password_ciphertext: Option<String>,
    pub base_dn: String,
    pub user_search_base: Option<String>,
    pub user_filter: String,
    pub group_search_base: Option<String>,
    pub group_filter: String,
    #[default]
    pub directory_flavor: String,
    #[default]
    pub page_size: i32,
    #[default]
    pub attribute_map: Value,
    #[default]
    pub group_mapping: Value,
    #[default]
    pub sync_cron: String,
    #[default]
    pub auto_provision: bool,
    #[default]
    pub auto_suspend: bool,
    #[default]
    pub remove_missing: bool,
    #[default]
    pub is_active: bool,
    pub last_synced_at: Option<Timestamp>,
    pub last_sync_status: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub sync_logs: HasMany<PluginSyncLog>,
}

#[model]
pub struct ExternalIdentity {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub provider_type: String,
    pub provider_key: String,
    pub external_subject: String,
    pub external_username: Option<String>,
    #[default]
    pub raw_attributes: Value,
    #[default]
    pub suspended_by_directory: bool,
    pub last_synced_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct OidcProvider {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub slug: String,
    #[default]
    pub provider_preset: String,
    pub issuer_url: String,
    pub discovery_url: String,
    pub client_id: String,
    #[serde(skip)]
    pub client_secret_ciphertext: Option<String>,
    pub custom_ca_pem: Option<String>,
    #[default]
    pub allow_insecure_tls: bool,
    #[default]
    pub ssrf_allowlist: Json<Vec<String>>,
    #[default]
    pub scopes: Json<Vec<String>>,
    #[default]
    pub group_claim: String,
    #[default]
    pub group_mapping: Value,
    #[default]
    pub auto_provision: bool,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

#[model]
pub struct OrganizationDomain {
    pub id: u64,
    pub organization_id: u64,
    pub domain: String,
    pub verification_token: String,
    pub verified_at: Option<Timestamp>,
    #[default]
    pub sso_enforced: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

pub struct OrganizationDomainPolicy;

#[policy]
impl OrganizationDomainPolicy {
    pub async fn manage(user: &User, domain: &OrganizationDomain) -> laravel::Result<Access> {
        if user.is_super_admin {
            return Ok(Access::allow());
        }
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(domain.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization owners or administrators can manage organization domains.",
            ))
        }
    }
}

pub struct DirectoryConfigPolicy;

#[policy]
impl DirectoryConfigPolicy {
    pub async fn view(user: &User, config: &DirectoryConfig) -> laravel::Result<Access> {
        let is_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(config.organization_id)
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

    pub async fn manage(user: &User, config: &DirectoryConfig) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(config.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization administrators can manage directory configurations.",
            ))
        }
    }
}

pub struct OidcProviderPolicy;

#[policy]
impl OidcProviderPolicy {
    pub async fn view(user: &User, provider: &OidcProvider) -> laravel::Result<Access> {
        let is_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(provider.organization_id)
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

    pub async fn manage(user: &User, provider: &OidcProvider) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(provider.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization administrators can manage OIDC providers.",
            ))
        }
    }
}

#[factory(DirectoryConfig)]
pub struct DirectoryConfigFactory;

impl DirectoryConfigFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<DirectoryConfig> {
        create!(DirectoryConfig {
            organization: Organization::factory(),
            name: format!("Corporate LDAP {}", fake.unique().alphanumeric(4)),
            ldap_url: "ldap://ldap.example.com:389",
            base_dn: "dc=example,dc=com",
            user_filter: "(&(objectClass=inetOrgPerson)(|(uid={login})(mail={login})))",
            group_filter: "(objectClass=groupOfNames)",
            attribute_map: json!({}),
            group_mapping: json!({}),
            ssrf_allowlist: Json(vec![]),
        })
    }
}

#[factory(ExternalIdentity)]
pub struct ExternalIdentityFactory;

impl ExternalIdentityFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ExternalIdentity> {
        let uid = fake.unique().alphanumeric(8).to_lowercase();
        create!(ExternalIdentity {
            organization: Organization::factory(),
            user: User::factory(),
            provider_type: "ldap",
            provider_key: "ldap:1",
            external_subject: format!("uid={uid},ou=people,dc=example,dc=com"),
            external_username: uid,
        })
    }
}

#[factory(OidcProvider)]
pub struct OidcProviderFactory;

impl OidcProviderFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<OidcProvider> {
        let slug = format!("oidc-{}", fake.unique().alphanumeric(6).to_lowercase());
        create!(OidcProvider {
            organization: Organization::factory(),
            name: format!("OIDC {}", fake.words(1)),
            slug,
            issuer_url: "https://sso.example.com/realms/corp",
            discovery_url: "https://sso.example.com/realms/corp/.well-known/openid-configuration",
            client_id: fake.unique().alphanumeric(16),
            ssrf_allowlist: Json(vec![]),
            scopes: Json(vec![
                "openid".to_owned(),
                "profile".to_owned(),
                "email".to_owned(),
                "groups".to_owned(),
            ]),
            group_mapping: json!({}),
        })
    }
}
