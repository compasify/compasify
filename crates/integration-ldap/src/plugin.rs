use async_trait::async_trait;
use integration_sdk::{
    DirectoryAttributeMap, DirectoryConnectionReport, DirectoryFlavor, DirectoryProvider, DirectoryProviderConfig,
    DirectorySecrets, DirectorySnapshot, DirectoryTlsMode, DirectoryUser, HealthStatus, IntegrationPlugin,
    PluginCategory, PluginContext, PluginDescriptor, PluginHealthState, SdkError, SdkResult,
};
use serde::Deserialize;

use crate::client::LdapClient;

pub const LDAP_DIRECTORY_PLUGIN_ID: &str = "ldap-directory";

/// Built-in Compasify plugin providing strictly read-only LDAP / Active Directory
/// authentication and directory user/group synchronization.
#[derive(Debug, Clone, Copy, Default)]
pub struct LdapDirectoryPlugin {
    client: LdapClient,
}

impl LdapDirectoryPlugin {
    /// Creates a new `LdapDirectoryPlugin`.
    pub fn new() -> Self {
        Self {
            client: LdapClient::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct PluginDirectoryConfigPayload {
    ldap_url: String,
    #[serde(default)]
    tls_mode: DirectoryTlsMode,
    #[serde(default)]
    bind_dn: String,
    base_dn: String,
    #[serde(default)]
    user_search_base: Option<String>,
    #[serde(default = "default_user_filter")]
    user_filter: String,
    #[serde(default)]
    group_search_base: Option<String>,
    #[serde(default = "default_group_filter")]
    group_filter: String,
    #[serde(default)]
    flavor: DirectoryFlavor,
    #[serde(default = "default_page_size")]
    page_size: u32,
    #[serde(default)]
    attribute_map: DirectoryAttributeMap,
}

fn default_user_filter() -> String {
    "(objectClass=inetOrgPerson)".to_owned()
}

fn default_group_filter() -> String {
    "(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup)(objectClass=group))"
        .to_owned()
}

fn default_page_size() -> u32 {
    500
}

fn config_from_context(ctx: &PluginContext) -> SdkResult<(DirectoryProviderConfig, DirectorySecrets)> {
    let payload: PluginDirectoryConfigPayload = serde_json::from_value(ctx.config.clone())
        .map_err(|err| SdkError::InvalidConfig(format!("invalid LDAP plugin config: {err}")))?;

    let cfg = DirectoryProviderConfig {
        ldap_url: payload.ldap_url,
        tls_mode: payload.tls_mode,
        tls: ctx.tls.clone(),
        ssrf_policy: ctx.ssrf_policy.clone(),
        bind_dn: payload.bind_dn,
        base_dn: payload.base_dn,
        user_search_base: payload.user_search_base,
        user_filter: payload.user_filter,
        group_search_base: payload.group_search_base,
        group_filter: payload.group_filter,
        flavor: payload.flavor,
        page_size: payload.page_size,
        attribute_map: payload.attribute_map,
    };

    let secrets = DirectorySecrets {
        bind_password: ctx.secrets.get("bind_password").unwrap_or_default().to_owned(),
    };

    Ok((cfg, secrets))
}

#[async_trait]
impl IntegrationPlugin for LdapDirectoryPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: LDAP_DIRECTORY_PLUGIN_ID.to_owned(),
            name: "LDAP / Active Directory (Read-Only)".to_owned(),
            category: PluginCategory::Identity,
            version: "1.0.0".to_owned(),
            description: "Strictly read-only enterprise LDAP, Active Directory, OpenLDAP, and FreeIPA authentication and directory synchronization.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: false,
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["ldap_url", "base_dn"],
                "properties": {
                    "ldap_url": { "type": "string", "title": "LDAP URL" },
                    "tls_mode": { "type": "string", "enum": ["none", "start_tls", "ldaps"], "default": "start_tls" },
                    "bind_dn": { "type": "string", "title": "Bind DN" },
                    "base_dn": { "type": "string", "title": "Base DN" },
                    "user_search_base": { "type": ["string", "null"], "title": "User Search Base" },
                    "user_filter": { "type": "string", "default": "(objectClass=inetOrgPerson)" },
                    "group_search_base": { "type": ["string", "null"], "title": "Group Search Base" },
                    "group_filter": { "type": "string", "default": "(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup)(objectClass=group))" },
                    "flavor": { "type": "string", "enum": ["generic", "active_directory", "open_ldap", "free_ipa"], "default": "generic" },
                    "page_size": { "type": "integer", "minimum": 0, "maximum": 10000, "default": 500 }
                }
            }),
            secret_fields: vec!["bind_password".to_owned()],
            ui_slots: vec![],
            automation_actions: vec![],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        let (cfg, secrets) = config_from_context(ctx)?;
        let report = self.client.test_connection(&cfg, &secrets).await?;

        let (state, message) = if report.reachable && report.bind_ok {
            (
                PluginHealthState::Healthy,
                Some(format!(
                    "Connected{} ({} sample users, {} sample groups)",
                    report
                        .server_banner
                        .as_deref()
                        .map(|b| format!(" to {b}"))
                        .unwrap_or_default(),
                    report.sample_user_count,
                    report.sample_group_count
                )),
            )
        } else if report.reachable {
            (
                PluginHealthState::Degraded,
                Some(
                    report
                        .diagnostics
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "LDAP server reachable but bind failed".to_owned()),
                ),
            )
        } else {
            (
                PluginHealthState::Unhealthy,
                Some(
                    report
                        .diagnostics
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "LDAP server unreachable".to_owned()),
                ),
            )
        };

        Ok(HealthStatus::new(state, message, Some(report.latency_ms)))
    }
}

#[async_trait]
impl DirectoryProvider for LdapDirectoryPlugin {
    async fn test_connection(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
    ) -> SdkResult<DirectoryConnectionReport> {
        self.client.test_connection(cfg, secrets).await
    }

    async fn authenticate_user(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
        username_or_email: &str,
        password: &str,
    ) -> SdkResult<Option<DirectoryUser>> {
        self.client
            .authenticate_user(cfg, secrets, username_or_email, password)
            .await
    }

    async fn list_users_and_groups(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
    ) -> SdkResult<DirectorySnapshot> {
        self.client.list_users_and_groups(cfg, secrets).await
    }
}
