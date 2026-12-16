use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use laravel::auth::Authorizable;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use crate::events::page_events::PageCrdtDeltaBroadcast;
use crate::models::{
    GitSyncDirection, GitSyncProvider, GitSyncRunStatus, GitSyncStatus, Page, PageAccess, PageContentType, PageScope,
    PageSpace, PageVersion, PageVersionReason, ProjectPage, SpaceGitSyncConfig, SpaceGitSyncPolicy, SpaceGitSyncRun,
    User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs_collab::sync_crdt_from_doc;
use crate::services::enterprise_integrations::{decrypt_enterprise_secret, encrypt_enterprise_secret};
use crate::services::tiptap::{self, ImportLinkContext, UnresolvedLinkKind};
use crate::services::{docs, docs_notifications};

pub const MAX_GIT_SYNC_FILES: usize = 500;
pub const MAX_GIT_SYNC_FILE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_GIT_SYNC_TOTAL_BYTES: usize = 50 * 1024 * 1024;
pub const COMPASIFY_SYNC_MARKER: &str = "[compasify-sync]";
const GIT_SYNC_HTTP_TIMEOUT_SECS: u64 = 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitSyncWarning {
    pub code: String,
    pub path: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CompasifyDocsConfig {
    #[serde(default)]
    pub space_key: Option<String>,
    #[serde(default)]
    pub ignore_globs: Vec<String>,
    #[serde(default)]
    pub default_access: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoTarget {
    pub provider: GitSyncProvider,
    pub api_base_url: String,
    pub owner_and_repo: String,
    pub encoded_project_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SummaryEntry {
    pub title: String,
    pub rel_path: String,
    pub parent_rel_path: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UpsertGitSyncParams {
    pub provider: String,
    pub repo_url: String,
    pub branch: Option<String>,
    pub docs_root: Option<String>,
    pub is_enabled: Option<bool>,
    pub auto_push: Option<bool>,
    pub auto_pull: Option<bool>,
    pub access_token: Option<String>,
    pub clear_access_token: Option<bool>,
    pub webhook_secret: Option<String>,
    pub clear_webhook_secret: Option<bool>,
    pub ssrf_allowlist: Option<Vec<String>>,
}

#[derive(db::FromRow)]
struct IdRow {
    #[allow(dead_code)]
    id: i64,
}

#[derive(Clone, Debug)]
struct RemoteTreeEntry {
    rel_path: String,
    sha: Option<String>,
    size: Option<usize>,
}

#[derive(Clone, Debug)]
struct PendingMarkdownPage {
    rel_path: String,
    parent_rel_path: Option<String>,
    title: String,
    markdown: String,
}

#[derive(Clone, Debug)]
struct PendingGitAsset {
    placeholder_token: String,
    rel_path: String,
    filename: String,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct PreparedGitPage {
    rel_path: String,
    parent_rel_path: Option<String>,
    title: String,
    icon_emoji: Option<String>,
    properties: Value,
    doc: Value,
    unresolved_links: Vec<tiptap::UnresolvedDocLink>,
    pending_assets: Vec<PendingGitAsset>,
}

pub fn config_to_dto(config: &SpaceGitSyncConfig) -> Value {
    let app_cfg = laravel::config();
    let base = app_cfg.app.url.trim_end_matches('/');
    json!({
        "id": config.id,
        "organization_id": config.organization_id,
        "space_id": config.space_id,
        "provider": config.provider,
        "repo_url": config.repo_url,
        "branch": config.branch,
        "docs_root": config.docs_root,
        "is_enabled": config.is_enabled,
        "auto_push": config.auto_push,
        "auto_pull": config.auto_pull,
        "has_access_token": config.access_token_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "has_webhook_secret": config.webhook_secret_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "ssrf_allowlist": config.ssrf_allowlist.0,
        "webhook_url": format!("{base}/webhooks/docs-git/{}", config.id),
        "last_synced_commit_sha": config.last_synced_commit_sha,
        "last_sync_status": config.last_sync_status,
        "last_sync_error": config.last_sync_error,
        "last_synced_at": config.last_synced_at,
        "created_at": config.created_at,
        "updated_at": config.updated_at,
    })
}

pub fn run_to_dto(run: &SpaceGitSyncRun) -> Value {
    json!({
        "id": run.id,
        "organization_id": run.organization_id,
        "config_id": run.config_id,
        "space_id": run.space_id,
        "direction": run.direction,
        "status": run.status,
        "commit_sha": run.commit_sha,
        "pages_created": run.pages_created,
        "pages_updated": run.pages_updated,
        "assets_imported": run.assets_imported,
        "warnings": run.warnings,
        "error_message": run.error_message,
        "triggered_by_id": run.triggered_by_id,
        "created_at": run.created_at,
    })
}

pub fn is_compasify_sync_commit(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains(COMPASIFY_SYNC_MARKER) || lower.contains("compasify-sync: space:")
}

pub fn normalize_docs_root(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok("docs".to_owned());
    }
    if trimmed.contains('\0')
        || trimmed.chars().any(char::is_control)
        || trimmed.contains('\\')
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return Err("Docs root contains invalid characters.".to_owned());
    }
    let decoded = percent_decode_recursive(trimmed)?;
    if decoded.starts_with('/') || decoded.contains('\\') || has_windows_drive_prefix(&decoded) {
        return Err("Docs root must be a relative path inside the repository.".to_owned());
    }
    let parts: Vec<&str> = decoded.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|p| *p == "." || *p == "..") {
        return Err("Docs root cannot contain '.' or '..' segments.".to_owned());
    }
    let joined = parts.join("/");
    if joined.chars().count() > 200 {
        return Err("Docs root must be 200 characters or fewer.".to_owned());
    }
    Ok(joined)
}

pub fn parse_repo_target(provider: GitSyncProvider, raw_url: &str) -> Result<RepoTarget, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err("Repository URL is required.".to_owned());
    }
    let parsed = Url::parse(trimmed).map_err(|err| format!("Invalid repository URL: {err}"))?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err("Repository URL must use http:// or https://.".to_owned());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Repository URL must not embed credentials.".to_owned());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("Repository URL must not contain query parameters or fragments.".to_owned());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Repository URL must include a valid host.".to_owned())?
        .to_ascii_lowercase();
    let port_suffix = parsed.port().map(|p| format!(":{p}")).unwrap_or_default();

    let raw_path = parsed.path().trim_matches('/');
    let stripped_git = raw_path.strip_suffix(".git").unwrap_or(raw_path).trim_matches('/');
    let segments: Vec<&str> = stripped_git.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() < 2 {
        return Err("Repository URL must include owner/namespace and repository name.".to_owned());
    }
    if segments
        .iter()
        .any(|s| *s == "." || *s == ".." || s.contains('\\') || s.contains('\0'))
    {
        return Err("Repository URL path contains invalid segments.".to_owned());
    }

    match provider {
        GitSyncProvider::Github => {
            if segments.len() != 2 {
                return Err("GitHub repository URL must be in the format https://host/owner/repo.".to_owned());
            }
            let owner_and_repo = format!("{}/{}", segments[0], segments[1]);
            let api_base_url = if host == "github.com" {
                "https://api.github.com".to_owned()
            } else {
                format!("{scheme}://{host}{port_suffix}/api/v3")
            };
            Ok(RepoTarget {
                provider,
                api_base_url,
                encoded_project_path: owner_and_repo.clone(),
                owner_and_repo,
            })
        }
        GitSyncProvider::Gitlab => {
            let owner_and_repo = segments.join("/");
            let encoded_project_path = encode_url_component(&owner_and_repo);
            let api_base_url = format!("{scheme}://{host}{port_suffix}/api/v4");
            Ok(RepoTarget {
                provider,
                api_base_url,
                owner_and_repo,
                encoded_project_path,
            })
        }
    }
}

pub fn percent_decode_recursive(raw: &str) -> Result<String, String> {
    let mut current = raw.to_owned();
    for _ in 0..3 {
        let next = percent_decode_once(&current)?;
        if next == current {
            return Ok(current);
        }
        current = next;
    }
    Ok(current)
}

fn percent_decode_once(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Invalid percent-encoding in path.".to_owned());
            }
            let hi = hex_nibble(bytes[i + 1]).ok_or_else(|| "Invalid percent-encoding in path.".to_owned())?;
            let lo = hex_nibble(bytes[i + 2]).ok_or_else(|| "Invalid percent-encoding in path.".to_owned())?;
            let decoded_byte = (hi << 4) | lo;
            if decoded_byte == 0 {
                return Err("Path contains forbidden null byte.".to_owned());
            }
            out.push(decoded_byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "Path contains invalid UTF-8 bytes.".to_owned())
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn has_windows_drive_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn encode_url_component(raw: &str) -> String {
    url::form_urlencoded::byte_serialize(raw.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

pub fn validate_repo_tree_path(raw: &str) -> Result<String, GitSyncWarning> {
    let reject = |msg: &str| GitSyncWarning {
        code: "path_traversal_rejected".to_owned(),
        path: Some(raw.to_owned()),
        message: msg.to_owned(),
    };

    if raw.is_empty() || raw.contains('\0') || raw.chars().any(char::is_control) {
        return Err(reject("Repository path contains invalid control characters."));
    }
    if raw.contains('\\') || raw.starts_with('/') || raw.contains('?') || raw.contains('#') {
        return Err(reject("Repository path contains unsafe characters or leading slash."));
    }
    let decoded = percent_decode_recursive(raw).map_err(|err| reject(&err))?;
    if decoded.contains('\0')
        || decoded.chars().any(char::is_control)
        || decoded.contains('\\')
        || decoded.starts_with('/')
        || has_windows_drive_prefix(&decoded)
    {
        return Err(reject("Decoded repository path escapes repository boundaries."));
    }
    let parts: Vec<&str> = decoded.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|p| *p == "." || *p == "..") {
        return Err(reject(
            "Repository path contains forbidden '.' or '..' traversal segments.",
        ));
    }
    Ok(parts.join("/"))
}

pub fn resolve_safe_relative_path(
    base_dir_rel: &str,
    raw_link: &str,
    allow_leading_dot_slash: bool,
) -> Result<String, GitSyncWarning> {
    let reject = |msg: &str| GitSyncWarning {
        code: "path_traversal_rejected".to_owned(),
        path: Some(raw_link.to_owned()),
        message: msg.to_owned(),
    };

    let without_suffix = raw_link.split(['?', '#']).next().unwrap_or("").trim();
    if without_suffix.is_empty()
        || without_suffix.contains('\0')
        || without_suffix.chars().any(char::is_control)
        || without_suffix.starts_with("//")
        || without_suffix.starts_with('/')
        || without_suffix.contains('\\')
    {
        return Err(reject("Link path must be a safe relative path within docs root."));
    }

    let head = without_suffix.split('/').next().unwrap_or("");
    if head.contains(':') {
        return Err(reject("Link path must not contain a URI scheme or drive prefix."));
    }

    let decoded = percent_decode_recursive(without_suffix).map_err(|err| reject(&err))?;
    if decoded.contains('\0')
        || decoded.chars().any(char::is_control)
        || decoded.starts_with('/')
        || decoded.contains('\\')
        || has_windows_drive_prefix(&decoded)
    {
        return Err(reject("Decoded link path escapes docs root."));
    }

    let cleaned = if allow_leading_dot_slash {
        decoded.strip_prefix("./").unwrap_or(&decoded)
    } else {
        decoded.as_str()
    };

    let raw_segs: Vec<&str> = cleaned.split('/').collect();
    if raw_segs.iter().any(|s| s.is_empty() || *s == "." || *s == "..") {
        return Err(reject(
            "Path contains forbidden '.' or '..' traversal segments escaping docs root.",
        ));
    }

    if base_dir_rel.is_empty() {
        Ok(raw_segs.join("/"))
    } else {
        Ok(format!("{}/{}", base_dir_rel.trim_matches('/'), raw_segs.join("/")))
    }
}

pub fn parse_summary_md(markdown: &str) -> (Vec<SummaryEntry>, Vec<GitSyncWarning>) {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut seen_paths = HashSet::new();

    for line in markdown.lines() {
        let indent = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum::<usize>();
        let trimmed = line.trim();
        let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| strip_ordered_list_prefix(trimmed))
        else {
            continue;
        };

        let Some((title, raw_link)) = parse_markdown_link(rest.trim()) else {
            continue;
        };

        let resolved = match resolve_safe_relative_path("", raw_link, true) {
            Ok(p) => p,
            Err(w) => {
                warnings.push(w);
                continue;
            }
        };

        let lower = resolved.to_ascii_lowercase();
        if !(lower.ends_with(".md") || lower.ends_with(".markdown")) {
            continue;
        }

        while stack.last().is_some_and(|(prev_indent, _)| *prev_indent >= indent) {
            stack.pop();
        }
        let parent_rel_path = stack.last().map(|(_, p)| p.clone());

        if seen_paths.insert(lower) {
            entries.push(SummaryEntry {
                title: docs::normalize_title(title),
                rel_path: resolved.clone(),
                parent_rel_path,
            });
            stack.push((indent, resolved));
        }
    }

    (entries, warnings)
}

fn strip_ordered_list_prefix(trimmed: &str) -> Option<&str> {
    let dot_pos = trimmed.find(". ")?;
    if dot_pos > 0 && trimmed[..dot_pos].chars().all(|c| c.is_ascii_digit()) {
        Some(&trimmed[dot_pos + 2..])
    } else {
        None
    }
}

fn parse_markdown_link(input: &str) -> Option<(&str, &str)> {
    let open = input.find('[')?;
    let close = input[open + 1..].find(']')? + open + 1;
    let after = input[close + 1..].trim_start();
    let inner_start = after.strip_prefix('(')?;
    let inner_end = inner_start.find(')')?;
    let title = input[open + 1..close].trim();
    let dest_raw = inner_start[..inner_end].trim();
    let dest = dest_raw
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .unwrap_or_else(|| dest_raw.split_whitespace().next().unwrap_or(""));
    if title.is_empty() || dest.is_empty() {
        return None;
    }
    Some((title, dest))
}

pub fn parse_compasify_docs_yaml(raw: &str) -> CompasifyDocsConfig {
    serde_yml::from_str::<CompasifyDocsConfig>(raw).unwrap_or_default()
}

fn matches_ignore_globs(rel_path: &str, globs: &[String]) -> bool {
    for raw in globs {
        let pattern = raw.trim().trim_matches('/');
        if pattern.is_empty() {
            continue;
        }
        if let Some(prefix) = pattern.strip_suffix("/**") {
            if rel_path == prefix || rel_path.starts_with(&format!("{prefix}/")) {
                return true;
            }
        } else if let Some(ext) = pattern.strip_prefix("*.") {
            if rel_path
                .to_ascii_lowercase()
                .ends_with(&format!(".{}", ext.to_ascii_lowercase()))
            {
                return true;
            }
        } else if rel_path == pattern {
            return true;
        }
    }
    false
}

pub async fn upsert_config(
    actor: &User,
    space: &PageSpace,
    params: UpsertGitSyncParams,
    request: Option<&Request>,
) -> laravel::Result<SpaceGitSyncConfig> {
    actor.authorize(SpaceGitSyncPolicy::manage, space).await?;

    let Some(provider) = GitSyncProvider::parse(&params.provider) else {
        invalid!(provider => "Provider must be github or gitlab.");
    };

    if let Err(msg) = parse_repo_target(provider, &params.repo_url) {
        invalid!(repo_url => msg);
    }
    let repo_url = params.repo_url.trim().trim_end_matches('/').to_owned();

    let branch = params
        .branch
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("main")
        .to_owned();
    if branch.chars().count() > 120 || branch.contains("..") || branch.chars().any(char::is_control) {
        invalid!(branch => "Branch name is invalid.");
    }

    let docs_root = match normalize_docs_root(params.docs_root.as_deref().unwrap_or("docs")) {
        Ok(r) => r,
        Err(msg) => invalid!(docs_root => msg),
    };

    let allowlist: Vec<String> = params
        .ssrf_allowlist
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .take(50)
        .collect();

    let existing = SpaceGitSyncConfig::first_where(SpaceGitSyncConfig::space_id.eq(space.id)).await?;

    let token_cipher = if params.clear_access_token.unwrap_or(false) {
        None
    } else if let Some(raw) = params.access_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        encrypt_enterprise_secret(space.organization_id, "git_sync_access_token", raw)?
    } else {
        existing.as_ref().and_then(|c| c.access_token_ciphertext.clone())
    };

    let secret_cipher = if params.clear_webhook_secret.unwrap_or(false) {
        None
    } else if let Some(raw) = params
        .webhook_secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        encrypt_enterprise_secret(space.organization_id, "git_sync_webhook_secret", raw)?
    } else {
        existing.as_ref().and_then(|c| c.webhook_secret_ciphertext.clone())
    };

    let config = match existing {
        Some(mut cfg) => {
            let is_enabled = params.is_enabled.unwrap_or(cfg.is_enabled);
            let auto_push = params.auto_push.unwrap_or(cfg.auto_push);
            let auto_pull = params.auto_pull.unwrap_or(cfg.auto_pull);
            update!(cfg {
                provider,
                repo_url: &repo_url,
                branch: &branch,
                docs_root: &docs_root,
                is_enabled,
                auto_push,
                auto_pull,
                access_token_ciphertext: token_cipher.as_deref(),
                webhook_secret_ciphertext: secret_cipher.as_deref(),
                ssrf_allowlist: laravel::db::Json(allowlist),
                updated_by_id: Some(actor.id),
            })
            .await?;
            cfg
        }
        None => {
            create!(SpaceGitSyncConfig {
                organization_id: space.organization_id,
                space_id: space.id,
                provider,
                repo_url: &repo_url,
                branch: &branch,
                docs_root: &docs_root,
                is_enabled: params.is_enabled.unwrap_or(true),
                auto_push: params.auto_push.unwrap_or(true),
                auto_pull: params.auto_pull.unwrap_or(true),
                access_token_ciphertext: token_cipher.as_deref(),
                webhook_secret_ciphertext: secret_cipher.as_deref(),
                ssrf_allowlist: laravel::db::Json(allowlist),
                created_by_id: actor.id,
                updated_by_id: Some(actor.id),
            })
            .await?
        }
    };

    record_audit(
        request,
        space.organization_id,
        actor.id,
        "git_sync.configured",
        Some("space_git_sync_config"),
        Some(config.id),
        format!("Updated Git sync configuration for space {}", space.key),
        json!({
            "space_id": space.id,
            "provider": config.provider,
            "repo_url": config.repo_url,
            "branch": config.branch,
            "docs_root": config.docs_root,
            "is_enabled": config.is_enabled,
        }),
    )
    .await?;

    Ok(config)
}

pub async fn delete_config(
    actor: &User,
    space: &PageSpace,
    config: SpaceGitSyncConfig,
    request: Option<&Request>,
) -> laravel::Result<()> {
    actor.authorize(SpaceGitSyncPolicy::manage, space).await?;
    let cfg_id = config.id;
    config.delete().await?;

    record_audit(
        request,
        space.organization_id,
        actor.id,
        "git_sync.deleted",
        Some("space_git_sync_config"),
        Some(cfg_id),
        format!("Removed Git sync configuration for space {}", space.key),
        json!({ "space_id": space.id, "config_id": cfg_id }),
    )
    .await?;

    Ok(())
}

pub async fn dispatch_auto_push_if_enabled(space_id: u64) -> laravel::Result<()> {
    let Some(cfg) = SpaceGitSyncConfig::first_where(SpaceGitSyncConfig::space_id.eq(space_id)).await? else {
        return Ok(());
    };
    if !cfg.is_enabled || !cfg.auto_push {
        return Ok(());
    }
    crate::jobs::PushSpaceGitSyncJob { space_id }.dispatch().await?;
    Ok(())
}

pub async fn run_auto_push_job(space_id: u64) -> laravel::Result<()> {
    let Some(mut cfg) = SpaceGitSyncConfig::first_where(SpaceGitSyncConfig::space_id.eq(space_id)).await? else {
        return Ok(());
    };
    if !cfg.is_enabled || !cfg.auto_push {
        return Ok(());
    }
    let Some(space) = PageSpace::find(space_id).await? else {
        return Ok(());
    };
    if space.is_archived() {
        return Ok(());
    }
    let actor_id = cfg.updated_by_id.unwrap_or(cfg.created_by_id);
    let Some(actor) = User::find(actor_id).await? else {
        return Ok(());
    };
    let _ = push_sync(&mut cfg, &space, &actor, None).await?;
    Ok(())
}

pub async fn pull_sync(
    config: &mut SpaceGitSyncConfig,
    space: &PageSpace,
    actor: &User,
    expected_head_sha: Option<&str>,
    request: Option<&Request>,
) -> laravel::Result<SpaceGitSyncRun> {
    let token = decrypt_enterprise_secret(
        config.organization_id,
        "git_sync_access_token",
        config.access_token_ciphertext.as_deref(),
    )?;
    let ssrf = SsrfPolicy::new(config.ssrf_allowlist.0.clone());
    let target = parse_repo_target(config.provider, &config.repo_url).map_err(laravel::Error::msg)?;

    let outcome = pull_sync_inner(
        config,
        space,
        actor,
        &target,
        &ssrf,
        token.as_deref(),
        expected_head_sha,
    )
    .await;
    match outcome {
        Ok(run) => {
            record_audit(
                request,
                space.organization_id,
                actor.id,
                "git_sync.pulled",
                Some("space_git_sync_run"),
                Some(run.id),
                format!(
                    "Inbound Git sync ({}) for space {}: {} created, {} updated",
                    run.status.as_str(),
                    space.key,
                    run.pages_created,
                    run.pages_updated
                ),
                json!({
                    "space_id": space.id,
                    "status": run.status,
                    "commit_sha": run.commit_sha,
                    "pages_created": run.pages_created,
                    "pages_updated": run.pages_updated,
                    "assets_imported": run.assets_imported,
                }),
            )
            .await?;
            Ok(run)
        }
        Err(err) => {
            let err_msg = err.to_string();
            let run = record_run_and_status(
                config,
                GitSyncDirection::Inbound,
                GitSyncRunStatus::Failed,
                expected_head_sha,
                0,
                0,
                0,
                Vec::new(),
                Some(&err_msg),
                Some(actor.id),
            )
            .await?;
            Ok(run)
        }
    }
}

async fn pull_sync_inner(
    config: &mut SpaceGitSyncConfig,
    space: &PageSpace,
    actor: &User,
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    expected_head_sha: Option<&str>,
) -> laravel::Result<SpaceGitSyncRun> {
    let (head_sha, head_msg, base_tree_sha) = match target.provider {
        GitSyncProvider::Github => github_head_commit(target, ssrf, token, &config.branch).await?,
        GitSyncProvider::Gitlab => gitlab_head_commit(target, ssrf, token, &config.branch).await?,
    };
    let effective_sha = expected_head_sha.unwrap_or(&head_sha).to_owned();

    if config.last_synced_commit_sha.as_deref() == Some(effective_sha.as_str()) || is_compasify_sync_commit(&head_msg) {
        return record_run_and_status(
            config,
            GitSyncDirection::Inbound,
            GitSyncRunStatus::Skipped,
            Some(&effective_sha),
            0,
            0,
            0,
            Vec::new(),
            None,
            Some(actor.id),
        )
        .await;
    }

    let mut warnings = Vec::new();
    let (tree_entries, truncated) = match target.provider {
        GitSyncProvider::Github => {
            github_fetch_tree(target, ssrf, token, &base_tree_sha, &config.docs_root, &mut warnings).await?
        }
        GitSyncProvider::Gitlab => {
            gitlab_fetch_tree(target, ssrf, token, &config.branch, &config.docs_root, &mut warnings).await?
        }
    };

    if truncated {
        warnings.push(GitSyncWarning {
            code: "repo_tree_truncated".to_owned(),
            path: None,
            message: "Repository tree response was truncated by remote provider; sync aborted safely.".to_owned(),
        });
        return record_run_and_status(
            config,
            GitSyncDirection::Inbound,
            GitSyncRunStatus::Failed,
            Some(&effective_sha),
            0,
            0,
            0,
            warnings,
            Some("Repository tree was truncated by provider."),
            Some(actor.id),
        )
        .await;
    }

    if tree_entries.len() > MAX_GIT_SYNC_FILES {
        warnings.push(GitSyncWarning {
            code: "max_files_exceeded".to_owned(),
            path: None,
            message: format!("Repository docs directory exceeds the maximum of {MAX_GIT_SYNC_FILES} files."),
        });
        return record_run_and_status(
            config,
            GitSyncDirection::Inbound,
            GitSyncRunStatus::Failed,
            Some(&effective_sha),
            0,
            0,
            0,
            warnings,
            Some("Too many files under docs root."),
            Some(actor.id),
        )
        .await;
    }

    let entry_map: HashMap<String, RemoteTreeEntry> =
        tree_entries.iter().map(|e| (e.rel_path.clone(), e.clone())).collect();
    let entry_lower_map: HashMap<String, String> = tree_entries
        .iter()
        .map(|e| (e.rel_path.to_ascii_lowercase(), e.rel_path.clone()))
        .collect();

    let mut total_bytes: usize = 0;

    let docs_yaml = if let Some(entry) = entry_map.get(".compasify-docs.yaml") {
        let bytes = fetch_remote_blob(
            target,
            ssrf,
            token,
            &config.branch,
            &config.docs_root,
            entry,
            &mut total_bytes,
        )
        .await?;
        let text = std::str::from_utf8(&bytes).unwrap_or("");
        parse_compasify_docs_yaml(text)
    } else {
        CompasifyDocsConfig::default()
    };

    let summary_entries = if let Some(entry) = entry_map.get("SUMMARY.md") {
        let bytes = fetch_remote_blob(
            target,
            ssrf,
            token,
            &config.branch,
            &config.docs_root,
            entry,
            &mut total_bytes,
        )
        .await?;
        let text = std::str::from_utf8(&bytes).map_err(|_| laravel::Error::msg("SUMMARY.md must be valid UTF-8."))?;
        let (parsed_entries, sum_warnings) = parse_summary_md(text);
        warnings.extend(sum_warnings);
        Some(parsed_entries)
    } else {
        None
    };

    let mut md_paths: Vec<String> = tree_entries
        .iter()
        .map(|e| e.rel_path.clone())
        .filter(|p| {
            let lower = p.to_ascii_lowercase();
            (lower.ends_with(".md") || lower.ends_with(".markdown"))
                && !p.eq_ignore_ascii_case("SUMMARY.md")
                && !matches_ignore_globs(p, &docs_yaml.ignore_globs)
        })
        .collect();
    md_paths.sort();

    let mut ordered_pages: Vec<PendingMarkdownPage> = Vec::new();
    let mut visited_md: HashSet<String> = HashSet::new();

    if let Some(summary_list) = summary_entries {
        for item in summary_list {
            let lower = item.rel_path.to_ascii_lowercase();
            let Some(actual_rel) = entry_lower_map.get(&lower).cloned() else {
                continue;
            };
            if matches_ignore_globs(&actual_rel, &docs_yaml.ignore_globs) || !visited_md.insert(lower) {
                continue;
            }
            let entry = &entry_map[&actual_rel];
            let bytes = fetch_remote_blob(
                target,
                ssrf,
                token,
                &config.branch,
                &config.docs_root,
                entry,
                &mut total_bytes,
            )
            .await?;
            let Some(md_text) = decode_utf8_markdown(&bytes, &actual_rel, &mut warnings) else {
                continue;
            };
            ordered_pages.push(PendingMarkdownPage {
                rel_path: actual_rel,
                parent_rel_path: item.parent_rel_path,
                title: item.title,
                markdown: md_text,
            });
        }
    }

    // Fallback or remaining unreferenced Markdown pages ordered by directory tree.
    let mut folder_parent_by_dir: HashMap<String, String> = HashMap::new();
    for path in &md_paths {
        if let Some((dir, file)) = path.rsplit_once('/')
            && (file.eq_ignore_ascii_case("readme.md") || file.eq_ignore_ascii_case("index.md"))
        {
            folder_parent_by_dir.insert(dir.to_owned(), path.clone());
        }
    }

    for path in &md_paths {
        let lower = path.to_ascii_lowercase();
        if !visited_md.insert(lower) {
            continue;
        }
        let entry = &entry_map[path];
        let bytes = fetch_remote_blob(
            target,
            ssrf,
            token,
            &config.branch,
            &config.docs_root,
            entry,
            &mut total_bytes,
        )
        .await?;
        let Some(md_text) = decode_utf8_markdown(&bytes, path, &mut warnings) else {
            continue;
        };
        let parent_rel_path = if let Some((dir, file)) = path.rsplit_once('/') {
            if file.eq_ignore_ascii_case("readme.md") || file.eq_ignore_ascii_case("index.md") {
                dir.rsplit_once('/')
                    .and_then(|(gp, _)| folder_parent_by_dir.get(gp).cloned())
            } else {
                folder_parent_by_dir.get(dir).cloned()
            }
        } else {
            None
        };
        ordered_pages.push(PendingMarkdownPage {
            rel_path: path.clone(),
            parent_rel_path,
            title: title_from_rel_path(path),
            markdown: md_text,
        });
    }

    let link_ctx = ImportLinkContext::default();
    let mut prepared_pages = Vec::with_capacity(ordered_pages.len());

    for item in ordered_pages {
        let parsed = tiptap::markdown_to_doc(&item.markdown, &link_ctx);
        let title = parsed
            .frontmatter
            .title
            .as_deref()
            .or(parsed.inferred_title.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(docs::normalize_title)
            .unwrap_or_else(|| item.title.clone());
        let properties = parsed.frontmatter.to_properties_value();
        let base_dir = item.rel_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");

        let mut pending_assets = Vec::new();
        for link in &parsed.unresolved_links {
            if let UnresolvedLinkKind::RelativeAsset { path: rel, .. } = &link.kind {
                let resolved_asset = match resolve_safe_relative_path(base_dir, rel, true) {
                    Ok(p) => p,
                    Err(w) => {
                        warnings.push(w);
                        continue;
                    }
                };
                let Some(actual_asset_rel) = entry_lower_map.get(&resolved_asset.to_ascii_lowercase()).cloned() else {
                    continue;
                };
                let asset_entry = &entry_map[&actual_asset_rel];
                match fetch_remote_blob(
                    target,
                    ssrf,
                    token,
                    &config.branch,
                    &config.docs_root,
                    asset_entry,
                    &mut total_bytes,
                )
                .await
                {
                    Ok(bytes) => {
                        let fname = actual_asset_rel.rsplit('/').next().unwrap_or("asset.bin").to_owned();
                        pending_assets.push(PendingGitAsset {
                            placeholder_token: link.placeholder_token.clone(),
                            rel_path: actual_asset_rel,
                            filename: fname,
                            bytes,
                        });
                    }
                    Err(err) => {
                        warnings.push(GitSyncWarning {
                            code: "asset_fetch_failed".to_owned(),
                            path: Some(actual_asset_rel),
                            message: err.to_string(),
                        });
                    }
                }
            }
        }

        prepared_pages.push(PreparedGitPage {
            rel_path: item.rel_path,
            parent_rel_path: item.parent_rel_path,
            title,
            icon_emoji: parsed.frontmatter.icon,
            properties,
            doc: parsed.doc,
            unresolved_links: parsed.unresolved_links,
            pending_assets,
        });
    }

    let default_access = match docs_yaml.default_access.as_deref() {
        Some(a) if a.eq_ignore_ascii_case("private") => PageAccess::Private,
        _ => PageAccess::Public,
    };

    let space_id = space.id;
    let org_id = space.organization_id;
    let project_id = space.project_id;
    let scope = if project_id.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let actor_id = actor.id;
    let actor_id_i64 = actor.id as i64;
    let commit_note = format!("Synced from {} commit {}", config.provider.as_str(), effective_sha);

    let (created_count, updated_count, assets_imported, tx_warnings, updated_pages) = db::transaction(async |_| {
        let mut created_count = 0_i32;
        let mut updated_count = 0_i32;
        let mut assets_imported = 0_i32;
        let mut tx_warnings: Vec<GitSyncWarning> = Vec::new();
        let mut path_to_page: HashMap<String, Page> = HashMap::new();
        let mut updated_pages: Vec<(Page, bool, Vec<u8>)> = Vec::new();

        // Pass 1: Create or match existing pages in order so parent_rel_path resolves.
        for prep in &prepared_pages {
            let ext_id = format!("{space_id}:{}", prep.rel_path);
            let parent_id = prep
                .parent_rel_path
                .as_ref()
                .and_then(|p| path_to_page.get(&p.to_ascii_lowercase()))
                .map(|p| p.id);

            let existing = Page::first_where(
                Page::organization_id.eq(org_id)
                    & Page::space_id.eq(space_id)
                    & Page::external_source.eq("git_sync")
                    & Page::external_id.eq(&ext_id)
                    & Page::deleted_at.is_null(),
            )
            .await?;

            let page = match existing {
                Some(p) => {
                    let pid = p.id as i64;
                    db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
                        .select_as::<IdRow>()
                        .await?;
                    Page::find_or_fail(p.id).await?
                }
                None => {
                    let sort_order = docs::next_sibling_rank_in_space(org_id, space_id, parent_id).await?;
                    let slug = docs::slugify(&prep.title);
                    let empty = tiptap::empty_doc();
                    let html = tiptap::to_clean_html("", &empty, true, &HashMap::new());
                    let page = create!(Page {
                        organization_id: org_id,
                        space_id: Some(space_id),
                        owned_by_id: actor_id,
                        parent_id,
                        sort_order: &sort_order,
                        title: &prep.title,
                        slug: &slug,
                        icon_emoji: prep.icon_emoji.as_deref(),
                        cover_color: None::<&str>,
                        access: default_access,
                        is_global: scope == PageScope::Workspace,
                        scope,
                        content_type: PageContentType::Page,
                        properties: prep.properties.clone(),
                        content_json: empty,
                        content_html: &html,
                        content_stripped: Some(""),
                        external_source: Some("git_sync"),
                        external_id: Some(ext_id.as_str()),
                        created_by_id: actor_id,
                        updated_by_id: Some(actor_id),
                    })
                    .await?;
                    if let Some(pid) = project_id {
                        create!(ProjectPage {
                            organization_id: org_id,
                            project_id: pid,
                            page_id: page.id,
                        })
                        .await?;
                    }
                    created_count += 1;
                    page
                }
            };

            path_to_page.insert(prep.rel_path.to_ascii_lowercase(), page);
        }

        // Pass 2: Store safe assets, rewrite placeholders, update content & CRDT.
        for prep in &prepared_pages {
            let Some(page) = path_to_page.get(&prep.rel_path.to_ascii_lowercase()).cloned() else {
                continue;
            };
            let is_existing = page.content_version > 1
                || PageVersion::query()
                    .filter(PageVersion::page_id.eq(page.id))
                    .exists()
                    .await?;

            let mut asset_urls: HashMap<String, String> = HashMap::new();
            let mut rejected_tokens: HashSet<String> = HashSet::new();

            for asset in &prep.pending_assets {
                match docs::try_store_asset_bytes(&page, actor_id, &asset.filename, &asset.bytes).await? {
                    Ok(stored) => {
                        asset_urls.insert(asset.placeholder_token.clone(), stored.url());
                        assets_imported += 1;
                    }
                    Err(rejection) => {
                        rejected_tokens.insert(asset.placeholder_token.clone());
                        tx_warnings.push(GitSyncWarning {
                            code: "blocked_asset_type".to_owned(),
                            path: Some(asset.rel_path.clone()),
                            message: rejection.message,
                        });
                    }
                }
            }

            let base_dir = prep.rel_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            let mut doc_links: HashMap<String, (u64, String, String)> = HashMap::new();
            for link in &prep.unresolved_links {
                match &link.kind {
                    UnresolvedLinkKind::RelativeAsset { .. } => {
                        if !asset_urls.contains_key(&link.placeholder_token) {
                            rejected_tokens.insert(link.placeholder_token.clone());
                        }
                    }
                    UnresolvedLinkKind::RelativeDoc { path, label } => {
                        if let Ok(resolved) = resolve_safe_relative_path(base_dir, path, true)
                            && let Some(target_page) = path_to_page.get(&resolved.to_ascii_lowercase())
                        {
                            doc_links.insert(
                                link.placeholder_token.clone(),
                                (
                                    target_page.id,
                                    label.clone().unwrap_or_else(|| target_page.title.clone()),
                                    target_page.url_for(project_id),
                                ),
                            );
                        } else {
                            rejected_tokens.insert(link.placeholder_token.clone());
                        }
                    }
                    _ => {}
                }
            }

            let mut doc = prep.doc.clone();
            rewrite_git_placeholders(&mut doc, &asset_urls, &doc_links, &rejected_tokens);
            let clean_doc = tiptap::sanitize_doc_for_page(&doc);
            let content_html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
            let content_stripped = tiptap::extract_text(&clean_doc);
            let stripped_opt = Some(content_stripped.clone());
            let next_slug = docs::slugify(&prep.title);
            let next_parent_id = prep
                .parent_rel_path
                .as_ref()
                .and_then(|p| path_to_page.get(&p.to_ascii_lowercase()))
                .map(|p| p.id)
                .map(|id| id as i64);
            let now: Timestamp = laravel::now().into();
            let pid = page.id as i64;
            let props = prep.properties.clone();
            let icon = prep.icon_emoji.as_deref();
            let title_str = prep.title.as_str();

            db::query!(
                "UPDATE pages
                 SET title = {title_str},
                     slug = {next_slug},
                     parent_id = COALESCE({next_parent_id}::bigint, parent_id),
                     icon_emoji = COALESCE({icon}::varchar, icon_emoji),
                     properties = {props},
                     content_json = {clean_doc},
                     content_html = {content_html},
                     content_stripped = {stripped_opt},
                     content_version = CASE WHEN {is_existing} THEN content_version + 1 ELSE content_version END,
                     updated_by_id = {actor_id_i64},
                     updated_at = {now}
                 WHERE id = {pid}"
            )
            .update()
            .await?;

            let crdt_bytes = sync_crdt_from_doc(page.id, &clean_doc).await?;
            let refreshed = Page::find_or_fail(page.id).await?;
            docs::sync_page_logs(&refreshed, &clean_doc, actor_id).await?;

            let next_ver =
                db::query!("SELECT COALESCE(MAX(version_number), 0) + 1 FROM page_versions WHERE page_id = {pid}")
                    .scalar::<i32>()
                    .await?
                    .unwrap_or(1);

            create!(PageVersion {
                organization_id: refreshed.organization_id,
                page_id: refreshed.id,
                version_number: next_ver,
                title: &refreshed.title,
                content_json: clean_doc,
                content_html: &content_html,
                content_stripped: stripped_opt.as_deref(),
                snapshot_reason: PageVersionReason::Auto,
                version_note: Some(commit_note.as_str()),
                created_by_id: actor_id,
                created_at: now,
            })
            .await?;

            if is_existing {
                updated_count += 1;
            }
            updated_pages.push((refreshed, is_existing, crdt_bytes));
        }

        Ok((
            created_count,
            updated_count,
            assets_imported,
            tx_warnings,
            updated_pages,
        ))
    })
    .await?;

    warnings.extend(tx_warnings);

    for (mut p, is_existing, crdt_bytes) in updated_pages {
        let _ = docs::on_page_content_or_title_changed(&mut p, actor.id).await;
        docs_notifications::with_skipped_notifications(async {
            docs::broadcast_content(&p, actor).await;
            if is_existing {
                let _ = laravel::broadcast::event(PageCrdtDeltaBroadcast {
                    page_id: p.id,
                    actor_id: actor.id,
                    actor_name: actor.name.clone(),
                    update_b64: BASE64_STANDARD.encode(&crdt_bytes),
                    content_version: p.content_version,
                    updated_at: p.updated_at,
                    reset: true,
                })
                .await;
            }
        })
        .await;
    }

    let status = if warnings.is_empty() {
        GitSyncRunStatus::Success
    } else {
        GitSyncRunStatus::Partial
    };

    record_run_and_status(
        config,
        GitSyncDirection::Inbound,
        status,
        Some(&effective_sha),
        created_count,
        updated_count,
        assets_imported,
        warnings,
        None,
        Some(actor.id),
    )
    .await
}

pub async fn push_sync(
    config: &mut SpaceGitSyncConfig,
    space: &PageSpace,
    actor: &User,
    request: Option<&Request>,
) -> laravel::Result<SpaceGitSyncRun> {
    let token = decrypt_enterprise_secret(
        config.organization_id,
        "git_sync_access_token",
        config.access_token_ciphertext.as_deref(),
    )?;
    let ssrf = SsrfPolicy::new(config.ssrf_allowlist.0.clone());
    let target = parse_repo_target(config.provider, &config.repo_url).map_err(laravel::Error::msg)?;

    let outcome = push_sync_inner(config, space, actor, &target, &ssrf, token.as_deref()).await;
    match outcome {
        Ok(run) => {
            record_audit(
                request,
                space.organization_id,
                actor.id,
                "git_sync.pushed",
                Some("space_git_sync_run"),
                Some(run.id),
                format!(
                    "Outbound Git sync ({}) for space {} (commit {:?})",
                    run.status.as_str(),
                    space.key,
                    run.commit_sha
                ),
                json!({
                    "space_id": space.id,
                    "status": run.status,
                    "commit_sha": run.commit_sha,
                    "pages_updated": run.pages_updated,
                }),
            )
            .await?;
            Ok(run)
        }
        Err(err) => {
            let err_msg = err.to_string();
            let run = record_run_and_status(
                config,
                GitSyncDirection::Outbound,
                GitSyncRunStatus::Failed,
                None,
                0,
                0,
                0,
                Vec::new(),
                Some(&err_msg),
                Some(actor.id),
            )
            .await?;
            Ok(run)
        }
    }
}

async fn push_sync_inner(
    config: &mut SpaceGitSyncConfig,
    space: &PageSpace,
    actor: &User,
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
) -> laravel::Result<SpaceGitSyncRun> {
    let pages = Page::query()
        .filter(
            Page::organization_id.eq(space.organization_id)
                & Page::space_id.eq(space.id)
                & Page::content_type.eq(PageContentType::Page)
                & Page::deleted_at.is_null()
                & Page::archived_at.is_null()
                & Page::moved_to_page_id.is_null(),
        )
        .order_by(Page::sort_order.asc())
        .order_by(Page::id.asc())
        .limit(MAX_GIT_SYNC_FILES as u64)
        .get()
        .await?;

    let mut children_map: HashMap<Option<u64>, Vec<&Page>> = HashMap::new();
    let page_ids: HashSet<u64> = pages.iter().map(|p| p.id).collect();
    for p in &pages {
        let key = p.parent_id.filter(|pid| page_ids.contains(pid));
        children_map.entry(key).or_default().push(p);
    }

    let mut files: Vec<(String, String)> = Vec::new();
    let mut summary_lines = vec!["# Summary".to_owned(), String::new()];
    let mut used_paths: HashSet<String> = HashSet::new();

    #[allow(clippy::too_many_arguments)]
    fn walk_pages(
        parent_id: Option<u64>,
        depth: usize,
        children_map: &HashMap<Option<u64>, Vec<&Page>>,
        used_paths: &mut HashSet<String>,
        files: &mut Vec<(String, String)>,
        summary_lines: &mut Vec<String>,
    ) {
        let Some(list) = children_map.get(&parent_id) else {
            return;
        };
        for page in list {
            let rel_path = assign_export_rel_path(page, used_paths);
            let indent = "  ".repeat(depth);
            let safe_title = page.title.replace(['[', ']', '\n', '\r'], " ");
            summary_lines.push(format!("{indent}- [{safe_title}]({rel_path})"));

            let md_body = tiptap::to_markdown_roundtrip(&page.content_json, true, &HashMap::new());
            let mut fm = serde_yml::Mapping::new();
            fm.insert(
                serde_yml::Value::String("title".to_owned()),
                serde_yml::Value::String(page.title.clone()),
            );
            if let Some(ref icon) = page.icon_emoji {
                fm.insert(
                    serde_yml::Value::String("icon".to_owned()),
                    serde_yml::Value::String(icon.clone()),
                );
            }
            if page.access == PageAccess::Private {
                fm.insert(
                    serde_yml::Value::String("access".to_owned()),
                    serde_yml::Value::String("private".to_owned()),
                );
            }
            let yaml = serde_yml::to_string(&fm).unwrap_or_default();
            let full_md = if yaml.is_empty() {
                md_body
            } else {
                format!("---\n{yaml}---\n\n{md_body}")
            };
            files.push((rel_path, full_md));

            walk_pages(Some(page.id), depth + 1, children_map, used_paths, files, summary_lines);
        }
    }

    walk_pages(None, 0, &children_map, &mut used_paths, &mut files, &mut summary_lines);

    let summary_md = format!("{}\n", summary_lines.join("\n"));
    let config_yaml = format!("space_key: {}\n", space.key);
    files.push(("SUMMARY.md".to_owned(), summary_md));
    files.push((".compasify-docs.yaml".to_owned(), config_yaml));

    let docs_prefix = config.docs_root.trim_matches('/');
    let local_hash = compute_tree_manifest_hash(&files);

    if let Some(head_sha) =
        check_remote_tree_matches(target, ssrf, token, &config.branch, docs_prefix, &files, &local_hash).await
    {
        return record_run_and_status(
            config,
            GitSyncDirection::Outbound,
            GitSyncRunStatus::Skipped,
            Some(&head_sha),
            0,
            0,
            0,
            Vec::new(),
            None,
            Some(actor.id),
        )
        .await;
    }

    let full_files: Vec<(String, String)> = files
        .into_iter()
        .map(|(rel, content)| (format!("{docs_prefix}/{rel}"), content))
        .collect();

    let commit_message = format!(
        "docs({}): sync {} page(s) {}\n\nCompasify-Sync: space:{}",
        space.key,
        pages.len(),
        COMPASIFY_SYNC_MARKER,
        space.id
    );

    let new_sha = match target.provider {
        GitSyncProvider::Github => {
            match github_push_files(
                target,
                ssrf,
                token,
                &config.branch,
                docs_prefix,
                &full_files,
                &commit_message,
            )
            .await?
            {
                Ok(sha) => sha,
                Err(unchanged_head_sha) => {
                    return record_run_and_status(
                        config,
                        GitSyncDirection::Outbound,
                        GitSyncRunStatus::Skipped,
                        Some(&unchanged_head_sha),
                        0,
                        0,
                        0,
                        Vec::new(),
                        None,
                        Some(actor.id),
                    )
                    .await;
                }
            }
        }
        GitSyncProvider::Gitlab => {
            gitlab_push_files(
                target,
                ssrf,
                token,
                &config.branch,
                docs_prefix,
                &full_files,
                &commit_message,
            )
            .await?
        }
    };

    record_run_and_status(
        config,
        GitSyncDirection::Outbound,
        GitSyncRunStatus::Success,
        Some(&new_sha),
        0,
        pages.len() as i32,
        0,
        Vec::new(),
        None,
        Some(actor.id),
    )
    .await
}

pub fn compute_tree_manifest_hash(files: &[(String, String)]) -> String {
    let mut ordered: BTreeMap<&str, &str> = BTreeMap::new();
    for (path, content) in files {
        ordered.insert(path.as_str(), content.as_str());
    }
    let mut hasher = Sha256::new();
    for (path, content) in ordered {
        hasher.update((path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update((content.len() as u64).to_le_bytes());
        hasher.update(content.as_bytes());
    }
    hex::encode(hasher.finalize())
}

async fn check_remote_tree_matches(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    branch: &str,
    docs_root: &str,
    local_files: &[(String, String)],
    local_hash: &str,
) -> Option<String> {
    let (head_sha, _, tree_sha) = match target.provider {
        GitSyncProvider::Github => github_head_commit(target, ssrf, token, branch).await.ok()?,
        GitSyncProvider::Gitlab => gitlab_head_commit(target, ssrf, token, branch).await.ok()?,
    };

    let mut dummy_warnings = Vec::new();
    let (entries, truncated) = match target.provider {
        GitSyncProvider::Github => github_fetch_tree(target, ssrf, token, &tree_sha, docs_root, &mut dummy_warnings)
            .await
            .ok()?,
        GitSyncProvider::Gitlab => gitlab_fetch_tree(target, ssrf, token, branch, docs_root, &mut dummy_warnings)
            .await
            .ok()?,
    };
    if truncated {
        return None;
    }

    let local_paths: HashSet<&str> = local_files.iter().map(|(rel_path, _)| rel_path.as_str()).collect();
    if entries.iter().any(|entry| {
        entry.rel_path.to_ascii_lowercase().ends_with(".md") && !local_paths.contains(entry.rel_path.as_str())
    }) {
        return None;
    }

    let entry_by_path: HashMap<&str, &RemoteTreeEntry> =
        entries.iter().map(|entry| (entry.rel_path.as_str(), entry)).collect();

    let mut total_bytes = 0usize;
    let mut remote_files: Vec<(String, String)> = Vec::with_capacity(local_files.len());
    for (rel_path, _) in local_files {
        let entry = entry_by_path.get(rel_path.as_str())?;
        let bytes = fetch_remote_blob(target, ssrf, token, branch, docs_root, entry, &mut total_bytes)
            .await
            .ok()?;
        let text = String::from_utf8(bytes).ok()?;
        remote_files.push((rel_path.clone(), text));
    }

    if compute_tree_manifest_hash(&remote_files) == local_hash {
        Some(head_sha)
    } else {
        None
    }
}

fn assign_export_rel_path(page: &Page, used_paths: &mut HashSet<String>) -> String {
    if page.external_source.as_deref() == Some("git_sync")
        && let Some(ref ext_id) = page.external_id
        && let Some((_, rel)) = ext_id.split_once(':')
        && validate_repo_tree_path(rel).is_ok()
        && used_paths.insert(rel.to_ascii_lowercase())
    {
        return rel.to_owned();
    }

    let base_slug = if page.slug.trim().is_empty() {
        format!("page-{}", page.id)
    } else {
        page.slug.clone()
    };
    let candidate = format!("{base_slug}.md");
    if used_paths.insert(candidate.to_ascii_lowercase()) {
        return candidate;
    }
    let fallback = format!("{base_slug}-{}.md", page.id);
    used_paths.insert(fallback.to_ascii_lowercase());
    fallback
}

#[allow(clippy::too_many_arguments)]
async fn record_run_and_status(
    config: &mut SpaceGitSyncConfig,
    direction: GitSyncDirection,
    status: GitSyncRunStatus,
    commit_sha: Option<&str>,
    pages_created: i32,
    pages_updated: i32,
    assets_imported: i32,
    warnings: Vec<GitSyncWarning>,
    error_message: Option<&str>,
    triggered_by_id: Option<u64>,
) -> laravel::Result<SpaceGitSyncRun> {
    let now: Timestamp = laravel::now().into();
    let warnings_json = serde_json::to_value(&warnings).unwrap_or_else(|_| json!([]));

    let run = create!(SpaceGitSyncRun {
        organization_id: config.organization_id,
        config_id: config.id,
        space_id: config.space_id,
        direction,
        status,
        commit_sha,
        pages_created,
        pages_updated,
        assets_imported,
        warnings: warnings_json,
        error_message,
        triggered_by_id,
        created_at: now,
    })
    .await?;

    let cfg_status = match status {
        GitSyncRunStatus::Success | GitSyncRunStatus::Skipped => GitSyncStatus::Success,
        GitSyncRunStatus::Partial => GitSyncStatus::Partial,
        GitSyncRunStatus::Failed => GitSyncStatus::Failed,
    };
    let next_sha = commit_sha
        .map(str::to_owned)
        .or_else(|| config.last_synced_commit_sha.clone());

    update!(config {
        last_synced_commit_sha: next_sha.as_deref(),
        last_sync_status: Some(cfg_status),
        last_sync_error: error_message,
        last_synced_at: Some(now),
    })
    .await?;

    Ok(run)
}

// ---------------------------------------------------------------------------
// Direct HTTP Clients (GitHub Git Data API & GitLab Repository API)
// ---------------------------------------------------------------------------

async fn validate_pinned_target(url: &str, ssrf: &SsrfPolicy) -> laravel::Result<integration_sdk::ValidatedTarget> {
    ssrf.validate_http_url_with_dns(url)
        .await
        .map_err(|err| laravel::Error::msg(format!("SSRF validation failed for '{url}': {err}")))
}

macro_rules! build_pinned_http_client {
    ($url:expr, $ssrf:expr) => {{
        let target = validate_pinned_target($url, $ssrf).await?;
        let client = SelfHostedHttpClient::build_client(
            &SelfHostedTlsConfig {
                custom_ca_pem: None,
                allow_insecure_tls: false,
                timeout_secs: GIT_SYNC_HTTP_TIMEOUT_SECS,
            },
            Some(&target),
        )
        .map_err(|err| laravel::Error::msg(err.to_string()))?;
        (target, client)
    }};
}

async fn github_json_get(url: &str, ssrf: &SsrfPolicy, token: Option<&str>) -> laravel::Result<Value> {
    let (target, client) = build_pinned_http_client!(url, ssrf);
    let mut req = client
        .get(&target.url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Compasify-GitSync/1.0")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(tok) = token {
        req = req.bearer_auth(tok);
    }
    let resp = tokio::time::timeout(Duration::from_secs(GIT_SYNC_HTTP_TIMEOUT_SECS), req.send())
        .await
        .map_err(|_| laravel::Error::msg("GitHub API request timed out."))?
        .map_err(|err| laravel::Error::msg(format!("GitHub API request failed: {err}")))?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        return Err(laravel::Error::msg(format!(
            "GitHub API returned HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    resp.json::<Value>()
        .await
        .map_err(|err| laravel::Error::msg(format!("Invalid GitHub JSON response: {err}")))
}

async fn github_json_send(
    method: &str,
    url: &str,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    body: &Value,
) -> laravel::Result<Value> {
    let (target, client) = build_pinned_http_client!(url, ssrf);
    let mut req = match method {
        "PATCH" => client.patch(&target.url),
        _ => client.post(&target.url),
    }
    .header("Accept", "application/vnd.github+json")
    .header("User-Agent", "Compasify-GitSync/1.0")
    .header("X-GitHub-Api-Version", "2022-11-28")
    .json(body);

    if let Some(tok) = token {
        req = req.bearer_auth(tok);
    }
    let resp = tokio::time::timeout(Duration::from_secs(GIT_SYNC_HTTP_TIMEOUT_SECS), req.send())
        .await
        .map_err(|_| laravel::Error::msg("GitHub API write timed out."))?
        .map_err(|err| laravel::Error::msg(format!("GitHub API write failed: {err}")))?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        return Err(laravel::Error::msg(format!(
            "GitHub API write returned HTTP {code}: {}",
            text.chars().take(240).collect::<String>()
        )));
    }
    resp.json::<Value>()
        .await
        .map_err(|err| laravel::Error::msg(format!("Invalid GitHub JSON response: {err}")))
}

async fn github_head_commit(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    branch: &str,
) -> laravel::Result<(String, String, String)> {
    let ref_url = format!(
        "{}/repos/{}/git/ref/heads/{}",
        target.api_base_url,
        target.owner_and_repo,
        encode_url_component(branch)
    );
    let ref_val = github_json_get(&ref_url, ssrf, token).await?;
    let head_sha = ref_val
        .pointer("/object/sha")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("Missing commit SHA in GitHub ref response."))?
        .to_owned();

    let commit_url = format!(
        "{}/repos/{}/git/commits/{}",
        target.api_base_url, target.owner_and_repo, head_sha
    );
    let commit_val = github_json_get(&commit_url, ssrf, token).await?;
    let message = commit_val
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let tree_sha = commit_val
        .pointer("/tree/sha")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("Missing tree SHA in GitHub commit response."))?
        .to_owned();

    Ok((head_sha, message, tree_sha))
}

async fn github_fetch_tree(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    tree_sha: &str,
    docs_root: &str,
    warnings: &mut Vec<GitSyncWarning>,
) -> laravel::Result<(Vec<RemoteTreeEntry>, bool)> {
    let url = format!(
        "{}/repos/{}/git/trees/{}?recursive=1",
        target.api_base_url, target.owner_and_repo, tree_sha
    );
    let val = github_json_get(&url, ssrf, token).await?;
    let truncated = val.get("truncated").and_then(Value::as_bool).unwrap_or(false);
    let mut entries = Vec::new();
    let prefix = format!("{}/", docs_root.trim_matches('/'));

    if let Some(items) = val.get("tree").and_then(Value::as_array) {
        for item in items {
            let mode = item.get("mode").and_then(Value::as_str).unwrap_or("");
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
            let raw_path = item.get("path").and_then(Value::as_str).unwrap_or("");

            if mode == "120000" || kind == "symlink" {
                warnings.push(GitSyncWarning {
                    code: "symlink_rejected".to_owned(),
                    path: Some(raw_path.to_owned()),
                    message: format!("Rejected symlink entry '{raw_path}' (mode {mode})."),
                });
                continue;
            }
            if kind != "blob" {
                continue;
            }

            let validated_path = match validate_repo_tree_path(raw_path) {
                Ok(p) => p,
                Err(w) => {
                    warnings.push(w);
                    continue;
                }
            };

            let Some(rel_path) = validated_path.strip_prefix(&prefix) else {
                continue;
            };
            if rel_path.is_empty() {
                continue;
            }

            entries.push(RemoteTreeEntry {
                rel_path: rel_path.to_owned(),
                sha: item.get("sha").and_then(Value::as_str).map(str::to_owned),
                size: item.get("size").and_then(Value::as_u64).map(|s| s as usize),
            });
        }
    }

    Ok((entries, truncated))
}

async fn github_push_files(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    branch: &str,
    docs_root: &str,
    files: &[(String, String)],
    commit_message: &str,
) -> laravel::Result<Result<String, String>> {
    let (head_sha, _, base_tree_sha) = github_head_commit(target, ssrf, token, branch).await?;
    let mut tree_items = Vec::with_capacity(files.len());
    let exported_paths: HashSet<&str> = files.iter().map(|(path, _)| path.as_str()).collect();

    let mut dummy_warnings = Vec::new();
    if let Ok((entries, truncated)) =
        github_fetch_tree(target, ssrf, token, &base_tree_sha, docs_root, &mut dummy_warnings).await
        && !truncated
    {
        for entry in entries {
            if !entry.rel_path.to_ascii_lowercase().ends_with(".md") {
                continue;
            }
            let full_path = if docs_root.is_empty() {
                entry.rel_path
            } else {
                format!("{docs_root}/{}", entry.rel_path)
            };
            if !exported_paths.contains(full_path.as_str()) {
                tree_items.push(json!({
                    "path": full_path,
                    "mode": "100644",
                    "type": "blob",
                    "sha": Value::Null,
                }));
            }
        }
    }

    for (path, content) in files {
        let blob_url = format!("{}/repos/{}/git/blobs", target.api_base_url, target.owner_and_repo);
        let blob_resp = github_json_send(
            "POST",
            &blob_url,
            ssrf,
            token,
            &json!({
                "content": content,
                "encoding": "utf-8",
            }),
        )
        .await?;
        let blob_sha = blob_resp
            .get("sha")
            .and_then(Value::as_str)
            .ok_or_else(|| laravel::Error::msg("Missing blob SHA from GitHub."))?;
        tree_items.push(json!({
            "path": path,
            "mode": "100644",
            "type": "blob",
            "sha": blob_sha,
        }));
    }

    let tree_url = format!("{}/repos/{}/git/trees", target.api_base_url, target.owner_and_repo);
    let tree_resp = github_json_send(
        "POST",
        &tree_url,
        ssrf,
        token,
        &json!({
            "base_tree": base_tree_sha,
            "tree": tree_items,
        }),
    )
    .await?;
    let new_tree_sha = tree_resp
        .get("sha")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("Missing tree SHA from GitHub."))?;

    if new_tree_sha == base_tree_sha {
        return Ok(Err(head_sha));
    }

    let commit_url = format!("{}/repos/{}/git/commits", target.api_base_url, target.owner_and_repo);
    let commit_resp = github_json_send(
        "POST",
        &commit_url,
        ssrf,
        token,
        &json!({
            "message": commit_message,
            "tree": new_tree_sha,
            "parents": [head_sha],
        }),
    )
    .await?;
    let new_commit_sha = commit_resp
        .get("sha")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("Missing commit SHA from GitHub."))?
        .to_owned();

    let ref_url = format!(
        "{}/repos/{}/git/refs/heads/{}",
        target.api_base_url,
        target.owner_and_repo,
        encode_url_component(branch)
    );
    github_json_send("PATCH", &ref_url, ssrf, token, &json!({ "sha": new_commit_sha })).await?;

    Ok(Ok(new_commit_sha))
}

async fn gitlab_json_get(
    url: &str,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
) -> laravel::Result<(Value, Option<String>)> {
    let (target, client) = build_pinned_http_client!(url, ssrf);
    let mut req = client
        .get(&target.url)
        .header("Accept", "application/json")
        .header("User-Agent", "Compasify-GitSync/1.0");
    if let Some(tok) = token {
        req = req.header("PRIVATE-TOKEN", tok);
    }
    let resp = tokio::time::timeout(Duration::from_secs(GIT_SYNC_HTTP_TIMEOUT_SECS), req.send())
        .await
        .map_err(|_| laravel::Error::msg("GitLab API request timed out."))?
        .map_err(|err| laravel::Error::msg(format!("GitLab API request failed: {err}")))?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        return Err(laravel::Error::msg(format!(
            "GitLab API returned HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let next_page = resp
        .headers()
        .get("x-next-page")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let json_val = resp
        .json::<Value>()
        .await
        .map_err(|err| laravel::Error::msg(format!("Invalid GitLab JSON response: {err}")))?;
    Ok((json_val, next_page))
}

async fn gitlab_head_commit(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    branch: &str,
) -> laravel::Result<(String, String, String)> {
    let url = format!(
        "{}/projects/{}/repository/branches/{}",
        target.api_base_url,
        target.encoded_project_path,
        encode_url_component(branch)
    );
    let (val, _) = gitlab_json_get(&url, ssrf, token).await?;
    let sha = val
        .pointer("/commit/id")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("Missing commit SHA in GitLab branch response."))?
        .to_owned();
    let msg = val
        .pointer("/commit/message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    Ok((sha.clone(), msg, sha))
}

async fn gitlab_fetch_tree(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    branch: &str,
    docs_root: &str,
    warnings: &mut Vec<GitSyncWarning>,
) -> laravel::Result<(Vec<RemoteTreeEntry>, bool)> {
    let mut entries = Vec::new();
    let mut page = Some("1".to_owned());
    let prefix = format!("{}/", docs_root.trim_matches('/'));
    let mut pages_fetched = 0usize;

    while let Some(page_num) = page {
        pages_fetched += 1;
        if pages_fetched > 10 {
            return Ok((entries, true));
        }
        let url = format!(
            "{}/projects/{}/repository/tree?recursive=true&ref={}&path={}&per_page=100&page={}",
            target.api_base_url,
            target.encoded_project_path,
            encode_url_component(branch),
            encode_url_component(docs_root.trim_matches('/')),
            encode_url_component(&page_num)
        );
        let (val, next_page) = gitlab_json_get(&url, ssrf, token).await?;
        if let Some(items) = val.as_array() {
            for item in items {
                let mode = item.get("mode").and_then(Value::as_str).unwrap_or("");
                let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
                let raw_path = item.get("path").and_then(Value::as_str).unwrap_or("");
                if mode == "120000" || kind == "symlink" {
                    warnings.push(GitSyncWarning {
                        code: "symlink_rejected".to_owned(),
                        path: Some(raw_path.to_owned()),
                        message: format!("Rejected symlink entry '{raw_path}' (mode {mode})."),
                    });
                    continue;
                }
                if kind != "blob" {
                    continue;
                }
                let validated_path = match validate_repo_tree_path(raw_path) {
                    Ok(p) => p,
                    Err(w) => {
                        warnings.push(w);
                        continue;
                    }
                };
                let Some(rel_path) = validated_path.strip_prefix(&prefix) else {
                    continue;
                };
                if !rel_path.is_empty() {
                    entries.push(RemoteTreeEntry {
                        rel_path: rel_path.to_owned(),
                        sha: item.get("id").and_then(Value::as_str).map(str::to_owned),
                        size: None,
                    });
                }
            }
        }
        page = next_page;
        if entries.len() > MAX_GIT_SYNC_FILES {
            break;
        }
    }

    Ok((entries, false))
}

async fn gitlab_push_files(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    branch: &str,
    docs_root: &str,
    files: &[(String, String)],
    commit_message: &str,
) -> laravel::Result<String> {
    let mut existing_paths: HashSet<String> = HashSet::new();
    let mut existing_md_paths: Vec<String> = Vec::new();
    let mut dummy_warnings = Vec::new();
    if let Ok((entries, truncated)) =
        gitlab_fetch_tree(target, ssrf, token, branch, docs_root, &mut dummy_warnings).await
    {
        for e in entries {
            let full_path = if docs_root.is_empty() {
                e.rel_path.clone()
            } else {
                format!("{docs_root}/{}", e.rel_path)
            };
            if !truncated && e.rel_path.to_ascii_lowercase().ends_with(".md") {
                existing_md_paths.push(full_path.clone());
            }
            existing_paths.insert(full_path);
        }
    }

    let exported_paths: HashSet<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
    let mut actions: Vec<Value> = files
        .iter()
        .map(|(path, content)| {
            let action = if existing_paths.contains(path) {
                "update"
            } else {
                "create"
            };
            json!({
                "action": action,
                "file_path": path,
                "content": content,
            })
        })
        .collect();

    for deleted_path in existing_md_paths {
        if !exported_paths.contains(deleted_path.as_str()) {
            actions.push(json!({
                "action": "delete",
                "file_path": deleted_path,
            }));
        }
    }

    let url = format!(
        "{}/projects/{}/repository/commits",
        target.api_base_url, target.encoded_project_path
    );
    let (pinned, client) = build_pinned_http_client!(&url, ssrf);
    let mut req = client
        .post(&pinned.url)
        .header("Accept", "application/json")
        .header("User-Agent", "Compasify-GitSync/1.0")
        .json(&json!({
            "branch": branch,
            "commit_message": commit_message,
            "actions": actions,
        }));
    if let Some(tok) = token {
        req = req.header("PRIVATE-TOKEN", tok);
    }
    let resp = tokio::time::timeout(Duration::from_secs(GIT_SYNC_HTTP_TIMEOUT_SECS), req.send())
        .await
        .map_err(|_| laravel::Error::msg("GitLab commit API timed out."))?
        .map_err(|err| laravel::Error::msg(format!("GitLab commit API failed: {err}")))?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        return Err(laravel::Error::msg(format!(
            "GitLab commit API returned HTTP {code}: {}",
            text.chars().take(240).collect::<String>()
        )));
    }
    let val = resp
        .json::<Value>()
        .await
        .map_err(|err| laravel::Error::msg(format!("Invalid GitLab commit response: {err}")))?;
    let sha = val
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| laravel::Error::msg("Missing commit SHA in GitLab commit response."))?
        .to_owned();
    Ok(sha)
}

async fn fetch_remote_blob(
    target: &RepoTarget,
    ssrf: &SsrfPolicy,
    token: Option<&str>,
    branch: &str,
    docs_root: &str,
    entry: &RemoteTreeEntry,
    total_bytes: &mut usize,
) -> laravel::Result<Vec<u8>> {
    if let Some(declared) = entry.size
        && declared > MAX_GIT_SYNC_FILE_BYTES
    {
        return Err(laravel::Error::msg(format!(
            "File '{}' exceeds the 10 MB per-file sync limit.",
            entry.rel_path
        )));
    }

    let bytes = match target.provider {
        GitSyncProvider::Github => {
            let sha = entry
                .sha
                .as_deref()
                .ok_or_else(|| laravel::Error::msg("Missing blob SHA for GitHub entry."))?;
            let url = format!(
                "{}/repos/{}/git/blobs/{}",
                target.api_base_url, target.owner_and_repo, sha
            );
            let val = github_json_get(&url, ssrf, token).await?;
            let content = val
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| laravel::Error::msg("Missing blob content in GitHub response."))?;
            let cleaned: String = content.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            BASE64_STANDARD
                .decode(cleaned.as_bytes())
                .map_err(|err| laravel::Error::msg(format!("Invalid base64 blob from GitHub: {err}")))?
        }
        GitSyncProvider::Gitlab => {
            let full_path = format!("{}/{}", docs_root.trim_matches('/'), entry.rel_path);
            let url = format!(
                "{}/projects/{}/repository/files/{}/raw?ref={}",
                target.api_base_url,
                target.encoded_project_path,
                encode_url_component(&full_path),
                encode_url_component(branch)
            );
            let (pinned, client) = build_pinned_http_client!(&url, ssrf);
            let mut req = client.get(&pinned.url).header("User-Agent", "Compasify-GitSync/1.0");
            if let Some(tok) = token {
                req = req.header("PRIVATE-TOKEN", tok);
            }
            let mut resp = tokio::time::timeout(Duration::from_secs(GIT_SYNC_HTTP_TIMEOUT_SECS), req.send())
                .await
                .map_err(|_| laravel::Error::msg("GitLab file fetch timed out."))?
                .map_err(|err| laravel::Error::msg(format!("GitLab file fetch failed: {err}")))?;
            if !resp.status().is_success() {
                return Err(laravel::Error::msg(format!(
                    "GitLab file fetch returned HTTP {}",
                    resp.status().as_u16()
                )));
            }
            if let Some(cl) = resp.content_length()
                && cl > MAX_GIT_SYNC_FILE_BYTES as u64
            {
                return Err(laravel::Error::msg("File exceeds the 10 MB per-file sync limit."));
            }
            let mut buf = Vec::new();
            while let Some(chunk) = tokio::time::timeout(Duration::from_secs(GIT_SYNC_HTTP_TIMEOUT_SECS), resp.chunk())
                .await
                .map_err(|_| laravel::Error::msg("GitLab file stream timed out."))?
                .map_err(|err| laravel::Error::msg(format!("GitLab file stream failed: {err}")))?
            {
                if buf.len() + chunk.len() > MAX_GIT_SYNC_FILE_BYTES {
                    return Err(laravel::Error::msg("File exceeds the 10 MB per-file sync limit."));
                }
                buf.extend_from_slice(&chunk);
            }
            buf
        }
    };

    if bytes.len() > MAX_GIT_SYNC_FILE_BYTES {
        return Err(laravel::Error::msg(format!(
            "File '{}' exceeds the 10 MB per-file sync limit.",
            entry.rel_path
        )));
    }
    *total_bytes = total_bytes
        .checked_add(bytes.len())
        .ok_or_else(|| laravel::Error::msg("Git sync total bytes overflow."))?;
    if *total_bytes > MAX_GIT_SYNC_TOTAL_BYTES {
        return Err(laravel::Error::msg("Git sync run exceeded the 50 MB total size cap."));
    }

    Ok(bytes)
}

fn decode_utf8_markdown(bytes: &[u8], rel_path: &str, warnings: &mut Vec<GitSyncWarning>) -> Option<String> {
    if bytes.contains(&0) {
        warnings.push(GitSyncWarning {
            code: "invalid_markdown_file".to_owned(),
            path: Some(rel_path.to_owned()),
            message: format!("Skipped binary file '{rel_path}'."),
        });
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Some(s.strip_prefix('\u{FEFF}').unwrap_or(s).to_owned()),
        Err(_) => {
            warnings.push(GitSyncWarning {
                code: "invalid_utf8".to_owned(),
                path: Some(rel_path.to_owned()),
                message: format!("Skipped non-UTF-8 Markdown file '{rel_path}'."),
            });
            None
        }
    }
}

fn title_from_rel_path(rel_path: &str) -> String {
    let base = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let stem = base
        .strip_suffix(".markdown")
        .or_else(|| base.strip_suffix(".md"))
        .unwrap_or(base)
        .replace(['-', '_'], " ");
    docs::normalize_title(&stem)
}

fn rewrite_git_placeholders(
    node: &mut Value,
    asset_urls: &HashMap<String, String>,
    doc_links: &HashMap<String, (u64, String, String)>,
    rejected_tokens: &HashSet<String>,
) {
    let Some(obj) = node.as_object_mut() else {
        return;
    };
    let node_type = obj.get("type").and_then(Value::as_str).unwrap_or("").to_owned();

    if node_type == "image"
        && let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
        && let Some(src) = attrs.get("src").and_then(Value::as_str).map(str::to_owned)
    {
        if let Some(new_url) = asset_urls.get(&src) {
            attrs.insert("src".to_owned(), Value::String(new_url.clone()));
        } else if rejected_tokens.contains(&src) {
            let alt_text = attrs
                .get("alt")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_owned();
            if alt_text.is_empty() {
                attrs.insert("src".to_owned(), Value::String(String::new()));
            } else {
                obj.clear();
                obj.insert("type".to_owned(), Value::String("text".to_owned()));
                obj.insert("text".to_owned(), Value::String(alt_text));
                return;
            }
        }
    }

    if let Some(Value::Array(children)) = obj.get_mut("content") {
        let mut new_children = Vec::with_capacity(children.len());
        for mut child in std::mem::take(children) {
            let mut strip_marks = false;
            if child.get("type").and_then(Value::as_str) == Some("text")
                && let Some(marks) = child.get("marks").and_then(Value::as_array)
            {
                for mark in marks {
                    if mark.get("type").and_then(Value::as_str) == Some("link")
                        && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str)
                        && rejected_tokens.contains(href)
                    {
                        strip_marks = true;
                        break;
                    }
                }
            }

            if let Some(marks) = child.get_mut("marks").and_then(Value::as_array_mut) {
                if strip_marks {
                    marks.retain(|m| {
                        !(m.get("type").and_then(Value::as_str) == Some("link")
                            && m.pointer("/attrs/href")
                                .and_then(Value::as_str)
                                .is_some_and(|h| rejected_tokens.contains(h)))
                    });
                } else {
                    for mark in marks.iter_mut() {
                        if mark.get("type").and_then(Value::as_str) == Some("link")
                            && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str).map(str::to_owned)
                        {
                            if let Some((_, _, target_url)) = doc_links.get(&href) {
                                mark["attrs"]["href"] = Value::String(target_url.clone());
                            } else if let Some(asset_url) = asset_urls.get(&href) {
                                mark["attrs"]["href"] = Value::String(asset_url.clone());
                            }
                        }
                    }
                }
            }

            rewrite_git_placeholders(&mut child, asset_urls, doc_links, rejected_tokens);
            new_children.push(child);
        }
        obj.insert("content".to_owned(), Value::Array(new_children));
    }
}

#[allow(clippy::too_many_arguments)]
async fn record_audit(
    request: Option<&Request>,
    organization_id: u64,
    actor_id: u64,
    action: &str,
    target_type: Option<&str>,
    target_id: Option<u64>,
    summary: String,
    diff: Value,
) -> laravel::Result<()> {
    match request {
        Some(req) => {
            AuditLogger::record_from_request(
                req,
                organization_id,
                actor_id,
                "docs",
                action,
                target_type,
                target_id,
                summary,
                diff,
            )
            .await?;
        }
        None => {
            AuditLogger::record(
                organization_id,
                Some(actor_id),
                "docs",
                action,
                target_type,
                target_id,
                summary,
                diff,
                None,
            )
            .await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_md_parses_nested_hierarchy_and_rejects_traversal() {
        let md = r#"
# Table of contents

- [Home](README.md)
- [Guide](guide/intro.md)
  - [Install](guide/install.md)
  - [Escape](../../secret.md)
  - [Encoded Escape](%2e%2e/secret.md)
  - [Root Escape](/etc/passwd)
  - [Query Stripped](guide/config.md?raw=1#top)
"#;
        let (entries, warnings) = parse_summary_md(md);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].rel_path, "README.md");
        assert_eq!(entries[0].parent_rel_path, None);
        assert_eq!(entries[1].rel_path, "guide/intro.md");
        assert_eq!(entries[2].rel_path, "guide/install.md");
        assert_eq!(entries[2].parent_rel_path.as_deref(), Some("guide/intro.md"));
        assert_eq!(entries[3].rel_path, "guide/config.md");
        assert_eq!(entries[3].parent_rel_path.as_deref(), Some("guide/intro.md"));

        assert_eq!(warnings.len(), 3);
        assert!(warnings.iter().all(|w| w.code == "path_traversal_rejected"));
    }

    #[test]
    fn tree_path_validator_blocks_encoded_traversal_backslashes_and_drives() {
        assert!(validate_repo_tree_path("docs/intro.md").is_ok());
        assert!(validate_repo_tree_path("docs/../../etc/passwd").is_err());
        assert!(validate_repo_tree_path("docs/%2e%2e/secret.md").is_err());
        assert!(validate_repo_tree_path("docs/%252e%252e/secret.md").is_err());
        assert!(validate_repo_tree_path("/etc/passwd").is_err());
        assert!(validate_repo_tree_path("docs\\evil.md").is_err());
        assert!(validate_repo_tree_path("C:/secret.md").is_err());
    }

    #[test]
    fn maps_github_ghes_and_gitlab_urls_correctly() {
        let gh = parse_repo_target(GitSyncProvider::Github, "https://github.com/acme/handbook.git").unwrap();
        assert_eq!(gh.api_base_url, "https://api.github.com");
        assert_eq!(gh.owner_and_repo, "acme/handbook");

        let ghes = parse_repo_target(GitSyncProvider::Github, "https://git.corp.internal/platform/docs").unwrap();
        assert_eq!(ghes.api_base_url, "https://git.corp.internal/api/v3");
        assert_eq!(ghes.owner_and_repo, "platform/docs");

        let gl = parse_repo_target(GitSyncProvider::Gitlab, "https://gitlab.example.com/eng/core/docs-repo").unwrap();
        assert_eq!(gl.api_base_url, "https://gitlab.example.com/api/v4");
        assert_eq!(gl.owner_and_repo, "eng/core/docs-repo");
        assert_eq!(gl.encoded_project_path, "eng%2Fcore%2Fdocs-repo");

        assert!(parse_repo_target(GitSyncProvider::Github, "https://user:pass@github.com/a/b").is_err());
    }

    #[test]
    fn detects_anti_loop_sync_commit_markers() {
        assert!(is_compasify_sync_commit("docs(ENG): sync 4 page(s) [compasify-sync]"));
        assert!(is_compasify_sync_commit("Update\n\nCompasify-Sync: space:12"));
        assert!(!is_compasify_sync_commit("docs: fix typo in README"));
    }

    #[test]
    fn normalizes_docs_root_safely() {
        assert_eq!(normalize_docs_root("").unwrap(), "docs");
        assert_eq!(normalize_docs_root("/docs/handbook/").unwrap(), "docs/handbook");
        assert!(normalize_docs_root("../secrets").is_err());
        assert!(normalize_docs_root("%2e%2e/secrets").is_err());
        assert!(normalize_docs_root("C:\\docs").is_err());
    }

    #[test]
    fn tree_manifest_hash_is_deterministic_and_order_independent() {
        let a = vec![
            ("SUMMARY.md".to_owned(), "# Summary\n".to_owned()),
            (".compasify-docs.yaml".to_owned(), "space_key: ENG\n".to_owned()),
            ("intro.md".to_owned(), "Hello".to_owned()),
        ];
        let b = vec![
            ("intro.md".to_owned(), "Hello".to_owned()),
            ("SUMMARY.md".to_owned(), "# Summary\n".to_owned()),
            (".compasify-docs.yaml".to_owned(), "space_key: ENG\n".to_owned()),
        ];
        let c = vec![
            ("intro.md".to_owned(), "Hello!".to_owned()),
            ("SUMMARY.md".to_owned(), "# Summary\n".to_owned()),
            (".compasify-docs.yaml".to_owned(), "space_key: ENG\n".to_owned()),
        ];
        assert_eq!(compute_tree_manifest_hash(&a), compute_tree_manifest_hash(&b));
        assert_ne!(compute_tree_manifest_hash(&a), compute_tree_manifest_hash(&c));
    }
}
