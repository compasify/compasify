use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::str::FromStr;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use integration_chat::{
    ChatCommandAction, ChatInteractionAction, ChatNotificationPayload, ChatOpsPlugin, ChatPlatform,
    extract_slack_link_shared_urls, extract_unfurl_issue_keys, format_command_response, format_unfurl_payload,
    parse_interaction, parse_slash_command, verify_platform_webhook,
};
use integration_confluence::{
    ConfluenceClient, ConfluenceConnectionReport, ConfluencePageDetail, ConfluenceSpace, ConversionResources,
    ResolvedFile, attachment_placeholder, confluence_storage_to_doc, confluence_storage_to_doc_with,
};
use integration_gitlab::{
    AlertProviderKind, CiProviderKind, CreateGitLabIssueInput, GitLabClient, GitLabGroup, GitLabProjectDto,
    GitLabResource, GitLabWebhookKind, NormalizedAlertEvent, RegisterWebhookInput, UpdateGitLabIssueInput,
    compute_deterministic_fingerprint, normalize_alert_webhook_batch, normalize_ci_webhook, normalize_gitlab_webhook,
};
use integration_mail_ingest::{
    ImapClient, ImapConfig, ImapConnectionReport, MailIngestPlugin, ParsedEmailDetail, SmartLinkMetadata,
    normalize_message_id, resolve_smart_link,
};
use integration_sdk::{
    ChatDeliveryReceipt, ChatUnfurlIssue, CreateBranchInput, CreateMergeRequestInput, CreateWikiPageInput,
    PluginContext, RemoteIssueLinkInput, ScmBranch, ScmMergeRequest, SecretMap, SelfHostedTlsConfig, SsrfPolicy,
    WikiPage, WikiPageSummary, constant_time_eq, generate_random_urlsafe_token,
};
use laravel::auth::Authorizable;
use laravel::cache;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::actions::issues::create::{CreateIssueParams, create_issue_with_options};
use crate::actions::issues::update::{UpdateIssueParams, assign_issue_to_self, update_issue};
use crate::actions::issues::worklog::log_work;
use crate::bridges::confluence_import::{DraftMetadata, FileStage, NewDraft, fingerprint, save_draft};
use crate::bridges::confluence_report::{ImportOptions, ImportReport};
use crate::events::IssueCommented;
use crate::models::ProjectPolicy;
use crate::models::{
    ActivityAction, AlertIncident, Attachment, ChatConnection, ChatProjectChannel, ChatUserLink, CiAlertReceiver,
    Comment, ConfluenceImportBatch, ConfluenceInstance, ConfluenceSpaceMapping, DevIntegration, DevLinkKind,
    DevProvider, EmailMessageThread, GitLabInstance, GitLabIssueSyncLink, GitLabRepoMapping, ImportedDocDraft,
    IntegrationDeliveryLog, Issue, IssueActivity, IssueConfluenceLink, IssueDevLink, IssueKeyRedirect, IssuePolicy,
    IssueType, MailIngestConfig, OrgRole, OrganizationMember, Priority, Project, ProjectPermission, Sprint, Status,
    StatusCategory, User, Version,
};
use crate::services::file_storage;
use crate::services::jql_executor::JqlExecutor;
use crate::services::permissions::PermissionService;
use crate::services::tiptap;
use crate::services::workflow_engine::{TransitionInput, WorkflowEngine};

use super::dev_webhooks::{
    SmartOutcome, SmartTransitionTarget, announce_dev_links, resolve_issue_by_key, transition_for_merge_request,
};

use super::gitlab_merge_requests::{self, Snapshot};

type HmacSha256 = Hmac<Sha256>;

pub use compasify_core::config::services::{decrypt_enterprise_secret, encrypt_enterprise_secret};

fn app_base_url() -> String {
    laravel::config().app.url.trim_end_matches('/').to_owned()
}

pub fn confluence_instance_to_dto(inst: &ConfluenceInstance) -> Value {
    json!({
        "id": inst.id,
        "organization_id": inst.organization_id,
        "name": inst.name,
        "base_url": inst.base_url,
        "auth_mode": inst.auth_mode,
        "username": inst.username,
        "has_token": inst.token_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "custom_ca_pem": inst.custom_ca_pem,
        "has_custom_ca_pem": inst.custom_ca_pem.as_deref().is_some_and(|s| !s.trim().is_empty()),
        "allow_insecure_tls": inst.allow_insecure_tls,
        "ssrf_allowlist": inst.ssrf_allowlist.0,
        "is_active": inst.is_active,
        "last_tested_at": inst.last_tested_at,
        "last_status": inst.last_status,
        "created_at": inst.created_at,
        "updated_at": inst.updated_at,
    })
}

pub fn confluence_space_mapping_to_dto(m: &ConfluenceSpaceMapping, instance_name: Option<&str>) -> Value {
    json!({
        "id": m.id,
        "organization_id": m.organization_id,
        "project_id": m.project_id,
        "confluence_instance_id": m.confluence_instance_id,
        "instance_name": instance_name,
        "space_key": m.space_key,
        "space_name": m.space_name,
        "auto_link_enabled": m.auto_link_enabled,
        "created_at": m.created_at,
        "updated_at": m.updated_at,
    })
}

pub fn gitlab_instance_to_dto(inst: &GitLabInstance) -> Value {
    let base = app_base_url();
    json!({
        "id": inst.id,
        "organization_id": inst.organization_id,
        "name": inst.name,
        "base_url": inst.base_url,
        "auth_mode": inst.auth_mode,
        "has_token": inst.token_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "has_webhook_secret": inst.webhook_secret_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "oauth_client_id": inst.oauth_client_id,
        "has_oauth_client_secret": inst.oauth_client_secret_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "oauth_connected": inst.oauth_access_token_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "oauth_expires_at": inst.oauth_expires_at,
        "custom_ca_pem": inst.custom_ca_pem,
        "has_custom_ca_pem": inst.custom_ca_pem.as_deref().is_some_and(|s| !s.trim().is_empty()),
        "allow_insecure_tls": inst.allow_insecure_tls,
        "ssrf_allowlist": inst.ssrf_allowlist.0,
        "is_active": inst.is_active,
        "last_tested_at": inst.last_tested_at,
        "last_status": inst.last_status,
        "webhook_url": format!("{base}/webhooks/gitlab/instance/{}", inst.id),
        "created_at": inst.created_at,
        "updated_at": inst.updated_at,
    })
}

pub fn gitlab_repo_mapping_to_dto(m: &GitLabRepoMapping, instance_name: Option<&str>) -> Value {
    json!({
        "id": m.id,
        "organization_id": m.organization_id,
        "project_id": m.project_id,
        "gitlab_instance_id": m.gitlab_instance_id,
        "instance_name": instance_name,
        "gitlab_project_id": m.gitlab_project_id,
        "path_with_namespace": m.path_with_namespace,
        "default_branch": m.default_branch,
        "web_url": m.web_url,
        "remote_webhook_id": m.remote_webhook_id,
        "dev_integration_id": m.dev_integration_id,
        "smart_commits_enabled": m.smart_commits_enabled,
        "bidirectional_issue_sync": m.bidirectional_issue_sync,
        "created_at": m.created_at,
        "updated_at": m.updated_at,
    })
}

pub fn ci_alert_receiver_to_dto(r: &CiAlertReceiver, project: Option<&Project>) -> Value {
    let base = app_base_url();
    let webhook_url = if r.kind == "ci" {
        format!("{base}/webhooks/ci/{}/{}", r.provider, r.endpoint_token)
    } else {
        format!("{base}/webhooks/alerts/{}/{}", r.provider, r.endpoint_token)
    };
    json!({
        "id": r.id,
        "organization_id": r.organization_id,
        "project_id": r.project_id,
        "project_key": project.map(|p| p.key.as_str()),
        "project_name": project.map(|p| p.name.as_str()),
        "kind": r.kind,
        "provider": r.provider,
        "name": r.name,
        "endpoint_token": r.endpoint_token,
        "webhook_url": webhook_url,
        "has_secret": r.secret_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "default_issue_type_id": r.default_issue_type_id,
        "default_priority_id": r.default_priority_id,
        "is_active": r.is_active,
        "created_at": r.created_at,
        "updated_at": r.updated_at,
    })
}

pub fn alert_incident_to_dto(inc: &AlertIncident, issue_key: Option<&str>) -> Value {
    json!({
        "id": inc.id,
        "organization_id": inc.organization_id,
        "project_id": inc.project_id,
        "receiver_id": inc.receiver_id,
        "issue_id": inc.issue_id,
        "issue_key": issue_key,
        "provider": inc.provider,
        "fingerprint": inc.fingerprint,
        "severity": inc.severity,
        "status": inc.status,
        "title": inc.title,
        "external_url": inc.external_url,
        "occurrence_count": inc.occurrence_count,
        "first_seen_at": inc.first_seen_at,
        "last_seen_at": inc.last_seen_at,
        "resolved_at": inc.resolved_at,
    })
}

pub fn chat_connection_to_dto(c: &ChatConnection) -> Value {
    let base = app_base_url();
    json!({
        "id": c.id,
        "organization_id": c.organization_id,
        "platform": c.platform,
        "name": c.name,
        "api_base_url": c.api_base_url,
        "has_webhook_url": c.webhook_url_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "has_bot_token": c.bot_token_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "has_signing_secret": c.signing_secret_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "public_key_hex": c.public_key_hex,
        "ssrf_allowlist": c.ssrf_allowlist.0,
        "custom_ca_pem": c.custom_ca_pem,
        "has_custom_ca_pem": c.custom_ca_pem.as_deref().is_some_and(|s| !s.trim().is_empty()),
        "allow_insecure_tls": c.allow_insecure_tls,
        "is_active": c.is_active,
        "commands_url": format!("{base}/webhooks/chat/{}/{}/commands", c.platform, c.id),
        "interactions_url": format!("{base}/webhooks/chat/{}/{}/interactions", c.platform, c.id),
        "events_url": format!("{base}/webhooks/chat/{}/{}/events", c.platform, c.id),
        "created_at": c.created_at,
        "updated_at": c.updated_at,
    })
}

pub fn chat_project_channel_to_dto(ch: &ChatProjectChannel, conn: Option<&ChatConnection>) -> Value {
    json!({
        "id": ch.id,
        "organization_id": ch.organization_id,
        "project_id": ch.project_id,
        "chat_connection_id": ch.chat_connection_id,
        "connection_name": conn.map(|c| c.name.as_str()),
        "platform": conn.map(|c| c.platform.as_str()),
        "channel_id": ch.channel_id,
        "channel_name": ch.channel_name,
        "notify_events": ch.notify_events.0,
        "is_active": ch.is_active,
        "created_at": ch.created_at,
        "updated_at": ch.updated_at,
    })
}

pub fn chat_user_link_to_dto(l: &ChatUserLink, conn_name: Option<&str>) -> Value {
    json!({
        "id": l.id,
        "organization_id": l.organization_id,
        "chat_connection_id": l.chat_connection_id,
        "connection_name": conn_name,
        "provider": l.provider,
        "external_workspace_id": l.external_workspace_id,
        "external_user_id": l.external_user_id,
        "user_id": l.user_id,
        "verified_at": l.verified_at,
    })
}

pub fn mail_ingest_config_to_dto(cfg: &MailIngestConfig, project: Option<&Project>) -> Value {
    let base = app_base_url();
    json!({
        "id": cfg.id,
        "organization_id": cfg.organization_id,
        "project_id": cfg.project_id,
        "project_key": project.map(|p| p.key.as_str()),
        "project_name": project.map(|p| p.name.as_str()),
        "name": cfg.name,
        "ingest_address": cfg.ingest_address,
        "mode": cfg.mode,
        "imap_host": cfg.imap_host,
        "imap_port": cfg.imap_port,
        "imap_tls_mode": cfg.imap_tls_mode,
        "imap_username": cfg.imap_username,
        "has_imap_password": cfg.imap_password_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "imap_mailbox": cfg.imap_mailbox,
        "custom_ca_pem": cfg.custom_ca_pem,
        "has_custom_ca_pem": cfg.custom_ca_pem.as_deref().is_some_and(|s| !s.trim().is_empty()),
        "allow_insecure_tls": cfg.allow_insecure_tls,
        "ssrf_allowlist": cfg.ssrf_allowlist.0,
        "webhook_token": cfg.webhook_token,
        "webhook_url": format!("{base}/webhooks/mail/{}", cfg.webhook_token),
        "has_webhook_secret": cfg.webhook_secret_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "default_issue_type_id": cfg.default_issue_type_id,
        "poll_cron": cfg.poll_cron,
        "last_polled_at": cfg.last_polled_at,
        "last_poll_status": cfg.last_poll_status,
        "last_poll_error": cfg.last_poll_error,
        "is_active": cfg.is_active,
        "created_at": cfg.created_at,
        "updated_at": cfg.updated_at,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn record_delivery_log(
    organization_id: u64,
    plugin_id: &str,
    direction: &str,
    event_name: &str,
    target_url: Option<String>,
    status_code: Option<i32>,
    duration_ms: Option<i32>,
    payload_excerpt: Value,
    error_message: Option<String>,
) {
    let _ = create!(IntegrationDeliveryLog {
        organization_id,
        plugin_installation_id: None,
        plugin_id,
        direction,
        event_name,
        target_url: target_url.map(|s| s.chars().take(1000).collect::<String>()),
        status_code,
        duration_ms,
        payload_excerpt,
        error_message,
        created_at: laravel::now(),
    })
    .await;
}

// ---------------------------------------------------------------------------
// Confluence Service
// ---------------------------------------------------------------------------

pub struct ConfluenceService;

impl ConfluenceService {
    pub fn build_context(inst: &ConfluenceInstance) -> laravel::Result<PluginContext> {
        let mut secrets = SecretMap::new();
        if let Some(tok) = decrypt_enterprise_secret(
            inst.organization_id,
            "confluence_token",
            inst.token_ciphertext.as_deref(),
        )? {
            secrets.insert("api_token", tok);
        }

        Ok(PluginContext {
            organization_id: inst.organization_id,
            project_id: None,
            config: json!({
                "base_url": inst.base_url,
                "auth_mode": inst.auth_mode,
                "username": inst.username,
            }),
            secrets,
            ssrf_policy: SsrfPolicy::new(inst.ssrf_allowlist.0.clone()),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: inst.custom_ca_pem.clone(),
                allow_insecure_tls: inst.allow_insecure_tls,
                timeout_secs: 15,
            },
        })
    }

    pub fn preview_cache_key(instance_id: u64, page_id: &str) -> String {
        format!("confluence:preview:{instance_id}:{}", page_id.trim())
    }

    pub async fn invalidate_preview_cache(instance_id: u64, page_id: &str) {
        let key = Self::preview_cache_key(instance_id, page_id);
        let _ = cache::forget(&key).await;
    }

    pub async fn test_connection(inst: &mut ConfluenceInstance) -> laravel::Result<ConfluenceConnectionReport> {
        let ctx = Self::build_context(inst)?;
        let report = ConfluenceClient::new()
            .test_connection(&ctx)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let status = if report.reachable && report.authenticated {
            "healthy"
        } else if report.reachable {
            "auth_failed"
        } else {
            "unreachable"
        };

        let _ = update!(inst {
            last_tested_at: Some(laravel::now()),
            last_status: Some(status),
        })
        .await;

        record_delivery_log(
            inst.organization_id,
            "confluence-wiki",
            "outbound",
            "confluence.test_connection",
            Some(inst.base_url.clone()),
            Some(if report.authenticated { 200 } else { 502 }),
            Some(report.latency_ms as i32),
            json!({ "reachable": report.reachable, "authenticated": report.authenticated, "space_count": report.space_count }),
            if report.authenticated { None } else { Some(report.message.clone()) },
        )
        .await;

        Ok(report)
    }

    pub async fn list_spaces(inst: &ConfluenceInstance) -> laravel::Result<Vec<ConfluenceSpace>> {
        const SPACES_PER_REQUEST: usize = 250;
        const MAX_REQUESTS: usize = 40;
        let ctx = Self::build_context(inst)?;
        let client = ConfluenceClient::new();
        let mut spaces: Vec<ConfluenceSpace> = Vec::new();
        let mut seen = HashSet::new();
        for _ in 0..MAX_REQUESTS {
            let fetched = client
                .list_spaces(&ctx, SPACES_PER_REQUEST, spaces.len())
                .await
                .map_err(|err| laravel::Error::msg(err.to_string()))?;
            let known = spaces.len();
            spaces.extend(fetched.into_iter().filter(|space| seen.insert(space.key.clone())));
            // Confluence may answer with fewer spaces than asked for, so only an empty step ends the list.
            if spaces.len() == known {
                break;
            }
        }
        Ok(spaces)
    }

    pub async fn search_pages(
        inst: &ConfluenceInstance,
        query: &str,
        limit: usize,
    ) -> laravel::Result<Vec<WikiPageSummary>> {
        let ctx = Self::build_context(inst)?;
        ConfluenceClient::new()
            .search_cql(&ctx, query, limit)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))
    }

    pub async fn get_page_preview_cached(inst: &ConfluenceInstance, page_id: &str) -> laravel::Result<Value> {
        let key = Self::preview_cache_key(inst.id, page_id);
        if let Ok(Some(mut cached_val)) = cache::get::<Value>(&key).await {
            if let Some(obj) = cached_val.as_object_mut() {
                obj.insert("cached".to_owned(), Value::Bool(true));
            }
            return Ok(cached_val);
        }

        let ctx = Self::build_context(inst)?;
        let detail: ConfluencePageDetail = ConfluenceClient::new()
            .get_page_detail(&ctx, page_id)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let converted = confluence_storage_to_doc(&detail.title, &detail.storage_xhtml, &inst.base_url);
        let payload = json!({
            "id": detail.id,
            "space_key": detail.space_key,
            "title": detail.title,
            "url": detail.url,
            "version": detail.version,
            "clean_html": converted.clean_html,
            "markdown": converted.markdown,
            "plain_text": converted.plain_text,
            "updated_at_iso": detail.updated_at_iso,
            "cached": false,
        });

        let _ = cache::put(&key, &payload, 600.seconds()).await;
        Ok(payload)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn link_page_to_issue(
        user: &User,
        issue: &Issue,
        inst: &ConfluenceInstance,
        page_id: &str,
        space_key: Option<&str>,
        title: Option<&str>,
        page_url: Option<&str>,
        excerpt: Option<&str>,
    ) -> laravel::Result<IssueConfluenceLink> {
        let ctx = Self::build_context(inst)?;
        let client = ConfluenceClient::new();

        let (resolved_space, resolved_title, resolved_url, resolved_excerpt) =
            if space_key.is_none() || title.is_none() || page_url.is_none() {
                let detail = client
                    .get_page_detail(&ctx, page_id)
                    .await
                    .map_err(|err| laravel::Error::msg(err.to_string()))?;
                let converted = confluence_storage_to_doc(&detail.title, &detail.storage_xhtml, &inst.base_url);
                let ex: String = converted.plain_text.chars().take(280).collect();
                (
                    space_key.unwrap_or(&detail.space_key).to_owned(),
                    title.unwrap_or(&detail.title).to_owned(),
                    page_url.unwrap_or(&detail.url).to_owned(),
                    excerpt.map(str::to_owned).or_else(|| (!ex.is_empty()).then_some(ex)),
                )
            } else {
                (
                    space_key.unwrap_or_default().to_owned(),
                    title.unwrap_or_default().to_owned(),
                    page_url.unwrap_or_default().to_owned(),
                    excerpt.map(str::to_owned),
                )
            };

        validate_safe_http_url(&resolved_url)?;

        let existing = IssueConfluenceLink::first_where(
            IssueConfluenceLink::issue_id.eq(issue.id)
                & IssueConfluenceLink::confluence_instance_id.eq(inst.id)
                & IssueConfluenceLink::page_id.eq(page_id),
        )
        .await?;

        let link = if let Some(mut existing_link) = existing {
            update!(existing_link {
                space_key: &resolved_space,
                title: &resolved_title,
                page_url: &resolved_url,
                excerpt: resolved_excerpt.as_deref(),
                last_synced_at: Some(laravel::now()),
            })
            .await?;
            existing_link
        } else {
            create!(IssueConfluenceLink {
                organization_id: issue.organization_id,
                issue_id: issue.id,
                confluence_instance_id: inst.id,
                page_id,
                space_key: &resolved_space,
                title: &resolved_title,
                page_url: &resolved_url,
                excerpt: resolved_excerpt.as_deref(),
                last_synced_at: Some(laravel::now()),
                created_by: Some(user.id),
            })
            .await?
        };

        let issue_url = format!("{}/browse/{}", app_base_url(), issue.key);
        let _ = client
            .add_remote_issue_link(
                &ctx,
                RemoteIssueLinkInput {
                    page_id: page_id.to_owned(),
                    issue_key: issue.key.clone(),
                    issue_title: issue.summary.clone(),
                    issue_url,
                },
            )
            .await;

        Ok(link)
    }

    pub async fn unlink_page_from_issue(
        issue: &Issue,
        inst: Option<&ConfluenceInstance>,
        link: IssueConfluenceLink,
    ) -> laravel::Result<()> {
        let instance_id = link.confluence_instance_id;
        let page_id = link.page_id.clone();
        link.delete().await?;
        Self::invalidate_preview_cache(instance_id, &page_id).await;

        if let Some(instance) = inst
            && let Ok(ctx) = Self::build_context(instance)
        {
            let _ = ConfluenceClient::new()
                .remove_remote_issue_link(&ctx, &page_id, &issue.key)
                .await;
        }
        Ok(())
    }

    pub async fn create_page_and_link(
        user: &User,
        issue: &Issue,
        inst: &ConfluenceInstance,
        space_key: &str,
        title: &str,
        parent_id: Option<&str>,
        content_markdown: &str,
    ) -> laravel::Result<(WikiPage, IssueConfluenceLink)> {
        let ctx = Self::build_context(inst)?;
        let client = ConfluenceClient::new();
        let page = client
            .create_page(
                &ctx,
                CreateWikiPageInput {
                    space_key: space_key.to_owned(),
                    parent_id: parent_id.map(str::to_owned),
                    title: title.to_owned(),
                    content_markdown: content_markdown.to_owned(),
                },
            )
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let excerpt: String = content_markdown.chars().take(280).collect();
        let link = Self::link_page_to_issue(
            user,
            issue,
            inst,
            &page.id,
            Some(&page.space_key),
            Some(&page.title),
            Some(&page.url),
            (!excerpt.is_empty()).then_some(excerpt.as_str()),
        )
        .await?;

        Ok((page, link))
    }

    pub async fn create_page_from_storage(
        inst: &ConfluenceInstance,
        space_key: &str,
        title: &str,
        parent_id: Option<&str>,
        storage_xhtml: &str,
        fallback_markdown: &str,
    ) -> laravel::Result<WikiPage> {
        let ctx = Self::build_context(inst)?;
        ConfluenceClient::new()
            .create_page_storage(&ctx, space_key, title, parent_id, storage_xhtml, fallback_markdown)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))
    }

    pub async fn import_space_archive(
        user: &User,
        project: &Project,
        zip_bytes: &[u8],
        space_key_override: Option<&str>,
    ) -> laravel::Result<(ConfluenceImportBatch, Vec<ImportedDocDraft>)> {
        let entries = read_bounded_confluence_zip(zip_bytes)?;
        let entry_map: HashMap<String, Vec<u8>> = entries.into_iter().collect();

        let entities = entry_map
            .iter()
            .find(|(path, _)| {
                path.eq_ignore_ascii_case("entities.xml") || path.to_ascii_lowercase().ends_with("/entities.xml")
            })
            .map(|(_, xml)| {
                std::str::from_utf8(xml)
                    .map_err(|_| unprocessable("Confluence entities.xml must be valid UTF-8."))
                    .and_then(parse_confluence_entities_xml)
            })
            .transpose()?;
        let mut html_paths: Vec<String> = Vec::new();
        if entities.is_none() {
            html_paths = entry_map
                .keys()
                .filter(|p| {
                    let lower = p.to_ascii_lowercase();
                    lower.ends_with(".html") || lower.ends_with(".htm")
                })
                .cloned()
                .collect();
            html_paths.sort();
            if html_paths.is_empty() {
                return Err(unprocessable(
                    "Archive does not contain Confluence entities.xml or HTML pages.",
                ));
            }
            if html_paths.len() > 1 {
                html_paths.retain(|p| !p.eq_ignore_ascii_case("index.html"));
            }
        }

        let space_key = space_key_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| entities.as_ref().and_then(|e| e.space_key.clone()))
            .unwrap_or_else(|| if entities.is_some() { "SPACE" } else { "HTML" }.to_owned());
        let options = ImportOptions {
            is_fetched: true,
            vietnamese: user.locale.starts_with("vi"),
            ..Default::default()
        };
        let mut report = ImportReport::default();
        report.notes.insert("archive_without_history".to_owned());
        if entities.is_none() {
            report.notes.insert("archive_without_access".to_owned());
        }

        let settings = file_storage::resolve_settings().await?;
        let (disk_name, _) = file_storage::active_disk(&settings)?;
        let mut batch = create!(ConfluenceImportBatch {
            organization_id: project.organization_id,
            project_id: project.id,
            confluence_instance_id: None::<u64>,
            space_key: &space_key,
            started_by: user.id,
            status: "running",
            pages_imported: 0,
            storage_disk: &disk_name,
            options_json: serde_json::to_value(&options)?,
            report_json: serde_json::to_value(&report)?,
        })
        .await?;

        let outcome = match entities {
            Some(parsed) => {
                Self::stage_entities_archive(user, &mut batch, parsed, &entry_map, options.vietnamese, &mut report)
                    .await
            }
            None => Self::stage_html_archive(user, &mut batch, &html_paths, &entry_map, &mut report).await,
        };
        let drafts = match outcome {
            Ok(drafts) => drafts,
            Err(err) => {
                let message: String = err.to_string().chars().take(1000).collect();
                update!(batch {
                    status: "failed",
                    error_message: Some(message.as_str()),
                    finished_at: Some(laravel::now()),
                })
                .await?;
                return Err(err);
            }
        };
        update!(batch {
            status: "completed",
            total_pages: Some(drafts.len() as i32),
            report_json: serde_json::to_value(&report)?,
            finished_at: Some(laravel::now()),
        })
        .await?;
        Ok((batch, drafts))
    }

    async fn stage_entities_archive(
        user: &User,
        batch: &mut ConfluenceImportBatch,
        parsed: ParsedConfluenceSpaceXml,
        entry_map: &HashMap<String, Vec<u8>>,
        vietnamese: bool,
        report: &mut ImportReport,
    ) -> laravel::Result<Vec<ImportedDocDraft>> {
        let stage = FileStage::open(batch).await?;
        let parents: HashMap<String, Option<String>> = parsed
            .pages
            .iter()
            .map(|page| (page.id.clone(), page.parent_id.clone()))
            .collect();
        let mut drafts = Vec::new();
        for page in parsed.pages {
            let first_pass = confluence_storage_to_doc(&page.title, &page.storage_xhtml, "");
            let mut names: Vec<(String, Option<&str>)> = page
                .attachments
                .iter()
                .map(|a| (a.filename.clone(), Some(a.id.as_str())))
                .collect();
            for file in first_pass.file_refs.iter().filter(|f| f.page_title.is_none()) {
                if !names.iter().any(|(name, _)| name.eq_ignore_ascii_case(&file.filename)) {
                    names.push((file.filename.clone(), None));
                }
            }

            let mut resources = ConversionResources {
                vietnamese,
                attachment_names: page.attachments.iter().map(|a| a.filename.clone()).collect(),
                ..Default::default()
            };
            let mut files = Vec::new();
            for (idx, (name, attachment_id)) in names.iter().enumerate() {
                let resolved = match find_confluence_archive_attachment(entry_map, &page.id, *attachment_id, name) {
                    Some(bytes) => match stage.put(&page.id, idx, name, bytes, false).await? {
                        Ok(file) => {
                            let url = stage.url(&file);
                            files.push(file);
                            report.files_imported += 1;
                            ResolvedFile::Available(url)
                        }
                        Err(reason) => {
                            report.file_issue(&page.title, name, "rejected", Some(reason));
                            ResolvedFile::Unavailable
                        }
                    },
                    None => {
                        report.file_issue(&page.title, name, "missing", None);
                        ResolvedFile::Unavailable
                    }
                };
                resources
                    .files
                    .insert(attachment_placeholder("", name), resolved.clone());
                for file in &first_pass.file_refs {
                    if file.page_title.is_none() && file.filename.eq_ignore_ascii_case(name) {
                        resources.files.insert(file.placeholder.clone(), resolved.clone());
                    }
                }
            }
            for file in first_pass.file_refs.iter().filter(|f| f.page_title.is_some()) {
                report.file_issue(&page.title, &file.filename, "missing", None);
                resources
                    .files
                    .insert(file.placeholder.clone(), ResolvedFile::Unavailable);
            }

            let converted = confluence_storage_to_doc_with(&page.title, &page.storage_xhtml, "", &resources);
            report.count_macros(&converted.unsupported_macros);
            if converted.is_oversized {
                report.page_issue(&page.title, "oversized", None);
            }
            // The export names people by internal keys only, so restricted pages stay with the importer.
            let is_restricted = is_restricted_in_archive(&page.id, &parents, &parsed.restricted_page_ids);
            if is_restricted {
                report.restricted_pages += 1;
                report.page_issue(&page.title, "access_unknown", None);
            }
            let metadata = DraftMetadata {
                fingerprint: fingerprint(&page.title, &page.storage_xhtml, &files),
                ..Default::default()
            };
            let source_url = format!("/confluence-archive/{}/{}", batch.space_key, page.id);
            let draft = save_draft(
                user,
                batch,
                report,
                NewDraft {
                    external_page_id: &page.id,
                    parent_external_id: page.parent_id.as_deref(),
                    title: &page.title,
                    source_url: &source_url,
                    content_json: converted.tiptap_json,
                    content_html: &converted.clean_html,
                    content_markdown: &converted.markdown,
                    content_stripped: &converted.plain_text,
                    files: &files,
                    metadata: &metadata,
                    is_restricted,
                },
            )
            .await?;
            drafts.push(draft);
        }
        Ok(drafts)
    }

    async fn stage_html_archive(
        user: &User,
        batch: &mut ConfluenceImportBatch,
        html_paths: &[String],
        entry_map: &HashMap<String, Vec<u8>>,
        report: &mut ImportReport,
    ) -> laravel::Result<Vec<ImportedDocDraft>> {
        let stage = FileStage::open(batch).await?;
        let mut drafts = Vec::new();
        for (page_idx, html_path) in html_paths.iter().enumerate() {
            let Some(html) = entry_map.get(html_path) else {
                continue;
            };
            let Ok(html_str) = std::str::from_utf8(html) else {
                report.page_issue(html_path, "unreadable", None);
                continue;
            };
            let parsed = tiptap::html_to_doc(html_str, &tiptap::ImportLinkContext::default());
            let mut doc = parsed.doc;
            let title = parsed
                .inferred_title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| {
                    html_path
                        .rsplit('/')
                        .next()
                        .unwrap_or("Untitled")
                        .trim_end_matches(".html")
                        .trim_end_matches(".htm")
                        .to_owned()
                });
            let base_dir = html_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            let staged_page = format!("html-{page_idx}");
            let mut replacements: Vec<(String, String)> = Vec::new();
            let mut files = Vec::new();

            for (asset_idx, link) in parsed.unresolved_links.iter().enumerate() {
                let tiptap::UnresolvedLinkKind::RelativeAsset { path, .. } = &link.kind else {
                    continue;
                };
                let name = path
                    .split(['?', '#'])
                    .next()
                    .and_then(|p| p.rsplit('/').next())
                    .unwrap_or("asset.bin");
                let bytes = resolve_relative_zip_path(base_dir, path).and_then(|resolved| entry_map.get(&resolved));
                let Some(bytes) = bytes else {
                    report.file_issue(&title, name, "missing", None);
                    continue;
                };
                match stage.put(&staged_page, asset_idx, name, bytes, false).await? {
                    Ok(file) => {
                        replacements.push((link.placeholder_token.clone(), stage.url(&file)));
                        files.push(file);
                        report.files_imported += 1;
                    }
                    Err(reason) => report.file_issue(&title, name, "rejected", Some(reason)),
                }
            }

            rewrite_placeholders(&mut doc, &replacements);
            let doc = tiptap::sanitize_doc_for_page(&doc);
            let clean_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
            let markdown = tiptap::to_markdown_body(&doc, true, &HashMap::new());
            let plain_text = tiptap::extract_text(&doc);
            // Pages of an HTML export have no id of their own; the file path is stable between exports.
            let path_hash = hex::encode(Sha256::digest(format!("{}/{html_path}", batch.space_key).as_bytes()));
            let external_id = format!("html-{}", &path_hash[..16]);
            let source_url = format!("/confluence-archive/{}/{html_path}", batch.space_key);
            let metadata = DraftMetadata {
                fingerprint: fingerprint(&title, html_str, &files),
                ..Default::default()
            };
            let draft = save_draft(
                user,
                batch,
                report,
                NewDraft {
                    external_page_id: &external_id,
                    parent_external_id: None,
                    title: &title,
                    source_url: &source_url,
                    content_json: doc,
                    content_html: &clean_html,
                    content_markdown: &markdown,
                    content_stripped: &plain_text,
                    files: &files,
                    metadata: &metadata,
                    is_restricted: false,
                },
            )
            .await?;
            drafts.push(draft);
        }
        Ok(drafts)
    }

    pub fn build_sprint_retro_xhtml(project: &Project, sprint: &Sprint, issues: &[Issue]) -> String {
        let mut completed = Vec::new();
        let mut incomplete = Vec::new();
        let mut completed_points = 0.0_f64;
        let mut total_points = 0.0_f64;

        for iss in issues {
            let pts = iss.story_points.unwrap_or(0.0);
            total_points += pts;
            if iss.status.category == StatusCategory::Done {
                completed_points += pts;
                completed.push(iss);
            } else {
                incomplete.push(iss);
            }
        }

        let start_str = sprint
            .start_date
            .map(|d| d.to_string())
            .unwrap_or_else(|| "N/A".to_owned());
        let end_str = sprint
            .end_date
            .map(|d| d.to_string())
            .unwrap_or_else(|| "N/A".to_owned());
        let goal_str = sprint.goal.as_deref().unwrap_or("No sprint goal recorded.");

        let mut xhtml = format!(
            "<h1>{} — Sprint Retrospective: {}</h1>\
             <p><strong>Sprint Goal:</strong> {}</p>\
             <p><strong>Dates:</strong> {} to {}</p>\
             <p><strong>Velocity:</strong> {:.1} / {:.1} story points ({} completed, {} incomplete)</p>",
            xml_escape(&project.name),
            xml_escape(&sprint.name),
            xml_escape(goal_str),
            xml_escape(&start_str),
            xml_escape(&end_str),
            completed_points,
            total_points,
            completed.len(),
            incomplete.len(),
        );

        xhtml.push_str("<h2>Completed Issues</h2>");
        if completed.is_empty() {
            xhtml.push_str("<p>No completed issues.</p>");
        } else {
            xhtml.push_str("<ul>");
            for iss in completed {
                xhtml.push_str(&format!(
                    "<li><strong>{}</strong> — {} ({} pts)</li>",
                    xml_escape(&iss.key),
                    xml_escape(&iss.summary),
                    iss.story_points
                        .map(|p| format!("{p:.1}"))
                        .unwrap_or_else(|| "0".to_owned())
                ));
            }
            xhtml.push_str("</ul>");
        }

        xhtml.push_str("<h2>Incomplete / Carry-over Issues</h2>");
        if incomplete.is_empty() {
            xhtml.push_str("<p>All sprint issues completed.</p>");
        } else {
            xhtml.push_str("<ul>");
            for iss in incomplete {
                xhtml.push_str(&format!(
                    "<li><strong>{}</strong> — {} [{}]</li>",
                    xml_escape(&iss.key),
                    xml_escape(&iss.summary),
                    xml_escape(&iss.status.name),
                ));
            }
            xhtml.push_str("</ul>");
        }

        xhtml.push_str("<h2>Action Items</h2><ac:task-list><ac:task><ac:task-status>incomplete</ac:task-status><ac:task-body>Review carry-over items and assign owners</ac:task-body></ac:task></ac:task-list>");
        xhtml
    }

    pub fn build_release_notes_xhtml(
        project: &Project,
        version: &Version,
        groups: &[(IssueType, Vec<Issue>)],
    ) -> String {
        let rel_date = version
            .release_date
            .map(|d| d.to_string())
            .unwrap_or_else(|| "TBD".to_owned());
        let mut xhtml = format!(
            "<h1>{} — Release Notes: {}</h1>\
             <p><strong>Release Date:</strong> {}</p>",
            xml_escape(&project.name),
            xml_escape(&version.name),
            xml_escape(&rel_date),
        );
        if let Some(ref desc) = version.description
            && !desc.trim().is_empty()
        {
            xhtml.push_str(&format!("<p>{}</p>", xml_escape(desc.trim())));
        }

        if groups.is_empty() {
            xhtml.push_str("<p>No issues assigned to this release version.</p>");
            return xhtml;
        }

        for (issue_type, items) in groups {
            xhtml.push_str(&format!("<h2>{}</h2><ul>", xml_escape(&issue_type.name)));
            for iss in items {
                xhtml.push_str(&format!(
                    "<li><strong>{}</strong> — {} ({} · {})</li>",
                    xml_escape(&iss.key),
                    xml_escape(&iss.summary),
                    xml_escape(&iss.status.name),
                    xml_escape(&iss.priority.name),
                ));
            }
            xhtml.push_str("</ul>");
        }

        xhtml
    }
}

fn validate_safe_http_url(raw_url: &str) -> laravel::Result<()> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(laravel::Error::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            std::io::Error::other("URL must be a valid http:// or https:// URL without control characters."),
        ));
    }
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return Err(laravel::Error::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            std::io::Error::other("URL must be a valid http:// or https:// URL."),
        ));
    };
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(laravel::Error::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            std::io::Error::other("URL must use http:// or https:// with a valid host."),
        ));
    }
    Ok(())
}

fn rewrite_placeholders(node: &mut Value, replacements: &[(String, String)]) {
    let resolve = |slot: &mut Value| {
        if let Some((_, url)) = slot
            .as_str()
            .and_then(|current| replacements.iter().find(|(token, _)| token == current))
        {
            *slot = Value::String(url.clone());
        }
    };
    if let Some(src) = node.pointer_mut("/attrs/src") {
        resolve(src);
    }
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        for mark in marks {
            if let Some(href) = mark.pointer_mut("/attrs/href") {
                resolve(href);
            }
        }
    }
    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            rewrite_placeholders(child, replacements);
        }
    }
}

/// A view restriction covers the page it is set on and everything below it.
fn is_restricted_in_archive(
    page_id: &str,
    parents: &HashMap<String, Option<String>>,
    restricted: &HashSet<String>,
) -> bool {
    let mut current = Some(page_id);
    // Bounded by the number of pages, so a loop in the export cannot hang the import.
    for _ in 0..=parents.len() {
        let Some(id) = current else {
            return false;
        };
        if restricted.contains(id) {
            return true;
        }
        current = parents.get(id).and_then(|parent| parent.as_deref());
    }
    false
}

fn xml_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

const CONFLUENCE_MAX_ZIP_ENTRIES: usize = 1_000;
const CONFLUENCE_MAX_UNCOMPRESSED_BYTES: usize = 100 * 1024 * 1024;
const CONFLUENCE_MAX_SINGLE_FILE_BYTES: usize = 10 * 1024 * 1024;
const CONFLUENCE_MAX_ZIP_RATIO: u64 = 100;
const CONFLUENCE_MAX_XML_DEPTH: usize = 64;
const CONFLUENCE_MAX_XML_NODES: usize = 100_000;

fn unprocessable(msg: impl Into<String>) -> laravel::Error {
    laravel::Error::new(StatusCode::UNPROCESSABLE_ENTITY, std::io::Error::other(msg.into()))
}

fn validate_safe_zip_entry_path(raw: &str) -> laravel::Result<String> {
    if raw.is_empty() || raw.contains('\0') || raw.chars().any(char::is_control) {
        return Err(unprocessable(
            "Archive contains invalid control characters in entry path.",
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || raw.contains('\\') {
        return Err(unprocessable("Archive contains an unsafe absolute or backslash path."));
    }
    let parts: Vec<&str> = raw.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return Err(unprocessable("Archive contains an empty entry path."));
    }
    if let Some(first) = parts.first()
        && first.len() == 2
        && first.as_bytes()[0].is_ascii_alphabetic()
        && first.as_bytes()[1] == b':'
    {
        return Err(unprocessable("Archive contains a forbidden drive-prefixed path."));
    }
    if parts.iter().any(|p| *p == ".." || *p == ".") {
        return Err(unprocessable("Archive contains forbidden path traversal segments."));
    }
    Ok(parts.join("/"))
}

fn is_ignored_archive_entry(path: &str) -> bool {
    path == "__MACOSX"
        || path.starts_with("__MACOSX/")
        || path.split('/').any(|seg| seg == ".DS_Store" || seg == "Thumbs.db")
}

fn read_bounded_confluence_zip(zip_bytes: &[u8]) -> laravel::Result<Vec<(String, Vec<u8>)>> {
    let cursor = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|_| unprocessable("Invalid or corrupted ZIP archive."))?;
    if archive.len() > CONFLUENCE_MAX_ZIP_ENTRIES {
        return Err(unprocessable(format!(
            "Archive exceeds the maximum limit of {CONFLUENCE_MAX_ZIP_ENTRIES} entries."
        )));
    }

    let mut total_uncompressed: usize = 0;
    let mut entries = Vec::new();

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|_| unprocessable("Failed to read entry from ZIP archive."))?;
        if let Some(mode) = file.unix_mode()
            && (mode & 0o170000) == 0o120000
        {
            return Err(unprocessable("Archive contains forbidden symlinks."));
        }
        let raw_name = file.name().to_owned();
        if file.is_dir() || raw_name.ends_with('/') {
            validate_safe_zip_entry_path(raw_name.trim_end_matches('/'))?;
            continue;
        }
        let clean_path = validate_safe_zip_entry_path(&raw_name)?;
        if is_ignored_archive_entry(&clean_path) {
            continue;
        }

        let declared_size = file.size();
        if declared_size > CONFLUENCE_MAX_SINGLE_FILE_BYTES as u64 {
            return Err(unprocessable("Archive entry exceeds the 10 MB per-file limit."));
        }
        let compressed_size = file.compressed_size();
        if file.compression() != zip::CompressionMethod::Stored
            && ((compressed_size == 0 && declared_size > 0)
                || declared_size > compressed_size.saturating_mul(CONFLUENCE_MAX_ZIP_RATIO))
        {
            return Err(unprocessable("Archive entry exceeds safe compression ratio."));
        }

        let mut buf = Vec::with_capacity((declared_size as usize).min(64 * 1024));
        let mut chunk = [0_u8; 8192];
        loop {
            let n = file
                .read(&mut chunk)
                .map_err(|_| unprocessable("Failed to decompress ZIP archive entry."))?;
            if n == 0 {
                break;
            }
            if buf.len() + n > CONFLUENCE_MAX_SINGLE_FILE_BYTES {
                return Err(unprocessable("Archive entry exceeds the 10 MB per-file limit."));
            }
            total_uncompressed = total_uncompressed
                .checked_add(n)
                .ok_or_else(|| unprocessable("Archive exceeds total uncompressed size limit."))?;
            if total_uncompressed > CONFLUENCE_MAX_UNCOMPRESSED_BYTES {
                return Err(unprocessable("Archive exceeds the 100 MB total uncompressed limit."));
            }
            buf.extend_from_slice(&chunk[..n]);
        }

        if file.compression() != zip::CompressionMethod::Stored
            && ((compressed_size == 0 && !buf.is_empty())
                || (buf.len() as u64) > compressed_size.saturating_mul(CONFLUENCE_MAX_ZIP_RATIO))
        {
            return Err(unprocessable("Archive entry exceeds safe compression ratio."));
        }

        entries.push((clean_path, buf));
    }

    // Strip common single top-level wrapper folder when all files live under it.
    if !entries.is_empty() && entries.iter().all(|(p, _)| p.contains('/')) {
        let first_seg = entries[0].0.split('/').next().unwrap_or("");
        if !first_seg.is_empty()
            && entries
                .iter()
                .all(|(p, _)| p.starts_with(first_seg) && p.as_bytes().get(first_seg.len()) == Some(&b'/'))
        {
            let prefix_len = first_seg.len() + 1;
            entries = entries
                .into_iter()
                .map(|(p, b)| (p[prefix_len..].to_owned(), b))
                .collect();
        }
    }

    Ok(entries)
}

fn resolve_relative_zip_path(base_dir: &str, raw_rel: &str) -> Option<String> {
    let clean_rel = raw_rel.split(['?', '#']).next()?.trim().replace('\\', "/");
    if clean_rel.is_empty() || clean_rel.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in clean_rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

struct ParsedEntitiesAttachment {
    id: String,
    filename: String,
    page_id: Option<String>,
}

struct ParsedEntitiesBody {
    id: String,
    body_type: Option<String>,
    body: String,
    page_id: Option<String>,
}

struct ParsedEntitiesPage {
    id: String,
    title: String,
    parent_id: Option<String>,
    storage_xhtml: String,
    attachments: Vec<ParsedEntitiesAttachment>,
}

struct ParsedConfluenceSpaceXml {
    space_key: Option<String>,
    pages: Vec<ParsedEntitiesPage>,
    restricted_page_ids: HashSet<String>,
}

fn parse_confluence_entities_xml(xml: &str) -> laravel::Result<ParsedConfluenceSpaceXml> {
    use quick_xml::escape::resolve_predefined_entity;
    use quick_xml::events::Event;
    use quick_xml::{Reader, XmlVersion};

    #[derive(Default)]
    struct RawObject {
        class: String,
        id: String,
        title: String,
        content_status: String,
        space_key: String,
        parent_id: Option<String>,
        page_ref_id: Option<String>,
        body_type: Option<String>,
        body: String,
        file_name: String,
        body_content_ids: Vec<String>,
        attachment_ids: Vec<String>,
        kind: String,
        owning_set_id: Option<String>,
        has_permissions: bool,
        is_old_version: bool,
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut nodes: usize = 0;
    let mut current_obj: Option<RawObject> = None;
    let mut prop_name: Option<String> = None;
    let mut prop_class: Option<String> = None;
    let mut collection_name: Option<String> = None;
    let mut element_class: Option<String> = None;
    let mut reading_id = false;
    let mut text_buf = String::new();

    let mut space_keys: Vec<String> = Vec::new();
    let mut raw_pages: Vec<RawObject> = Vec::new();
    let mut bodies: HashMap<String, ParsedEntitiesBody> = HashMap::new();
    let mut attachments: HashMap<String, ParsedEntitiesAttachment> = HashMap::new();
    let mut view_sets: Vec<RawObject> = Vec::new();
    let mut used_set_ids: HashSet<String> = HashSet::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                nodes += 1;
                if depth > CONFLUENCE_MAX_XML_DEPTH || nodes > CONFLUENCE_MAX_XML_NODES {
                    return Err(unprocessable(
                        "Confluence entities.xml exceeds XML depth or node limits.",
                    ));
                }
                let local = e.local_name().as_ref().to_owned();
                let attr = |key: &str| -> Option<String> {
                    e.attributes()
                        .flatten()
                        .find(|a| a.key.as_ref() == key)
                        .and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok())
                        .map(|v| v.into_owned())
                };
                match local.as_str() {
                    "object" if current_obj.is_none() => {
                        current_obj = Some(RawObject {
                            class: attr("class").unwrap_or_default(),
                            ..Default::default()
                        });
                    }
                    "property" if current_obj.is_some() => {
                        prop_name = attr("name");
                        prop_class = attr("class");
                        text_buf.clear();
                    }
                    "collection" if current_obj.is_some() => {
                        collection_name = attr("name");
                    }
                    "element" if current_obj.is_some() && collection_name.is_some() => {
                        element_class = attr("class");
                    }
                    "id" if current_obj.is_some() => {
                        reading_id = true;
                        text_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(_)) => {
                nodes += 1;
                if nodes > CONFLUENCE_MAX_XML_NODES {
                    return Err(unprocessable("Confluence entities.xml exceeds XML node limits."));
                }
            }
            Ok(Event::Text(e)) => {
                if current_obj.is_some() && (reading_id || prop_name.is_some()) {
                    text_buf.push_str(e.xml_content(XmlVersion::Implicit1_0).as_ref());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if current_obj.is_some() && (reading_id || prop_name.is_some()) {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        text_buf.push(ch);
                    } else if let Some(rep) = resolve_predefined_entity(e.as_ref()) {
                        text_buf.push_str(rep);
                    } else {
                        text_buf.push('&');
                        text_buf.push_str(e.as_ref());
                        text_buf.push(';');
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if current_obj.is_some() && prop_name.is_some() {
                    text_buf.push_str(e.as_ref());
                }
            }
            Ok(Event::End(e)) => {
                let local = e.local_name().as_ref().to_owned();
                if let Some(obj) = current_obj.as_mut() {
                    match local.as_str() {
                        "id" if reading_id => {
                            let val = text_buf.trim().to_owned();
                            if !val.is_empty() {
                                if collection_name.as_deref() == Some("bodyContents")
                                    && element_class.as_deref() == Some("BodyContent")
                                {
                                    obj.body_content_ids.push(val);
                                } else if collection_name.as_deref() == Some("attachments")
                                    && element_class.as_deref() == Some("Attachment")
                                {
                                    obj.attachment_ids.push(val);
                                } else if prop_name.as_deref() == Some("parent")
                                    && prop_class.as_deref() == Some("Page")
                                {
                                    obj.parent_id = Some(val);
                                } else if collection_name.as_deref() == Some("contentPermissions") {
                                    obj.has_permissions = true;
                                } else if prop_name.as_deref() == Some("owningSet") {
                                    obj.owning_set_id = Some(val);
                                } else if prop_name.as_deref() == Some("originalVersion") {
                                    obj.is_old_version = true;
                                } else if matches!(
                                    prop_name.as_deref(),
                                    Some("content" | "owningContent" | "containerContent")
                                ) {
                                    obj.page_ref_id = Some(val);
                                } else if prop_name.is_none() && collection_name.is_none() && obj.id.is_empty() {
                                    obj.id = val;
                                }
                            }
                            reading_id = false;
                            text_buf.clear();
                        }
                        "element" => {
                            element_class = None;
                        }
                        "collection" => {
                            collection_name = None;
                        }
                        "property" => {
                            if let Some(pname) = prop_name.take() {
                                let val = std::mem::take(&mut text_buf);
                                match pname.as_str() {
                                    "title" => obj.title = val.trim().to_owned(),
                                    "key" => obj.space_key = val.trim().to_owned(),
                                    "contentStatus" => obj.content_status = val.trim().to_owned(),
                                    "type" => obj.kind = val.trim().to_owned(),
                                    "bodyType" => obj.body_type = Some(val.trim().to_owned()),
                                    "body" => obj.body = val,
                                    "fileName" | "filename" => obj.file_name = val.trim().to_owned(),
                                    _ => {}
                                }
                            }
                            prop_class = None;
                        }
                        "object" if depth == 2 => {
                            let finished = current_obj.take().expect("checked Some");
                            match finished.class.as_str() {
                                "Space" if !finished.space_key.is_empty() => {
                                    space_keys.push(finished.space_key);
                                }
                                "Page" if !finished.is_old_version => raw_pages.push(finished),
                                "ContentPermissionSet" if finished.kind.eq_ignore_ascii_case("view") => {
                                    view_sets.push(finished);
                                }
                                "ContentPermission" => used_set_ids.extend(finished.owning_set_id),
                                "BodyContent" if !finished.id.is_empty() => {
                                    bodies.insert(
                                        finished.id.clone(),
                                        ParsedEntitiesBody {
                                            id: finished.id,
                                            body_type: finished.body_type,
                                            body: finished.body,
                                            page_id: finished.page_ref_id,
                                        },
                                    );
                                }
                                "Attachment" if !finished.id.is_empty() && !finished.is_old_version => {
                                    let fname = if !finished.file_name.is_empty() {
                                        finished.file_name
                                    } else {
                                        finished.title
                                    };
                                    if !fname.is_empty() {
                                        attachments.insert(
                                            finished.id.clone(),
                                            ParsedEntitiesAttachment {
                                                id: finished.id,
                                                filename: fname,
                                                page_id: finished.page_ref_id,
                                            },
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(unprocessable("Malformed Confluence entities.xml file.")),
            _ => {}
        }
    }

    let mut pages = Vec::new();
    for rp in raw_pages {
        if rp.id.is_empty() || rp.title.is_empty() {
            continue;
        }
        if !rp.content_status.is_empty() && !rp.content_status.eq_ignore_ascii_case("current") {
            continue;
        }

        let mut candidate_bodies: Vec<&ParsedEntitiesBody> =
            rp.body_content_ids.iter().filter_map(|bid| bodies.get(bid)).collect();
        for b in bodies.values() {
            if b.page_id.as_deref() == Some(rp.id.as_str()) && !candidate_bodies.iter().any(|eb| eb.id == b.id) {
                candidate_bodies.push(b);
            }
        }
        let chosen_body = candidate_bodies
            .iter()
            .find(|b| b.body_type.as_deref() == Some("2"))
            .or_else(|| candidate_bodies.first())
            .map(|b| b.body.clone())
            .unwrap_or_else(|| rp.body.clone());

        let mut page_atts = Vec::new();
        for aid in &rp.attachment_ids {
            if let Some(att) = attachments.get(aid) {
                page_atts.push(ParsedEntitiesAttachment {
                    id: att.id.clone(),
                    filename: att.filename.clone(),
                    page_id: Some(rp.id.clone()),
                });
            }
        }
        for att in attachments.values() {
            if att.page_id.as_deref() == Some(rp.id.as_str()) && !page_atts.iter().any(|a| a.id == att.id) {
                page_atts.push(ParsedEntitiesAttachment {
                    id: att.id.clone(),
                    filename: att.filename.clone(),
                    page_id: Some(rp.id.clone()),
                });
            }
        }

        page_atts.sort_by(|a, b| (a.id.len(), &a.id).cmp(&(b.id.len(), &b.id)));

        pages.push(ParsedEntitiesPage {
            id: rp.id,
            title: rp.title,
            parent_id: rp.parent_id,
            storage_xhtml: chosen_body,
            attachments: page_atts,
        });
    }

    Ok(ParsedConfluenceSpaceXml {
        space_key: space_keys.into_iter().next(),
        pages,
        restricted_page_ids: view_sets
            .into_iter()
            .filter(|set| set.has_permissions || used_set_ids.contains(&set.id))
            .filter_map(|set| set.page_ref_id)
            .collect(),
    })
}

fn find_confluence_archive_attachment<'a>(
    entries: &'a HashMap<String, Vec<u8>>,
    page_id: &str,
    attachment_id: Option<&str>,
    filename: &str,
) -> Option<&'a [u8]> {
    if let Some(att_id) = attachment_id {
        let prefix = format!("attachments/{page_id}/{att_id}/");
        let mut versioned: Vec<(&String, &Vec<u8>)> = entries
            .iter()
            .filter(|(p, _)| p.starts_with(&prefix) || **p == format!("attachments/{page_id}/{att_id}"))
            .collect();
        // File names are version numbers, so 10 comes after 9.
        versioned.sort_by_key(|(path, _)| {
            let name = path.rsplit('/').next().unwrap_or_default();
            (name.parse::<u64>().unwrap_or(0), path.as_str())
        });
        if let Some((_, bytes)) = versioned.last() {
            return Some(bytes.as_slice());
        }
    }

    let by_page_fname = format!("attachments/{page_id}/{filename}");
    if let Some(bytes) = entries.get(&by_page_fname) {
        return Some(bytes.as_slice());
    }

    let lower_fname = filename.to_ascii_lowercase();
    entries
        .iter()
        .filter(|(p, _)| {
            // Another page may have a file of the same name, possibly one its readers may not share.
            p.strip_prefix("attachments/")
                .is_none_or(|rest| rest.split('/').next() == Some(page_id) || !rest.contains('/'))
        })
        .find(|(p, _)| {
            p.rsplit('/')
                .next()
                .is_some_and(|base| base.to_ascii_lowercase() == lower_fname)
        })
        .map(|(_, b)| b.as_slice())
}

// ---------------------------------------------------------------------------
// GitLab, CI & Alerting Service
// ---------------------------------------------------------------------------

pub struct GitLabService;

impl GitLabService {
    pub async fn ensure_fresh_oauth_token(inst: &mut GitLabInstance) -> laravel::Result<()> {
        if inst.auth_mode != "oauth" {
            return Ok(());
        }

        let now = Timestamp::now();
        let needs_refresh = match inst.oauth_expires_at {
            Some(exp) => exp.as_second() <= now.as_second() + 60,
            None => inst.oauth_access_token_ciphertext.is_none(),
        };
        if !needs_refresh {
            return Ok(());
        }

        let Some(refresh_token) = decrypt_enterprise_secret(
            inst.organization_id,
            "gitlab_oauth_refresh_token",
            inst.oauth_refresh_token_ciphertext.as_deref(),
        )?
        else {
            return Ok(());
        };
        let Some(client_id) = inst.oauth_client_id.as_deref().filter(|s| !s.trim().is_empty()) else {
            return Ok(());
        };
        let client_secret = decrypt_enterprise_secret(
            inst.organization_id,
            "gitlab_oauth_client_secret",
            inst.oauth_client_secret_ciphertext.as_deref(),
        )?
        .unwrap_or_default();

        let ctx = PluginContext {
            organization_id: inst.organization_id,
            project_id: None,
            config: json!({ "base_url": inst.base_url, "auth_mode": "oauth" }),
            secrets: SecretMap::new(),
            ssrf_policy: SsrfPolicy::new(inst.ssrf_allowlist.0.clone()),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: inst.custom_ca_pem.clone(),
                allow_insecure_tls: inst.allow_insecure_tls,
                timeout_secs: 15,
            },
        };

        let tok = GitLabClient::new()
            .refresh_oauth_token(&ctx, &inst.base_url, client_id, &client_secret, &refresh_token)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let access_ct =
            encrypt_enterprise_secret(inst.organization_id, "gitlab_oauth_access_token", &tok.access_token)?;
        let refresh_ct = match tok.refresh_token {
            Some(ref rt) if !rt.trim().is_empty() => {
                encrypt_enterprise_secret(inst.organization_id, "gitlab_oauth_refresh_token", rt)?
            }
            _ => inst.oauth_refresh_token_ciphertext.clone(),
        };
        let expires_at = tok
            .expires_in
            .and_then(|secs| Timestamp::from_second(now.as_second().saturating_add(secs)).ok());

        update!(inst {
            oauth_access_token_ciphertext: access_ct.as_deref(),
            oauth_refresh_token_ciphertext: refresh_ct.as_deref(),
            oauth_expires_at: expires_at,
        })
        .await?;

        Ok(())
    }

    pub async fn build_context(inst: &mut GitLabInstance) -> laravel::Result<PluginContext> {
        Self::ensure_fresh_oauth_token(inst).await?;
        Self::build_context_readonly(inst)
    }

    pub fn build_context_readonly(inst: &GitLabInstance) -> laravel::Result<PluginContext> {
        let mut secrets = SecretMap::new();
        if let Some(tok) =
            decrypt_enterprise_secret(inst.organization_id, "gitlab_token", inst.token_ciphertext.as_deref())?
        {
            secrets.insert("api_token", tok);
        }
        if let Some(ws) = decrypt_enterprise_secret(
            inst.organization_id,
            "gitlab_webhook_secret",
            inst.webhook_secret_ciphertext.as_deref(),
        )? {
            secrets.insert("webhook_secret", ws);
        }
        if let Some(at) = decrypt_enterprise_secret(
            inst.organization_id,
            "gitlab_oauth_access_token",
            inst.oauth_access_token_ciphertext.as_deref(),
        )? {
            secrets.insert("oauth_access_token", at);
        }

        Ok(PluginContext {
            organization_id: inst.organization_id,
            project_id: None,
            config: json!({
                "base_url": inst.base_url,
                "auth_mode": inst.auth_mode,
            }),
            secrets,
            ssrf_policy: SsrfPolicy::new(inst.ssrf_allowlist.0.clone()),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: inst.custom_ca_pem.clone(),
                allow_insecure_tls: inst.allow_insecure_tls,
                timeout_secs: 15,
            },
        })
    }

    pub async fn test_connection(
        inst: &mut GitLabInstance,
    ) -> laravel::Result<integration_gitlab::GitLabConnectionReport> {
        let ctx = Self::build_context(inst).await?;
        let report = GitLabClient::new()
            .test_connection(&ctx)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let status = if report.reachable && report.authenticated {
            "healthy"
        } else if report.reachable {
            "auth_failed"
        } else {
            "unreachable"
        };

        let _ = update!(inst {
            last_tested_at: Some(laravel::now()),
            last_status: Some(status),
        })
        .await;

        record_delivery_log(
            inst.organization_id,
            "dev-gitlab",
            "outbound",
            "gitlab.test_connection",
            Some(inst.base_url.clone()),
            Some(if report.authenticated { 200 } else { 502 }),
            Some(report.latency_ms as i32),
            json!({ "reachable": report.reachable, "authenticated": report.authenticated, "username": report.username }),
            if report.authenticated { None } else { Some(report.message.clone()) },
        )
        .await;

        Ok(report)
    }

    pub async fn list_groups(inst: &mut GitLabInstance, search: Option<&str>) -> laravel::Result<Vec<GitLabGroup>> {
        let ctx = Self::build_context(inst).await?;
        GitLabClient::new()
            .list_groups(&ctx, search, 100)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))
    }

    pub async fn list_projects(
        inst: &mut GitLabInstance,
        group_id: Option<&str>,
        search: Option<&str>,
    ) -> laravel::Result<Vec<GitLabProjectDto>> {
        let ctx = Self::build_context(inst).await?;
        GitLabClient::new()
            .list_projects(&ctx, group_id, search, 100)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))
    }

    pub async fn ensure_dev_integration_for_mapping(
        inst: &GitLabInstance,
        mapping: &mut GitLabRepoMapping,
    ) -> laravel::Result<u64> {
        if let Some(did) = mapping.dev_integration_id {
            return Ok(did);
        }
        let secret = decrypt_enterprise_secret(
            inst.organization_id,
            "gitlab_webhook_secret",
            inst.webhook_secret_ciphertext.as_deref(),
        )?
        .filter(|secret| !secret.trim().is_empty())
        .unwrap_or_else(|| generate_random_urlsafe_token(24));

        let dev_int = create!(DevIntegration {
            organization_id: inst.organization_id,
            provider: DevProvider::Gitlab,
            name: DevIntegration::name_for_repository(&inst.name, &mapping.path_with_namespace),
            webhook_secret: secret,
            api_token: None,
            repo_filter: Some(&mapping.path_with_namespace),
            smart_transitions_enabled: mapping.smart_commits_enabled,
            is_active: true,
        })
        .await?;

        update!(mapping {
            dev_integration_id: Some(dev_int.id),
        })
        .await?;
        Ok(dev_int.id)
    }

    pub async fn register_mapping_webhook(
        inst: &mut GitLabInstance,
        mapping: &mut GitLabRepoMapping,
    ) -> laravel::Result<u64> {
        let ctx = Self::build_context(inst).await?;
        let stored_secret = decrypt_enterprise_secret(
            inst.organization_id,
            "gitlab_webhook_secret",
            inst.webhook_secret_ciphertext.as_deref(),
        )?
        .filter(|secret| !secret.trim().is_empty());
        let secret = match stored_secret {
            Some(secret) => secret,
            None => {
                // Deliveries without a secret are always rejected, so a hook must never be registered without one.
                let secret = generate_random_urlsafe_token(24);
                let ciphertext = encrypt_enterprise_secret(inst.organization_id, "gitlab_webhook_secret", &secret)?;
                update!(inst {
                    webhook_secret_ciphertext: ciphertext.as_deref(),
                })
                .await?;
                secret
            }
        };
        let hook_url = format!("{}/webhooks/gitlab/instance/{}", app_base_url(), inst.id);
        let project_ref = if mapping.gitlab_project_id.trim().is_empty() {
            mapping.path_with_namespace.as_str()
        } else {
            mapping.gitlab_project_id.as_str()
        };

        let client = GitLabClient::new();
        let info = client
            .register_webhook(&ctx, project_ref, RegisterWebhookInput::new(hook_url, Some(secret)))
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;
        if let Some(previous) = mapping.remote_webhook_id.filter(|id| *id != info.id)
            && let Err(error) = client.remove_webhook(&ctx, project_ref, previous).await
        {
            tracing::warn!(mapping_id = mapping.id, %error, "Could not remove the replaced GitLab webhook");
        }

        update!(mapping {
            remote_webhook_id: Some(info.id),
        })
        .await?;
        Ok(info.id)
    }

    /// Links branches and merge requests that existed before the webhook. Never changes issue status.
    pub async fn import_mapping_history(
        inst: &mut GitLabInstance,
        mapping: &mut GitLabRepoMapping,
    ) -> laravel::Result<usize> {
        const MAX_PAGES: usize = 5;
        const MAX_OPEN_DETAILS: usize = 50;
        let ctx = Self::build_context(inst).await?;
        let dev_int_id = Self::ensure_dev_integration_for_mapping(inst, mapping).await?;
        let project_ref = if mapping.gitlab_project_id.trim().is_empty() {
            mapping.path_with_namespace.as_str()
        } else {
            mapping.gitlab_project_id.as_str()
        };
        let client = GitLabClient::new();
        let branches = client
            .list_branch_names(&ctx, project_ref, MAX_PAGES)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;
        let merge_requests = client
            .list_recent_merge_requests(&ctx, project_ref, MAX_PAGES)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let repo = mapping.path_with_namespace.as_str();
        let web_url = mapping.web_url.trim_end_matches('/');
        let mut linked = 0;
        for branch in &branches {
            for key in integration_gitlab::extract_branch_issue_keys(branch) {
                let Some(issue) = resolve_project_issue(inst.organization_id, mapping.project_id, &key).await? else {
                    continue;
                };
                upsert_issue_dev_link(
                    issue.id,
                    dev_int_id,
                    DevLinkKind::Branch,
                    &format!("branch:{repo}:{branch}"),
                    branch,
                    &format!("{web_url}/-/tree/{branch}"),
                    repo,
                    Some(branch),
                    "active",
                    None,
                    json!({ "branch": branch }),
                )
                .await?;
                linked += 1;
            }
        }
        // Oldest first, so the most recent activity ends up on top.
        for mr in merge_requests.iter().rev() {
            for key in integration_gitlab::merge_request_delivered_keys(&mr.title, &mr.source_branch, None) {
                let Some(issue) = resolve_project_issue(inst.organization_id, mapping.project_id, &key).await? else {
                    continue;
                };
                upsert_issue_dev_link(
                    issue.id,
                    dev_int_id,
                    DevLinkKind::PullRequest,
                    &format!("mr:{repo}!{}", mr.iid),
                    &format!("!{} {}", mr.iid, mr.title),
                    &mr.web_url,
                    repo,
                    Some(&mr.source_branch),
                    &mr.state,
                    (!mr.author_username.is_empty()).then_some(mr.author_username.as_str()),
                    json!({
                        "iid": mr.iid,
                        "state": mr.state,
                        "draft": mr.draft,
                        "merge_status": mr.merge_status,
                        "has_conflicts": mr.has_conflicts,
                        "source_branch": mr.source_branch,
                        "target_branch": mr.target_branch,
                    }),
                )
                .await?;
                linked += 1;
            }
            gitlab_merge_requests::remember(mapping.id, mapping.organization_id, Snapshot::from_detail(repo, mr))
                .await?;
            refresh_merge_request_links(
                dev_int_id,
                &format!("mr:{repo}!{}", mr.iid),
                &format!("!{} {}", mr.iid, mr.title),
                &mr.state,
                mr.draft,
            )
            .await?;
        }

        let same_repo: Vec<u64> = GitLabRepoMapping::query()
            .filter(GitLabRepoMapping::gitlab_instance_id.eq(inst.id) & GitLabRepoMapping::path_with_namespace.eq(repo))
            .order_by(GitLabRepoMapping::id.asc())
            .pluck(GitLabRepoMapping::project_id)
            .await?;
        for mr in merge_requests
            .iter()
            .filter(|mr| mr.state == "opened")
            .take(MAX_OPEN_DETAILS)
        {
            // The merge requests are already saved; one that GitLab refuses to detail must not lose the rest.
            if let Err(error) = import_open_merge_request(&ctx, mapping, dev_int_id, project_ref, &same_repo, mr).await
            {
                tracing::warn!(mapping_id = mapping.id, iid = mr.iid, %error, "Could not read a merge request's details");
            }
        }
        Ok(linked)
    }

    pub async fn remove_mapping_webhook(
        inst: &mut GitLabInstance,
        mapping: &mut GitLabRepoMapping,
    ) -> laravel::Result<()> {
        let Some(hook_id) = mapping.remote_webhook_id else {
            return Ok(());
        };
        let ctx = Self::build_context(inst).await?;
        let project_ref = if mapping.gitlab_project_id.trim().is_empty() {
            mapping.path_with_namespace.as_str()
        } else {
            mapping.gitlab_project_id.as_str()
        };
        GitLabClient::new()
            .remove_webhook(&ctx, project_ref, hook_id)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        update!(mapping {
            remote_webhook_id: None,
        })
        .await?;
        Ok(())
    }

    pub async fn create_branch_for_issue(
        inst: &mut GitLabInstance,
        mapping: &mut GitLabRepoMapping,
        issue: &Issue,
        branch_name: &str,
        source_ref: Option<&str>,
    ) -> laravel::Result<ScmBranch> {
        let ctx = Self::build_context(inst).await?;
        let repo_ref = if mapping.gitlab_project_id.trim().is_empty() {
            mapping.path_with_namespace.clone()
        } else {
            mapping.gitlab_project_id.clone()
        };
        let ref_name = source_ref
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&mapping.default_branch)
            .to_owned();

        let branch = GitLabClient::new()
            .create_branch(
                &ctx,
                CreateBranchInput {
                    repo: repo_ref,
                    branch_name: branch_name.trim().to_owned(),
                    source_ref: ref_name,
                },
            )
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let dev_int_id = Self::ensure_dev_integration_for_mapping(inst, mapping).await?;
        let branch_url = if branch.web_url.is_empty() {
            format!("{}/-/tree/{}", mapping.web_url.trim_end_matches('/'), branch.name)
        } else {
            branch.web_url.clone()
        };
        upsert_issue_dev_link(
            issue.id,
            dev_int_id,
            DevLinkKind::Branch,
            &format!("branch:{}:{}", mapping.path_with_namespace, branch.name),
            &branch.name,
            &branch_url,
            &mapping.path_with_namespace,
            Some(&branch.name),
            "active",
            None,
            json!({ "commit_sha": branch.commit_sha }),
        )
        .await?;

        Ok(branch)
    }

    pub async fn create_mr_for_issue(
        inst: &mut GitLabInstance,
        mapping: &mut GitLabRepoMapping,
        issue: &Issue,
        title: &str,
        source_branch: &str,
        target_branch: Option<&str>,
        description: Option<&str>,
    ) -> laravel::Result<ScmMergeRequest> {
        let ctx = Self::build_context(inst).await?;
        let repo_ref = if mapping.gitlab_project_id.trim().is_empty() {
            mapping.path_with_namespace.clone()
        } else {
            mapping.gitlab_project_id.clone()
        };
        let target = target_branch
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&mapping.default_branch)
            .to_owned();

        let mr = GitLabClient::new()
            .create_merge_request(
                &ctx,
                CreateMergeRequestInput {
                    repo: repo_ref,
                    title: title.trim().to_owned(),
                    source_branch: source_branch.trim().to_owned(),
                    target_branch: target.clone(),
                    description: description.map(str::to_owned),
                },
            )
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let dev_int_id = Self::ensure_dev_integration_for_mapping(inst, mapping).await?;
        upsert_issue_dev_link(
            issue.id,
            dev_int_id,
            DevLinkKind::PullRequest,
            &format!("mr:{}!{}", mapping.path_with_namespace, mr.number),
            &format!("!{} {}", mr.number, mr.title),
            &mr.web_url,
            &mapping.path_with_namespace,
            Some(source_branch.trim()),
            &mr.state,
            None,
            json!({
                "iid": mr.number,
                "source_branch": source_branch.trim(),
                "target_branch": target,
                "state": mr.state,
            }),
        )
        .await?;

        Ok(mr)
    }

    /// Links a merge request, commit or branch a person pasted. It never changes the issue's status.
    pub async fn link_resource_to_issue(
        inst: &mut GitLabInstance,
        mapping: &mut GitLabRepoMapping,
        issue: &Issue,
        resource: GitLabResource,
    ) -> laravel::Result<()> {
        let ctx = Self::build_context(inst).await?;
        let project_ref = if mapping.gitlab_project_id.trim().is_empty() {
            mapping.path_with_namespace.clone()
        } else {
            mapping.gitlab_project_id.clone()
        };
        let client = GitLabClient::new();
        let failed = |err: integration_sdk::SdkError| laravel::Error::msg(err.to_string());
        let repo = mapping.path_with_namespace.clone();
        let web_url = mapping.web_url.trim_end_matches('/').to_owned();
        let or_default = |url: String, path: String| {
            if url.is_empty() {
                format!("{web_url}/-/{path}")
            } else {
                url
            }
        };

        let (kind, external_id, title, url, branch, status, author, metadata) = match resource {
            GitLabResource::MergeRequest(iid) => {
                let mr = client.merge_request(&ctx, &project_ref, iid).await.map_err(failed)?;
                (
                    DevLinkKind::PullRequest,
                    format!("mr:{repo}!{iid}"),
                    format!("!{iid} {}", mr.title),
                    or_default(mr.web_url, format!("merge_requests/{iid}")),
                    Some(mr.source_branch.clone()),
                    mr.state.clone(),
                    Some(mr.author_username).filter(|name| !name.is_empty()),
                    json!({
                        "iid": iid,
                        "state": mr.state,
                        "draft": mr.draft,
                        "merge_status": mr.merge_status,
                        "has_conflicts": mr.has_conflicts,
                        "source_branch": mr.source_branch,
                        "target_branch": mr.target_branch,
                        "linked_by": "person",
                    }),
                )
            }
            GitLabResource::Commit(sha) => {
                let commit = client.commit(&ctx, &project_ref, &sha).await.map_err(failed)?;
                (
                    DevLinkKind::Commit,
                    commit.sha.clone(),
                    commit.message.lines().next().unwrap_or(&commit.sha).to_owned(),
                    or_default(commit.web_url, format!("commit/{}", commit.sha)),
                    None,
                    "committed".to_owned(),
                    commit.author_name,
                    json!({ "sha": commit.sha, "message": commit.message, "linked_by": "person" }),
                )
            }
            GitLabResource::Branch(name) => {
                let branch = client.branch(&ctx, &project_ref, &name).await.map_err(failed)?;
                (
                    DevLinkKind::Branch,
                    format!("branch:{repo}:{name}"),
                    name.clone(),
                    or_default(branch.web_url, format!("tree/{name}")),
                    Some(name.clone()),
                    "active".to_owned(),
                    None,
                    json!({ "branch": name, "commit_sha": branch.commit_sha, "linked_by": "person" }),
                )
            }
        };

        let dev_int_id = Self::ensure_dev_integration_for_mapping(inst, mapping).await?;
        upsert_issue_dev_link(
            issue.id,
            dev_int_id,
            kind,
            &external_id,
            &title,
            &url,
            &repo,
            branch.as_deref(),
            &status,
            author.as_deref(),
            metadata,
        )
        .await?;
        if let Some(mut link) = IssueDevLink::first_where(
            IssueDevLink::issue_id.eq(issue.id)
                & IssueDevLink::dev_integration_id.eq(dev_int_id)
                & IssueDevLink::kind.eq(kind)
                & IssueDevLink::external_id.eq(&external_id)
                & IssueDevLink::dismissed_at.is_not_null(),
        )
        .await?
        {
            update!(link { dismissed_at: None }).await?;
        }
        announce_dev_links([issue.id]).await
    }

    pub async fn process_instance_webhook(
        inst: &mut GitLabInstance,
        headers: &[(String, String)],
        body: &[u8],
    ) -> laravel::Result<Value> {
        let event = normalize_gitlab_webhook(headers, body).map_err(|err| laravel::Error::msg(err.to_string()))?;

        let all_mappings = GitLabRepoMapping::query()
            .filter(GitLabRepoMapping::gitlab_instance_id.eq(inst.id))
            .order_by(GitLabRepoMapping::id.asc())
            .get()
            .await?;

        let payload_project_id = event.raw_payload.pointer("/project/id").and_then(|v| {
            v.as_u64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(str::to_owned))
        });

        let matched_mappings: Vec<GitLabRepoMapping> = all_mappings
            .into_iter()
            .filter(|m| {
                m.path_with_namespace.eq_ignore_ascii_case(&event.repo_path)
                    || payload_project_id
                        .as_deref()
                        .is_some_and(|pid| !m.gitlab_project_id.trim().is_empty() && m.gitlab_project_id.trim() == pid)
            })
            .collect();

        let mut links_upserted = 0_usize;
        let mut smart_worklogs = 0_usize;
        let mut smart_comments = 0_usize;
        let mut smart_transitions = 0_usize;
        let mut warnings: Vec<String> = Vec::new();
        let mut synced_issue_ids: Vec<u64> = Vec::new();

        let mapped_projects: Vec<u64> = matched_mappings.iter().map(|mapping| mapping.project_id).collect();
        let mut touched_issues: HashSet<u64> = HashSet::new();

        for mut mapping in matched_mappings {
            let dev_int_id = Self::ensure_dev_integration_for_mapping(inst, &mut mapping).await?;
            let mut event = event.clone();
            attach_redmine_references(&mapping, &mut event).await?;
            let repo_web_url = event.repo_web_url.as_deref().unwrap_or(&mapping.web_url);

            match &event.kind {
                GitLabWebhookKind::Push {
                    branch,
                    commits,
                    after_sha,
                    ..
                } => {
                    let mut branch_keys = integration_gitlab::extract_issue_keys(branch);
                    let was_deleted = !after_sha.is_empty() && after_sha.bytes().all(|byte| byte == b'0');
                    if was_deleted {
                        touched_issues.extend(
                            mark_branch_deleted(dev_int_id, &format!("branch:{}:{branch}", event.repo_path)).await?,
                        );
                    } else if !branch.is_empty() {
                        for key in integration_gitlab::extract_branch_issue_keys(branch) {
                            if let Some(issue) = resolve_mentioned_issue(&mapping, &mapped_projects, &key).await? {
                                touched_issues.insert(issue.id);
                                upsert_issue_dev_link(
                                    issue.id,
                                    dev_int_id,
                                    DevLinkKind::Branch,
                                    &format!("branch:{}:{branch}", event.repo_path),
                                    branch,
                                    &format!("{}/-/tree/{branch}", repo_web_url.trim_end_matches('/')),
                                    &event.repo_path,
                                    Some(branch),
                                    "active",
                                    event.actor_name.as_deref(),
                                    json!({ "branch": branch }),
                                )
                                .await?;
                                links_upserted += 1;
                                if !branch_keys.contains(&key) {
                                    branch_keys.push(key);
                                }
                            }
                        }
                    }

                    for commit in commits {
                        let first_line = commit.message.lines().next().unwrap_or(&commit.message);
                        let ambiguous = commit.issue_keys.len() > 1
                            || branch_keys.iter().any(|key| !commit.issue_keys.contains(key));
                        for key in &commit.issue_keys {
                            if let Some(issue) = resolve_mentioned_issue(&mapping, &mapped_projects, key).await? {
                                touched_issues.insert(issue.id);
                                upsert_issue_dev_link(
                                    issue.id,
                                    dev_int_id,
                                    DevLinkKind::Commit,
                                    &commit.sha,
                                    first_line,
                                    &commit.url,
                                    &event.repo_path,
                                    (!branch.is_empty()).then_some(branch.as_str()),
                                    "committed",
                                    commit.author_name.as_deref(),
                                    json!({
                                        "sha": commit.sha,
                                        "message": commit.message,
                                        "association_ambiguous": ambiguous,
                                    }),
                                )
                                .await?;
                                links_upserted += 1;
                            }
                        }

                        if mapping.smart_commits_enabled && !commit.smart_commits.is_empty() {
                            let author_email = commit.author_email.as_deref().or(event.actor_email.as_deref());
                            let author = resolve_gitlab_member(inst, None, author_email).await?;

                            for cmd in &commit.smart_commits {
                                let Some(issue) =
                                    resolve_mentioned_issue(&mapping, &mapped_projects, &cmd.issue_key).await?
                                else {
                                    continue;
                                };

                                let Some(ref actor) = author else {
                                    warnings.push(format!(
                                        "Skipped smart commit for {} (commit {}): author email '{}' does not match an active member. Link this GitLab user under Integrations > GitLab.",
                                        cmd.issue_key,
                                        commit.sha,
                                        author_email.unwrap_or("<missing>")
                                    ));
                                    continue;
                                };

                                // A repository only changes issues of its own project; elsewhere a mention is just a link.
                                if issue.project_id != mapping.project_id {
                                    continue;
                                }
                                // GitLab repeats a commit when its branch is merged or pushed again.
                                if !claim_commit_commands(dev_int_id, &commit.sha, issue.id).await? {
                                    continue;
                                }

                                if let Some(mins) = cmd.time_minutes {
                                    if actor.can(IssuePolicy::work, &issue).await? {
                                        let desc = cmd.comment.clone().or_else(|| {
                                            Some(format!(
                                                "Smart commit {}",
                                                commit.sha.chars().take(8).collect::<String>()
                                            ))
                                        });
                                        let _ = log_work(issue.clone(), actor, mins, laravel::now().into(), desc, None)
                                            .await?;
                                        smart_worklogs += 1;
                                    } else {
                                        warnings.push(format!(
                                            "User {} lacks WorkOnIssues permission on {}",
                                            actor.email, issue.key
                                        ));
                                    }
                                }

                                if let Some(ref comment_text) = cmd.comment {
                                    if actor.can(IssuePolicy::comment, &issue).await? {
                                        add_plain_comment_as_user(&issue, actor, comment_text).await?;
                                        smart_comments += 1;
                                    } else {
                                        warnings.push(format!(
                                            "User {} lacks AddComments permission on {}",
                                            actor.email, issue.key
                                        ));
                                    }
                                }

                                if let Some(ref slug) = cmd.transition_slug
                                    && actor.can(IssuePolicy::transition, &issue).await?
                                    && let Some(target_status) =
                                        find_status_by_slug_or_name(inst.organization_id, slug).await?
                                    && target_status.id != issue.status_id
                                {
                                    let res = WorkflowEngine::execute_internal_transition(
                                        issue.clone(),
                                        actor,
                                        TransitionInput {
                                            to_status_id: Some(target_status.id),
                                            ..Default::default()
                                        },
                                        1,
                                    )
                                    .await;
                                    if res.is_ok() {
                                        smart_transitions += 1;
                                    } else {
                                        warnings.push(
                                            "Smart transition failed; check the workflow and required evidence."
                                                .to_owned(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                GitLabWebhookKind::MergeRequest {
                    iid,
                    title,
                    description,
                    state,
                    action,
                    draft,
                    merge_status,
                    has_conflicts,
                    source_branch,
                    target_branch,
                    web_url,
                    ..
                } => {
                    gitlab_merge_requests::remember(
                        mapping.id,
                        mapping.organization_id,
                        Snapshot {
                            repo_path: &event.repo_path,
                            iid: *iid,
                            title,
                            state,
                            draft: *draft,
                            source_branch,
                            target_branch,
                            web_url,
                            author_username: event.actor_username.as_deref().filter(|_| action == "open"),
                            reviewers: gitlab_merge_requests::reviewers_in_event(&event.raw_payload),
                            last_activity_at: None,
                        },
                    )
                    .await?;
                    if let Some(reviewer) = event.actor_username.as_deref()
                        && let Some(approved) = match action.as_str() {
                            "approved" | "approval" => Some(true),
                            "unapproved" | "unapproval" => Some(false),
                            _ => None,
                        }
                    {
                        gitlab_merge_requests::record_approval(mapping.id, *iid, reviewer, approved).await?;
                    }
                    touched_issues.extend(
                        refresh_merge_request_links(
                            dev_int_id,
                            &format!("mr:{}!{iid}", event.repo_path),
                            &format!("!{iid} {title}"),
                            state,
                            *draft,
                        )
                        .await?,
                    );

                    for key in &event.issue_keys {
                        if let Some(issue) = resolve_mentioned_issue(&mapping, &mapped_projects, key).await? {
                            touched_issues.insert(issue.id);
                            upsert_issue_dev_link(
                                issue.id,
                                dev_int_id,
                                DevLinkKind::PullRequest,
                                &format!("mr:{}!{iid}", event.repo_path),
                                &format!("!{iid} {title}"),
                                web_url,
                                &event.repo_path,
                                Some(source_branch),
                                state,
                                event.actor_name.as_deref(),
                                json!({
                                    "iid": iid,
                                    "state": state,
                                    "draft": draft,
                                    "merge_status": merge_status,
                                    "has_conflicts": has_conflicts,
                                    "source_branch": source_branch,
                                    "target_branch": target_branch,
                                }),
                            )
                            .await?;
                            links_upserted += 1;
                        }
                    }

                    let became_ready = action == "update"
                        && event.raw_payload.pointer("/changes/draft/previous") == Some(&Value::Bool(true))
                        && event.raw_payload.pointer("/changes/draft/current") == Some(&Value::Bool(false));
                    let target = match action.as_str() {
                        // GitLab titles a revert with the original title, which would close the issue it reopens.
                        "merge" if !title.starts_with("Revert ") => Some(SmartTransitionTarget::Done),
                        "open" | "reopen" if !*draft => Some(SmartTransitionTarget::InReview),
                        _ if became_ready => Some(SmartTransitionTarget::InReview),
                        _ => None,
                    };
                    if let Some(target) = target.filter(|_| mapping.smart_commits_enabled) {
                        let actor =
                            resolve_gitlab_member(inst, event.actor_username.as_deref(), event.actor_email.as_deref())
                                .await?;
                        let mut delivered = integration_gitlab::merge_request_delivered_keys(
                            title,
                            source_branch,
                            description.as_deref(),
                        );
                        let numbers =
                            integration_gitlab::merge_request_delivered_numbers(title, description.as_deref());
                        for key in redmine_issue_keys(&mapping, &numbers).await? {
                            if !delivered.contains(&key) {
                                delivered.push(key);
                            }
                        }
                        for key in delivered {
                            let Some(issue) = resolve_mentioned_issue(&mapping, &mapped_projects, &key).await? else {
                                continue;
                            };
                            // A repository only changes issues of its own project; elsewhere a mention is just a link.
                            if issue.project_id != mapping.project_id {
                                continue;
                            }
                            let was_removed = IssueDevLink::query()
                                .filter(
                                    IssueDevLink::issue_id.eq(issue.id)
                                        & IssueDevLink::dev_integration_id.eq(dev_int_id)
                                        & IssueDevLink::kind.eq(DevLinkKind::PullRequest)
                                        & IssueDevLink::external_id.eq(format!("mr:{}!{iid}", event.repo_path))
                                        & IssueDevLink::dismissed_at.is_not_null(),
                                )
                                .exists()
                                .await?;
                            if was_removed {
                                continue;
                            }
                            let has_open_merge_request = matches!(target, SmartTransitionTarget::Done)
                                && IssueDevLink::query()
                                    .filter(
                                        IssueDevLink::issue_id.eq(issue.id)
                                            & IssueDevLink::kind.eq(DevLinkKind::PullRequest)
                                            & IssueDevLink::status.eq("opened")
                                            & IssueDevLink::dismissed_at.is_null(),
                                    )
                                    .exists()
                                    .await?;
                            if has_open_merge_request {
                                continue;
                            }
                            match transition_for_merge_request(&issue, target, actor.as_ref()).await? {
                                SmartOutcome::Applied => smart_transitions += 1,
                                SmartOutcome::Skipped => (),
                                SmartOutcome::Failed => warnings.push(format!(
                                    "{} was not moved for merge request !{iid}; check its workflow and required evidence.",
                                    issue.key
                                )),
                            }
                        }
                    }
                }
                GitLabWebhookKind::MergeRequestNote {
                    iid,
                    title,
                    state,
                    draft,
                    source_branch,
                    target_branch,
                    web_url,
                    ..
                } => {
                    let external_id = format!("mr:{}!{iid}", event.repo_path);
                    for key in &event.issue_keys {
                        let Some(issue) = resolve_mentioned_issue(&mapping, &mapped_projects, key).await? else {
                            continue;
                        };
                        // The merge request's own events carry more detail than a comment does.
                        if dev_link_exists(issue.id, dev_int_id, DevLinkKind::PullRequest, &external_id).await? {
                            continue;
                        }
                        upsert_issue_dev_link(
                            issue.id,
                            dev_int_id,
                            DevLinkKind::PullRequest,
                            &external_id,
                            &format!("!{iid} {title}"),
                            web_url,
                            &event.repo_path,
                            Some(source_branch),
                            state,
                            None,
                            json!({
                                "iid": iid,
                                "state": state,
                                "draft": draft,
                                "source_branch": source_branch,
                                "target_branch": target_branch,
                                "linked_by": "comment",
                            }),
                        )
                        .await?;
                        touched_issues.insert(issue.id);
                        links_upserted += 1;
                    }
                }
                GitLabWebhookKind::CommitNote {
                    sha,
                    message,
                    author_name,
                    web_url,
                    ..
                } => {
                    for key in &event.issue_keys {
                        let Some(issue) = resolve_mentioned_issue(&mapping, &mapped_projects, key).await? else {
                            continue;
                        };
                        if dev_link_exists(issue.id, dev_int_id, DevLinkKind::Commit, sha).await? {
                            continue;
                        }
                        upsert_issue_dev_link(
                            issue.id,
                            dev_int_id,
                            DevLinkKind::Commit,
                            sha,
                            message.lines().next().unwrap_or(sha),
                            web_url,
                            &event.repo_path,
                            None,
                            "committed",
                            author_name.as_deref(),
                            json!({ "sha": sha, "message": message, "linked_by": "comment" }),
                        )
                        .await?;
                        touched_issues.insert(issue.id);
                        links_upserted += 1;
                    }
                }
                GitLabWebhookKind::Pipeline {
                    pipeline_id,
                    git_ref,
                    sha,
                    status,
                    duration_secs,
                    web_url,
                    jobs,
                } => {
                    let ci_keys = ci_issue_keys(&mapping, &event.issue_keys, git_ref).await?;
                    let association = resolve_ci_issue(
                        inst.organization_id,
                        mapping.project_id,
                        &ci_keys,
                        &event.repo_path,
                        Some(sha),
                        Some(dev_int_id),
                    )
                    .await?;
                    let jobs_val = serde_json::to_value(jobs).unwrap_or_else(|_| json!([]));
                    upsert_dev_pipeline(
                        inst.organization_id,
                        mapping.project_id,
                        association,
                        "gitlab_ci",
                        &format!("gl-pipeline:{pipeline_id}"),
                        &format!("gitlab-instance:{}", inst.id),
                        None,
                        &event.repo_path,
                        git_ref,
                        (!sha.is_empty()).then_some(sha.as_str()),
                        status,
                        web_url,
                        duration_secs.map(|d| d as i32),
                        jobs_val,
                        laravel::now().into(),
                    )
                    .await?;
                }
                GitLabWebhookKind::Deployment {
                    deployment_id,
                    environment_name,
                    status,
                    git_ref,
                    sha,
                    deployable_url,
                    ..
                } => {
                    let ci_keys = ci_issue_keys(&mapping, &event.issue_keys, git_ref).await?;
                    let association = resolve_ci_issue(
                        inst.organization_id,
                        mapping.project_id,
                        &ci_keys,
                        &event.repo_path,
                        Some(sha),
                        Some(dev_int_id),
                    )
                    .await?;
                    upsert_dev_deployment(
                        inst.organization_id,
                        mapping.project_id,
                        association,
                        "gitlab_ci",
                        &format!("gl-deploy:{deployment_id}"),
                        &format!("gitlab-instance:{}", inst.id),
                        None,
                        &event.repo_path,
                        environment_name,
                        git_ref,
                        (!sha.is_empty()).then_some(sha.as_str()),
                        status,
                        deployable_url.as_deref(),
                        event.actor_username.as_deref().or(event.actor_name.as_deref()),
                        laravel::now().into(),
                    )
                    .await?;
                }
                GitLabWebhookKind::Issue {
                    id: gl_issue_id,
                    iid: gl_issue_iid,
                    title,
                    description,
                    state,
                    labels,
                    web_url,
                    ..
                } if mapping.bidirectional_issue_sync => {
                    match handle_inbound_gitlab_issue_sync(
                        inst.organization_id,
                        &mapping,
                        *gl_issue_id,
                        *gl_issue_iid,
                        title,
                        description.as_deref(),
                        state,
                        labels,
                        web_url,
                    )
                    .await
                    {
                        Ok(Some(iid)) => synced_issue_ids.push(iid),
                        Ok(None) => (),
                        Err(err) if matches!(err.status().as_u16(), 403 | 404 | 409 | 422) => {
                            // The per-mapping transaction rolled back. Require a durable,
                            // content-free reconciliation record before acknowledging GitLab.
                            let warning = format!(
                                "GitLab issue #{gl_issue_iid} not synced for mapping {}; review permissions and workflow, then replay.",
                                mapping.id
                            );
                            create!(IntegrationDeliveryLog {
                                organization_id: inst.organization_id,
                                plugin_installation_id: None,
                                plugin_id: "dev-gitlab",
                                direction: "inbound",
                                event_name: "gitlab.issue_sync_denied",
                                target_url: None,
                                status_code: Some(i32::from(err.status().as_u16())),
                                duration_ms: None,
                                payload_excerpt: json!({"mapping_id":mapping.id,"gitlab_issue_iid":gl_issue_iid}),
                                error_message: Some(warning.clone()),
                                created_at: laravel::now(),
                            })
                            .await?;
                            warnings.push(warning);
                        }
                        Err(err) => return Err(err),
                    }
                }
                _ => {}
            }
        }

        announce_dev_links(touched_issues).await?;

        Ok(json!({
            "ok": true,
            "event": event.event_name,
            "repo": event.repo_path,
            "links_upserted": links_upserted,
            "smart_worklogs": smart_worklogs,
            "smart_comments": smart_comments,
            "smart_transitions": smart_transitions,
            "synced_issue_ids": synced_issue_ids,
            "warnings": warnings,
        }))
    }

    pub async fn sync_issue_to_gitlab(issue: &Issue, comment_body: Option<&str>) -> laravel::Result<()> {
        let mappings = GitLabRepoMapping::query()
            .filter(
                GitLabRepoMapping::project_id.eq(issue.project_id)
                    & GitLabRepoMapping::bidirectional_issue_sync.eq(true),
            )
            .get()
            .await?;

        if mappings.is_empty() {
            return Ok(());
        }

        let mut loaded = issue.clone();
        loaded.load((Issue::status, Issue::labels)).await?;
        let state_cat = match loaded.status.category {
            StatusCategory::Done => "closed",
            _ => "opened",
        };
        let label_names: Vec<String> = loaded.labels.iter().map(|l| l.name.clone()).collect();
        let desc_text = loaded.description_text.clone().unwrap_or_default();
        let content_hash = compute_issue_sync_hash(&loaded.summary, &desc_text, state_cat, &label_names);

        for mapping in mappings {
            let Some(mut inst) = GitLabInstance::find(mapping.gitlab_instance_id).await? else {
                continue;
            };
            if !inst.is_active {
                continue;
            }
            let ctx = Self::build_context(&mut inst).await?;
            let client = GitLabClient::new();
            let repo_ref = if mapping.gitlab_project_id.trim().is_empty() {
                mapping.path_with_namespace.as_str()
            } else {
                mapping.gitlab_project_id.as_str()
            };

            let existing_link = GitLabIssueSyncLink::first_where(
                GitLabIssueSyncLink::gitlab_repo_mapping_id.eq(mapping.id) & GitLabIssueSyncLink::issue_id.eq(issue.id),
            )
            .await?;

            if let Some(body) = comment_body {
                if let Some(ref link) = existing_link {
                    let _ = client.add_issue_note(&ctx, repo_ref, link.gitlab_issue_iid, body).await;
                }
                continue;
            }

            if let Some(mut link) = existing_link {
                if link.last_synced_hash == content_hash {
                    continue;
                }
                let state_event = if state_cat == "closed" {
                    Some("close".to_owned())
                } else {
                    Some("reopen".to_owned())
                };
                if let Ok(updated) = client
                    .update_issue(
                        &ctx,
                        repo_ref,
                        link.gitlab_issue_iid,
                        UpdateGitLabIssueInput {
                            title: Some(loaded.summary.clone()),
                            description: Some(desc_text.clone()),
                            state_event,
                            labels: Some(label_names.clone()),
                        },
                    )
                    .await
                {
                    let now = laravel::now();
                    update!(link {
                        last_sync_origin: "compasify",
                        last_synced_hash: &content_hash,
                        gitlab_web_url: &updated.web_url,
                        last_synced_at: now,
                    })
                    .await?;
                }
            } else if let Ok(created) = client
                .create_issue(
                    &ctx,
                    repo_ref,
                    CreateGitLabIssueInput {
                        title: loaded.summary.clone(),
                        description: (!desc_text.is_empty()).then_some(desc_text.clone()),
                        labels: label_names.clone(),
                    },
                )
                .await
            {
                let _ = create!(GitLabIssueSyncLink {
                    organization_id: issue.organization_id,
                    gitlab_repo_mapping_id: mapping.id,
                    issue_id: issue.id,
                    gitlab_issue_id: created.id,
                    gitlab_issue_iid: created.iid,
                    gitlab_web_url: &created.web_url,
                    last_sync_origin: "compasify",
                    last_synced_hash: &content_hash,
                    last_synced_at: laravel::now(),
                })
                .await;
            }
        }

        Ok(())
    }

    pub async fn process_ci_webhook(
        receiver: &CiAlertReceiver,
        headers: &[(String, String)],
        body: &[u8],
    ) -> laravel::Result<Value> {
        let kind = CiProviderKind::from_slug(&receiver.provider);
        let event = normalize_ci_webhook(kind, headers, body).map_err(|err| laravel::Error::msg(err.to_string()))?;

        let association = resolve_ci_issue(
            receiver.organization_id,
            receiver.project_id,
            &event.issue_keys,
            &event.repo_name,
            event.commit_sha.as_deref(),
            None,
        )
        .await?;
        let occurred_at = Timestamp::from_str(&event.occurred_at_iso).unwrap_or_else(|_| laravel::now().into());
        let ci_source = format!("receiver:{}", receiver.id);
        let ci_attempt = event.status_attempt.and_then(|attempt| i64::try_from(attempt).ok());

        let issue_id = if let Some(ref env_name) = event.environment_name {
            upsert_dev_deployment(
                receiver.organization_id,
                receiver.project_id,
                association,
                kind.as_str(),
                &event.external_id,
                &ci_source,
                ci_attempt,
                &event.repo_name,
                env_name,
                &event.git_ref,
                event.commit_sha.as_deref(),
                &event.status,
                event.pipeline_url.as_deref(),
                event.actor_name.as_deref(),
                occurred_at,
            )
            .await?
        } else {
            upsert_dev_pipeline(
                receiver.organization_id,
                receiver.project_id,
                association,
                kind.as_str(),
                &event.external_id,
                &ci_source,
                ci_attempt,
                &event.repo_name,
                &event.git_ref,
                event.commit_sha.as_deref(),
                &event.status,
                event.pipeline_url.as_deref().unwrap_or(""),
                None,
                json!([]),
                occurred_at,
            )
            .await?
        };

        Ok(json!({
            "ok": true,
            "provider": kind.as_str(),
            "external_id": event.external_id,
            "environment_name": event.environment_name,
            "status": event.status,
            "issue_id": issue_id,
        }))
    }

    pub async fn process_alert_webhook(
        receiver: &CiAlertReceiver,
        headers: &[(String, String)],
        body: &[u8],
    ) -> laravel::Result<Vec<Value>> {
        const MAX_ALERT_BATCH: usize = 100;
        let provider = AlertProviderKind::from_slug(&receiver.provider);
        let mut alerts = normalize_alert_webhook_batch(provider, headers, body)
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        if alerts.len() > MAX_ALERT_BATCH {
            return Err(laravel::Error::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                std::io::Error::other(format!(
                    "Alert webhook batch size {} exceeds maximum allowed ({MAX_ALERT_BATCH}).",
                    alerts.len()
                )),
            ));
        }

        if provider == AlertProviderKind::Sentry {
            for alert in &mut alerts {
                let has_stable_id = ["/fingerprint", "/data/issue/id", "/data/issue/shortId"]
                    .iter()
                    .any(|ptr| {
                        alert
                            .raw_payload
                            .pointer(ptr)
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .is_some_and(|s| !s.is_empty())
                    });
                if !has_stable_id {
                    let mut fp_labels = alert.labels.clone();
                    if let Some(proj) = alert
                        .raw_payload
                        .pointer("/data/issue/project/slug")
                        .or_else(|| alert.raw_payload.pointer("/project_slug"))
                        .or_else(|| alert.raw_payload.pointer("/data/event/project"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        fp_labels.insert("project".to_owned(), proj.to_owned());
                    }
                    alert.fingerprint =
                        compute_deterministic_fingerprint("sentry", &alert.title, &alert.summary, &fp_labels);
                }
            }
        }

        let mut results = Vec::with_capacity(alerts.len());
        for alert in alerts {
            let res = process_single_alert_atomic(receiver, &alert).await?;
            results.push(res);
        }
        Ok(results)
    }
}

pub fn compute_issue_sync_hash(title: &str, description: &str, state_cat: &str, labels: &[String]) -> String {
    let mut sorted_labels = labels.to_vec();
    sorted_labels.sort();
    let canonical = format!(
        "{}\n---\n{}\n---\n{}\n---\n{}",
        title.trim(),
        description.trim(),
        state_cat.trim().to_ascii_lowercase(),
        sorted_labels.join(",")
    );
    let digest = Sha256::digest(canonical.as_bytes());
    hex::encode(digest)
}

// GitLab only distinguishes open and closed. Preserve an already matching
// state; never choose another edge just because the first one has a gate.
async fn gitlab_status(project: &Project, issue: &Issue, closed: bool) -> laravel::Result<u64> {
    let current = Status::find_or_fail(issue.status_id).await?;
    if (current.category == StatusCategory::Done) == closed {
        return Ok(current.id);
    }
    WorkflowEngine::lock_scheme(project).await?;
    let workflow = WorkflowEngine::resolve_workflow(project, issue.issue_type_id)
        .await?
        .or_abort(422)?;
    WorkflowEngine::lock_definition(workflow.id).await?;
    let wid = workflow.id as i64;
    let org = project.organization_id as i64;
    let from = issue.status_id as i64;
    let candidates = db::query!(
        "SELECT s.* FROM statuses s
        JOIN workflow_statuses ws ON ws.status_id = s.id AND ws.workflow_id = {wid}
        WHERE s.organization_id = {org} AND EXISTS (
            SELECT 1 FROM workflow_transitions t WHERE t.workflow_id = ws.workflow_id
            AND t.to_status_id = s.id AND (t.from_status_id = {from} OR t.from_status_id IS NULL))
        ORDER BY ws.is_initial DESC, ws.id"
    )
    .select_as::<Status>()
    .await?;
    let category = if closed {
        StatusCategory::Done
    } else {
        StatusCategory::ToDo
    };
    candidates
        .iter()
        .find(|s| s.category == category)
        .map(|s| s.id)
        .or_abort(422)
}

#[allow(clippy::too_many_arguments)]
async fn handle_inbound_gitlab_issue_sync(
    org_id: u64,
    mapping: &GitLabRepoMapping,
    gl_issue_id: u64,
    gl_issue_iid: u64,
    title: &str,
    description: Option<&str>,
    state: &str,
    labels: &[String],
    web_url: &str,
) -> laravel::Result<Option<u64>> {
    let state_cat = if state.eq_ignore_ascii_case("closed") {
        "closed"
    } else {
        "opened"
    };
    let desc_str = description.unwrap_or("");
    let content_hash = compute_issue_sync_hash(title, desc_str, state_cat, labels);

    let outcome: Option<u64> = db::transaction(async |_| {
        let pid = mapping.project_id as i64;
        let project = db::query!("SELECT * FROM projects WHERE id = {pid} FOR NO KEY UPDATE")
            .select_one_as::<Project>()
            .await?
            .or_abort(404)?;
        laravel::abort_unless(project.organization_id == org_id, 404)?;
        let mapping_id = mapping.id as i64;
        let remote_id = gl_issue_iid as i64;
        if let Some(iid) = db::query!(
            "SELECT issue_id FROM gitlab_issue_sync_links
             WHERE gitlab_repo_mapping_id = {mapping_id} AND gitlab_issue_iid = {remote_id}"
        )
        .scalar::<i64>()
        .await?
        {
            // Lock the issue before the child link, then recheck the binding
            // and loop-suppression hash after waiting for any prior delivery.
            let issue = db::query!(
                "SELECT * FROM issues WHERE id = {iid} AND deleted_at IS NULL AND archived_at IS NULL FOR UPDATE"
            )
            .select_one_as::<Issue>()
            .await?
            .or_abort(404)?;
            laravel::abort_unless(
                issue.project_id == mapping.project_id && issue.organization_id == org_id,
                404,
            )?;
            let mut link = db::query!(
                "SELECT * FROM gitlab_issue_sync_links WHERE gitlab_repo_mapping_id = {mapping_id}
                 AND gitlab_issue_iid = {remote_id} AND issue_id = {iid} FOR UPDATE"
            )
            .select_one_as::<GitLabIssueSyncLink>()
            .await?
            .or_abort(409)?;
            if link.last_synced_hash == content_hash {
                return Ok(None);
            }

            let actor = resolve_project_sync_actor(org_id, mapping.project_id)
                .await?
                .or_abort(403)?;
            laravel::abort_unless(
                actor.suspended_at.is_none()
                    && !actor.is_agent()
                    && actor.can(IssuePolicy::view, &issue).await?
                    && actor.can(IssuePolicy::update, &issue).await?,
                403,
            )?;
            let sid = gitlab_status(&project, &issue, state_cat == "closed").await?;
            let mut params = UpdateIssueParams {
                summary: laravel::validation::Sometimes::Present(title.to_owned()),
                labels: laravel::validation::Sometimes::Present(labels.to_vec()),
                ..Default::default()
            };
            if sid != issue.status_id {
                params.status_id = laravel::validation::Sometimes::Present(sid);
            }
            let mut updated = update_issue(issue, &actor, params, 1).await?;
            if description.is_some() {
                let doc = tiptap::plain_text_to_doc(desc_str);
                update!(updated {
                    description_json: Some(doc),
                    description_text: Some(desc_str),
                })
                .await?;
            }
            // Advance loop suppression only after the workflow and content writes succeed.
            update!(link {
                last_sync_origin: "gitlab",
                last_synced_hash: &content_hash,
                last_synced_at: laravel::now(),
            })
            .await?;
            return Ok(Some(link.issue_id));
        }

        let actor = resolve_project_sync_actor(org_id, mapping.project_id)
            .await?
            .or_abort(403)?;
        laravel::abort_unless(
            actor.suspended_at.is_none()
                && !actor.is_agent()
                && actor.can(ProjectPolicy::create_issues, &project).await?,
            403,
        )?;
        let type_id = IssueType::default_for_project(&project, "task")
            .await?
            .or_abort(422)?
            .id;

        let created = create_issue_with_options(
            CreateIssueParams {
                project: project.clone(),
                reporter: actor.clone(),
                issue_type_id: type_id,
                status_id: None,
                priority_id: None,
                summary: title.to_owned(),
                description_json: (!desc_str.is_empty()).then(|| tiptap::plain_text_to_doc(desc_str)),
                assignee_id: None,
                team_id: None,
                parent_id: None,
                epic_id: None,
                story_points: None,
                original_estimate_minutes: None,
                start_date: None,
                due_date: None,
                labels: labels.to_vec(),
                component_ids: vec![],
                fix_version_ids: vec![],
                affects_version_ids: vec![],
                automation_depth: 1,
            },
            None,
            serde_json::Map::new(),
            None,
        )
        .await?;

        let target = gitlab_status(&project, &created, state_cat == "closed").await?;
        if created.status_id != target {
            update_issue(
                created.clone(),
                &actor,
                UpdateIssueParams {
                    status_id: laravel::validation::Sometimes::Present(target),
                    ..Default::default()
                },
                1,
            )
            .await?;
        }
        create!(GitLabIssueSyncLink {
            organization_id: org_id,
            gitlab_repo_mapping_id: mapping.id,
            issue_id: created.id,
            gitlab_issue_id: gl_issue_id,
            gitlab_issue_iid: gl_issue_iid,
            gitlab_web_url: web_url,
            last_sync_origin: "gitlab",
            last_synced_hash: &content_hash,
            last_synced_at: laravel::now(),
        })
        .await?;

        Ok(Some(created.id))
    })
    .await?;

    Ok(outcome)
}

async fn process_single_alert_atomic(
    receiver: &CiAlertReceiver,
    alert: &NormalizedAlertEvent,
) -> laravel::Result<Value> {
    let org_id = receiver.organization_id as i64;
    let project_id = receiver.project_id as i64;
    let receiver_id = receiver.id as i64;
    let provider_str = alert.provider.as_str().to_owned();
    let fingerprint = alert.fingerprint.clone();
    let severity = alert.severity.clone();
    let title: String = alert.title.chars().take(480).collect();
    let external_url = alert
        .external_url
        .as_deref()
        .map(|s| s.chars().take(980).collect::<String>());
    let payload_val = alert.raw_payload.clone();
    let alert_status = alert.status.clone();
    let summary = alert.summary.clone();
    let default_issue_type_id = receiver.default_issue_type_id;
    let default_priority_id = receiver.default_priority_id;

    db::transaction(async move |tx| {
        let now: Timestamp = laravel::now().into();

        db::query!(
            tx,
            "INSERT INTO alert_incidents
                (organization_id, project_id, receiver_id, issue_id, provider, fingerprint, severity, status, title, external_url, occurrence_count, first_seen_at, last_seen_at, resolved_at, last_payload, created_at, updated_at)
             VALUES
                ({org_id}, {project_id}, {receiver_id}, NULL, {provider_str}, {fingerprint}, {severity}, 'pending', {title}, {external_url}, 0, {now}, {now}, NULL, {payload_val}, {now}, {now})
             ON CONFLICT (project_id, provider, fingerprint) DO NOTHING"
        )
        .insert()
        .await?;

        let row = db::query!(
            tx,
            "SELECT id, issue_id, status, occurrence_count
             FROM alert_incidents
             WHERE project_id = {project_id} AND provider = {provider_str} AND fingerprint = {fingerprint}
             FOR UPDATE"
        )
        .select_one()
        .await?
        .or_abort(500)?;

        let incident_id: i64 = row.try_get("id")?;
        let existing_issue_id: Option<i64> = row.try_get("issue_id")?;
        let prev_status: String = row.try_get("status")?;
        let prev_count: i32 = row.try_get("occurrence_count")?;

        if alert_status == "resolved" {
            db::query!(
                tx,
                "UPDATE alert_incidents
                 SET status = 'resolved', resolved_at = {now}, last_seen_at = {now}, last_payload = {payload_val}, updated_at = {now}
                 WHERE id = {incident_id}"
            )
            .update()
            .await?;

            if prev_status != "resolved"
                && let Some(iid) = existing_issue_id
                && let Some(issue) = Issue::find(iid as u64).await?
                && let Some(actor) = resolve_project_sync_actor(org_id as u64, project_id as u64).await?
            {
                let comment_msg = format!(
                    "Alert resolved ({provider_str} · fingerprint {fingerprint}): {title}"
                );
                let _ = add_plain_comment_as_user(&issue, &actor, &comment_msg).await;
            }

            return Ok(json!({
                "incident_id": incident_id,
                "issue_id": existing_issue_id,
                "status": "resolved",
                "occurrence_count": prev_count,
                "created_issue": false,
            }));
        }

        // Firing alert
        let (final_issue_id, next_count, created_issue) = if let Some(iid) = existing_issue_id {
            if prev_status == "resolved"
                && let Some(issue) = Issue::find(iid as u64).await?
                && let Some(actor) = resolve_project_sync_actor(org_id as u64, project_id as u64).await?
            {
                let reopen_msg = format!("Alert re-triggered ({provider_str}): {title}");
                let _ = add_plain_comment_as_user(&issue, &actor, &reopen_msg).await;
            }
            (iid, prev_count.saturating_add(1), false)
        } else {
            let project = Project::find_or_fail(project_id as u64).await?;
            let actor = resolve_project_sync_actor(org_id as u64, project_id as u64)
                .await?
                .or_abort(500)?;
            let issue_type_id = match default_issue_type_id {
                Some(tid) => tid,
                None => IssueType::default_for_project(&project, "bug")
                    .await?
                    .map(|t| t.id)
                    .unwrap_or(1),
            };
            let priority_id = match default_priority_id {
                Some(pid) => Some(pid),
                None => map_severity_to_priority_id(org_id as u64, &severity).await?,
            };
            let mut desc_lines = vec![
                format!("Alert Provider: {provider_str}"),
                format!("Severity: {severity}"),
                format!("Fingerprint: {fingerprint}"),
            ];
            if let Some(ref url) = external_url {
                desc_lines.push(format!("Alert URL: {url}"));
            }
            if !summary.trim().is_empty() {
                desc_lines.push(String::new());
                desc_lines.push(summary.clone());
            }
            let created = create_issue_with_options(
                CreateIssueParams {
                    project: project.clone(),
                    reporter: actor,
                    issue_type_id,
                    status_id: None,
                    priority_id,
                    summary: format!("[{provider_str}] {title}"),
                    description_json: Some(tiptap::plain_text_to_doc(&desc_lines.join("\n"))),
                    assignee_id: None,
                    team_id: None,
                    parent_id: None,
                    epic_id: None,
                    story_points: None,
                    original_estimate_minutes: None,
                    start_date: None,
                    due_date: None,
                    labels: vec!["alert".to_owned(), provider_str.clone()],
                    component_ids: vec![],
                    fix_version_ids: vec![],
                    affects_version_ids: vec![],
                    automation_depth: 0,
                },
                None,
                serde_json::Map::new(),
                None,
            )
            .await?;

            // Also dispatch ChatOps alert_fired notification best-effort
            let issue_url = format!("{}/browse/{}", app_base_url(), created.key);
            let _ = ChatOpsService::dispatch_project_event_notifications(
                project.id,
                "alert_fired",
                ChatNotificationPayload {
                    event_type: "alert_fired".to_owned(),
                    title: format!("Alert Fired: {}", created.key),
                    body: format!("{} ({})", created.summary, severity),
                    issue_key: Some(created.key.clone()),
                    issue_url: Some(issue_url),
                    status: None,
                    priority: Some(severity.clone()),
                    assignee: None,
                    actor: Some(provider_str.clone()),
                    color: Some("#DE350B".to_owned()),
                },
            )
            .await;

            (created.id as i64, 1, true)
        };

        db::query!(
            tx,
            "UPDATE alert_incidents
             SET issue_id = {final_issue_id}, status = 'firing', severity = {severity}, title = {title},
                 external_url = {external_url}, occurrence_count = {next_count}, last_seen_at = {now},
                 resolved_at = NULL, last_payload = {payload_val}, updated_at = {now}
             WHERE id = {incident_id}"
        )
        .update()
        .await?;

        Ok(json!({
            "incident_id": incident_id,
            "issue_id": final_issue_id,
            "status": "firing",
            "occurrence_count": next_count,
            "created_issue": created_issue,
        }))
    })
    .await
}

async fn map_severity_to_priority_id(org_id: u64, severity: &str) -> laravel::Result<Option<u64>> {
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org_id))
        .order_by(Priority::rank.asc())
        .get()
        .await?;
    let target = match severity.to_ascii_lowercase().as_str() {
        "critical" | "fatal" => "highest",
        "high" | "error" => "high",
        "low" | "info" => "low",
        _ => "medium",
    };
    Ok(priorities
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(target))
        .or_else(|| priorities.first())
        .map(|p| p.id))
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn upsert_issue_dev_link(
    issue_id: u64,
    dev_integration_id: u64,
    kind: DevLinkKind,
    external_id: &str,
    title: &str,
    url: &str,
    repo_name: &str,
    branch_name: Option<&str>,
    status: &str,
    author_name: Option<&str>,
    metadata: Value,
) -> laravel::Result<()> {
    let kind_str = match kind {
        DevLinkKind::Branch => "branch",
        DevLinkKind::Commit => "commit",
        DevLinkKind::PullRequest => "pull_request",
        DevLinkKind::CiRun => "ci_run",
    };
    let iid = issue_id as i64;
    let did = dev_integration_id as i64;
    let title_t: String = title.chars().take(480).collect();
    let url_t: String = url.chars().take(980).collect();
    let now: Timestamp = laravel::now().into();
    let ambiguous = metadata["association_ambiguous"].as_bool().unwrap_or(false);
    // Only the commit message proves which issue a build of that commit belongs to.
    let proves_origin = matches!(kind, DevLinkKind::Commit) && metadata["linked_by"].is_null();

    if matches!(kind, DevLinkKind::Branch | DevLinkKind::PullRequest) {
        db::query!(
            "INSERT INTO issue_dev_links
                (issue_id, dev_integration_id, kind, external_id, title, url, repo_name, branch_name, status, author_name, metadata, occurred_at, created_at, updated_at)
             VALUES ({iid}, {did}, {kind_str}, {external_id}, {title_t}, {url_t}, {repo_name}, {branch_name}, {status}, {author_name}, {metadata}, {now}, {now}, {now})
             ON CONFLICT (dev_integration_id, kind, external_id, issue_id) WHERE kind IN ('branch', 'pull_request', 'commit')
             DO UPDATE SET
                title = EXCLUDED.title,
                url = EXCLUDED.url,
                repo_name = EXCLUDED.repo_name,
                branch_name = EXCLUDED.branch_name,
                status = EXCLUDED.status,
                author_name = COALESCE(EXCLUDED.author_name, issue_dev_links.author_name),
                metadata = EXCLUDED.metadata,
                occurred_at = EXCLUDED.occurred_at,
                updated_at = EXCLUDED.updated_at"
        )
        .insert()
        .await?;
        if matches!(kind, DevLinkKind::PullRequest) {
            // An issue dropped from the title keeps its link, so its state must follow the merge request too.
            db::query!(
                "UPDATE issue_dev_links SET status = {status}, updated_at = {now}
                 WHERE dev_integration_id = {did} AND kind = 'pull_request' AND external_id = {external_id}
                   AND status <> {status}"
            )
            .update()
            .await?;
        }
        return Ok(());
    }

    if matches!(kind, DevLinkKind::CiRun) {
        db::query!(
            "INSERT INTO issue_dev_links
                (issue_id, dev_integration_id, kind, external_id, title, url, repo_name, branch_name, status, author_name, metadata, occurred_at, created_at, updated_at)
             VALUES ({iid}, {did}, {kind_str}, {external_id}, {title_t}, {url_t}, {repo_name}, {branch_name}, {status}, {author_name}, {metadata}, {now}, {now}, {now})
             ON CONFLICT (dev_integration_id, kind, external_id) WHERE kind = 'ci_run' DO UPDATE SET
                issue_id = EXCLUDED.issue_id,
                title = EXCLUDED.title,
                url = EXCLUDED.url,
                repo_name = EXCLUDED.repo_name,
                branch_name = EXCLUDED.branch_name,
                status = EXCLUDED.status,
                author_name = EXCLUDED.author_name,
                metadata = EXCLUDED.metadata,
                occurred_at = EXCLUDED.occurred_at,
                updated_at = EXCLUDED.updated_at"
        )
        .insert()
        .await?;
        return Ok(());
    }

    db::query!(
        "WITH claim AS (
            INSERT INTO dev_commit_associations (organization_id, repo_name, commit_sha, first_issue_id, is_ambiguous)
            SELECT issue.organization_id, {repo_name}::varchar, {external_id}::varchar, COALESCE(link.issue_id, issue.id),
                {ambiguous} OR (link.issue_id IS NOT NULL AND link.issue_id <> issue.id)
            FROM issues issue
            LEFT JOIN LATERAL (
                SELECT earlier.issue_id FROM issue_dev_links earlier
                WHERE earlier.dev_integration_id = {did} AND earlier.kind = 'commit'
                  AND earlier.external_id = {external_id}::varchar AND earlier.repo_name = {repo_name}::varchar
                  AND earlier.metadata->>'linked_by' IS NULL
                ORDER BY earlier.id LIMIT 1
            ) link ON true
            WHERE issue.id = {iid} AND {proves_origin}
            ON CONFLICT (organization_id, repo_name, commit_sha) DO UPDATE SET
                is_ambiguous = dev_commit_associations.is_ambiguous OR EXCLUDED.is_ambiguous
                    OR dev_commit_associations.first_issue_id <> EXCLUDED.first_issue_id
         )
         INSERT INTO issue_dev_links
            (issue_id, dev_integration_id, kind, external_id, title, url, repo_name, branch_name, status, author_name, metadata, occurred_at, created_at, updated_at)
         VALUES ({iid}, {did}, {kind_str}, {external_id}, {title_t}, {url_t}, {repo_name}, {branch_name}, {status}, {author_name}, {metadata}, {now}, {now}, {now})
         ON CONFLICT (dev_integration_id, kind, external_id, issue_id) WHERE kind IN ('branch', 'pull_request', 'commit')
         DO UPDATE SET
            status = EXCLUDED.status,
            occurred_at = EXCLUDED.occurred_at,
            updated_at = EXCLUDED.updated_at"
    )
    .insert()
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn upsert_dev_pipeline(
    organization_id: u64,
    project_id: u64,
    association: CiIssueAssociation,
    provider: &str,
    external_id: &str,
    ci_source: &str,
    ci_attempt: Option<i64>,
    repo_name: &str,
    git_ref: &str,
    commit_sha: Option<&str>,
    status: &str,
    web_url: &str,
    duration_secs: Option<i32>,
    jobs_json: Value,
    occurred_at: Timestamp,
) -> laravel::Result<Option<u64>> {
    let oid = organization_id as i64;
    let pid = project_id as i64;
    let (association_state, iid) = association.persisted();
    let url_t: String = web_url.chars().take(980).collect();
    let now: Timestamp = laravel::now().into();

    let row = db::query!(
        "INSERT INTO dev_pipelines
            (organization_id, project_id, issue_id, issue_association_state, provider, external_id, ci_source, ci_attempt, ci_issue_anchor, repo_name, git_ref, commit_sha, status, web_url, duration_secs, jobs_json, occurred_at, created_at, updated_at)
         VALUES ({oid}, {pid}, {iid}, {association_state}, {provider}, {external_id}, {ci_source}, {ci_attempt}, {iid}, {repo_name}, {git_ref}, {commit_sha}, {status}, {url_t}, {duration_secs}, {jobs_json}, {occurred_at}, {now}, {now})
         ON CONFLICT (project_id, provider, external_id) DO UPDATE SET
            (issue_id, issue_association_state) = (
                SELECT CASE WHEN next.state = 'verified' THEN COALESCE(EXCLUDED.issue_id, dev_pipelines.issue_id) END, next.state
                FROM (SELECT CASE
                    WHEN dev_pipelines.issue_association_state = 'quarantined'
                      OR EXCLUDED.issue_association_state = 'quarantined'
                      OR dev_pipelines.repo_name <> EXCLUDED.repo_name
                      OR dev_pipelines.commit_sha IS DISTINCT FROM EXCLUDED.commit_sha
                      OR (dev_pipelines.ci_issue_anchor IS NOT NULL AND NOT EXISTS (
                          SELECT 1 FROM issues WHERE id = dev_pipelines.ci_issue_anchor
                            AND organization_id = {oid} AND project_id = {pid} AND deleted_at IS NULL AND archived_at IS NULL))
                 OR COALESCE(dev_pipelines.ci_issue_anchor <> EXCLUDED.issue_id, false)
                    THEN 'quarantined'
                    WHEN dev_pipelines.issue_association_state = 'verified' AND EXCLUDED.issue_association_state = 'pending'
                         AND dev_pipelines.ci_attempt = EXCLUDED.ci_attempt THEN 'verified'
                    WHEN dev_pipelines.issue_association_state = 'verified' AND
                         (dev_pipelines.issue_id IS NULL OR COALESCE(dev_pipelines.issue_id <> EXCLUDED.issue_id, false))
                    THEN 'quarantined' ELSE EXCLUDED.issue_association_state END AS state) next
            ),
            git_ref = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_pipelines.git_ref ELSE EXCLUDED.git_ref END,
            status = CASE WHEN dev_pipelines.ci_attempt IS NOT DISTINCT FROM EXCLUDED.ci_attempt
                AND (dev_pipelines.ci_attempt IS NOT NULL OR (dev_pipelines.issue_association_state = 'verified'
                    AND EXCLUDED.issue_association_state = 'verified'))
                THEN merge_dev_ci_status(dev_pipelines.status, EXCLUDED.status) ELSE EXCLUDED.status END,
            ci_attempt = GREATEST(dev_pipelines.ci_attempt, EXCLUDED.ci_attempt),
            ci_issue_anchor = COALESCE(dev_pipelines.ci_issue_anchor, dev_pipelines.issue_id, EXCLUDED.issue_id),
            web_url = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_pipelines.web_url ELSE EXCLUDED.web_url END,
            duration_secs = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_pipelines.duration_secs ELSE EXCLUDED.duration_secs END,
            jobs_json = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_pipelines.jobs_json ELSE EXCLUDED.jobs_json END,
            occurred_at = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_pipelines.occurred_at ELSE EXCLUDED.occurred_at END,
            updated_at = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_pipelines.updated_at ELSE EXCLUDED.updated_at END
         WHERE (dev_pipelines.ci_source IS NULL OR dev_pipelines.ci_source = EXCLUDED.ci_source)
           AND (EXCLUDED.issue_association_state = 'quarantined' OR dev_pipelines.issue_association_state = 'quarantined'
                OR dev_pipelines.repo_name <> EXCLUDED.repo_name OR dev_pipelines.commit_sha IS DISTINCT FROM EXCLUDED.commit_sha
                 OR COALESCE(dev_pipelines.ci_issue_anchor <> EXCLUDED.issue_id, false)
                 OR (dev_pipelines.ci_source = EXCLUDED.ci_source AND dev_pipelines.ci_attempt IS NULL
                     AND EXCLUDED.ci_attempt = 1 AND EXCLUDED.issue_association_state = 'verified'
                     AND EXCLUDED.commit_sha IS NOT NULL AND EXCLUDED.commit_sha <> '')
                 OR (dev_pipelines.ci_attempt IS NULL AND EXCLUDED.ci_attempt IS NULL
                    AND (EXCLUDED.issue_association_state <> 'pending' OR dev_pipelines.issue_association_state <> 'verified'))
                OR (dev_pipelines.ci_attempt <= EXCLUDED.ci_attempt AND (
                    EXCLUDED.issue_association_state <> 'pending'
                    OR (EXCLUDED.commit_sha IS NOT NULL AND EXCLUDED.commit_sha <> ''
                        AND NOT EXISTS (SELECT 1 FROM dev_commit_associations WHERE organization_id = {oid}
                            AND repo_name = dev_pipelines.repo_name AND commit_sha = dev_pipelines.commit_sha
                            AND (is_ambiguous OR first_issue_id <> dev_pipelines.ci_issue_anchor))))))
         RETURNING CASE WHEN {association_state}::varchar = 'verified' THEN issue_id END AS issue_id"
    )
    .insert_returning()
    .await?;
    let Some(row) = row else { return Ok(None) };
    let issue_id: Option<i64> = row.try_get("issue_id")?;
    Ok(issue_id.map(|id| id as u64))
}

#[allow(clippy::too_many_arguments)]
async fn upsert_dev_deployment(
    organization_id: u64,
    project_id: u64,
    association: CiIssueAssociation,
    provider: &str,
    external_id: &str,
    ci_source: &str,
    ci_attempt: Option<i64>,
    repo_name: &str,
    environment_name: &str,
    git_ref: &str,
    commit_sha: Option<&str>,
    status: &str,
    web_url: Option<&str>,
    actor_name: Option<&str>,
    occurred_at: Timestamp,
) -> laravel::Result<Option<u64>> {
    let oid = organization_id as i64;
    let pid = project_id as i64;
    let (association_state, iid) = association.persisted();
    let url_t = web_url.map(|u| u.chars().take(980).collect::<String>());
    let now: Timestamp = laravel::now().into();

    let row = db::query!(
        "INSERT INTO dev_deployments
            (organization_id, project_id, issue_id, issue_association_state, provider, external_id, ci_source, ci_attempt, ci_issue_anchor, repo_name, environment_name, git_ref, commit_sha, status, web_url, actor_name, occurred_at, created_at, updated_at)
         VALUES ({oid}, {pid}, {iid}, {association_state}, {provider}, {external_id}, {ci_source}, {ci_attempt}, {iid}, {repo_name}, {environment_name}, {git_ref}, {commit_sha}, {status}, {url_t}, {actor_name}, {occurred_at}, {now}, {now})
         ON CONFLICT (project_id, provider, external_id) DO UPDATE SET
            (issue_id, issue_association_state) = (
                SELECT CASE WHEN next.state = 'verified' THEN COALESCE(EXCLUDED.issue_id, dev_deployments.issue_id) END, next.state
                FROM (SELECT CASE
                    WHEN dev_deployments.issue_association_state = 'quarantined'
                      OR EXCLUDED.issue_association_state = 'quarantined'
                      OR dev_deployments.repo_name <> EXCLUDED.repo_name
                      OR dev_deployments.environment_name <> EXCLUDED.environment_name
                      OR dev_deployments.commit_sha IS DISTINCT FROM EXCLUDED.commit_sha
                      OR (dev_deployments.ci_issue_anchor IS NOT NULL AND NOT EXISTS (
                          SELECT 1 FROM issues WHERE id = dev_deployments.ci_issue_anchor
                            AND organization_id = {oid} AND project_id = {pid} AND deleted_at IS NULL AND archived_at IS NULL))
                 OR COALESCE(dev_deployments.ci_issue_anchor <> EXCLUDED.issue_id, false)
                    THEN 'quarantined'
                    WHEN dev_deployments.issue_association_state = 'verified' AND EXCLUDED.issue_association_state = 'pending'
                         AND dev_deployments.ci_attempt = EXCLUDED.ci_attempt THEN 'verified'
                    WHEN dev_deployments.issue_association_state = 'verified' AND
                         (dev_deployments.issue_id IS NULL OR COALESCE(dev_deployments.issue_id <> EXCLUDED.issue_id, false))
                    THEN 'quarantined' ELSE EXCLUDED.issue_association_state END AS state) next
            ),
            git_ref = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_deployments.git_ref ELSE EXCLUDED.git_ref END,
            status = CASE WHEN dev_deployments.ci_attempt IS NOT DISTINCT FROM EXCLUDED.ci_attempt
                AND (dev_deployments.ci_attempt IS NOT NULL OR (dev_deployments.issue_association_state = 'verified'
                    AND EXCLUDED.issue_association_state = 'verified'))
                THEN merge_dev_ci_status(dev_deployments.status, EXCLUDED.status) ELSE EXCLUDED.status END,
            ci_attempt = GREATEST(dev_deployments.ci_attempt, EXCLUDED.ci_attempt),
            ci_issue_anchor = COALESCE(dev_deployments.ci_issue_anchor, dev_deployments.issue_id, EXCLUDED.issue_id),
            web_url = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_deployments.web_url ELSE EXCLUDED.web_url END,
            actor_name = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_deployments.actor_name ELSE EXCLUDED.actor_name END,
            occurred_at = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_deployments.occurred_at ELSE EXCLUDED.occurred_at END,
            updated_at = CASE WHEN EXCLUDED.issue_association_state = 'pending' THEN dev_deployments.updated_at ELSE EXCLUDED.updated_at END
         WHERE (dev_deployments.ci_source IS NULL OR dev_deployments.ci_source = EXCLUDED.ci_source)
           AND (EXCLUDED.issue_association_state = 'quarantined' OR dev_deployments.issue_association_state = 'quarantined'
                OR dev_deployments.repo_name <> EXCLUDED.repo_name OR dev_deployments.environment_name <> EXCLUDED.environment_name
                OR dev_deployments.commit_sha IS DISTINCT FROM EXCLUDED.commit_sha
                 OR COALESCE(dev_deployments.ci_issue_anchor <> EXCLUDED.issue_id, false)
                 OR (dev_deployments.ci_source = EXCLUDED.ci_source AND dev_deployments.ci_attempt IS NULL
                     AND EXCLUDED.ci_attempt = 1 AND EXCLUDED.issue_association_state = 'verified'
                     AND EXCLUDED.commit_sha IS NOT NULL AND EXCLUDED.commit_sha <> '')
                 OR (dev_deployments.ci_attempt IS NULL AND EXCLUDED.ci_attempt IS NULL
                    AND (EXCLUDED.issue_association_state <> 'pending' OR dev_deployments.issue_association_state <> 'verified'))
                OR (dev_deployments.ci_attempt <= EXCLUDED.ci_attempt AND (
                    EXCLUDED.issue_association_state <> 'pending'
                    OR (EXCLUDED.commit_sha IS NOT NULL AND EXCLUDED.commit_sha <> ''
                        AND NOT EXISTS (SELECT 1 FROM dev_commit_associations WHERE organization_id = {oid}
                            AND repo_name = dev_deployments.repo_name AND commit_sha = dev_deployments.commit_sha
                            AND (is_ambiguous OR first_issue_id <> dev_deployments.ci_issue_anchor))))))
         RETURNING CASE WHEN {association_state}::varchar = 'verified' THEN issue_id END AS issue_id"
    )
    .insert_returning()
    .await?;
    let Some(row) = row else { return Ok(None) };
    let issue_id: Option<i64> = row.try_get("issue_id")?;
    Ok(issue_id.map(|id| id as u64))
}

async fn resolve_project_issue(org_id: u64, project_id: u64, key: &str) -> laravel::Result<Option<Issue>> {
    let upper = key.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return Ok(None);
    }
    if let Some(issue) =
        Issue::first_where(Issue::organization_id.eq(org_id) & Issue::project_id.eq(project_id) & Issue::key.eq(&upper))
            .await?
    {
        return Ok(Some(issue));
    }
    if let Some(redir) = IssueKeyRedirect::first_where(
        IssueKeyRedirect::organization_id.eq(org_id) & IssueKeyRedirect::old_key.eq(&upper),
    )
    .await?
        && let Some(issue) = Issue::find(redir.issue_id).await?
        && issue.organization_id == org_id
        && issue.project_id == project_id
    {
        return Ok(Some(issue));
    }
    Ok(None)
}

/// Finds the issue a mapped repository mentions, in any project of the organization.
///
/// A repository can be mapped to several projects. Each mapping handles its own project's issues and the first one
/// handles the projects that have no mapping, so an issue is never linked twice.
async fn resolve_mentioned_issue(
    mapping: &GitLabRepoMapping,
    mapped_projects: &[u64],
    key: &str,
) -> laravel::Result<Option<Issue>> {
    let issue = resolve_issue_by_key(mapping.organization_id, &key.trim().to_ascii_uppercase()).await?;
    Ok(issue.filter(|issue| {
        !issue.is_deleted()
            && issue.organization_id == mapping.organization_id
            && (issue.project_id == mapping.project_id
                || (mapped_projects.first() == Some(&mapping.project_id)
                    && !mapped_projects.contains(&issue.project_id)))
    }))
}

/// Learns who already answered a review, and links the issues named only by the description, commits or comments.
async fn import_open_merge_request(
    ctx: &PluginContext,
    mapping: &GitLabRepoMapping,
    dev_int_id: u64,
    project_ref: &str,
    mapped_projects: &[u64],
    mr: &integration_gitlab::GitLabMergeRequestDetail,
) -> laravel::Result<()> {
    let client = GitLabClient::new();
    let failed = |err: integration_sdk::SdkError| laravel::Error::msg(err.to_string());
    let repo = mapping.path_with_namespace.as_str();
    if !mr.reviewers.is_empty() {
        let mut snapshot = Snapshot::from_detail(repo, mr);
        snapshot.reviewers = Some(
            client
                .merge_request_reviewers(ctx, project_ref, mr.iid)
                .await
                .map_err(failed)?,
        );
        gitlab_merge_requests::remember(mapping.id, mapping.organization_id, snapshot).await?;
    }
    if gitlab_merge_requests::is_linked(mapping, mr.iid).await? {
        return Ok(());
    }

    let mentions = client
        .merge_request_mentions(ctx, project_ref, mr.iid)
        .await
        .map_err(failed)?;
    for commit in &mentions.commits {
        for key in mentioned_keys(mapping, &commit.message).await? {
            let Some(issue) = resolve_mentioned_issue(mapping, mapped_projects, &key).await? else {
                continue;
            };
            upsert_issue_dev_link(
                issue.id,
                dev_int_id,
                DevLinkKind::Commit,
                &commit.sha,
                commit.message.lines().next().unwrap_or(&commit.sha),
                &commit.web_url,
                repo,
                Some(&mr.source_branch),
                "committed",
                commit.author_name.as_deref(),
                json!({ "sha": commit.sha, "message": commit.message, "linked_by": "import" }),
            )
            .await?;
        }
    }
    for key in mentioned_keys(
        mapping,
        &format!("{}\n{}", mr.description, mentions.comments.join("\n")),
    )
    .await?
    {
        let Some(issue) = resolve_mentioned_issue(mapping, mapped_projects, &key).await? else {
            continue;
        };
        upsert_issue_dev_link(
            issue.id,
            dev_int_id,
            DevLinkKind::PullRequest,
            &format!("mr:{repo}!{}", mr.iid),
            &format!("!{} {}", mr.iid, mr.title),
            &mr.web_url,
            repo,
            Some(&mr.source_branch),
            &mr.state,
            Some(mr.author_username.as_str()).filter(|name| !name.is_empty()),
            json!({
                "iid": mr.iid,
                "state": mr.state,
                "draft": mr.draft,
                "source_branch": mr.source_branch,
                "target_branch": mr.target_branch,
                "linked_by": "import",
            }),
        )
        .await?;
    }
    Ok(())
}

async fn mentioned_keys(mapping: &GitLabRepoMapping, text: &str) -> laravel::Result<Vec<String>> {
    let mut keys = integration_gitlab::extract_issue_keys(text);
    keys.extend(redmine_issue_keys(mapping, &integration_gitlab::extract_numeric_references(text)).await?);
    keys.sort();
    keys.dedup();
    Ok(keys)
}

async fn dev_link_exists(
    issue_id: u64,
    dev_integration_id: u64,
    kind: DevLinkKind,
    external_id: &str,
) -> laravel::Result<bool> {
    IssueDevLink::query()
        .filter(
            IssueDevLink::issue_id.eq(issue_id)
                & IssueDevLink::dev_integration_id.eq(dev_integration_id)
                & IssueDevLink::kind.eq(kind)
                & IssueDevLink::external_id.eq(external_id),
        )
        .exists()
        .await
}

/// Reserves the commands of one commit for one issue. Returns false when they already ran or the link was removed.
async fn claim_commit_commands(dev_integration_id: u64, sha: &str, issue_id: u64) -> laravel::Result<bool> {
    let dev_integration_id = dev_integration_id as i64;
    let issue_id = issue_id as i64;
    let now: Timestamp = laravel::now().into();
    let claimed = db::query!(
        "UPDATE issue_dev_links SET commands_applied_at = {now}
         WHERE dev_integration_id = {dev_integration_id} AND kind = 'commit' AND external_id = {sha}
           AND issue_id = {issue_id} AND commands_applied_at IS NULL AND dismissed_at IS NULL
         RETURNING id"
    )
    .update_returning()
    .await?;
    Ok(claimed.is_some())
}

/// Marks a branch removed from GitLab and returns the issues that show it.
async fn mark_branch_deleted(dev_integration_id: u64, external_id: &str) -> laravel::Result<Vec<u64>> {
    let links = IssueDevLink::query()
        .filter(
            IssueDevLink::dev_integration_id.eq(dev_integration_id)
                & IssueDevLink::kind.eq(DevLinkKind::Branch)
                & IssueDevLink::external_id.eq(external_id),
        )
        .get()
        .await?;
    let mut issue_ids = Vec::with_capacity(links.len());
    for mut link in links {
        update!(link { status: "deleted" }).await?;
        issue_ids.push(link.issue_id);
    }
    Ok(issue_ids)
}

/// Brings every link of a merge request up to date and returns the issues that show it. A link made by hand or by a
/// comment has no key in the merge request itself, so its events would otherwise pass it by.
async fn refresh_merge_request_links(
    dev_integration_id: u64,
    external_id: &str,
    title: &str,
    state: &str,
    draft: bool,
) -> laravel::Result<Vec<u64>> {
    let links = IssueDevLink::query()
        .filter(
            IssueDevLink::dev_integration_id.eq(dev_integration_id)
                & IssueDevLink::kind.eq(DevLinkKind::PullRequest)
                & IssueDevLink::external_id.eq(external_id),
        )
        .get()
        .await?;
    let title: String = title.chars().take(480).collect();
    let mut issue_ids = Vec::with_capacity(links.len());
    for link in links {
        let id = link.id as i64;
        let changes = json!({ "state": state, "draft": draft });
        db::query!(
            "UPDATE issue_dev_links SET status = {state}, title = {title},
                metadata = COALESCE(metadata, '{{}}'::jsonb) || {changes}
             WHERE id = {id}"
        )
        .update()
        .await?;
        issue_ids.push(link.issue_id);
    }
    Ok(issue_ids)
}

enum CiIssueAssociation {
    Pending,
    Verified(u64),
    Quarantined,
}

impl CiIssueAssociation {
    fn persisted(self) -> (&'static str, Option<i64>) {
        match self {
            Self::Pending => ("pending", None),
            Self::Verified(issue_id) => ("verified", Some(issue_id as i64)),
            Self::Quarantined => ("quarantined", None),
        }
    }
}

async fn resolve_ci_issue(
    organization_id: u64,
    project_id: u64,
    keys: &[String],
    repo: &str,
    sha: Option<&str>,
    integration_id: Option<u64>,
) -> laravel::Result<CiIssueAssociation> {
    use CiIssueAssociation::{Pending, Quarantined, Verified};

    let explicit_issue = match keys {
        [] => None,
        [key] => match resolve_project_issue(organization_id, project_id, key).await? {
            Some(issue) => Some(issue.id),
            None => return Ok(Quarantined),
        },
        _ => return Ok(Quarantined),
    };
    let Some(sha) = sha.filter(|sha| !sha.is_empty()) else {
        return Ok(explicit_issue.map_or(Quarantined, Verified));
    };
    let organization_id = organization_id as i64;
    let project_id = project_id as i64;
    let integration_id = integration_id.map(|id| id as i64);
    let claim = db::query!(
        "SELECT first_issue_id, is_ambiguous FROM dev_commit_associations
         WHERE organization_id = {organization_id} AND repo_name = {repo} AND commit_sha = {sha}"
    )
    .select_one()
    .await?;
    let Some(claim) = claim else {
        return Ok(explicit_issue.map_or(Pending, Verified));
    };
    let is_ambiguous: bool = claim.try_get("is_ambiguous")?;
    let first_issue_id: i64 = claim.try_get("first_issue_id")?;
    if is_ambiguous || explicit_issue.is_some_and(|issue_id| issue_id != first_issue_id as u64) {
        return Ok(Quarantined);
    }
    let link = db::query!(
        "SELECT issue.id
         FROM issue_dev_links link
         JOIN issues issue ON issue.id = link.issue_id
         JOIN dev_integrations integration ON integration.id = link.dev_integration_id
         WHERE issue.id = {first_issue_id} AND issue.organization_id = {organization_id} AND issue.project_id = {project_id}
           AND issue.deleted_at IS NULL
           AND integration.organization_id = {organization_id}
           AND ({integration_id}::bigint IS NULL OR integration.id = {integration_id})
           AND link.kind = 'commit' AND link.external_id = {sha} AND link.repo_name = {repo}
           AND link.dismissed_at IS NULL"
    )
    .select_one()
    .await?;
    Ok(link.map_or(Quarantined, |_| Verified(first_issue_id as u64)))
}

pub fn verified_ci_association(table: &str) -> db::Condition {
    use db::col;

    col(format!("{table}.issue_id")).is_not_null()
        & col(format!("{table}.issue_association_state")).eq("verified")
        & !db::exists(db::table("dev_commit_associations").filter(
            col("dev_commit_associations.organization_id").eq(col(format!("{table}.organization_id")))
                & col("dev_commit_associations.repo_name").eq(col(format!("{table}.repo_name")))
                & col("dev_commit_associations.commit_sha").eq(col(format!("{table}.commit_sha")))
                & (col("dev_commit_associations.is_ambiguous").eq(true)
                    | col("dev_commit_associations.first_issue_id").ne(col(format!("{table}.issue_id")))),
        ))
}

/// Maps Redmine issue numbers to imported issues, preferring the mapped project over the rest of the organization.
async fn redmine_issue_keys(mapping: &GitLabRepoMapping, numbers: &[String]) -> laravel::Result<Vec<String>> {
    let organization_id = mapping.organization_id as i64;
    let project_id = mapping.project_id as i64;
    let mut keys = Vec::new();
    for number in numbers {
        let rows = db::query!(
            "SELECT DISTINCT issue.key, issue.project_id = {project_id} AS in_project FROM sync_issue_origins origin
             JOIN sync_connections connection ON connection.id = origin.connection_id
             JOIN issues issue ON issue.id = origin.issue_id
             WHERE connection.provider = 'redmine' AND origin.source_id = {number}
               AND issue.organization_id = {organization_id} AND issue.deleted_at IS NULL"
        )
        .select()
        .await?;
        let mut own = Vec::new();
        let mut elsewhere = Vec::new();
        for row in &rows {
            let group = if row.try_get::<bool>("in_project")? {
                &mut own
            } else {
                &mut elsewhere
            };
            group.push(row.try_get::<String>("key")?);
        }
        // Two Redmine servers can share a number; guessing would link the wrong issue.
        let candidates = if own.is_empty() { elsewhere } else { own };
        if let [key] = candidates.as_slice() {
            keys.push(key.clone());
        }
    }
    Ok(keys)
}

/// Lets `#1234` in commits, merge requests and comments keep working for issues imported from Redmine.
async fn attach_redmine_references(
    mapping: &GitLabRepoMapping,
    event: &mut integration_gitlab::NormalizedGitLabEvent,
) -> laravel::Result<()> {
    let text = match &mut event.kind {
        GitLabWebhookKind::Push { commits, .. } => {
            for commit in commits {
                let numbers = integration_gitlab::extract_numeric_references(&commit.message);
                for key in redmine_issue_keys(mapping, &numbers).await? {
                    if !commit.issue_keys.contains(&key) {
                        commit.issue_keys.push(key);
                    }
                }
            }
            return Ok(());
        }
        GitLabWebhookKind::MergeRequest { title, description, .. } => {
            format!("{title}\n{}", description.as_deref().unwrap_or(""))
        }
        GitLabWebhookKind::MergeRequestNote { note, .. } | GitLabWebhookKind::CommitNote { note, .. } => note.clone(),
        _ => return Ok(()),
    };
    let numbers = integration_gitlab::extract_numeric_references(&text);
    for key in redmine_issue_keys(mapping, &numbers).await? {
        if !event.issue_keys.contains(&key) {
            event.issue_keys.push(key);
        }
    }
    Ok(())
}

/// Falls back to a lowercase branch key only when it names a real issue, so `release-2` stays unassociated.
async fn ci_issue_keys(mapping: &GitLabRepoMapping, keys: &[String], git_ref: &str) -> laravel::Result<Vec<String>> {
    if !keys.is_empty() {
        return Ok(keys.to_vec());
    }
    let mut found = Vec::new();
    for key in integration_gitlab::extract_branch_issue_keys(git_ref) {
        if resolve_project_issue(mapping.organization_id, mapping.project_id, &key)
            .await?
            .is_some()
        {
            found.push(key);
        }
    }
    Ok(found)
}

/// Finds the member behind a GitLab identity: an administrator's explicit link first, then a matching account email.
async fn resolve_gitlab_member(
    inst: &GitLabInstance,
    username: Option<&str>,
    email: Option<&str>,
) -> laravel::Result<Option<User>> {
    let instance_id = inst.id as i64;
    let username = username.map(str::trim).unwrap_or("");
    let email = email.map(str::trim).unwrap_or("");
    let row = db::query!(
        "SELECT member_user.email FROM gitlab_user_links link
         JOIN users member_user ON member_user.id = link.user_id
         WHERE link.gitlab_instance_id = {instance_id}
           AND ((lower(link.gitlab_username) = lower({username}) AND {username} <> '')
             OR (lower(link.commit_email) = lower({email}) AND {email} <> ''))
         ORDER BY (lower(link.gitlab_username) = lower({username})) IS TRUE DESC
         LIMIT 1"
    )
    .select_one()
    .await?;
    let linked_email = row.map(|row| row.try_get::<String>("email")).transpose()?;
    resolve_strict_org_member_by_email(inst.organization_id, linked_email.as_deref().or(Some(email))).await
}

async fn resolve_strict_org_member_by_email(org_id: u64, raw_email: Option<&str>) -> laravel::Result<Option<User>> {
    let Some(email) = raw_email.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let normalized = email.to_ascii_lowercase();
    let Some(user) = User::first_where(User::email.eq(&normalized)).await? else {
        return Ok(None);
    };
    if user.suspended_at.is_some() {
        return Ok(None);
    }
    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;
    if is_member { Ok(Some(user)) } else { Ok(None) }
}

async fn resolve_project_sync_actor(org_id: u64, project_id: u64) -> laravel::Result<Option<User>> {
    if let Some(proj) = Project::find(project_id).await?
        && let Some(lead_id) = proj.lead_id
        && let Some(lead) = User::find(lead_id).await?
        && lead.suspended_at.is_none()
    {
        return Ok(Some(lead));
    }
    if let Some(admin_member) = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org_id)
            & (OrganizationMember::role.eq(OrgRole::Owner) | OrganizationMember::role.eq(OrgRole::Admin)),
    )
    .await?
        && let Some(admin) = User::find(admin_member.user_id).await?
    {
        return Ok(Some(admin));
    }
    Ok(None)
}

async fn find_status_by_slug_or_name(org_id: u64, slug_or_name: &str) -> laravel::Result<Option<Status>> {
    let normalized = slug_or_name.trim().to_ascii_lowercase().replace('_', "-");
    let statuses = Status::query()
        .filter(Status::organization_id.eq(org_id))
        .order_by(Status::id.asc())
        .get()
        .await?;

    Ok(statuses
        .iter()
        .find(|s| s.slug.eq_ignore_ascii_case(&normalized) || s.name.eq_ignore_ascii_case(slug_or_name.trim()))
        .or_else(|| match normalized.as_str() {
            "wip" | "in-progress" | "start" => statuses.iter().find(|s| s.category == StatusCategory::InProgress),
            "done" | "close" | "closed" | "resolve" | "resolved" => {
                statuses.iter().find(|s| s.category == StatusCategory::Done)
            }
            "todo" | "to-do" | "reopen" => statuses.iter().find(|s| s.category == StatusCategory::ToDo),
            _ => None,
        })
        .cloned())
}

async fn add_plain_comment_as_user(issue: &Issue, actor: &User, text: &str) -> laravel::Result<Comment> {
    let body_json = tiptap::plain_text_to_doc(text);
    let excerpt: String = text.chars().take(180).collect();

    let comment = db::transaction(async |_| {
        let c = create!(Comment {
            issue_id: issue.id,
            author_id: actor.id,
            body_json,
            body_text: text,
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(actor.id),
            action: ActivityAction::Commented,
            field_name: Some("comment"),
            new_value: Some(json!(c.id)),
            new_display: Some(excerpt.clone()),
            created_at: laravel::now(),
        })
        .await?;

        Ok(c)
    })
    .await?;

    let _ = laravel::broadcast::event(IssueCommented {
        issue_id: issue.id,
        comment_id: comment.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: actor.id,
        excerpt,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 1,
    })
    .await;

    Ok(comment)
}

// ---------------------------------------------------------------------------
// ChatOps Service
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatLinkClaims {
    pub org_id: u64,
    pub connection_id: u64,
    pub platform: String,
    pub external_workspace_id: String,
    pub external_user_id: String,
    pub exp: i64,
}

pub struct ChatOpsService;

impl ChatOpsService {
    pub fn build_context(conn: &ChatConnection) -> laravel::Result<PluginContext> {
        let mut secrets = SecretMap::new();
        if let Some(wh) = decrypt_enterprise_secret(
            conn.organization_id,
            "chat_webhook_url",
            conn.webhook_url_ciphertext.as_deref(),
        )? {
            secrets.insert("webhook_url", wh);
        }
        if let Some(bt) = decrypt_enterprise_secret(
            conn.organization_id,
            "chat_bot_token",
            conn.bot_token_ciphertext.as_deref(),
        )? {
            secrets.insert("bot_token", bt);
        }
        if let Some(ss) = decrypt_enterprise_secret(
            conn.organization_id,
            "chat_signing_secret",
            conn.signing_secret_ciphertext.as_deref(),
        )? {
            secrets.insert("signing_secret", ss);
        }

        Ok(PluginContext {
            organization_id: conn.organization_id,
            project_id: None,
            config: json!({
                "platform": conn.platform,
                "api_base_url": conn.api_base_url,
                "public_key_hex": conn.public_key_hex,
            }),
            secrets,
            ssrf_policy: SsrfPolicy::new(conn.ssrf_allowlist.0.clone()),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: conn.custom_ca_pem.clone(),
                allow_insecure_tls: conn.allow_insecure_tls,
                timeout_secs: 15,
            },
        })
    }

    pub async fn send_test_message(
        conn: &ChatConnection,
        channel: &str,
        message: &str,
    ) -> laravel::Result<ChatDeliveryReceipt> {
        let ctx = Self::build_context(conn)?;
        let payload = ChatNotificationPayload {
            event_type: "test".to_owned(),
            title: format!("Compasify Test Notification ({})", conn.name),
            body: message.to_owned(),
            issue_key: None,
            issue_url: Some(app_base_url()),
            status: None,
            priority: None,
            assignee: None,
            actor: Some("Compasify".to_owned()),
            color: Some("#0C66E4".to_owned()),
        };
        ChatOpsPlugin::new()
            .send_notification(&ctx, channel, &payload)
            .await
            .map_err(|err| laravel::Error::msg(err.to_string()))
    }

    pub async fn dispatch_project_event_notifications(
        project_id: u64,
        event_name: &str,
        payload: ChatNotificationPayload,
    ) -> laravel::Result<usize> {
        let channels = ChatProjectChannel::query()
            .filter(ChatProjectChannel::project_id.eq(project_id) & ChatProjectChannel::is_active.eq(true))
            .get()
            .await?;

        let mut sent = 0_usize;
        for ch in channels {
            if !ch.notify_events.0.is_empty()
                && !ch
                    .notify_events
                    .0
                    .iter()
                    .any(|e| e == event_name || (event_name == "user_mentioned" && e == "mention"))
            {
                continue;
            }
            let Some(conn) = ChatConnection::find(ch.chat_connection_id).await? else {
                continue;
            };
            if !conn.is_active {
                continue;
            }
            let ctx = Self::build_context(&conn)?;
            if ChatOpsPlugin::new()
                .send_notification(&ctx, &ch.channel_id, &payload)
                .await
                .is_ok()
            {
                sent += 1;
            }
        }
        Ok(sent)
    }

    pub fn verify_connection_webhook(conn: &ChatConnection, headers: &[(String, String)], body: &[u8]) -> bool {
        let Ok(platform) = ChatPlatform::from_str(&conn.platform) else {
            return false;
        };
        let signing_secret = decrypt_enterprise_secret(
            conn.organization_id,
            "chat_signing_secret",
            conn.signing_secret_ciphertext.as_deref(),
        )
        .ok()
        .flatten();
        let now_secs = Timestamp::now().as_second();
        verify_platform_webhook(
            platform,
            signing_secret.as_deref(),
            conn.public_key_hex.as_deref(),
            headers,
            body,
            now_secs,
        )
    }

    fn chat_link_hmac_key() -> laravel::Result<String> {
        laravel::config()
            .app
            .key
            .clone()
            .filter(|k| !k.trim().is_empty())
            .or_else(|| std::env::var("APP_KEY").ok().filter(|k| !k.trim().is_empty()))
            .ok_or_else(|| laravel::Error::msg("APP_KEY must be configured to sign or verify chat link tokens"))
    }

    pub fn sign_chat_link_token(claims: &ChatLinkClaims) -> laravel::Result<String> {
        let key = Self::chat_link_hmac_key()?;
        let payload_json = serde_json::to_vec(claims).map_err(|err| laravel::Error::msg(err.to_string()))?;
        let payload_b64 = URL_SAFE_NO_PAD.encode(&payload_json);
        let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key.as_bytes())
            .map_err(|err| laravel::Error::msg(err.to_string()))?;
        mac.update(payload_b64.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        Ok(format!("{payload_b64}.{sig_b64}"))
    }

    pub fn verify_chat_link_token(token: &str) -> Option<ChatLinkClaims> {
        let (payload_b64, sig_b64) = token.trim().split_once('.')?;
        let key = Self::chat_link_hmac_key().ok()?;
        let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key.as_bytes()).ok()?;
        mac.update(payload_b64.as_bytes());
        let expected_sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        if !constant_time_eq(expected_sig.as_bytes(), sig_b64.as_bytes()) {
            return None;
        }
        let payload_bytes = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
        let claims: ChatLinkClaims = serde_json::from_slice(&payload_bytes).ok()?;
        if claims.exp < Timestamp::now().as_second() {
            return None;
        }
        Some(claims)
    }

    pub async fn resolve_linked_user(
        conn: &ChatConnection,
        external_workspace_id: &str,
        external_user_id: &str,
    ) -> laravel::Result<Option<User>> {
        if external_user_id.trim().is_empty() {
            return Ok(None);
        }
        let existing = ChatUserLink::first_where(
            ChatUserLink::organization_id.eq(conn.organization_id)
                & ChatUserLink::provider.eq(&conn.platform)
                & ChatUserLink::external_workspace_id.eq(external_workspace_id.trim())
                & ChatUserLink::external_user_id.eq(external_user_id.trim()),
        )
        .await?;
        let link = match existing {
            Some(l) => Some(l),
            None => {
                ChatUserLink::first_where(
                    ChatUserLink::organization_id.eq(conn.organization_id)
                        & ChatUserLink::chat_connection_id.eq(conn.id)
                        & ChatUserLink::external_user_id.eq(external_user_id.trim()),
                )
                .await?
            }
        };
        if let Some(l) = link {
            let Some(user) = User::find(l.user_id).await? else {
                return Ok(None);
            };
            if user.suspended_at.is_some() {
                return Ok(None);
            }
            let is_member = OrganizationMember::query()
                .filter(
                    OrganizationMember::organization_id.eq(conn.organization_id)
                        & OrganizationMember::user_id.eq(user.id),
                )
                .exists()
                .await?;
            return Ok(is_member.then_some(user));
        }

        // Best-effort Slack users.info verified email auto-link if bot_token is configured
        if conn.platform == "slack"
            && conn.bot_token_ciphertext.as_deref().is_some_and(|s| !s.is_empty())
            && let Ok(ctx) = Self::build_context(conn)
            && let Ok(profile) = ChatOpsPlugin::new()
                .fetch_slack_user_profile(&ctx, external_user_id)
                .await
            && profile.email_verified
            && let Some(ref email) = profile.email
            && let Some(user) = resolve_strict_org_member_by_email(conn.organization_id, Some(email)).await?
        {
            let ws = profile.workspace_id.as_deref().unwrap_or(external_workspace_id).trim();
            let _ = create!(ChatUserLink {
                organization_id: conn.organization_id,
                chat_connection_id: conn.id,
                provider: &conn.platform,
                external_workspace_id: ws,
                external_user_id: external_user_id.trim(),
                user_id: user.id,
                verified_at: laravel::now(),
            })
            .await;
            return Ok(Some(user));
        }

        Ok(None)
    }

    pub async fn handle_slash_command(
        conn: &ChatConnection,
        headers: &[(String, String)],
        body: &[u8],
    ) -> laravel::Result<Value> {
        let platform = ChatPlatform::from_str(&conn.platform).map_err(|e| laravel::Error::msg(e.to_string()))?;
        let parsed = parse_slash_command(platform, headers, body).map_err(|e| laravel::Error::msg(e.to_string()))?;

        if parsed.is_ping {
            if let Some(challenge) = parsed.challenge {
                return Ok(json!({ "challenge": challenge }));
            }
            return Ok(json!({ "type": 1 }));
        }

        let build_link_url = || -> laravel::Result<String> {
            let claims = ChatLinkClaims {
                org_id: conn.organization_id,
                connection_id: conn.id,
                platform: conn.platform.clone(),
                external_workspace_id: parsed.external_workspace_id.clone(),
                external_user_id: parsed.external_user_id.clone(),
                exp: Timestamp::now().as_second() + 900,
            };
            let tok = Self::sign_chat_link_token(&claims)?;
            Ok(format!("{}/profile/chat-link?token={}", app_base_url(), tok))
        };

        if matches!(parsed.action, ChatCommandAction::Link) {
            let url = build_link_url()?;
            let msg = format!("Open this link while signed in to Compasify to verify your chat account: {url}");
            return Ok(format_command_response(
                platform,
                true,
                "Link Compasify Account",
                &[],
                &msg,
            ));
        }

        if matches!(parsed.action, ChatCommandAction::Help) {
            let msg = "Commands: `/jira create <PROJ> <summary>`, `/jira search <query>`, `/jira mine`, `/jira link`, `/jira help`";
            return Ok(format_command_response(platform, true, "Compasify Commands", &[], msg));
        }

        let Some(user) =
            Self::resolve_linked_user(conn, &parsed.external_workspace_id, &parsed.external_user_id).await?
        else {
            let url = build_link_url()?;
            let msg = format!("Your chat account is not linked to Compasify. Link your account first: {url}");
            return Ok(format_command_response(
                platform,
                true,
                "Account Link Required",
                &[],
                &msg,
            ));
        };

        match parsed.action {
            ChatCommandAction::Create { project_key, summary } => {
                let Some(project) = Project::first_where(
                    Project::organization_id.eq(conn.organization_id) & Project::key.eq(&project_key),
                )
                .await?
                else {
                    return Ok(format_command_response(
                        platform,
                        true,
                        "Project Not Found",
                        &[],
                        &format!("Project '{project_key}' not found."),
                    ));
                };
                if !PermissionService::can_project(&user, &project, ProjectPermission::CreateIssues).await? {
                    return Ok(format_command_response(
                        platform,
                        true,
                        "Permission Denied",
                        &[],
                        "You do not have permission to create issues in this project.",
                    ));
                }
                let type_id = IssueType::default_for_project(&project, "task")
                    .await?
                    .or_abort(500)?
                    .id;
                let created = create_issue_with_options(
                    CreateIssueParams {
                        project,
                        reporter: user,
                        issue_type_id: type_id,
                        status_id: None,
                        priority_id: None,
                        summary,
                        description_json: None,
                        assignee_id: None,
                        team_id: None,
                        parent_id: None,
                        epic_id: None,
                        story_points: None,
                        original_estimate_minutes: None,
                        start_date: None,
                        due_date: None,
                        labels: vec![],
                        component_ids: vec![],
                        fix_version_ids: vec![],
                        affects_version_ids: vec![],
                        automation_depth: 0,
                    },
                    None,
                    serde_json::Map::new(),
                    None,
                )
                .await?;
                let url = format!("{}/browse/{}", app_base_url(), created.key);
                let issue_item = ChatUnfurlIssue {
                    issue_key: created.key.clone(),
                    title: created.summary.clone(),
                    status: "Open".to_owned(),
                    priority: "Medium".to_owned(),
                    assignee: None,
                    url,
                };
                Ok(format_command_response(
                    platform,
                    false,
                    &format!("Created {}", created.key),
                    &[issue_item],
                    &format!("Created {} — {}", created.key, created.summary),
                ))
            }
            ChatCommandAction::Search { query } => {
                let (issue_ids, _) = JqlExecutor::search_ids(
                    &user,
                    conn.organization_id,
                    None,
                    &format!("text ~ \"{}\"", query.replace('"', "\\\"")),
                    10,
                    0,
                    false,
                )
                .await
                .unwrap_or_default();
                let items = load_unfurl_items(&user, &issue_ids).await?;
                Ok(format_command_response(
                    platform,
                    true,
                    &format!("Search: {query}"),
                    &items,
                    &format!("Found {} matching issue(s).", items.len()),
                ))
            }
            ChatCommandAction::Mine => {
                let raw = Issue::query()
                    .filter(Issue::organization_id.eq(conn.organization_id) & Issue::assignee_id.eq(user.id))
                    .with((Issue::status, Issue::priority, Issue::assignee))
                    .order_by(Issue::updated_at.desc())
                    .limit(10)
                    .get()
                    .await?;
                let mut items = Vec::new();
                for iss in raw {
                    if user.can(IssuePolicy::view, &iss).await? {
                        items.push(issue_to_unfurl(&iss));
                    }
                }
                Ok(format_command_response(
                    platform,
                    true,
                    "My Open Issues",
                    &items,
                    &format!("{} issue(s) assigned to you.", items.len()),
                ))
            }
            ChatCommandAction::Link | ChatCommandAction::Help => Ok(json!({ "ok": true })),
        }
    }

    pub async fn handle_interaction(conn: &ChatConnection, body: &[u8]) -> laravel::Result<Value> {
        let platform = ChatPlatform::from_str(&conn.platform).map_err(|e| laravel::Error::msg(e.to_string()))?;
        let parsed = parse_interaction(platform, body).map_err(|e| laravel::Error::msg(e.to_string()))?;

        let Some(user) =
            Self::resolve_linked_user(conn, &parsed.external_workspace_id, &parsed.external_user_id).await?
        else {
            return Ok(format_command_response(
                platform,
                true,
                "Account Link Required",
                &[],
                "Your chat account is not linked to Compasify. Run `/jira link` first.",
            ));
        };

        let issue_key = match &parsed.action {
            ChatInteractionAction::AssignToMe { issue_key } => issue_key.clone(),
            ChatInteractionAction::Transition { issue_key, .. } => issue_key.clone(),
            ChatInteractionAction::AddComment { issue_key, .. } => issue_key.clone(),
        };

        let Some(issue) =
            Issue::first_where(Issue::organization_id.eq(conn.organization_id) & Issue::key.eq(&issue_key)).await?
        else {
            return Ok(format_command_response(
                platform,
                true,
                "Issue Not Found",
                &[],
                &format!("Issue {issue_key} was not found."),
            ));
        };

        if !user.can(IssuePolicy::view, &issue).await? {
            return Ok(format_command_response(
                platform,
                true,
                "Permission Denied",
                &[],
                "You do not have access to this issue.",
            ));
        }

        match parsed.action {
            ChatInteractionAction::AssignToMe { .. } => {
                if !user.can(IssuePolicy::assign, &issue).await? {
                    return Ok(format_command_response(
                        platform,
                        true,
                        "Permission Denied",
                        &[],
                        "You do not have permission to assign this issue.",
                    ));
                }
                if let Err(error) = assign_issue_to_self(issue, &user).await {
                    let message = match error.status() {
                        StatusCode::NOT_FOUND => "You do not have access to this issue.",
                        StatusCode::FORBIDDEN => "You do not have permission to assign this issue.",
                        _ => return Err(error),
                    };
                    return Ok(format_command_response(
                        platform,
                        true,
                        "Permission Denied",
                        &[],
                        message,
                    ));
                }
                Ok(format_command_response(
                    platform,
                    false,
                    "Assigned",
                    &[],
                    &format!("{issue_key} assigned to {}.", user.name),
                ))
            }
            ChatInteractionAction::Transition { transition_name, .. } => {
                if !user.can(IssuePolicy::transition, &issue).await? {
                    return Ok(format_command_response(
                        platform,
                        true,
                        "Permission Denied",
                        &[],
                        "You do not have permission to transition this issue.",
                    ));
                }
                let target_name = transition_name.as_deref().unwrap_or("done");
                let Some(target_status) = find_status_by_slug_or_name(conn.organization_id, target_name).await? else {
                    return Ok(format_command_response(
                        platform,
                        true,
                        "Status Not Found",
                        &[],
                        &format!("Could not resolve status '{target_name}'."),
                    ));
                };
                WorkflowEngine::execute_transition(
                    issue,
                    &user,
                    TransitionInput {
                        to_status_id: Some(target_status.id),
                        ..Default::default()
                    },
                    0,
                )
                .await
                .map_err(|err| laravel::Error::msg(format!("Transition failed: {err}")))?;
                Ok(format_command_response(
                    platform,
                    false,
                    "Transitioned",
                    &[],
                    &format!("{issue_key} moved to {}.", target_status.name),
                ))
            }
            ChatInteractionAction::AddComment { comment, .. } => {
                if !user.can(IssuePolicy::comment, &issue).await? {
                    return Ok(format_command_response(
                        platform,
                        true,
                        "Permission Denied",
                        &[],
                        "You do not have permission to comment on this issue.",
                    ));
                }
                let text = comment.unwrap_or_else(|| "Commented from ChatOps".to_owned());
                add_plain_comment_as_user(&issue, &user, &text).await?;
                Ok(format_command_response(
                    platform,
                    false,
                    "Comment Added",
                    &[],
                    &format!("Added comment on {issue_key}."),
                ))
            }
        }
    }

    pub async fn handle_events(conn: &ChatConnection, body: &[u8]) -> laravel::Result<Value> {
        let val: Value = serde_json::from_slice(body).map_err(|err| laravel::Error::msg(err.to_string()))?;
        if val.get("type").and_then(Value::as_str) == Some("url_verification") {
            return Ok(json!({ "challenge": val.get("challenge").and_then(Value::as_str).unwrap_or("") }));
        }
        if conn.platform == "discord" && val.get("type").and_then(Value::as_u64) == Some(1) {
            return Ok(json!({ "type": 1 }));
        }

        let platform = ChatPlatform::from_str(&conn.platform).map_err(|e| laravel::Error::msg(e.to_string()))?;
        let event_obj = val.get("event").unwrap_or(&val);
        let ext_ws = val
            .get("team_id")
            .or_else(|| val.get("guild_id"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let ext_user = event_obj
            .get("user")
            .or_else(|| val.get("user_id"))
            .and_then(Value::as_str)
            .unwrap_or("");

        let Some(user) = Self::resolve_linked_user(conn, ext_ws, ext_user).await? else {
            return Ok(json!({ "ok": true, "unfurls": {} }));
        };

        let urls = extract_slack_link_shared_urls(body);
        let text = event_obj.get("text").and_then(Value::as_str).unwrap_or("");
        let keys = extract_unfurl_issue_keys(text, &urls);

        let mut unfurls = serde_json::Map::new();
        for key in keys {
            let Some(mut issue) =
                Issue::first_where(Issue::organization_id.eq(conn.organization_id) & Issue::key.eq(&key)).await?
            else {
                continue;
            };
            // Strict permission enforcement: restricted issue NEVER unfurled for unauthorized user
            if !user.can(IssuePolicy::view, &issue).await? {
                continue;
            }
            issue.load((Issue::status, Issue::priority, Issue::assignee)).await?;
            let item = issue_to_unfurl(&issue);
            let card = format_unfurl_payload(platform, &item);
            let match_url = urls
                .iter()
                .find(|u| u.to_ascii_uppercase().contains(&key))
                .cloned()
                .unwrap_or(item.url);
            unfurls.insert(match_url, card);
        }

        Ok(json!({ "ok": true, "unfurls": unfurls }))
    }
}

fn issue_to_unfurl(issue: &Issue) -> ChatUnfurlIssue {
    ChatUnfurlIssue {
        issue_key: issue.key.clone(),
        title: issue.summary.clone(),
        status: issue.status.name.clone(),
        priority: issue.priority.name.clone(),
        assignee: issue.assignee.as_ref().map(|u| u.name.clone()),
        url: format!("{}/browse/{}", app_base_url(), issue.key),
    }
}

async fn load_unfurl_items(user: &User, issue_ids: &[u64]) -> laravel::Result<Vec<ChatUnfurlIssue>> {
    if issue_ids.is_empty() {
        return Ok(Vec::new());
    }
    let issues = Issue::query()
        .filter(Issue::id.is_in(issue_ids))
        .with((Issue::status, Issue::priority, Issue::assignee))
        .get()
        .await?;
    let mut out = Vec::new();
    for iss in issues {
        if user.can(IssuePolicy::view, &iss).await? {
            out.push(issue_to_unfurl(&iss));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Mail Ingest Service
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Serialize)]
pub struct MailPollReport {
    pub ok: bool,
    pub scanned: usize,
    pub created_issues: usize,
    pub created_comments: usize,
    pub errors: Vec<String>,
}

pub struct MailIngestService;

impl MailIngestService {
    pub fn build_context(cfg: &MailIngestConfig) -> laravel::Result<PluginContext> {
        let mut secrets = SecretMap::new();
        if let Some(pw) = decrypt_enterprise_secret(
            cfg.organization_id,
            "mail_imap_password",
            cfg.imap_password_ciphertext.as_deref(),
        )? {
            secrets.insert("imap_password", pw);
        }
        if let Some(ws) = decrypt_enterprise_secret(
            cfg.organization_id,
            "mail_webhook_secret",
            cfg.webhook_secret_ciphertext.as_deref(),
        )? {
            secrets.insert("webhook_secret", ws);
        }

        Ok(PluginContext {
            organization_id: cfg.organization_id,
            project_id: Some(cfg.project_id),
            config: json!({
                "imap_host": cfg.imap_host,
                "imap_port": cfg.imap_port,
                "imap_tls_mode": cfg.imap_tls_mode,
                "imap_username": cfg.imap_username,
                "imap_mailbox": cfg.imap_mailbox,
                "ingest_address": cfg.ingest_address,
                "mark_seen": true,
            }),
            secrets,
            ssrf_policy: SsrfPolicy::new(cfg.ssrf_allowlist.0.clone()),
            tls: SelfHostedTlsConfig {
                custom_ca_pem: cfg.custom_ca_pem.clone(),
                allow_insecure_tls: cfg.allow_insecure_tls,
                timeout_secs: 15,
            },
        })
    }

    pub async fn test_connection(cfg: &MailIngestConfig) -> laravel::Result<ImapConnectionReport> {
        let ctx = Self::build_context(cfg)?;
        let imap_cfg = ImapConfig::from_plugin_context(&ctx).map_err(|e| laravel::Error::msg(e.to_string()))?;
        ImapClient::new()
            .test_connection(&imap_cfg, &ctx.ssrf_policy, &ctx.tls)
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))
    }

    pub async fn poll_config(cfg: &mut MailIngestConfig, max_messages: usize) -> laravel::Result<MailPollReport> {
        let ctx = Self::build_context(cfg)?;
        let plugin = MailIngestPlugin::new();

        let emails = match plugin.poll_mailbox_detailed(&ctx, max_messages).await {
            Ok(list) => list,
            Err(err) => {
                let err_msg = err.to_string();
                let _ = update!(cfg {
                    last_polled_at: Some(laravel::now()),
                    last_poll_status: Some("failed"),
                    last_poll_error: Some(&err_msg),
                })
                .await;
                return Ok(MailPollReport {
                    ok: false,
                    scanned: 0,
                    created_issues: 0,
                    created_comments: 0,
                    errors: vec![err_msg],
                });
            }
        };

        let mut report = MailPollReport {
            ok: true,
            scanned: emails.len(),
            ..Default::default()
        };
        let mut succeeded_uids: Vec<u32> = Vec::new();

        for email in emails {
            let uid_opt = email.uid;
            match Self::ingest_parsed_email(cfg, email).await {
                Ok(MailIngestOutcome::CreatedIssue(_)) => {
                    report.created_issues += 1;
                    if let Some(uid) = uid_opt {
                        succeeded_uids.push(uid);
                    }
                }
                Ok(MailIngestOutcome::CreatedComment(_)) => {
                    report.created_comments += 1;
                    if let Some(uid) = uid_opt {
                        succeeded_uids.push(uid);
                    }
                }
                Ok(MailIngestOutcome::DuplicateSkipped) => {
                    if let Some(uid) = uid_opt {
                        succeeded_uids.push(uid);
                    }
                }
                Err(err) => report.errors.push(err.to_string()),
            }
        }

        if !succeeded_uids.is_empty()
            && let Err(err) = plugin.mark_messages_seen(&ctx, &succeeded_uids).await
        {
            report.errors.push(format!("Failed to mark IMAP messages seen: {err}"));
        }

        let _ = update!(cfg {
            last_polled_at: Some(laravel::now()),
            last_poll_status: Some(if report.errors.is_empty() { "ok" } else { "partial" }),
            last_poll_error: report.errors.first().map(String::as_str),
        })
        .await;

        Ok(report)
    }

    pub async fn ingest_parsed_email(
        cfg: &MailIngestConfig,
        email: ParsedEmailDetail,
    ) -> laravel::Result<MailIngestOutcome> {
        let org_id = cfg.organization_id;
        let project_id = cfg.project_id;
        let default_issue_type_id = cfg.default_issue_type_id;
        let norm_msg_id = normalize_message_id(&email.message_id);
        let msg_id_key = if norm_msg_id.is_empty() {
            format!("empty-{}", laravel::str::random(16))
        } else {
            norm_msg_id
        };
        let lock_key = format!("mail:{org_id}:{msg_id_key}");

        db::transaction(async move |tx| {
            // Serialize concurrent poll + webhook retries for the same (org_id, message_id)
            db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({lock_key}))")
                .select_one()
                .await?;

            if EmailMessageThread::first_where(
                EmailMessageThread::organization_id.eq(org_id) & EmailMessageThread::message_id.eq(&msg_id_key),
            )
            .await?
            .is_some()
            {
                return Ok(MailIngestOutcome::DuplicateSkipped);
            }

            // Try matching an existing issue via In-Reply-To / References -> email_message_threads
            let mut matched_issue: Option<Issue> = None;
            let mut candidate_thread_ids = Vec::new();
            if let Some(ref irt) = email.in_reply_to {
                let norm = normalize_message_id(irt);
                if !norm.is_empty() {
                    candidate_thread_ids.push(norm);
                }
            }
            for r in &email.references {
                let norm = normalize_message_id(r);
                if !norm.is_empty() && !candidate_thread_ids.contains(&norm) {
                    candidate_thread_ids.push(norm);
                }
            }
            if !candidate_thread_ids.is_empty() {
                let threads = EmailMessageThread::query()
                    .filter(
                        EmailMessageThread::organization_id.eq(org_id)
                            & EmailMessageThread::message_id.is_in(&candidate_thread_ids),
                    )
                    .order_by(EmailMessageThread::id.desc())
                    .get()
                    .await?;
                for thread in threads {
                    if let Some(iss) = Issue::find(thread.issue_id).await?
                        && iss.organization_id == org_id
                        && iss.project_id == project_id
                    {
                        matched_issue = Some(iss);
                        break;
                    }
                }
            }

            // Fallback: match [KEY-123] in subject strictly within the configured project
            if matched_issue.is_none()
                && let Some(ref key_hint) = email.issue_key_hint
            {
                matched_issue = resolve_project_issue(org_id, project_id, key_hint).await?;
            }

            let reporter = match resolve_strict_org_member_by_email(org_id, Some(&email.from_email)).await? {
                Some(u) => u,
                None => resolve_project_sync_actor(org_id, project_id).await?.or_abort(500)?,
            };

            let body_text = if !email.stripped_text_body.trim().is_empty() {
                email.stripped_text_body.clone()
            } else if !email.text_body.trim().is_empty() {
                email.text_body.clone()
            } else {
                format!("Email from {}", email.from_email)
            };

            if let Some(issue) = matched_issue {
                let comment_content = if !email.from_email.is_empty() && reporter.email != email.from_email {
                    format!("From: {}\n\n{}", email.from_email, body_text)
                } else {
                    body_text
                };
                let comment = add_plain_comment_as_user(&issue, &reporter, &comment_content).await?;
                save_email_attachments(&issue, &reporter, &email.attachments).await?;

                create!(EmailMessageThread {
                    organization_id: org_id,
                    issue_id: issue.id,
                    message_id: &msg_id_key,
                    subject: Some(&email.subject),
                    sender_email: Some(&email.from_email),
                    created_at: laravel::now(),
                })
                .await?;

                return Ok(MailIngestOutcome::CreatedComment(comment.id));
            }

            // New issue from inbound email
            let project = Project::find_or_fail(project_id).await?;
            let issue_type_id = match default_issue_type_id {
                Some(tid) => tid,
                None => IssueType::default_for_project(&project, "task")
                    .await?
                    .map(|t| t.id)
                    .unwrap_or(1),
            };
            let summary = if email.subject.trim().is_empty() {
                format!("Email from {}", email.from_email)
            } else {
                email.subject.trim().chars().take(480).collect()
            };
            let full_desc = if !email.from_email.is_empty() {
                format!("Reported via email by {}\n\n{}", email.from_email, body_text)
            } else {
                body_text
            };

            let created = create_issue_with_options(
                CreateIssueParams {
                    project,
                    reporter: reporter.clone(),
                    issue_type_id,
                    status_id: None,
                    priority_id: None,
                    summary,
                    description_json: Some(tiptap::plain_text_to_doc(&full_desc)),
                    assignee_id: None,
                    team_id: None,
                    parent_id: None,
                    epic_id: None,
                    story_points: None,
                    original_estimate_minutes: None,
                    start_date: None,
                    due_date: None,
                    labels: vec!["email-ingest".to_owned()],
                    component_ids: vec![],
                    fix_version_ids: vec![],
                    affects_version_ids: vec![],
                    automation_depth: 0,
                },
                None,
                serde_json::Map::new(),
                None,
            )
            .await?;

            save_email_attachments(&created, &reporter, &email.attachments).await?;

            create!(EmailMessageThread {
                organization_id: org_id,
                issue_id: created.id,
                message_id: &msg_id_key,
                subject: Some(&email.subject),
                sender_email: Some(&email.from_email),
                created_at: laravel::now(),
            })
            .await?;

            Ok(MailIngestOutcome::CreatedIssue(created.id))
        })
        .await
    }
}

pub enum MailIngestOutcome {
    CreatedIssue(u64),
    CreatedComment(u64),
    DuplicateSkipped,
}

async fn save_email_attachments(
    issue: &Issue,
    uploader: &User,
    attachments: &[integration_mail_ingest::ExtractedAttachment],
) -> laravel::Result<()> {
    const MAX_EMAIL_ATTACHMENTS: usize = 20;
    const MAX_SINGLE_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024; // 10 MiB
    const MAX_TOTAL_ATTACHMENTS_BYTES: usize = 25 * 1024 * 1024; // 25 MiB

    if attachments.is_empty() {
        return Ok(());
    }
    if attachments.len() > MAX_EMAIL_ATTACHMENTS {
        return Err(laravel::Error::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            std::io::Error::other(format!(
                "Email attachment count {} exceeds maximum ({MAX_EMAIL_ATTACHMENTS}).",
                attachments.len()
            )),
        ));
    }

    let mut total_bytes: usize = 0;
    for att in attachments {
        let len = att.bytes.len().max(att.size_bytes);
        if len > MAX_SINGLE_ATTACHMENT_BYTES {
            return Err(laravel::Error::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                std::io::Error::other(format!("Email attachment '{}' exceeds 10 MiB limit.", att.filename)),
            ));
        }
        total_bytes = total_bytes.saturating_add(len);
        if total_bytes > MAX_TOTAL_ATTACHMENTS_BYTES {
            return Err(laravel::Error::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                std::io::Error::other("Total email attachments exceed 25 MiB limit."),
            ));
        }
    }

    let local_disk = storage::disk("local")?;
    for (idx, att) in attachments.iter().enumerate() {
        let safe_name: String = att
            .filename
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let rel_path = format!(
            "attachments/{}/email-{}-{}-{}",
            issue.id,
            laravel::str::random(8),
            idx,
            safe_name
        );
        local_disk.put(&rel_path, att.bytes.clone()).await?;
        create!(Attachment {
            issue_id: issue.id,
            uploader_id: uploader.id,
            filename: &att.filename,
            storage_disk: "local",
            storage_path: &rel_path,
            mime_type: &att.content_type,
            size_bytes: att.size_bytes as i64,
            created_at: laravel::now(),
        })
        .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Smart Link Service
// ---------------------------------------------------------------------------

pub struct SmartLinkService;

fn target_matches_instance_url(target_url: &url::Url, instance_url: Option<&str>) -> bool {
    let Some(raw) = instance_url.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Ok(inst_parsed) = url::Url::parse(raw) else {
        return false;
    };
    let Some(target_host) = target_url.host_str() else {
        return false;
    };
    let Some(inst_host) = inst_parsed.host_str() else {
        return false;
    };
    if !target_host.eq_ignore_ascii_case(inst_host) {
        return false;
    }
    match (target_url.port_or_known_default(), inst_parsed.port_or_known_default()) {
        (Some(tp), Some(ip)) => tp == ip,
        _ => true,
    }
}

fn push_ca_pem(ca_pems: &mut Vec<String>, raw: Option<&str>) {
    if let Some(pem) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        ca_pems.push(pem.to_owned());
    }
}

impl SmartLinkService {
    pub async fn resolve_for_org(organization_id: u64, raw_url: &str) -> laravel::Result<SmartLinkMetadata> {
        let trimmed = raw_url.trim();
        let Ok(parsed_target) = url::Url::parse(trimmed) else {
            return Err(laravel::Error::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                std::io::Error::other("Smart Link URL must be a valid http or https URL."),
            ));
        };
        if !matches!(parsed_target.scheme(), "http" | "https") || parsed_target.host_str().is_none() {
            return Err(laravel::Error::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                std::io::Error::other("Smart Link URL must use http or https."),
            ));
        }

        let mut allowlist = Vec::new();
        let mut seen = HashSet::new();
        let mut ca_pems: Vec<String> = Vec::new();
        let mut allow_insecure_tls = false;

        let (confs, gls, plugins) = tokio::try_join!(
            ConfluenceInstance::query()
                .filter(
                    ConfluenceInstance::organization_id.eq(organization_id) & ConfluenceInstance::is_active.eq(true)
                )
                .get(),
            GitLabInstance::query()
                .filter(GitLabInstance::organization_id.eq(organization_id) & GitLabInstance::is_active.eq(true))
                .get(),
            crate::models::PluginInstallation::query()
                .filter(
                    crate::models::PluginInstallation::organization_id.eq(organization_id)
                        & crate::models::PluginInstallation::enabled.eq(true),
                )
                .get(),
        )?;

        for c in confs {
            push_ca_pem(&mut ca_pems, c.custom_ca_pem.as_deref());
            if target_matches_instance_url(&parsed_target, Some(&c.base_url)) {
                for entry in c.ssrf_allowlist.0 {
                    if seen.insert(entry.clone()) {
                        allowlist.push(entry);
                    }
                }
                if c.allow_insecure_tls {
                    allow_insecure_tls = true;
                }
            }
        }
        for g in gls {
            push_ca_pem(&mut ca_pems, g.custom_ca_pem.as_deref());
            if target_matches_instance_url(&parsed_target, Some(&g.base_url)) {
                for entry in g.ssrf_allowlist.0 {
                    if seen.insert(entry.clone()) {
                        allowlist.push(entry);
                    }
                }
                if g.allow_insecure_tls {
                    allow_insecure_tls = true;
                }
            }
        }
        for p in plugins {
            push_ca_pem(&mut ca_pems, p.custom_ca_pem.as_deref());
            let inst_url = p
                .config_json
                .get("base_url")
                .or_else(|| p.config_json.get("url"))
                .and_then(Value::as_str);
            if target_matches_instance_url(&parsed_target, inst_url) {
                for entry in p.ssrf_allowlist.0 {
                    if seen.insert(entry.clone()) {
                        allowlist.push(entry);
                    }
                }
                if p.allow_insecure_tls {
                    allow_insecure_tls = true;
                }
            }
        }

        let custom_ca_pem = (!ca_pems.is_empty()).then(|| ca_pems.join("\n"));
        let ssrf = SsrfPolicy::new(allowlist);
        let tls = SelfHostedTlsConfig {
            custom_ca_pem,
            allow_insecure_tls,
            timeout_secs: 10,
        };

        resolve_smart_link(trimmed, &ssrf, &tls).await.map_err(|err| {
            let status = match &err {
                integration_sdk::SdkError::SsrfBlocked(_, _) | integration_sdk::SdkError::InvalidConfig(_) => {
                    StatusCode::UNPROCESSABLE_ENTITY
                }
                _ => StatusCode::BAD_GATEWAY,
            };
            laravel::Error::new(status, std::io::Error::other(err.to_string()))
        })
    }
}
