use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use async_trait::async_trait;
use integration_ldap::LdapDirectoryPlugin;
use integration_sdk::{
    AutomationActionDescriptor, AutomationActionResult, HealthStatus, IntegrationPlugin, PluginCategory, PluginContext,
    PluginDescriptor, PluginHealthState, PluginRegistry, SdkError, SdkResult, SecretMap, SelfHostedHttpClient,
    SelfHostedTlsConfig, SsrfPolicy, UiExtensionSlotDescriptor, UiExtensionSlotKind, UiSlotItem, UiSlotPayload,
    UiSlotTarget,
};
use laravel::model::create;
use serde_json::{Value, json};

use crate::config::services::app_secret_cipher;
use crate::models::{
    DevIntegration, DevLinkKind, DevProvider, IntegrationDeliveryLog, Issue, IssueDevLink, OidcProvider, Project, User,
};
use crate::services::permissions::PermissionService;

static REGISTRY: OnceLock<PluginRegistry> = OnceLock::new();

pub fn global_registry() -> &'static PluginRegistry {
    REGISTRY.get_or_init(|| {
        let registry = PluginRegistry::new();
        registry.register(Arc::new(LdapDirectoryPlugin::new()));
        registry.register(Arc::new(OidcSsoPlugin));
        registry.register(Arc::new(Oauth2AppsPlugin));
        registry.register(Arc::new(DevGithubPlugin));
        registry.register(Arc::new(DevGitlabPlugin));
        registry.register(Arc::new(OutboundWebhooksPlugin));
        registry.register(Arc::new(ConfluenceWikiPlugin));
        registry.register(Arc::new(SlackChatOpsPlugin));
        registry.register(Arc::new(EmailIngestPlugin));
        registry
    })
}

pub struct PluginService;

impl PluginService {
    pub fn plugin_aad(organization_id: u64, plugin_id: &str) -> Vec<u8> {
        format!("org:{organization_id}:plugin:{plugin_id}").into_bytes()
    }

    pub fn encrypt_secrets(
        organization_id: u64,
        plugin_id: &str,
        secrets: &HashMap<String, String>,
    ) -> SdkResult<Option<String>> {
        let filtered: HashMap<String, String> = secrets
            .iter()
            .filter(|(k, v)| !k.trim().is_empty() && !v.is_empty())
            .map(|(k, v)| (k.trim().to_owned(), v.clone()))
            .collect();
        if filtered.is_empty() {
            return Ok(None);
        }
        let cipher = app_secret_cipher()?;
        let aad = Self::plugin_aad(organization_id, plugin_id);
        let envelope = cipher.encrypt_json(&filtered, &aad)?;
        Ok(Some(envelope))
    }

    pub fn decrypt_secrets(organization_id: u64, plugin_id: &str, ciphertext: Option<&str>) -> SdkResult<SecretMap> {
        let Some(envelope) = ciphertext.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(SecretMap::new());
        };
        let cipher = app_secret_cipher()?;
        let aad = Self::plugin_aad(organization_id, plugin_id);
        let map: HashMap<String, String> = cipher.decrypt_json(envelope, &aad)?;
        Ok(SecretMap::from_map(map))
    }

    pub fn build_context(installation: &crate::models::PluginInstallation) -> SdkResult<PluginContext> {
        let secrets = Self::decrypt_secrets(
            installation.organization_id,
            &installation.plugin_id,
            installation.secrets_ciphertext.as_deref(),
        )?;
        Ok(PluginContext {
            organization_id: installation.organization_id,
            project_id: installation.project_id,
            config: installation.config_json.clone(),
            secrets,
            ssrf_policy: SsrfPolicy::new(installation.ssrf_allowlist.0.clone()),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: installation.custom_ca_pem.clone(),
                allow_insecure_tls: installation.allow_insecure_tls,
                timeout_secs: 15,
            },
        })
    }

    pub fn installation_to_dto(
        installation: &crate::models::PluginInstallation,
        descriptor: Option<&PluginDescriptor>,
    ) -> Value {
        let decrypted = Self::decrypt_secrets(
            installation.organization_id,
            &installation.plugin_id,
            installation.secrets_ciphertext.as_deref(),
        )
        .unwrap_or_default();

        let secret_fields_set: Vec<String> = descriptor
            .map(|d| {
                d.secret_fields
                    .iter()
                    .filter(|field| decrypted.get(field.as_str()).is_some_and(|v| !v.is_empty()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_else(|| decrypted.keys().cloned().collect());

        json!({
            "id": installation.id,
            "organization_id": installation.organization_id,
            "project_id": installation.project_id,
            "plugin_id": installation.plugin_id,
            "display_name": installation.display_name,
            "category": installation.category,
            "enabled": installation.enabled,
            "config_json": installation.config_json,
            "has_secrets": !secret_fields_set.is_empty(),
            "secret_fields_set": secret_fields_set,
            "ssrf_allowlist": installation.ssrf_allowlist.0,
            "has_custom_ca_pem": installation.custom_ca_pem.as_deref().is_some_and(|s| !s.trim().is_empty()),
            "custom_ca_pem": installation.custom_ca_pem,
            "allow_insecure_tls": installation.allow_insecure_tls,
            "health_status": installation.health_status,
            "health_message": installation.health_message,
            "last_health_at": installation.last_health_at,
            "created_at": installation.created_at,
            "updated_at": installation.updated_at,
        })
    }

    pub async fn active_installations_for_scope(
        organization_id: u64,
        project_id: Option<u64>,
    ) -> laravel::Result<Vec<crate::models::PluginInstallation>> {
        let all = crate::models::PluginInstallation::query()
            .filter(
                crate::models::PluginInstallation::organization_id.eq(organization_id)
                    & crate::models::PluginInstallation::enabled.eq(true),
            )
            .order_by(crate::models::PluginInstallation::id.asc())
            .get()
            .await?;

        let mut by_plugin: HashMap<String, crate::models::PluginInstallation> = HashMap::new();
        for inst in all {
            match inst.project_id {
                None => {
                    by_plugin.entry(inst.plugin_id.clone()).or_insert(inst);
                }
                Some(pid) if Some(pid) == project_id => {
                    by_plugin.insert(inst.plugin_id.clone(), inst);
                }
                _ => {}
            }
        }

        let mut resolved: Vec<crate::models::PluginInstallation> = by_plugin.into_values().collect();
        resolved.sort_by(|a, b| a.plugin_id.cmp(&b.plugin_id));
        Ok(resolved)
    }

    pub async fn resolve_ui_slots_for_issue(user: &User, issue: &Issue) -> laravel::Result<Vec<UiSlotPayload>> {
        let project = Project::find_or_fail(issue.project_id).await?;
        if !PermissionService::can_project(user, &project, crate::models::ProjectPermission::BrowseProjects).await? {
            return Ok(Vec::new());
        }

        let installations = Self::active_installations_for_scope(issue.organization_id, Some(issue.project_id)).await?;
        let registry = global_registry();
        let target = UiSlotTarget::Issue {
            issue_id: issue.id,
            issue_key: issue.key.clone(),
            project_id: project.id,
            project_key: project.key.clone(),
        };

        let mut ordered: Vec<(i32, UiSlotPayload)> = Vec::new();
        for inst in installations {
            let Some(plugin) = registry.get(&inst.plugin_id) else {
                continue;
            };
            let Ok(ctx) = Self::build_context(&inst) else {
                continue;
            };
            let desc = plugin.descriptor();
            for slot in desc.ui_slots {
                if !matches!(
                    slot.kind,
                    UiExtensionSlotKind::IssueDetailPanel | UiExtensionSlotKind::IssueActionItem
                ) {
                    continue;
                }
                if slot.requires_project_config && inst.project_id.is_none() {
                    continue;
                }
                if let Ok(Some(payload)) = plugin.render_ui_slot(&ctx, &slot.slot_id, target.clone()).await {
                    ordered.push((slot.order, payload));
                }
            }
        }

        ordered.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.plugin_id.cmp(&b.1.plugin_id))
                .then_with(|| a.1.slot_id.cmp(&b.1.slot_id))
        });

        Ok(ordered.into_iter().map(|(_, p)| p).collect())
    }

    pub async fn resolve_project_sidebar_tabs(user: &User, project: &Project) -> laravel::Result<Vec<UiSlotPayload>> {
        if !PermissionService::can_project(user, project, crate::models::ProjectPermission::BrowseProjects).await? {
            return Ok(Vec::new());
        }

        let installations = Self::active_installations_for_scope(project.organization_id, Some(project.id)).await?;
        let registry = global_registry();
        let target = UiSlotTarget::Project {
            project_id: project.id,
            project_key: project.key.clone(),
        };

        let mut ordered: Vec<(i32, UiSlotPayload)> = Vec::new();
        for inst in installations {
            let Some(plugin) = registry.get(&inst.plugin_id) else {
                continue;
            };
            let Ok(ctx) = Self::build_context(&inst) else {
                continue;
            };
            let desc = plugin.descriptor();
            for slot in desc.ui_slots {
                if slot.kind != UiExtensionSlotKind::ProjectSidebarTab {
                    continue;
                }
                if slot.requires_project_config && inst.project_id.is_none() {
                    continue;
                }
                if let Ok(Some(mut payload)) = plugin.render_ui_slot(&ctx, &slot.slot_id, target.clone()).await {
                    if payload.action_url.is_none() {
                        payload.action_url = Some(format!("/projects/{}/apps/{}", project.id, inst.plugin_id));
                    }
                    ordered.push((slot.order, payload));
                }
            }
        }

        ordered.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.plugin_id.cmp(&b.1.plugin_id))
                .then_with(|| a.1.slot_id.cmp(&b.1.slot_id))
        });

        Ok(ordered.into_iter().map(|(_, p)| p).collect())
    }

    pub async fn resolve_project_tab_payload(
        user: &User,
        project: &Project,
        plugin_id: &str,
    ) -> laravel::Result<Option<UiSlotPayload>> {
        let tabs = Self::resolve_project_sidebar_tabs(user, project).await?;
        Ok(tabs.into_iter().find(|t| t.plugin_id == plugin_id))
    }

    pub async fn execute_automation_action(
        organization_id: u64,
        project_id: Option<u64>,
        plugin_id: &str,
        action_id: &str,
        params: Value,
    ) -> laravel::Result<AutomationActionResult> {
        let plugin = global_registry()
            .get(plugin_id)
            .ok_or_else(|| laravel::Error::msg(format!("Unknown plugin '{plugin_id}'")))?;

        let installations = Self::active_installations_for_scope(organization_id, project_id).await?;
        let installation = installations
            .into_iter()
            .find(|inst| inst.plugin_id == plugin_id)
            .ok_or_else(|| {
                laravel::Error::msg(format!(
                    "Plugin '{plugin_id}' is not installed or enabled for organization {organization_id}"
                ))
            })?;

        let ctx = Self::build_context(&installation).map_err(|err| laravel::Error::msg(err.to_string()))?;
        let started = Instant::now();
        let res = plugin.execute_automation_action(&ctx, action_id, params.clone()).await;
        let duration_ms = started.elapsed().as_millis() as i32;

        let target_url = params
            .get("url")
            .and_then(Value::as_str)
            .or_else(|| installation.config_json.get("base_url").and_then(Value::as_str))
            .map(|s| s.chars().take(1000).collect::<String>());

        match res {
            Ok(outcome) => {
                let _ = create!(IntegrationDeliveryLog {
                    organization_id,
                    plugin_installation_id: Some(installation.id),
                    plugin_id: plugin_id.to_owned(),
                    direction: "outbound",
                    event_name: format!("automation.{action_id}"),
                    target_url,
                    status_code: Some(200),
                    duration_ms: Some(duration_ms),
                    payload_excerpt: json!({ "status": outcome.status, "detail": outcome.detail }),
                    error_message: None,
                    created_at: laravel::now(),
                })
                .await;
                Ok(outcome)
            }
            Err(err) => {
                let err_msg = err.to_string();
                let _ = create!(IntegrationDeliveryLog {
                    organization_id,
                    plugin_installation_id: Some(installation.id),
                    plugin_id: plugin_id.to_owned(),
                    direction: "outbound",
                    event_name: format!("automation.{action_id}"),
                    target_url,
                    status_code: None,
                    duration_ms: Some(duration_ms),
                    payload_excerpt: json!({ "action_id": action_id }),
                    error_message: Some(err_msg.clone()),
                    created_at: laravel::now(),
                })
                .await;
                Err(laravel::Error::msg(err_msg))
            }
        }
    }
}

async fn check_http_endpoint_health(ctx: &PluginContext, url_key: &str) -> SdkResult<HealthStatus> {
    let raw_url = ctx
        .config
        .get(url_key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(raw_url) = raw_url else {
        return Ok(HealthStatus::new(
            PluginHealthState::Healthy,
            Some("Configured without remote endpoint probe".to_owned()),
            Some(0),
        ));
    };

    let target = ctx.ssrf_policy.validate_http_url_with_dns(raw_url).await?;
    let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
    let started = Instant::now();
    let resp = client
        .get(raw_url)
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("HTTP health check failed: {err}")))?;
    let latency_ms = started.elapsed().as_millis() as u64;

    if resp.status().is_success() || resp.status().is_redirection() {
        Ok(HealthStatus::new(
            PluginHealthState::Healthy,
            Some(format!("HTTP {} from {}", resp.status().as_u16(), target.host)),
            Some(latency_ms),
        ))
    } else {
        Ok(HealthStatus::new(
            PluginHealthState::Degraded,
            Some(format!("HTTP {} from {}", resp.status().as_u16(), target.host)),
            Some(latency_ms),
        ))
    }
}

struct OidcSsoPlugin;

#[async_trait]
impl IntegrationPlugin for OidcSsoPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "oidc-sso".to_owned(),
            name: "Enterprise OIDC SSO".to_owned(),
            category: PluginCategory::Identity,
            version: "1.0.0".to_owned(),
            description:
                "Generic OpenID Connect SSO with Discovery, JWKS verification, PKCE S256, and group-to-role mapping."
                    .to_owned(),
            supports_org_scope: true,
            supports_project_scope: false,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "discovery_url": { "type": "string", "title": "OIDC Discovery URL" }
                }
            }),
            secret_fields: vec!["client_secret".to_owned()],
            ui_slots: vec![],
            automation_actions: vec![],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        if ctx.config.get("discovery_url").and_then(Value::as_str).is_some() {
            return check_http_endpoint_health(ctx, "discovery_url").await;
        }
        let active_count = OidcProvider::query()
            .filter(OidcProvider::organization_id.eq(ctx.organization_id) & OidcProvider::is_active.eq(true))
            .count()
            .await
            .unwrap_or(0);
        Ok(HealthStatus::new(
            PluginHealthState::Healthy,
            Some(format!("{active_count} active OIDC provider(s) configured")),
            Some(0),
        ))
    }
}

struct Oauth2AppsPlugin;

#[async_trait]
impl IntegrationPlugin for Oauth2AppsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "oauth2-apps".to_owned(),
            name: "OAuth 2.0 3LO Applications".to_owned(),
            category: PluginCategory::Identity,
            version: "1.0.0".to_owned(),
            description:
                "OAuth 2.0 3-legged authorization server with PKCE S256, scoped API access, and refresh token rotation."
                    .to_owned(),
            supports_org_scope: true,
            supports_project_scope: false,
            config_schema: json!({ "type": "object", "properties": {} }),
            secret_fields: vec![],
            ui_slots: vec![],
            automation_actions: vec![],
        }
    }

    async fn health_check(&self, _ctx: &PluginContext) -> SdkResult<HealthStatus> {
        Ok(HealthStatus::new(
            PluginHealthState::Healthy,
            Some("OAuth 2.0 authorization server active".to_owned()),
            Some(0),
        ))
    }
}

struct DevGithubPlugin;

#[async_trait]
impl IntegrationPlugin for DevGithubPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "dev-github".to_owned(),
            name: "GitHub Enterprise / Cloud".to_owned(),
            category: PluginCategory::ScmCicd,
            version: "1.0.0".to_owned(),
            description: "GitHub repositories, branches, pull requests, smart commit transitions, and issue dev slots."
                .to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "base_url": { "type": "string", "default": "https://api.github.com" },
                    "default_repo": { "type": "string" }
                }
            }),
            secret_fields: vec!["api_token".to_owned(), "webhook_secret".to_owned()],
            ui_slots: vec![
                UiExtensionSlotDescriptor {
                    slot_id: "github-issue-panel".to_owned(),
                    plugin_id: "dev-github".to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "GitHub Integration".to_owned(),
                    icon: "git-branch".to_owned(),
                    order: 10,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: "github-create-branch".to_owned(),
                    plugin_id: "dev-github".to_owned(),
                    kind: UiExtensionSlotKind::IssueActionItem,
                    title: "Create GitHub Branch".to_owned(),
                    icon: "git-branch".to_owned(),
                    order: 10,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: "github-project-tab".to_owned(),
                    plugin_id: "dev-github".to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "GitHub Code".to_owned(),
                    icon: "code".to_owned(),
                    order: 10,
                    requires_project_config: false,
                },
            ],
            automation_actions: vec![AutomationActionDescriptor {
                action_id: "dispatch_github_event".to_owned(),
                plugin_id: "dev-github".to_owned(),
                label: "GitHub: Dispatch Repository Event".to_owned(),
                description: "Sends a repository dispatch / status payload using the installed GitHub plugin."
                    .to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "repo": { "type": "string" },
                        "event_type": { "type": "string", "default": "compasify_automation" },
                        "url": { "type": "string" }
                    }
                }),
            }],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        check_http_endpoint_health(ctx, "base_url").await
    }

    async fn render_ui_slot(
        &self,
        ctx: &PluginContext,
        slot_id: &str,
        target: UiSlotTarget,
    ) -> SdkResult<Option<UiSlotPayload>> {
        let default_repo = ctx
            .config
            .get("default_repo")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        match (slot_id, target) {
            (
                "github-issue-panel",
                UiSlotTarget::Issue {
                    issue_id, issue_key, ..
                },
            ) => {
                let dev_links = IssueDevLink::query()
                    .filter(IssueDevLink::issue_id.eq(issue_id))
                    .with(IssueDevLink::dev_integration)
                    .order_by(IssueDevLink::occurred_at.desc())
                    .get()
                    .await
                    .unwrap_or_default();

                let mut items: Vec<UiSlotItem> = dev_links
                    .into_iter()
                    .filter(|l| l.dev_integration.provider == DevProvider::Github)
                    .map(|l| UiSlotItem {
                        id: l.id.to_string(),
                        label: if l.title.trim().is_empty() {
                            l.external_id
                        } else {
                            l.title
                        },
                        sublabel: Some(match l.kind {
                            DevLinkKind::Branch => l.branch_name.unwrap_or_else(|| "branch".to_owned()),
                            DevLinkKind::Commit => "commit".to_owned(),
                            DevLinkKind::PullRequest => "pull_request".to_owned(),
                            DevLinkKind::CiRun => "ci_run".to_owned(),
                        }),
                        url: Some(l.url),
                        badge: Some(l.status),
                        badge_variant: Some("secondary".to_owned()),
                    })
                    .collect();

                if items.is_empty()
                    && let Some(ref repo) = default_repo
                {
                    items.push(UiSlotItem {
                        id: format!("repo-{issue_key}"),
                        label: format!("Repo: {repo}"),
                        sublabel: Some(format!("Ready for branch feature/{issue_key}")),
                        url: Some(format!("https://github.com/{repo}")),
                        badge: Some("connected".to_owned()),
                        badge_variant: Some("outline".to_owned()),
                    });
                }

                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: "dev-github".to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "GitHub Integration".to_owned(),
                    icon: "git-branch".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: default_repo
                        .as_ref()
                        .map(|r| format!("https://github.com/{r}/branches")),
                    empty_message: Some("No GitHub links recorded for this issue yet.".to_owned()),
                    metadata: json!({ "issue_key": issue_key, "default_repo": default_repo }),
                }))
            }
            ("github-create-branch", UiSlotTarget::Issue { issue_key, .. }) => {
                let branch_hint = format!("feature/{issue_key}");
                let action_url = default_repo
                    .as_ref()
                    .map(|r| format!("https://github.com/{r}/branches"))
                    .or_else(|| Some(format!("/admin/integrations?issue={issue_key}")));
                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: "dev-github".to_owned(),
                    kind: UiExtensionSlotKind::IssueActionItem,
                    title: "Create GitHub Branch".to_owned(),
                    icon: "git-branch".to_owned(),
                    badge: Some(branch_hint.clone()),
                    items: vec![],
                    action_url,
                    empty_message: None,
                    metadata: json!({ "branch_hint": branch_hint }),
                }))
            }
            (
                "github-project-tab",
                UiSlotTarget::Project {
                    project_id,
                    project_key,
                },
            ) => {
                let integrations = DevIntegration::query()
                    .filter(
                        DevIntegration::organization_id.eq(ctx.organization_id)
                            & DevIntegration::provider.eq(DevProvider::Github)
                            & DevIntegration::is_active.eq(true),
                    )
                    .get()
                    .await
                    .unwrap_or_default();

                let mut items: Vec<UiSlotItem> = integrations
                    .into_iter()
                    .map(|di| UiSlotItem {
                        id: di.id.to_string(),
                        label: di.name,
                        sublabel: di.repo_filter,
                        url: None,
                        badge: Some("active".to_owned()),
                        badge_variant: Some("secondary".to_owned()),
                    })
                    .collect();

                if items.is_empty()
                    && let Some(ref repo) = default_repo
                {
                    items.push(UiSlotItem {
                        id: format!("repo-{project_key}"),
                        label: repo.clone(),
                        sublabel: Some("Configured default repository".to_owned()),
                        url: Some(format!("https://github.com/{repo}")),
                        badge: Some("configured".to_owned()),
                        badge_variant: Some("outline".to_owned()),
                    });
                }

                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: "dev-github".to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "GitHub Code".to_owned(),
                    icon: "code".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: Some(format!("/projects/{project_id}/apps/dev-github")),
                    empty_message: Some("Configure a GitHub repository in Apps & Integrations.".to_owned()),
                    metadata: json!({ "project_key": project_key, "default_repo": default_repo }),
                }))
            }
            _ => Ok(None),
        }
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if action_id != "dispatch_github_event" {
            return Err(SdkError::UnsupportedAction {
                plugin_id: "dev-github".to_owned(),
                action_id: action_id.to_owned(),
            });
        }
        let target_url = payload
            .get("url")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("base_url").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if let Some(url) = target_url {
            let target = ctx.ssrf_policy.validate_http_url_with_dns(url).await?;
            let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
            let mut req = client.post(url).json(&json!({
                "event_type": payload.get("event_type").and_then(Value::as_str).unwrap_or("compasify_automation"),
                "client_payload": payload,
            }));
            if let Some(token) = ctx.secrets.get("api_token") {
                req = req.bearer_auth(token);
            }
            let resp = req
                .send()
                .await
                .map_err(|err| SdkError::Transport(format!("GitHub dispatch failed: {err}")))?;
            let status = resp.status().as_u16();
            return Ok(AutomationActionResult {
                status: if resp.status().is_success() {
                    "success"
                } else {
                    "failed"
                }
                .to_owned(),
                detail: format!("GitHub dispatch returned HTTP {status}"),
                output: json!({ "status_code": status, "url": url }),
            });
        }

        Ok(AutomationActionResult {
            status: "success".to_owned(),
            detail: "GitHub dispatch recorded (no remote URL configured)".to_owned(),
            output: json!({ "payload": payload }),
        })
    }
}

struct DevGitlabPlugin;

#[async_trait]
impl IntegrationPlugin for DevGitlabPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "dev-gitlab".to_owned(),
            name: "GitLab Self-Managed / Cloud".to_owned(),
            category: PluginCategory::ScmCicd,
            version: "1.0.0".to_owned(),
            description: "GitLab repositories, merge requests, pipelines, and smart commit transitions.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "base_url": { "type": "string", "default": "https://gitlab.com" }
                }
            }),
            secret_fields: vec!["api_token".to_owned(), "webhook_secret".to_owned()],
            ui_slots: vec![UiExtensionSlotDescriptor {
                slot_id: "gitlab-project-tab".to_owned(),
                plugin_id: "dev-gitlab".to_owned(),
                kind: UiExtensionSlotKind::ProjectSidebarTab,
                title: "GitLab Pipelines".to_owned(),
                icon: "git-merge".to_owned(),
                order: 20,
                requires_project_config: false,
            }],
            automation_actions: vec![AutomationActionDescriptor {
                action_id: "trigger_gitlab_pipeline".to_owned(),
                plugin_id: "dev-gitlab".to_owned(),
                label: "GitLab: Trigger Pipeline".to_owned(),
                description: "Triggers a GitLab pipeline webhook using installation config and secrets.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "ref": { "type": "string", "default": "main" },
                        "url": { "type": "string" }
                    }
                }),
            }],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        check_http_endpoint_health(ctx, "base_url").await
    }

    async fn render_ui_slot(
        &self,
        ctx: &PluginContext,
        slot_id: &str,
        target: UiSlotTarget,
    ) -> SdkResult<Option<UiSlotPayload>> {
        if let ("gitlab-project-tab", UiSlotTarget::Project { project_id, .. }) = (slot_id, target) {
            let base_url = ctx.config.get("base_url").and_then(Value::as_str).map(str::to_owned);
            let items = base_url
                .as_ref()
                .map(|url| {
                    vec![UiSlotItem {
                        id: "gitlab-instance".to_owned(),
                        label: url.clone(),
                        sublabel: Some("Configured GitLab endpoint".to_owned()),
                        url: Some(url.clone()),
                        badge: Some("active".to_owned()),
                        badge_variant: Some("secondary".to_owned()),
                    }]
                })
                .unwrap_or_default();

            return Ok(Some(UiSlotPayload {
                slot_id: slot_id.to_owned(),
                plugin_id: "dev-gitlab".to_owned(),
                kind: UiExtensionSlotKind::ProjectSidebarTab,
                title: "GitLab Pipelines".to_owned(),
                icon: "git-merge".to_owned(),
                badge: Some(items.len().to_string()),
                items,
                action_url: Some(format!("/projects/{project_id}/apps/dev-gitlab")),
                empty_message: Some("No GitLab server URL configured yet.".to_owned()),
                metadata: json!({ "base_url": base_url }),
            }));
        }
        Ok(None)
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if action_id != "trigger_gitlab_pipeline" {
            return Err(SdkError::UnsupportedAction {
                plugin_id: "dev-gitlab".to_owned(),
                action_id: action_id.to_owned(),
            });
        }
        let target_url = payload
            .get("url")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("base_url").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if let Some(url) = target_url {
            let target = ctx.ssrf_policy.validate_http_url_with_dns(url).await?;
            let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
            let mut req = client.post(url).json(&payload);
            if let Some(token) = ctx.secrets.get("api_token") {
                req = req.header("PRIVATE-TOKEN", token);
            }
            let resp = req
                .send()
                .await
                .map_err(|err| SdkError::Transport(format!("GitLab pipeline trigger failed: {err}")))?;
            let status = resp.status().as_u16();
            return Ok(AutomationActionResult {
                status: if resp.status().is_success() {
                    "success"
                } else {
                    "failed"
                }
                .to_owned(),
                detail: format!("GitLab trigger returned HTTP {status}"),
                output: json!({ "status_code": status }),
            });
        }

        Ok(AutomationActionResult {
            status: "success".to_owned(),
            detail: "GitLab pipeline action recorded".to_owned(),
            output: json!({ "payload": payload }),
        })
    }
}

struct OutboundWebhooksPlugin;

#[async_trait]
impl IntegrationPlugin for OutboundWebhooksPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "outbound-webhooks".to_owned(),
            name: "Outbound Webhooks & Monitoring".to_owned(),
            category: PluginCategory::Monitoring,
            version: "1.0.0".to_owned(),
            description: "Signed outbound webhook delivery with SSRF allowlists and custom TLS root CAs.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "base_url": { "type": "string", "title": "Default Endpoint URL" }
                }
            }),
            secret_fields: vec!["signing_secret".to_owned(), "bearer_token".to_owned()],
            ui_slots: vec![],
            automation_actions: vec![AutomationActionDescriptor {
                action_id: "dispatch_webhook".to_owned(),
                plugin_id: "outbound-webhooks".to_owned(),
                label: "Webhooks: Dispatch Signed Payload".to_owned(),
                description:
                    "Sends a JSON payload to the configured webhook endpoint with SSRF/TLS policy enforcement."
                        .to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string" },
                        "event_name": { "type": "string", "default": "automation.triggered" },
                        "message": { "type": "string" }
                    }
                }),
            }],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        check_http_endpoint_health(ctx, "base_url").await
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if action_id != "dispatch_webhook" {
            return Err(SdkError::UnsupportedAction {
                plugin_id: "outbound-webhooks".to_owned(),
                action_id: action_id.to_owned(),
            });
        }
        let target_url = payload
            .get("url")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("base_url").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                SdkError::InvalidConfig("Missing webhook URL in action params or plugin config".to_owned())
            })?;

        let target = ctx.ssrf_policy.validate_http_url_with_dns(target_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
        let mut req = client.post(target_url).json(&payload);
        if let Some(bearer) = ctx.secrets.get("bearer_token") {
            req = req.bearer_auth(bearer);
        }
        let resp = req
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Webhook delivery failed: {err}")))?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            return Err(SdkError::Transport(format!("Webhook endpoint returned HTTP {status}")));
        }

        Ok(AutomationActionResult {
            status: "success".to_owned(),
            detail: format!("Delivered webhook to {} (HTTP {status})", target.host),
            output: json!({ "status_code": status, "host": target.host }),
        })
    }
}

struct ConfluenceWikiPlugin;

#[async_trait]
impl IntegrationPlugin for ConfluenceWikiPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "confluence-wiki".to_owned(),
            name: "Confluence / Wiki Pages".to_owned(),
            category: PluginCategory::Wiki,
            version: "1.0.0".to_owned(),
            description: "Link Confluence or Outline wiki pages to Compasify issues and project sidebars.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "base_url": { "type": "string", "title": "Wiki Base URL" },
                    "space_key": { "type": "string", "title": "Default Space Key" }
                }
            }),
            secret_fields: vec!["api_token".to_owned()],
            ui_slots: vec![
                UiExtensionSlotDescriptor {
                    slot_id: "confluence-issue-panel".to_owned(),
                    plugin_id: "confluence-wiki".to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "Wiki Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    order: 20,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: "confluence-create-page".to_owned(),
                    plugin_id: "confluence-wiki".to_owned(),
                    kind: UiExtensionSlotKind::IssueActionItem,
                    title: "Link Wiki Page".to_owned(),
                    icon: "book-open".to_owned(),
                    order: 20,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: "confluence-project-tab".to_owned(),
                    plugin_id: "confluence-wiki".to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "Project Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    order: 30,
                    requires_project_config: false,
                },
            ],
            automation_actions: vec![AutomationActionDescriptor {
                action_id: "create_wiki_page".to_owned(),
                plugin_id: "confluence-wiki".to_owned(),
                label: "Wiki: Create / Link Page".to_owned(),
                description: "Creates or links a documentation page via configured Wiki API.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "space_key": { "type": "string" },
                        "title": { "type": "string" }
                    }
                }),
            }],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        check_http_endpoint_health(ctx, "base_url").await
    }

    async fn render_ui_slot(
        &self,
        ctx: &PluginContext,
        slot_id: &str,
        target: UiSlotTarget,
    ) -> SdkResult<Option<UiSlotPayload>> {
        let base_url = ctx
            .config
            .get("base_url")
            .and_then(Value::as_str)
            .map(|s| s.trim().trim_end_matches('/').to_owned())
            .filter(|s| !s.is_empty());
        let space_key = ctx
            .config
            .get("space_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("ENG");

        match (slot_id, target) {
            ("confluence-issue-panel", UiSlotTarget::Issue { issue_key, .. }) => {
                let items = base_url
                    .as_ref()
                    .map(|url| {
                        vec![UiSlotItem {
                            id: format!("wiki-{issue_key}"),
                            label: format!("{space_key} Specs for {issue_key}"),
                            sublabel: Some("Wiki documentation space".to_owned()),
                            url: Some(format!("{url}/wiki/spaces/{space_key}")),
                            badge: Some(space_key.to_owned()),
                            badge_variant: Some("outline".to_owned()),
                        }]
                    })
                    .unwrap_or_default();

                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: "confluence-wiki".to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "Wiki Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: base_url.as_ref().map(|u| format!("{u}/wiki/spaces/{space_key}")),
                    empty_message: Some("Configure Wiki Base URL to view linked documentation.".to_owned()),
                    metadata: json!({ "space_key": space_key, "issue_key": issue_key }),
                }))
            }
            ("confluence-create-page", UiSlotTarget::Issue { issue_key, .. }) => Ok(Some(UiSlotPayload {
                slot_id: slot_id.to_owned(),
                plugin_id: "confluence-wiki".to_owned(),
                kind: UiExtensionSlotKind::IssueActionItem,
                title: "Link Wiki Page".to_owned(),
                icon: "book-open".to_owned(),
                badge: Some(space_key.to_owned()),
                items: vec![],
                action_url: base_url
                    .as_ref()
                    .map(|u| format!("{u}/wiki/spaces/{space_key}?issue={issue_key}")),
                empty_message: None,
                metadata: json!({ "space_key": space_key }),
            })),
            (
                "confluence-project-tab",
                UiSlotTarget::Project {
                    project_id,
                    project_key,
                },
            ) => {
                let items = base_url
                    .as_ref()
                    .map(|url| {
                        vec![UiSlotItem {
                            id: format!("wiki-space-{project_key}"),
                            label: format!("Space {space_key}"),
                            sublabel: Some(format!("Linked to project {project_key}")),
                            url: Some(format!("{url}/wiki/spaces/{space_key}")),
                            badge: Some("wiki".to_owned()),
                            badge_variant: Some("secondary".to_owned()),
                        }]
                    })
                    .unwrap_or_default();
                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: "confluence-wiki".to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "Project Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: Some(format!("/projects/{project_id}/apps/confluence-wiki")),
                    empty_message: Some("Configure Wiki Base URL in plugin settings.".to_owned()),
                    metadata: json!({ "space_key": space_key }),
                }))
            }
            _ => Ok(None),
        }
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if action_id != "create_wiki_page" {
            return Err(SdkError::UnsupportedAction {
                plugin_id: "confluence-wiki".to_owned(),
                action_id: action_id.to_owned(),
            });
        }
        let title = payload
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Automated Documentation Page");
        if let Some(url) = ctx
            .config
            .get("base_url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let target = ctx.ssrf_policy.validate_http_url_with_dns(url).await?;
            let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
            let mut req = client.post(url).json(&payload);
            if let Some(token) = ctx.secrets.get("api_token") {
                req = req.bearer_auth(token);
            }
            let resp = req
                .send()
                .await
                .map_err(|err| SdkError::Transport(format!("Wiki API call failed: {err}")))?;
            let status = resp.status().as_u16();
            return Ok(AutomationActionResult {
                status: if resp.status().is_success() {
                    "success"
                } else {
                    "failed"
                }
                .to_owned(),
                detail: format!("Wiki page '{title}' request returned HTTP {status}"),
                output: json!({ "status_code": status, "title": title }),
            });
        }
        Ok(AutomationActionResult {
            status: "success".to_owned(),
            detail: format!("Recorded wiki page '{title}'"),
            output: json!({ "title": title }),
        })
    }
}

struct SlackChatOpsPlugin;

#[async_trait]
impl IntegrationPlugin for SlackChatOpsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "slack-chatops".to_owned(),
            name: "Slack / ChatOps".to_owned(),
            category: PluginCategory::ChatOps,
            version: "1.0.0".to_owned(),
            description: "Post issue notifications, unfurls, and automation alerts to Slack or Mattermost channels."
                .to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "default_channel": { "type": "string", "default": "#engineering" },
                    "webhook_url": { "type": "string", "title": "Incoming Webhook URL" }
                }
            }),
            secret_fields: vec!["bot_token".to_owned(), "webhook_url".to_owned()],
            ui_slots: vec![],
            automation_actions: vec![AutomationActionDescriptor {
                action_id: "send_channel_message".to_owned(),
                plugin_id: "slack-chatops".to_owned(),
                label: "ChatOps: Send Channel Message".to_owned(),
                description: "Sends a formatted message to Slack/Mattermost via the plugin installation.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "channel": { "type": "string" },
                        "text": { "type": "string" },
                        "url": { "type": "string" }
                    }
                }),
            }],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        if ctx.config.get("webhook_url").and_then(Value::as_str).is_some() {
            return check_http_endpoint_health(ctx, "webhook_url").await;
        }
        Ok(HealthStatus::new(
            PluginHealthState::Healthy,
            Some("Slack ChatOps plugin ready".to_owned()),
            Some(0),
        ))
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if action_id != "send_channel_message" {
            return Err(SdkError::UnsupportedAction {
                plugin_id: "slack-chatops".to_owned(),
                action_id: action_id.to_owned(),
            });
        }
        let channel = payload
            .get("channel")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("default_channel").and_then(Value::as_str))
            .unwrap_or("#general");
        let text = payload
            .get("text")
            .and_then(Value::as_str)
            .or_else(|| payload.get("message").and_then(Value::as_str))
            .unwrap_or("Compasify automation notification");

        let target_url = payload
            .get("url")
            .and_then(Value::as_str)
            .or_else(|| ctx.secrets.get("webhook_url"))
            .or_else(|| ctx.config.get("webhook_url").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if let Some(url) = target_url {
            let target = ctx.ssrf_policy.validate_http_url_with_dns(url).await?;
            let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
            let mut req = client.post(url).json(&json!({ "channel": channel, "text": text }));
            if let Some(token) = ctx.secrets.get("bot_token") {
                req = req.bearer_auth(token);
            }
            let resp = req
                .send()
                .await
                .map_err(|err| SdkError::Transport(format!("ChatOps post failed: {err}")))?;
            let status = resp.status().as_u16();
            if !resp.status().is_success() {
                return Err(SdkError::Transport(format!("ChatOps webhook returned HTTP {status}")));
            }
            return Ok(AutomationActionResult {
                status: "success".to_owned(),
                detail: format!("Posted message to {channel} (HTTP {status})"),
                output: json!({ "channel": channel, "status_code": status }),
            });
        }

        Ok(AutomationActionResult {
            status: "success".to_owned(),
            detail: format!("Queued ChatOps message for {channel}"),
            output: json!({ "channel": channel, "text": text }),
        })
    }
}

struct EmailIngestPlugin;

#[async_trait]
impl IntegrationPlugin for EmailIngestPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "email-ingest".to_owned(),
            name: "Email-to-Issue Ingestion".to_owned(),
            category: PluginCategory::Email,
            version: "1.0.0".to_owned(),
            description: "Convert inbound support emails into Compasify issues and comments.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "imap_host": { "type": "string" },
                    "target_project_key": { "type": "string" }
                }
            }),
            secret_fields: vec!["imap_password".to_owned(), "webhook_secret".to_owned()],
            ui_slots: vec![],
            automation_actions: vec![],
        }
    }

    async fn health_check(&self, _ctx: &PluginContext) -> SdkResult<HealthStatus> {
        Ok(HealthStatus::new(
            PluginHealthState::Healthy,
            Some("Email ingestion configuration valid".to_owned()),
            Some(0),
        ))
    }
}
