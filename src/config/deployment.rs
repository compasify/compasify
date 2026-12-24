use laravel::config::app::Environment;
use laravel::config::{Config, Section};

const PLACEHOLDER_REVERB_SECRET: &str = "compasify-secret";

#[derive(Debug, Clone, Section)]
pub struct ProxyConfig {
    /// Addresses or networks whose `X-Forwarded-*` headers are believed. Empty trusts none.
    #[env("TRUSTED_PROXIES", separator = ",")]
    pub trusted: Vec<String>,
}

#[derive(Debug, Clone, Section)]
pub struct MailRecipientConfig {
    /// The only addresses that receive real email. Empty means everyone when deployed and nobody in development.
    #[env("MAIL_ALLOWED_RECIPIENTS", separator = ",")]
    pub allowed: Vec<String>,
}

/// Development databases hold copies of real people, so nobody is emailed there unless listed.
pub fn may_email(config: &Config, address: &str) -> bool {
    let allowed = &config.section::<MailRecipientConfig>().allowed;
    let mut allowed = allowed
        .iter()
        .map(|entry| entry.trim())
        .filter(|entry| !entry.is_empty())
        .peekable();
    if allowed.peek().is_none() {
        return !is_development(config);
    }
    allowed.any(|entry| entry.eq_ignore_ascii_case(address.trim()))
}

pub fn is_development(config: &Config) -> bool {
    matches!(config.app.env, Environment::Local | Environment::Testing)
}

/// Stops a deployed instance from running on secrets that earlier releases published in this
/// repository: anyone can forge sessions, decrypt stored credentials or sign broadcasts with them.
pub fn refuse_placeholder_secrets(config: &Config) -> laravel::Result<()> {
    if is_development(config) {
        return Ok(());
    }
    if config.app.key.as_deref().is_some_and(is_placeholder_app_key) {
        return Err(laravel::Error::msg(
            "APP_KEY is the public placeholder. Set a private key, such as `base64:` followed by the output of `openssl rand -base64 32`.",
        ));
    }
    if config
        .reverb
        .apps
        .iter()
        .any(|app| app.secret.trim() == PLACEHOLDER_REVERB_SECRET)
    {
        return Err(laravel::Error::msg(
            "REVERB_APP_SECRET is the public placeholder. Set a private value, such as the output of `openssl rand -hex 32`.",
        ));
    }
    Ok(())
}

/// The published key is 32 zero bytes, which base64 spells as a run of `A`.
fn is_placeholder_app_key(key: &str) -> bool {
    let encoded = key.trim().trim_start_matches("base64:").trim_end_matches('=');
    !encoded.is_empty() && encoded.bytes().all(|byte| byte == b'A')
}
