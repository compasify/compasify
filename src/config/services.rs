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
pub struct GitIntegrationsConfig {
    #[env("GITHUB_APP_SLUG", default = "compasify-dev")]
    pub github_app_slug: String,
    #[env("GITHUB_WEBHOOK_DEFAULT_SECRET")]
    pub github_webhook_default_secret: Option<String>,
    #[env("GITLAB_WEBHOOK_DEFAULT_SECRET")]
    pub gitlab_webhook_default_secret: Option<String>,
}
