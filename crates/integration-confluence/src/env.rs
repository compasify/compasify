use std::fmt;

use integration_sdk::{PluginContext, SecretMap, SelfHostedTlsConfig, SsrfPolicy};

use crate::types::ConfluenceAuthMode;

/// Default Confluence configuration loaded at runtime from environment variables.
///
/// Secrets (`token`) are always redacted in `Debug` output and never serialized into
/// sanitized frontend configuration payloads.
#[derive(Clone, PartialEq, Eq)]
pub struct ConfluenceEnvDefaults {
    pub url: Option<String>,
    pub token: Option<String>,
    pub username: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: bool,
    pub ssrf_allowlist: Vec<String>,
}

impl fmt::Debug for ConfluenceEnvDefaults {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfluenceEnvDefaults")
            .field("url", &self.url)
            .field("token", &self.token.as_ref().map(|_| "[REDACTED]"))
            .field("username", &self.username)
            .field(
                "custom_ca_pem",
                &self.custom_ca_pem.as_ref().map(|p| format!("[PEM len={}]", p.len())),
            )
            .field("allow_insecure_tls", &self.allow_insecure_tls)
            .field("ssrf_allowlist", &self.ssrf_allowlist)
            .finish()
    }
}

impl ConfluenceEnvDefaults {
    /// Reads Confluence defaults from process environment variables at runtime.
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads Confluence defaults from a custom key-lookup closure (useful for deterministic unit tests).
    pub fn from_lookup<F>(mut lookup: F) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let read_non_empty =
            |val: Option<String>| -> Option<String> { val.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) };

        let url = read_non_empty(lookup("CONFLUENCE_URL"));
        let token = lookup("CONFLUENCE_TOKEN")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let username = read_non_empty(lookup("CONFLUENCE_USERNAME"));
        let custom_ca_pem = read_non_empty(lookup("CONFLUENCE_CA_CERT_PEM"));
        let allow_insecure_tls = read_non_empty(lookup("CONFLUENCE_ALLOW_INSECURE_TLS"))
            .and_then(|v| parse_env_bool(&v))
            .unwrap_or(false);
        let ssrf_allowlist = read_non_empty(lookup("CONFLUENCE_SSRF_ALLOWLIST"))
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        Self {
            url,
            token,
            username,
            custom_ca_pem,
            allow_insecure_tls,
            ssrf_allowlist,
        }
    }

    /// Returns `true` when `CONFLUENCE_URL` is configured.
    pub fn is_configured(&self) -> bool {
        self.url.is_some()
    }

    /// Infers the default authentication mode based on whether `CONFLUENCE_USERNAME` is set.
    pub fn resolved_auth_mode(&self) -> ConfluenceAuthMode {
        if self.username.is_some() {
            ConfluenceAuthMode::BasicAuth
        } else {
            ConfluenceAuthMode::PatBearer
        }
    }

    /// Returns a sanitized non-secret JSON summary safe for admin UI prefill props.
    /// Never includes `CONFLUENCE_TOKEN`.
    pub fn to_sanitized_json(&self) -> serde_json::Value {
        serde_json::json!({
            "configured": self.is_configured(),
            "url": self.url,
            "auth_mode": self.resolved_auth_mode().as_db_str(),
            "username": self.username,
            "has_token": self.token.is_some(),
            "has_custom_ca_pem": self.custom_ca_pem.is_some(),
            "allow_insecure_tls": self.allow_insecure_tls,
            "ssrf_allowlist": self.ssrf_allowlist,
        })
    }

    /// Builds a [`PluginContext`] from these environment defaults and an additional SSRF allowlist.
    pub fn to_plugin_context(&self, ssrf_allowlist: Vec<String>) -> PluginContext {
        let mut combined_allowlist = Vec::new();
        for entry in self.ssrf_allowlist.iter().chain(ssrf_allowlist.iter()) {
            let trimmed = entry.trim();
            if !trimmed.is_empty() && !combined_allowlist.iter().any(|existing| existing == trimmed) {
                combined_allowlist.push(trimmed.to_owned());
            }
        }

        let mut secrets = SecretMap::new();
        if let Some(ref token) = self.token {
            secrets.insert("api_token", token.clone());
        }

        PluginContext {
            organization_id: 0,
            project_id: None,
            config: serde_json::json!({
                "base_url": self.url.clone().unwrap_or_default(),
                "auth_mode": self.resolved_auth_mode(),
                "username": self.username,
            }),
            secrets,
            ssrf_policy: SsrfPolicy::new(combined_allowlist),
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
