use std::fmt;

use integration_sdk::{
    DirectoryAttributeMap, DirectoryFlavor, DirectoryProviderConfig, DirectorySecrets, DirectoryTlsMode,
    SelfHostedTlsConfig, SsrfPolicy,
};

/// Default directory configuration loaded at runtime from environment variables.
///
/// Secrets (`bind_password`) are always redacted in `Debug` output and never serialized
/// into sanitized frontend configuration payloads.
#[derive(Clone, PartialEq, Eq)]
pub struct LdapEnvDefaults {
    pub ldap_url: Option<String>,
    pub base_dn: Option<String>,
    pub bind_dn: Option<String>,
    pub bind_password: Option<String>,
    pub starttls: Option<bool>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: bool,
    pub user_filter: Option<String>,
    pub group_filter: Option<String>,
    pub user_search_base: Option<String>,
    pub group_search_base: Option<String>,
}

impl fmt::Debug for LdapEnvDefaults {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LdapEnvDefaults")
            .field("ldap_url", &self.ldap_url)
            .field("base_dn", &self.base_dn)
            .field("bind_dn", &self.bind_dn)
            .field("bind_password", &self.bind_password.as_ref().map(|_| "[REDACTED]"))
            .field("starttls", &self.starttls)
            .field(
                "custom_ca_pem",
                &self.custom_ca_pem.as_ref().map(|p| format!("[PEM len={}]", p.len())),
            )
            .field("allow_insecure_tls", &self.allow_insecure_tls)
            .field("user_filter", &self.user_filter)
            .field("group_filter", &self.group_filter)
            .field("user_search_base", &self.user_search_base)
            .field("group_search_base", &self.group_search_base)
            .finish()
    }
}

impl LdapEnvDefaults {
    /// Reads LDAP defaults from process environment variables at runtime.
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads LDAP defaults from a custom key-lookup closure (useful for deterministic unit tests).
    pub fn from_lookup<F>(mut lookup: F) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let read_non_empty =
            |val: Option<String>| -> Option<String> { val.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) };

        let ldap_url = read_non_empty(lookup("LDAP_URL"));
        let base_dn = read_non_empty(lookup("LDAP_BASE_DN"));
        let bind_dn = read_non_empty(lookup("LDAP_USERNAME"));
        let bind_password = lookup("LDAP_PASSWORD").filter(|s| !s.is_empty());
        let starttls = read_non_empty(lookup("LDAP_STARTTLS")).and_then(|v| parse_env_bool(&v));
        let custom_ca_pem = read_non_empty(lookup("LDAP_CA_CERT_PEM"));
        let allow_insecure_tls = read_non_empty(lookup("LDAP_ALLOW_INSECURE_TLS"))
            .and_then(|v| parse_env_bool(&v))
            .unwrap_or(false);
        let user_filter = read_non_empty(lookup("LDAP_USER_FILTER"));
        let group_filter = read_non_empty(lookup("LDAP_GROUP_FILTER"));
        let user_search_base = read_non_empty(lookup("LDAP_USER_SEARCH_BASE"));
        let group_search_base = read_non_empty(lookup("LDAP_GROUP_SEARCH_BASE"));

        Self {
            ldap_url,
            base_dn,
            bind_dn,
            bind_password,
            starttls,
            custom_ca_pem,
            allow_insecure_tls,
            user_filter,
            group_filter,
            user_search_base,
            group_search_base,
        }
    }

    /// Resolves the effective [`DirectoryTlsMode`] from `ldap_url` and `LDAP_STARTTLS`.
    pub fn resolved_tls_mode(&self) -> DirectoryTlsMode {
        if let Some(url) = self.ldap_url.as_deref()
            && url.to_ascii_lowercase().starts_with("ldaps://")
        {
            return DirectoryTlsMode::Ldaps;
        }
        match self.starttls {
            Some(true) => DirectoryTlsMode::StartTls,
            Some(false) => DirectoryTlsMode::None,
            None => DirectoryTlsMode::StartTls,
        }
    }

    /// Returns `true` when minimum required fields (`LDAP_URL` and `LDAP_BASE_DN`) are present.
    pub fn is_configured(&self) -> bool {
        self.ldap_url.is_some() && self.base_dn.is_some()
    }

    /// Returns a sanitized non-secret JSON summary safe for admin UI prefill props.
    /// Never includes `LDAP_PASSWORD`.
    pub fn to_sanitized_json(&self) -> serde_json::Value {
        serde_json::json!({
            "configured": self.is_configured(),
            "ldap_url": self.ldap_url,
            "base_dn": self.base_dn,
            "bind_dn": self.bind_dn,
            "has_bind_password": self.bind_password.is_some(),
            "tls_mode": self.resolved_tls_mode(),
            "has_custom_ca_pem": self.custom_ca_pem.is_some(),
            "allow_insecure_tls": self.allow_insecure_tls,
            "user_filter": self.user_filter.clone().unwrap_or_else(|| "(objectClass=inetOrgPerson)".to_owned()),
            "group_filter": self.group_filter.clone().unwrap_or_else(|| "(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup)(objectClass=group))".to_owned()),
            "user_search_base": self.user_search_base,
            "group_search_base": self.group_search_base,
        })
    }

    /// Converts environment defaults into a [`DirectoryProviderConfig`] + [`DirectorySecrets`] pair.
    pub fn into_provider_config(
        &self,
        ssrf_allowlist: Vec<String>,
        flavor: DirectoryFlavor,
    ) -> (DirectoryProviderConfig, DirectorySecrets) {
        let cfg = DirectoryProviderConfig {
            ldap_url: self.ldap_url.clone().unwrap_or_default(),
            tls_mode: self.resolved_tls_mode(),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: self.custom_ca_pem.clone(),
                allow_insecure_tls: self.allow_insecure_tls,
                timeout_secs: 15,
            },
            ssrf_policy: SsrfPolicy::new(ssrf_allowlist),
            bind_dn: self.bind_dn.clone().unwrap_or_default(),
            base_dn: self.base_dn.clone().unwrap_or_default(),
            user_search_base: self.user_search_base.clone(),
            user_filter: self
                .user_filter
                .clone()
                .unwrap_or_else(|| "(objectClass=inetOrgPerson)".to_owned()),
            group_search_base: self.group_search_base.clone(),
            group_filter: self.group_filter.clone().unwrap_or_else(|| {
                "(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup)(objectClass=group))"
                    .to_owned()
            }),
            flavor,
            page_size: 500,
            attribute_map: DirectoryAttributeMap::default(),
        };
        let secrets = DirectorySecrets {
            bind_password: self.bind_password.clone().unwrap_or_default(),
        };
        (cfg, secrets)
    }
}

fn parse_env_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}
