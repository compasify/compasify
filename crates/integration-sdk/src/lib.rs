pub mod app_database;
pub mod app_egress;
pub mod app_grants;
pub mod app_manifest;
pub mod app_package;
pub mod automation;
pub mod crypto;
pub mod error;
pub mod http_tls;
pub mod oauth3lo;
pub mod registry;
pub mod ssrf;
pub mod traits;
pub mod ui_slots;

pub use automation::{AutomationActionDescriptor, AutomationActionResult};
pub use crypto::{SecretCipher, SecretMap};
pub use error::{SdkError, SdkResult};
pub use http_tls::{SelfHostedHttpClient, SelfHostedTlsConfig, build_root_cert_store};
pub use oauth3lo::{
    OAUTH_SCOPES, constant_time_eq, generate_pkce_s256_pair, generate_random_urlsafe_token, hash_secret_sha256,
    validate_scopes, verify_pkce_s256,
};
pub use registry::{DeliveryDirection, DeliveryLogEntry, PluginRegistry, SyncDiffItem, SyncDiffKind, SyncSummary};
pub use ssrf::{
    SsrfPolicy, ValidatedTarget, is_always_blocked_metadata_host, is_always_blocked_metadata_ip, is_default_blocked_ip,
};
pub use traits::{
    ChatDeliveryReceipt, ChatMessageInput, ChatProvider, ChatSlashCommandInput, ChatSlashCommandResponse,
    ChatUnfurlIssue, CreateBranchInput, CreateMergeRequestInput, CreateWikiPageInput, DirectoryAttributeMap,
    DirectoryConnectionReport, DirectoryFlavor, DirectoryGroup, DirectoryProvider, DirectoryProviderConfig,
    DirectorySecrets, DirectorySnapshot, DirectoryTlsMode, DirectoryUser, HealthStatus, IngestedEmail,
    IntegrationPlugin, MailIngestProvider, PluginCategory, PluginContext, PluginDescriptor, PluginHealthState,
    RemoteIssueLinkInput, ScmBranch, ScmMergeRequest, ScmPipelineStatus, ScmProvider, ScmRepository, ScmWebhookEvent,
    WikiPage, WikiPageSummary, WikiProvider,
};
pub use ui_slots::{UiExtensionSlotDescriptor, UiExtensionSlotKind, UiSlotItem, UiSlotPayload, UiSlotTarget};

#[cfg(test)]
mod app_contract_tests;
