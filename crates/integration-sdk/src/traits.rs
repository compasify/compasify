use std::fmt;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::automation::{AutomationActionDescriptor, AutomationActionResult};
use crate::crypto::SecretMap;
use crate::error::{SdkError, SdkResult};
use crate::http_tls::SelfHostedTlsConfig;
use crate::ssrf::SsrfPolicy;
use crate::ui_slots::{UiExtensionSlotDescriptor, UiSlotPayload, UiSlotTarget};

/// High-level functional category for an integration plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginCategory {
    Identity,
    Wiki,
    ScmCicd,
    ChatOps,
    Email,
    Monitoring,
}

/// Runtime health classification for a plugin installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginHealthState {
    Healthy,
    Degraded,
    Unhealthy,
    Unknown,
}

/// Health-check outcome returned by [`IntegrationPlugin::health_check`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthStatus {
    pub state: PluginHealthState,
    pub message: Option<String>,
    pub latency_ms: Option<u64>,
    pub checked_at_iso: String,
}

impl HealthStatus {
    /// Returns an RFC 3339 UTC timestamp string for `checked_at_iso`.
    pub fn now_iso() -> String {
        jiff::Timestamp::now().to_string()
    }

    /// Constructs a `HealthStatus` stamped with the current UTC timestamp.
    pub fn new(state: PluginHealthState, message: Option<String>, latency_ms: Option<u64>) -> Self {
        Self {
            state,
            message,
            latency_ms,
            checked_at_iso: Self::now_iso(),
        }
    }
}

/// Static catalog metadata for an integration plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginDescriptor {
    pub id: String,
    pub name: String,
    pub category: PluginCategory,
    pub version: String,
    pub description: String,
    pub supports_org_scope: bool,
    pub supports_project_scope: bool,
    pub config_schema: serde_json::Value,
    pub secret_fields: Vec<String>,
    pub ui_slots: Vec<UiExtensionSlotDescriptor>,
    pub automation_actions: Vec<AutomationActionDescriptor>,
}

/// Execution context passed to plugin operations with decrypted in-memory secrets and SSRF/TLS policy.
#[derive(Debug, Clone)]
pub struct PluginContext {
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub config: serde_json::Value,
    pub secrets: SecretMap,
    pub ssrf_policy: SsrfPolicy,
    pub tls: SelfHostedTlsConfig,
}

/// Core trait implemented by every integration plugin registered in [`crate::PluginRegistry`].
#[async_trait]
pub trait IntegrationPlugin: Send + Sync {
    /// Returns the static descriptor advertised in the Apps & Integrations marketplace.
    fn descriptor(&self) -> PluginDescriptor;

    /// Checks connectivity/configuration health for a specific installation context.
    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus>;

    /// Renders a dynamic UI extension slot for an issue or project, if supported.
    async fn render_ui_slot(
        &self,
        _ctx: &PluginContext,
        _slot_id: &str,
        _target: UiSlotTarget,
    ) -> SdkResult<Option<UiSlotPayload>> {
        Ok(None)
    }

    /// Executes an automation action exposed by this plugin.
    async fn execute_automation_action(
        &self,
        _ctx: &PluginContext,
        action_id: &str,
        _payload: serde_json::Value,
    ) -> SdkResult<AutomationActionResult> {
        Err(SdkError::UnsupportedAction {
            plugin_id: self.descriptor().id,
            action_id: action_id.to_owned(),
        })
    }
}

// ---------------------------------------------------------------------------
// 1. DirectoryProvider (Read-Only Enterprise LDAP / Active Directory)
// ---------------------------------------------------------------------------

/// Transport security mode for LDAP directory connections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectoryTlsMode {
    None,
    #[default]
    StartTls,
    Ldaps,
}

/// Directory server dialect controlling disabled-account and nested-group evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectoryFlavor {
    #[default]
    Generic,
    ActiveDirectory,
    OpenLdap,
    FreeIpa,
}

/// LDAP attribute mapping configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryAttributeMap {
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub job_title: Option<String>,
    pub department: Option<String>,
    pub avatar: Option<String>,
    pub group_name: String,
    pub group_member: String,
}

impl Default for DirectoryAttributeMap {
    fn default() -> Self {
        Self {
            username: "uid".to_owned(),
            email: "mail".to_owned(),
            display_name: "displayName".to_owned(),
            job_title: Some("title".to_owned()),
            department: Some("department".to_owned()),
            avatar: Some("jpegPhoto".to_owned()),
            group_name: "cn".to_owned(),
            group_member: "member".to_owned(),
        }
    }
}

/// Non-secret configuration for a read-only directory provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryProviderConfig {
    pub ldap_url: String,
    pub tls_mode: DirectoryTlsMode,
    pub tls: SelfHostedTlsConfig,
    pub ssrf_policy: SsrfPolicy,
    pub bind_dn: String,
    pub base_dn: String,
    pub user_search_base: Option<String>,
    pub user_filter: String,
    pub group_search_base: Option<String>,
    pub group_filter: String,
    pub flavor: DirectoryFlavor,
    pub page_size: u32,
    pub attribute_map: DirectoryAttributeMap,
}

/// Sensitive credentials for binding to the directory service account.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectorySecrets {
    pub bind_password: String,
}

impl fmt::Debug for DirectorySecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DirectorySecrets")
            .field("bind_password", &"[REDACTED]")
            .finish()
    }
}

/// Normalized user entry returned by a read-only directory lookup/authentication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DirectoryUser {
    pub external_subject: String,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub job_title: Option<String>,
    pub department: Option<String>,
    pub avatar_bytes: Option<Vec<u8>>,
    pub is_disabled: bool,
    pub groups: Vec<String>,
    pub raw_attributes: serde_json::Value,
}

/// Normalized group entry returned by a read-only directory snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryGroup {
    pub external_subject: String,
    pub name: String,
    pub slug_hint: String,
    pub member_subjects: Vec<String>,
    pub nested_group_subjects: Vec<String>,
}

/// Read-only point-in-time snapshot of directory users and groups.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DirectorySnapshot {
    pub users: Vec<DirectoryUser>,
    pub groups: Vec<DirectoryGroup>,
    pub warnings: Vec<String>,
}

/// Diagnostic report produced by [`DirectoryProvider::test_connection`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryConnectionReport {
    pub reachable: bool,
    pub bind_ok: bool,
    pub tls_active: bool,
    pub server_banner: Option<String>,
    pub sample_user_count: usize,
    pub sample_group_count: usize,
    pub latency_ms: u64,
    pub diagnostics: Vec<String>,
}

/// Read-only directory authentication and snapshot capability trait.
#[async_trait]
pub trait DirectoryProvider: Send + Sync {
    async fn test_connection(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
    ) -> SdkResult<DirectoryConnectionReport>;

    async fn authenticate_user(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
        username_or_email: &str,
        password: &str,
    ) -> SdkResult<Option<DirectoryUser>>;

    async fn list_users_and_groups(
        &self,
        cfg: &DirectoryProviderConfig,
        secrets: &DirectorySecrets,
    ) -> SdkResult<DirectorySnapshot>;
}

// ---------------------------------------------------------------------------
// 2. WikiProvider
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiPageSummary {
    pub id: String,
    pub space_key: String,
    pub title: String,
    pub url: String,
    pub updated_at_iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiPage {
    pub id: String,
    pub space_key: String,
    pub title: String,
    pub url: String,
    pub content_markdown: String,
    pub updated_at_iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateWikiPageInput {
    pub space_key: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub content_markdown: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteIssueLinkInput {
    pub page_id: String,
    pub issue_key: String,
    pub issue_title: String,
    pub issue_url: String,
}

/// Capability trait for external wiki/knowledge-base providers (Confluence, Outline, Notion, etc.).
#[async_trait]
pub trait WikiProvider: Send + Sync {
    async fn search_pages(&self, ctx: &PluginContext, query: &str, limit: usize) -> SdkResult<Vec<WikiPageSummary>>;

    async fn get_page(&self, ctx: &PluginContext, page_id: &str) -> SdkResult<WikiPage>;

    async fn create_page(&self, ctx: &PluginContext, input: CreateWikiPageInput) -> SdkResult<WikiPage>;

    async fn add_remote_issue_link(&self, ctx: &PluginContext, input: RemoteIssueLinkInput) -> SdkResult<()>;
}

// ---------------------------------------------------------------------------
// 3. ScmProvider
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScmRepository {
    pub id: String,
    pub full_name: String,
    pub default_branch: String,
    pub web_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateBranchInput {
    pub repo: String,
    pub branch_name: String,
    pub source_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScmBranch {
    pub name: String,
    pub commit_sha: String,
    pub web_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateMergeRequestInput {
    pub repo: String,
    pub title: String,
    pub description: Option<String>,
    pub source_branch: String,
    pub target_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScmMergeRequest {
    pub id: String,
    pub number: u64,
    pub title: String,
    pub state: String,
    pub web_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScmWebhookEvent {
    pub event_type: String,
    pub repo: String,
    pub actor: Option<String>,
    pub branch: Option<String>,
    pub commit_messages: Vec<String>,
    pub issue_keys: Vec<String>,
    pub raw_payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScmPipelineStatus {
    pub pipeline_id: String,
    pub ref_name: String,
    pub status: String,
    pub web_url: String,
    pub updated_at_iso: Option<String>,
}

/// Capability trait for source-code and CI/CD providers (GitHub, GitLab, Bitbucket, Gitea).
#[async_trait]
pub trait ScmProvider: Send + Sync {
    async fn list_repositories(&self, ctx: &PluginContext) -> SdkResult<Vec<ScmRepository>>;

    async fn create_branch(&self, ctx: &PluginContext, input: CreateBranchInput) -> SdkResult<ScmBranch>;

    async fn create_merge_request(
        &self,
        ctx: &PluginContext,
        input: CreateMergeRequestInput,
    ) -> SdkResult<ScmMergeRequest>;

    async fn verify_and_normalize_webhook(
        &self,
        ctx: &PluginContext,
        headers: &[(String, String)],
        body: &[u8],
    ) -> SdkResult<ScmWebhookEvent>;

    async fn fetch_pipeline_status(
        &self,
        ctx: &PluginContext,
        repo: &str,
        git_ref: &str,
    ) -> SdkResult<Option<ScmPipelineStatus>>;
}

// ---------------------------------------------------------------------------
// 4. ChatProvider
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessageInput {
    pub channel: String,
    pub text: String,
    pub thread_ts: Option<String>,
    pub blocks: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatDeliveryReceipt {
    pub message_id: String,
    pub channel: String,
    pub delivered_at_iso: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatUnfurlIssue {
    pub issue_key: String,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub assignee: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSlashCommandInput {
    pub command: String,
    pub text: String,
    pub user_id: String,
    pub channel_id: String,
    pub response_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatSlashCommandResponse {
    pub ephemeral: bool,
    pub text: String,
    pub blocks: Option<serde_json::Value>,
}

/// Capability trait for ChatOps integrations (Slack, Microsoft Teams, Mattermost, Discord).
#[async_trait]
pub trait ChatProvider: Send + Sync {
    async fn send_message(&self, ctx: &PluginContext, input: ChatMessageInput) -> SdkResult<ChatDeliveryReceipt>;

    async fn unfurl_issue(&self, ctx: &PluginContext, issue: ChatUnfurlIssue) -> SdkResult<serde_json::Value>;

    async fn handle_slash_command(
        &self,
        ctx: &PluginContext,
        input: ChatSlashCommandInput,
    ) -> SdkResult<ChatSlashCommandResponse>;
}

// ---------------------------------------------------------------------------
// 5. MailIngestProvider
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestedEmail {
    pub message_id: String,
    pub from_email: String,
    pub from_name: Option<String>,
    pub to_addresses: Vec<String>,
    pub subject: String,
    pub text_body: String,
    pub html_body: Option<String>,
    pub received_at_iso: String,
}

/// Capability trait for email-to-issue ingestion providers (IMAP/Graph/inbound webhooks).
#[async_trait]
pub trait MailIngestProvider: Send + Sync {
    async fn poll_mailbox(&self, ctx: &PluginContext, max_messages: usize) -> SdkResult<Vec<IngestedEmail>>;

    async fn parse_inbound_webhook(
        &self,
        ctx: &PluginContext,
        headers: &[(String, String)],
        body: &[u8],
    ) -> SdkResult<IngestedEmail>;
}
