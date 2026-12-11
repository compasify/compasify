use std::collections::HashSet;
use std::fmt;

use integration_sdk::{PluginContext, SecretMap, SelfHostedTlsConfig, SsrfPolicy};

/// Default GitLab instance configuration loaded at runtime from environment variables.
///
/// Secrets (`token` and `webhook_secret`) are always redacted in `Debug` output and never
/// serialized into sanitized frontend configuration payloads.
#[derive(Clone, PartialEq, Eq)]
pub struct GitLabEnvDefaults {
    pub base_url: Option<String>,
    pub token: Option<String>,
    pub webhook_secret: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: bool,
    pub ssrf_allowlist: Vec<String>,
}

impl fmt::Debug for GitLabEnvDefaults {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GitLabEnvDefaults")
            .field("base_url", &self.base_url)
            .field("token", &self.token.as_ref().map(|_| "[REDACTED]"))
            .field("webhook_secret", &self.webhook_secret.as_ref().map(|_| "[REDACTED]"))
            .field(
                "custom_ca_pem",
                &self.custom_ca_pem.as_ref().map(|p| format!("[PEM len={}]", p.len())),
            )
            .field("allow_insecure_tls", &self.allow_insecure_tls)
            .field("ssrf_allowlist", &self.ssrf_allowlist)
            .finish()
    }
}

impl GitLabEnvDefaults {
    /// Reads GitLab defaults from process environment variables at runtime.
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads GitLab defaults from a custom key-lookup closure (useful for deterministic unit tests).
    pub fn from_lookup<F>(mut lookup: F) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let read_non_empty =
            |val: Option<String>| -> Option<String> { val.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) };

        let base_url = read_non_empty(lookup("GITLAB_URL")).map(|u| u.trim_end_matches('/').to_owned());
        let token = lookup("GITLAB_TOKEN")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let webhook_secret = lookup("GITLAB_WEBHOOK_SECRET")
            .or_else(|| lookup("GITLAB_WEBHOOK_DEFAULT_SECRET"))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let custom_ca_pem = read_non_empty(lookup("GITLAB_CA_CERT_PEM"));
        let allow_insecure_tls = read_non_empty(lookup("GITLAB_ALLOW_INSECURE_TLS"))
            .and_then(|v| parse_env_bool(&v))
            .unwrap_or(false);
        let ssrf_allowlist = read_non_empty(lookup("GITLAB_SSRF_ALLOWLIST"))
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        Self {
            base_url,
            token,
            webhook_secret,
            custom_ca_pem,
            allow_insecure_tls,
            ssrf_allowlist,
        }
    }

    /// Returns `true` when `GITLAB_URL` is configured.
    pub fn is_configured(&self) -> bool {
        self.base_url.is_some()
    }

    /// Returns a sanitized non-secret JSON summary safe for admin UI prefill props.
    /// Never includes `GITLAB_TOKEN` or `GITLAB_WEBHOOK_SECRET`.
    pub fn to_sanitized_json(&self) -> serde_json::Value {
        serde_json::json!({
            "configured": self.is_configured(),
            "base_url": self.base_url,
            "has_token": self.token.is_some(),
            "has_webhook_secret": self.webhook_secret.is_some(),
            "has_custom_ca_pem": self.custom_ca_pem.is_some(),
            "allow_insecure_tls": self.allow_insecure_tls,
            "ssrf_allowlist": self.ssrf_allowlist,
        })
    }

    /// Builds a [`PluginContext`] hydrated from these environment defaults and optional extra SSRF allowlist entries.
    pub fn to_plugin_context(&self, extra_ssrf_allowlist: Vec<String>) -> PluginContext {
        let mut merged_allowlist = Vec::new();
        let mut seen = HashSet::new();
        for entry in self.ssrf_allowlist.iter().chain(extra_ssrf_allowlist.iter()) {
            let trimmed = entry.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
                merged_allowlist.push(trimmed.to_owned());
            }
        }

        let mut secrets = SecretMap::new();
        if let Some(ref token) = self.token {
            secrets.insert("api_token", token.clone());
        }
        if let Some(ref secret) = self.webhook_secret {
            secrets.insert("webhook_secret", secret.clone());
        }

        PluginContext {
            organization_id: 0,
            project_id: None,
            config: serde_json::json!({
                "base_url": self.base_url.clone().unwrap_or_default(),
                "auth_mode": "pat",
            }),
            secrets,
            ssrf_policy: SsrfPolicy::new(merged_allowlist),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: self.custom_ca_pem.clone(),
                allow_insecure_tls: self.allow_insecure_tls,
                timeout_secs: 15,
            },
        }
    }
}

fn parse_env_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}
