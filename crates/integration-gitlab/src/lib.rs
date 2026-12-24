pub mod ci_alerts;
pub mod client;
pub mod env;
pub mod plugin;
pub mod smart_commits;
pub mod types;
pub mod webhooks;

pub use ci_alerts::{
    AlertProviderKind, CiProviderKind, NormalizedAlertEvent, NormalizedCiDeploymentEvent,
    compute_deterministic_fingerprint, normalize_alert_webhook, normalize_alert_webhook_batch, normalize_ci_webhook,
    verify_hmac_sha256_or_bearer, verify_sentry_signature,
};
pub use client::{GitLabClient, encode_gitlab_id};
pub use env::GitLabEnvDefaults;
pub use plugin::{GITLAB_PLUGIN_ID, GitLabPlugin};
pub use smart_commits::{
    SmartCommitCommand, extract_branch_issue_keys, extract_issue_keys, extract_numeric_references,
    merge_request_delivered_keys, merge_request_delivered_numbers, parse_duration_sequence, parse_smart_commits,
};
pub use types::{
    CreateGitLabIssueInput, GitLabAuthMode, GitLabCommitDetail, GitLabConnectionReport, GitLabDeployment,
    GitLabEnvironment, GitLabGroup, GitLabIssueDto, GitLabIssueNote, GitLabMergeRequestDetail,
    GitLabMergeRequestMentions, GitLabOAuthTokenResponse, GitLabPipelineDetail, GitLabPipelineJob, GitLabProjectDto,
    GitLabResource, GitLabReviewer, GitLabWebhookInfo, RegisterWebhookInput, UpdateGitLabIssueInput,
    parse_gitlab_resource_url,
};
pub use webhooks::{
    GitLabWebhookKind, NormalizedGitLabCommit, NormalizedGitLabEvent, normalize_gitlab_webhook, verify_gitlab_token,
};
