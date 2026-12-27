use laravel::config::Section;

pub use compasify_integrations::config::services::{
    CollaborationSources, GitIntegrationsConfig, JiraSources, OAuthConfig, RedmineOrigins, SocialPolicyConfig,
    app_secret_cipher, confluence_env_defaults, decrypt_enterprise_secret, encrypt_enterprise_secret,
    gitlab_env_defaults, ldap_env_defaults,
};

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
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
