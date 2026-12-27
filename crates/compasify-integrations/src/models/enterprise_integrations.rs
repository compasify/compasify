use laravel::auth::{Access, policy};
use laravel::db::Json as DbJson;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{DevIntegration, Issue, Organization, OrganizationMember, Project, ProjectPermission, User};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::{PermissionContext, PermissionService};

#[model]
pub struct ConfluenceInstance {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub base_url: String,
    #[default]
    pub auth_mode: String,
    pub username: Option<String>,
    #[serde(skip)]
    pub token_ciphertext: Option<String>,
    pub custom_ca_pem: Option<String>,
    #[default]
    pub allow_insecure_tls: bool,
    #[default]
    pub ssrf_allowlist: DbJson<Vec<String>>,
    #[default]
    pub is_active: bool,
    pub last_tested_at: Option<Timestamp>,
    pub last_status: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub space_mappings: HasMany<ConfluenceSpaceMapping>,
    #[has_many]
    pub issue_links: HasMany<IssueConfluenceLink>,
    #[has_many]
    pub import_batches: HasMany<ConfluenceImportBatch>,
}

#[model]
pub struct ConfluenceSpaceMapping {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub confluence_instance_id: u64,
    pub space_key: String,
    pub space_name: Option<String>,
    #[default]
    pub auto_link_enabled: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub confluence_instance: BelongsTo<ConfluenceInstance>,
}

#[model]
pub struct IssueConfluenceLink {
    pub id: u64,
    pub organization_id: u64,
    pub issue_id: u64,
    pub confluence_instance_id: u64,
    pub page_id: String,
    pub space_key: String,
    pub title: String,
    pub page_url: String,
    pub excerpt: Option<String>,
    pub last_synced_at: Option<Timestamp>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to]
    pub confluence_instance: BelongsTo<ConfluenceInstance>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
}

#[model]
pub struct ConfluenceImportBatch {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub confluence_instance_id: Option<u64>,
    pub space_key: String,
    pub started_by: u64,
    #[default]
    pub status: String,
    #[default]
    pub pages_imported: i32,
    #[default]
    pub storage_disk: String,
    pub error_message: Option<String>,
    pub total_pages: Option<i32>,
    #[default]
    #[serde(skip)]
    pub next_start: i64,
    #[default]
    pub pages_promoted: i32,
    #[default]
    #[serde(skip)]
    pub options_json: Value,
    /// Names pages and people, some of them restricted, so handlers decide who sees it.
    #[default]
    #[serde(skip)]
    pub report_json: Value,
    #[serde(skip)]
    pub lease_until: Option<Timestamp>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub confluence_instance: BelongsTo<Option<ConfluenceInstance>>,
    #[belongs_to(foreign_key = "started_by")]
    pub starter: BelongsTo<User>,
    #[has_many(foreign_key = "batch_id")]
    pub drafts: HasMany<ImportedDocDraft>,
}

#[model]
pub struct ImportedDocDraft {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub batch_id: u64,
    pub external_page_id: String,
    pub parent_external_id: Option<String>,
    pub title: String,
    pub source_url: String,
    pub content_json: Value,
    pub content_html: String,
    pub content_markdown: String,
    pub content_stripped: String,
    #[default]
    #[serde(skip)]
    pub attachments_json: Value,
    #[default]
    #[serde(skip)]
    pub metadata_json: Value,
    /// Confluence limited who may view this page, so only the person who imported it sees the draft.
    #[default]
    pub is_restricted: bool,
    pub page_id: Option<u64>,
    #[default]
    pub promotion_status: String,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "batch_id")]
    pub batch: BelongsTo<ConfluenceImportBatch>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<User>,
}

impl ImportedDocDraft {
    pub fn is_visible_to(&self, user_id: u64) -> bool {
        !self.is_restricted || self.created_by == user_id
    }
}

/// Links a Docs page to the Confluence page it was imported from.
#[model]
pub struct ConfluencePageSource {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub confluence_instance_id: Option<u64>,
    #[default]
    pub space_key: String,
    pub external_page_id: String,
    pub title: String,
    #[default]
    pub fingerprint: String,
    /// Content version the last import left behind; a higher one means someone edited the page here.
    #[default]
    pub imported_content_version: i32,
    #[default]
    pub assets_json: Value,
    #[default]
    pub comments_json: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "gitlab_instances")]
pub struct GitLabInstance {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub base_url: String,
    #[default]
    pub auth_mode: String,
    #[serde(skip)]
    pub token_ciphertext: Option<String>,
    #[serde(skip)]
    pub webhook_secret_ciphertext: Option<String>,
    pub oauth_client_id: Option<String>,
    #[serde(skip)]
    pub oauth_client_secret_ciphertext: Option<String>,
    #[serde(skip)]
    pub oauth_access_token_ciphertext: Option<String>,
    #[serde(skip)]
    pub oauth_refresh_token_ciphertext: Option<String>,
    pub oauth_expires_at: Option<Timestamp>,
    pub custom_ca_pem: Option<String>,
    #[default]
    pub allow_insecure_tls: bool,
    #[default]
    pub ssrf_allowlist: DbJson<Vec<String>>,
    #[default]
    pub is_active: bool,
    pub last_tested_at: Option<Timestamp>,
    pub last_status: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many(foreign_key = "gitlab_instance_id")]
    pub repo_mappings: HasMany<GitLabRepoMapping>,
}

#[model(table = "gitlab_repo_mappings")]
pub struct GitLabRepoMapping {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub gitlab_instance_id: u64,
    pub gitlab_project_id: String,
    pub path_with_namespace: String,
    #[default]
    pub default_branch: String,
    pub web_url: String,
    pub remote_webhook_id: Option<u64>,
    pub dev_integration_id: Option<u64>,
    #[default]
    pub smart_commits_enabled: bool,
    #[default]
    pub bidirectional_issue_sync: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "gitlab_instance_id")]
    pub gitlab_instance: BelongsTo<GitLabInstance>,
    #[belongs_to]
    pub dev_integration: BelongsTo<Option<DevIntegration>>,
    #[has_many(foreign_key = "gitlab_repo_mapping_id")]
    pub issue_sync_links: HasMany<GitLabIssueSyncLink>,
}

#[model(table = "gitlab_issue_sync_links")]
pub struct GitLabIssueSyncLink {
    pub id: u64,
    pub organization_id: u64,
    pub gitlab_repo_mapping_id: u64,
    pub issue_id: u64,
    pub gitlab_issue_id: u64,
    pub gitlab_issue_iid: u64,
    pub gitlab_web_url: String,
    pub last_sync_origin: String,
    pub last_synced_hash: String,
    pub last_synced_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "gitlab_repo_mapping_id")]
    pub gitlab_repo_mapping: BelongsTo<GitLabRepoMapping>,
    #[belongs_to]
    pub issue: BelongsTo<Issue>,
}

#[model]
pub struct DevPipeline {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_id: Option<u64>,
    #[default]
    #[serde(skip)]
    pub issue_association_state: String,
    pub provider: String,
    pub external_id: String,
    pub repo_name: String,
    pub git_ref: String,
    pub commit_sha: Option<String>,
    pub status: String,
    pub web_url: String,
    pub duration_secs: Option<i32>,
    #[default]
    pub jobs_json: Value,
    pub occurred_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub issue: BelongsTo<Option<Issue>>,
}

#[model]
pub struct DevDeployment {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_id: Option<u64>,
    #[default]
    #[serde(skip)]
    pub issue_association_state: String,
    pub provider: String,
    pub external_id: String,
    pub repo_name: String,
    pub environment_name: String,
    pub git_ref: String,
    pub commit_sha: Option<String>,
    pub status: String,
    pub web_url: Option<String>,
    pub actor_name: Option<String>,
    pub occurred_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub issue: BelongsTo<Option<Issue>>,
}

#[model]
pub struct CiAlertReceiver {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub kind: String,
    pub provider: String,
    pub name: String,
    pub endpoint_token: String,
    #[serde(skip)]
    pub secret_ciphertext: Option<String>,
    pub default_issue_type_id: Option<u64>,
    pub default_priority_id: Option<u64>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[has_many(foreign_key = "receiver_id")]
    pub incidents: HasMany<AlertIncident>,
}

#[model]
pub struct AlertIncident {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub receiver_id: u64,
    pub issue_id: Option<u64>,
    pub provider: String,
    pub fingerprint: String,
    pub severity: String,
    pub status: String,
    pub title: String,
    pub external_url: Option<String>,
    #[default]
    pub occurrence_count: i32,
    pub first_seen_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub resolved_at: Option<Timestamp>,
    #[default]
    pub last_payload: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to(foreign_key = "receiver_id")]
    pub receiver: BelongsTo<CiAlertReceiver>,
    #[belongs_to]
    pub issue: BelongsTo<Option<Issue>>,
}

#[model]
pub struct ChatConnection {
    pub id: u64,
    pub organization_id: u64,
    pub platform: String,
    pub name: String,
    pub api_base_url: Option<String>,
    #[serde(skip)]
    pub webhook_url_ciphertext: Option<String>,
    #[serde(skip)]
    pub bot_token_ciphertext: Option<String>,
    #[serde(skip)]
    pub signing_secret_ciphertext: Option<String>,
    pub public_key_hex: Option<String>,
    #[default]
    pub ssrf_allowlist: DbJson<Vec<String>>,
    pub custom_ca_pem: Option<String>,
    #[default]
    pub allow_insecure_tls: bool,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub project_channels: HasMany<ChatProjectChannel>,
    #[has_many]
    pub user_links: HasMany<ChatUserLink>,
}

#[model]
pub struct ChatProjectChannel {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub chat_connection_id: u64,
    pub channel_id: String,
    pub channel_name: String,
    #[default]
    pub notify_events: DbJson<Vec<String>>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
    #[belongs_to]
    pub chat_connection: BelongsTo<ChatConnection>,
}

#[model]
pub struct ChatUserLink {
    pub id: u64,
    pub organization_id: u64,
    pub chat_connection_id: u64,
    pub provider: String,
    #[default]
    pub external_workspace_id: String,
    pub external_user_id: String,
    pub user_id: u64,
    pub verified_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub chat_connection: BelongsTo<ChatConnection>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct MailIngestConfig {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    pub ingest_address: String,
    pub mode: String,
    pub imap_host: Option<String>,
    #[default]
    pub imap_port: i32,
    #[default]
    pub imap_tls_mode: String,
    pub imap_username: Option<String>,
    #[serde(skip)]
    pub imap_password_ciphertext: Option<String>,
    #[default]
    pub imap_mailbox: String,
    pub custom_ca_pem: Option<String>,
    #[default]
    pub allow_insecure_tls: bool,
    #[default]
    pub ssrf_allowlist: DbJson<Vec<String>>,
    pub webhook_token: String,
    #[serde(skip)]
    pub webhook_secret_ciphertext: Option<String>,
    pub default_issue_type_id: Option<u64>,
    #[default]
    pub poll_cron: String,
    pub last_polled_at: Option<Timestamp>,
    pub last_poll_status: Option<String>,
    pub last_poll_error: Option<String>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Project>,
}

#[model]
pub struct EmailMessageThread {
    pub id: u64,
    pub organization_id: u64,
    pub issue_id: u64,
    pub message_id: String,
    pub subject: Option<String>,
    pub sender_email: Option<String>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub issue: BelongsTo<Issue>,
}

async fn authorize_org_member(user: &User, organization_id: u64) -> laravel::Result<Access> {
    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;

    if is_member {
        Ok(Access::allow())
    } else {
        Ok(Access::deny_as_not_found())
    }
}

async fn authorize_org_admin(
    user: &User,
    organization_id: u64,
    denial_message: &'static str,
) -> laravel::Result<Access> {
    let Some(member) = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    else {
        return Ok(Access::deny_as_not_found());
    };

    if member.role.is_admin() {
        Ok(Access::allow())
    } else {
        Ok(Access::deny(denial_message))
    }
}

async fn authorize_project_permission(
    user: &User,
    project_id: u64,
    permission: ProjectPermission,
) -> laravel::Result<Access> {
    let Some(project) = Project::find(project_id).await? else {
        return Ok(Access::deny_as_not_found());
    };
    PermissionService::authorize_project(user, &project, permission).await
}

async fn authorize_issue_permission(
    user: &User,
    issue_id: u64,
    permission: ProjectPermission,
) -> laravel::Result<Access> {
    let Some(issue) = Issue::find(issue_id).await? else {
        return Ok(Access::deny_as_not_found());
    };
    let Some(project) = Project::find(issue.project_id).await? else {
        return Ok(Access::deny_as_not_found());
    };
    let access = PermissionService::authorize_project_with_context(
        user,
        &project,
        permission,
        PermissionContext {
            reporter_id: Some(issue.reporter_id),
            assignee_id: issue.assignee_id,
        },
    )
    .await?;
    if access != Access::allow() {
        return Ok(access);
    }
    if !IssueSecurityService::can_view(user, &issue).await? {
        return Ok(Access::deny_as_not_found());
    }
    Ok(Access::allow())
}

pub struct ConfluenceInstancePolicy;

#[policy]
impl ConfluenceInstancePolicy {
    pub async fn view(user: &User, instance: &ConfluenceInstance) -> laravel::Result<Access> {
        authorize_org_member(user, instance.organization_id).await
    }

    pub async fn manage(user: &User, instance: &ConfluenceInstance) -> laravel::Result<Access> {
        authorize_org_admin(
            user,
            instance.organization_id,
            "Only organization administrators can manage Confluence instances.",
        )
        .await
    }
}

pub struct ConfluenceSpaceMappingPolicy;

#[policy]
impl ConfluenceSpaceMappingPolicy {
    pub async fn view(user: &User, mapping: &ConfluenceSpaceMapping) -> laravel::Result<Access> {
        authorize_project_permission(user, mapping.project_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, mapping: &ConfluenceSpaceMapping) -> laravel::Result<Access> {
        authorize_project_permission(user, mapping.project_id, ProjectPermission::AdministerProjects).await
    }
}

pub struct IssueConfluenceLinkPolicy;

#[policy]
impl IssueConfluenceLinkPolicy {
    pub async fn view(user: &User, link: &IssueConfluenceLink) -> laravel::Result<Access> {
        authorize_issue_permission(user, link.issue_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn update(user: &User, link: &IssueConfluenceLink) -> laravel::Result<Access> {
        authorize_issue_permission(user, link.issue_id, ProjectPermission::EditIssues).await
    }
}

pub struct ConfluenceImportBatchPolicy;

#[policy]
impl ConfluenceImportBatchPolicy {
    pub async fn view(user: &User, batch: &ConfluenceImportBatch) -> laravel::Result<Access> {
        authorize_project_permission(user, batch.project_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, batch: &ConfluenceImportBatch) -> laravel::Result<Access> {
        authorize_project_permission(user, batch.project_id, ProjectPermission::AdministerProjects).await
    }
}

pub struct ImportedDocDraftPolicy;

#[policy]
impl ImportedDocDraftPolicy {
    pub async fn view(user: &User, draft: &ImportedDocDraft) -> laravel::Result<Access> {
        if !draft.is_visible_to(user.id) {
            return Ok(Access::deny_as_not_found());
        }
        authorize_project_permission(user, draft.project_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, draft: &ImportedDocDraft) -> laravel::Result<Access> {
        if !draft.is_visible_to(user.id) {
            return Ok(Access::deny_as_not_found());
        }
        authorize_project_permission(user, draft.project_id, ProjectPermission::AdministerProjects).await
    }
}

pub struct GitLabInstancePolicy;

#[policy]
impl GitLabInstancePolicy {
    pub async fn view(user: &User, instance: &GitLabInstance) -> laravel::Result<Access> {
        authorize_org_member(user, instance.organization_id).await
    }

    pub async fn manage(user: &User, instance: &GitLabInstance) -> laravel::Result<Access> {
        authorize_org_admin(
            user,
            instance.organization_id,
            "Only organization administrators can manage GitLab instances.",
        )
        .await
    }
}

pub struct GitLabRepoMappingPolicy;

#[policy]
impl GitLabRepoMappingPolicy {
    pub async fn view(user: &User, mapping: &GitLabRepoMapping) -> laravel::Result<Access> {
        authorize_project_permission(user, mapping.project_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, mapping: &GitLabRepoMapping) -> laravel::Result<Access> {
        authorize_project_permission(user, mapping.project_id, ProjectPermission::AdministerProjects).await
    }
}

pub struct GitLabIssueSyncLinkPolicy;

#[policy]
impl GitLabIssueSyncLinkPolicy {
    pub async fn view(user: &User, link: &GitLabIssueSyncLink) -> laravel::Result<Access> {
        authorize_issue_permission(user, link.issue_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, link: &GitLabIssueSyncLink) -> laravel::Result<Access> {
        authorize_issue_permission(user, link.issue_id, ProjectPermission::EditIssues).await
    }
}

pub struct DevPipelinePolicy;

#[policy]
impl DevPipelinePolicy {
    pub async fn view(user: &User, pipeline: &DevPipeline) -> laravel::Result<Access> {
        authorize_project_permission(user, pipeline.project_id, ProjectPermission::BrowseProjects).await
    }
}

pub struct DevDeploymentPolicy;

#[policy]
impl DevDeploymentPolicy {
    pub async fn view(user: &User, deployment: &DevDeployment) -> laravel::Result<Access> {
        authorize_project_permission(user, deployment.project_id, ProjectPermission::BrowseProjects).await
    }
}

pub struct CiAlertReceiverPolicy;

#[policy]
impl CiAlertReceiverPolicy {
    pub async fn view(user: &User, receiver: &CiAlertReceiver) -> laravel::Result<Access> {
        authorize_org_member(user, receiver.organization_id).await
    }

    pub async fn manage(user: &User, receiver: &CiAlertReceiver) -> laravel::Result<Access> {
        authorize_org_admin(
            user,
            receiver.organization_id,
            "Only organization administrators can manage CI/alert receivers.",
        )
        .await
    }
}

pub struct AlertIncidentPolicy;

#[policy]
impl AlertIncidentPolicy {
    pub async fn view(user: &User, incident: &AlertIncident) -> laravel::Result<Access> {
        authorize_project_permission(user, incident.project_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, incident: &AlertIncident) -> laravel::Result<Access> {
        authorize_project_permission(user, incident.project_id, ProjectPermission::AdministerProjects).await
    }
}

pub struct ChatConnectionPolicy;

#[policy]
impl ChatConnectionPolicy {
    pub async fn view(user: &User, connection: &ChatConnection) -> laravel::Result<Access> {
        authorize_org_member(user, connection.organization_id).await
    }

    pub async fn manage(user: &User, connection: &ChatConnection) -> laravel::Result<Access> {
        authorize_org_admin(
            user,
            connection.organization_id,
            "Only organization administrators can manage chat connections.",
        )
        .await
    }
}

pub struct ChatProjectChannelPolicy;

#[policy]
impl ChatProjectChannelPolicy {
    pub async fn view(user: &User, channel: &ChatProjectChannel) -> laravel::Result<Access> {
        authorize_project_permission(user, channel.project_id, ProjectPermission::BrowseProjects).await
    }

    pub async fn manage(user: &User, channel: &ChatProjectChannel) -> laravel::Result<Access> {
        authorize_project_permission(user, channel.project_id, ProjectPermission::AdministerProjects).await
    }
}

pub struct ChatUserLinkPolicy;

#[policy]
impl ChatUserLinkPolicy {
    pub async fn view(user: &User, link: &ChatUserLink) -> laravel::Result<Access> {
        authorize_org_member(user, link.organization_id).await
    }

    pub async fn manage(user: &User, link: &ChatUserLink) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(link.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if link.user_id == user.id || member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only the linked user or organization administrators can manage this chat user link.",
            ))
        }
    }
}

pub struct MailIngestConfigPolicy;

#[policy]
impl MailIngestConfigPolicy {
    pub async fn view(user: &User, config: &MailIngestConfig) -> laravel::Result<Access> {
        authorize_org_member(user, config.organization_id).await
    }

    pub async fn manage(user: &User, config: &MailIngestConfig) -> laravel::Result<Access> {
        authorize_org_admin(
            user,
            config.organization_id,
            "Only organization administrators can manage mail ingest configurations.",
        )
        .await
    }
}

pub struct EmailMessageThreadPolicy;

#[policy]
impl EmailMessageThreadPolicy {
    pub async fn view(user: &User, thread: &EmailMessageThread) -> laravel::Result<Access> {
        authorize_issue_permission(user, thread.issue_id, ProjectPermission::BrowseProjects).await
    }
}

#[factory(ConfluenceInstance)]
pub struct ConfluenceInstanceFactory;

impl ConfluenceInstanceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ConfluenceInstance> {
        create!(ConfluenceInstance {
            organization: Organization::factory(),
            name: format!("Confluence {}", fake.unique().alphanumeric(4)),
            base_url: "https://confluence.example.com",
            auth_mode: "pat",
            ssrf_allowlist: DbJson(vec![]),
        })
    }
}

#[factory(GitLabInstance)]
pub struct GitLabInstanceFactory;

impl GitLabInstanceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<GitLabInstance> {
        create!(GitLabInstance {
            organization: Organization::factory(),
            name: format!("GitLab {}", fake.unique().alphanumeric(4)),
            base_url: "https://gitlab.example.com",
            auth_mode: "pat",
            ssrf_allowlist: DbJson(vec![]),
        })
    }
}

#[factory(ChatConnection)]
pub struct ChatConnectionFactory;

impl ChatConnectionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ChatConnection> {
        create!(ChatConnection {
            organization: Organization::factory(),
            platform: "slack",
            name: format!("Chat {}", fake.unique().alphanumeric(4)),
            ssrf_allowlist: DbJson(vec![]),
        })
    }
}

#[factory(CiAlertReceiver)]
pub struct CiAlertReceiverFactory;

impl CiAlertReceiverFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<CiAlertReceiver> {
        create!(CiAlertReceiver {
            organization: Organization::factory(),
            project: Project::factory(),
            kind: "alert",
            provider: "sentry",
            name: format!("Alert Receiver {}", fake.unique().alphanumeric(4)),
            endpoint_token: fake.unique().alphanumeric(32),
        })
    }
}

#[factory(MailIngestConfig)]
pub struct MailIngestConfigFactory;

impl MailIngestConfigFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<MailIngestConfig> {
        let suffix = fake.unique().alphanumeric(6).to_lowercase();
        create!(MailIngestConfig {
            organization: Organization::factory(),
            project: Project::factory(),
            name: format!("Support Mail {suffix}"),
            ingest_address: format!("support-{suffix}@example.com"),
            mode: "webhook",
            ssrf_allowlist: DbJson(vec![]),
            webhook_token: fake.unique().alphanumeric(32),
        })
    }
}

#[factory(AlertIncident)]
pub struct AlertIncidentFactory;

impl AlertIncidentFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AlertIncident> {
        create!(AlertIncident {
            organization: Organization::factory(),
            project: Project::factory(),
            receiver: CiAlertReceiver::factory(),
            provider: "sentry",
            fingerprint: fake.unique().alphanumeric(16),
            severity: "high",
            status: "firing",
            title: fake.sentence(),
            first_seen_at: laravel::now(),
            last_seen_at: laravel::now(),
            last_payload: json!({}),
        })
    }
}
