use integration_confluence::ConfluenceEnvDefaults;
use integration_gitlab::GitLabEnvDefaults;
use integration_ldap::LdapEnvDefaults;
use integration_sdk::{SdkResult, SecretCipher};
use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct OAuthConfig {
    #[env("OAUTH_MODE", default = "auto")]
    pub mode: String,

    #[env("GOOGLE_CLIENT_ID")]
    pub google_client_id: Option<String>,
    #[env("GOOGLE_CLIENT_SECRET")]
    pub google_client_secret: Option<String>,
    #[env("GOOGLE_REDIRECT_URI")]
    pub google_redirect_uri: Option<String>,

    #[env("GITHUB_CLIENT_ID")]
    pub github_client_id: Option<String>,
    #[env("GITHUB_CLIENT_SECRET")]
    pub github_client_secret: Option<String>,
    #[env("GITHUB_REDIRECT_URI")]
    pub github_redirect_uri: Option<String>,

    #[env("MICROSOFT_CLIENT_ID")]
    pub microsoft_client_id: Option<String>,
    #[env("MICROSOFT_CLIENT_SECRET")]
    pub microsoft_client_secret: Option<String>,
    #[env("MICROSOFT_TENANT", default = "common")]
    pub microsoft_tenant: String,
    #[env("MICROSOFT_REDIRECT_URI")]
    pub microsoft_redirect_uri: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct SocialPolicyConfig {
    #[env("GOOGLE_ALLOWED_DOMAINS")]
    pub google_allowed_domains: Option<String>,
    #[env("MICROSOFT_ALLOWED_TENANTS")]
    pub microsoft_allowed_tenants: Option<String>,
    #[env("MICROSOFT_TRUSTED_TENANTS")]
    pub microsoft_trusted_tenants: Option<String>,
    #[env("GITHUB_URL")]
    pub github_url: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct GitIntegrationsConfig {
    #[env("GITHUB_APP_SLUG", default = "compasify-dev")]
    pub github_app_slug: String,
    #[env("GITHUB_WEBHOOK_DEFAULT_SECRET")]
    pub github_webhook_default_secret: Option<String>,
    #[env("GITLAB_WEBHOOK_DEFAULT_SECRET")]
    pub gitlab_webhook_default_secret: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct ApiSafetyConfig {
    #[env("API_RATE_LIMIT_PER_MINUTE", default = 120)]
    pub rate_limit_per_minute: u32,
    #[env("API_WRITE_RATE_LIMIT_PER_MINUTE", default = 60)]
    pub write_rate_limit_per_minute: u32,
    #[env("API_UNAUTH_RATE_LIMIT_PER_MINUTE", default = 60)]
    pub unauth_rate_limit_per_minute: u32,
    #[env("API_IDEMPOTENCY_TTL_HOURS", default = 24)]
    pub idempotency_ttl_hours: i64,
}

pub fn ldap_env_defaults() -> LdapEnvDefaults {
    LdapEnvDefaults::from_env()
}

pub fn confluence_env_defaults() -> ConfluenceEnvDefaults {
    ConfluenceEnvDefaults::from_env()
}

pub fn gitlab_env_defaults() -> GitLabEnvDefaults {
    GitLabEnvDefaults::from_env()
}

pub fn app_secret_cipher() -> SdkResult<SecretCipher> {
    let key = laravel::config()
        .app
        .key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| std::env::var("APP_KEY").ok().filter(|k| !k.trim().is_empty()))
        .unwrap_or_default();

    SecretCipher::from_app_key(&key)
}

/// Deployment policy, never supplied by an organization or a connector request.
#[derive(Debug, Clone, Section)]
pub struct RedmineOrigins {
    #[env("APP_ENV")]
    pub environment: Option<String>,
    #[env("REDMINE_TEST_SANDBOX")]
    pub sandbox: Option<String>,
    #[env("REDMINE_HTTP_ORIGINS")]
    pub http: Option<String>,
    #[env("REDMINE_PRIVATE_ORIGINS")]
    pub private: Option<String>,
}

/// Operator-provisioned connector profiles. Never render settings in errors or Inertia props.
#[derive(Clone, Section)]
pub struct JiraSources {
    #[env("SYNC_JIRA_SOURCES")]
    pub profiles: Option<String>,
}

impl std::fmt::Debug for JiraSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JiraSources(<redacted>)")
    }
}

/// Independent lists: a broken profile for one provider must not prevent a
/// different provider's operator from previewing an import.
#[derive(Clone, Section)]
pub struct CollaborationSources {
    #[env("SYNC_LINEAR_SOURCES")]
    pub linear: Option<String>,
    #[env("SYNC_GITHUB_SOURCES")]
    pub github: Option<String>,
    #[env("SYNC_GITLAB_SOURCES")]
    pub gitlab: Option<String>,
    #[env("SYNC_TRELLO_SOURCES")]
    pub trello: Option<String>,
    #[env("SYNC_ASANA_SOURCES")]
    pub asana: Option<String>,
    #[env("SYNC_CLICKUP_SOURCES")]
    pub clickup: Option<String>,
    #[env("SYNC_MONDAY_SOURCES")]
    pub monday: Option<String>,
    #[env("SYNC_YOUTRACK_SOURCES")]
    pub youtrack: Option<String>,
    #[env("SYNC_OPENPROJECT_SOURCES")]
    pub openproject: Option<String>,
    #[env("SYNC_PLANE_SOURCES")]
    pub plane: Option<String>,
    #[env("APP_ENV")]
    pub environment: Option<String>,
    #[env("SYNC_COLLABORATION_REHEARSAL")]
    pub rehearsal: Option<String>,
}

impl std::fmt::Debug for CollaborationSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CollaborationSources(<redacted>)")
    }
}
