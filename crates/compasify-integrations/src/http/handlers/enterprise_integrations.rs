use std::collections::{BTreeMap, HashMap};

use integration_gitlab::{GitLabClient, GitLabResource, parse_gitlab_resource_url};
use integration_sdk::{
    PluginContext, SecretMap, SelfHostedTlsConfig, SsrfPolicy, constant_time_eq, generate_random_urlsafe_token,
};
use laravel::db::Json as DbJson;
use laravel::http::{Created, UploadedFile};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage::FileResponse;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::bridges::confluence_import;
use crate::bridges::confluence_report::{ImportOptions, ImportReport, UpdateMode};
use crate::bridges::docs_confluence::resolve_import_target;
use crate::config::services::{confluence_env_defaults, gitlab_env_defaults};
use crate::models::{
    AlertIncident, ChatConnection, ChatProjectChannel, ChatUserLink, CiAlertReceiver, ConfluenceImportBatch,
    ConfluenceInstance, ConfluenceSpaceMapping, DevDeployment, DevLinkKind, DevPipeline, GitLabInstance,
    GitLabRepoMapping, ImportedDocDraft, Issue, IssueConfluenceLink, IssueDevLink, IssuePolicy, MailIngestConfig,
    OrganizationMember, OrganizationPolicy, Project, ProjectPolicy, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::enterprise_integrations::{
    ChatOpsService, ConfluenceService, GitLabService, MailIngestService, SmartLinkService, alert_incident_to_dto,
    chat_connection_to_dto, chat_project_channel_to_dto, chat_user_link_to_dto, ci_alert_receiver_to_dto,
    confluence_instance_to_dto, confluence_space_mapping_to_dto, decrypt_enterprise_secret, encrypt_enterprise_secret,
    gitlab_instance_to_dto, gitlab_repo_mapping_to_dto, mail_ingest_config_to_dto, verified_ci_association,
};
use crate::services::gitlab_merge_requests;
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

fn friendly_confluence_space_error(space_key: &str, instance_name: &str, err: &laravel::Error) -> String {
    let raw = err.to_string();
    let lower = raw.to_ascii_lowercase();
    if lower.contains("not found") || lower.contains("http 404") {
        return format!("Confluence space '{space_key}' was not found or is not accessible on '{instance_name}'.");
    }
    if lower.contains("authentication failed") || lower.contains("http 401") || lower.contains("http 403") {
        return format!(
            "Confluence authentication failed or access was denied for space '{space_key}' on '{instance_name}'."
        );
    }
    raw
}

fn wants_pure_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}

fn app_base_url() -> String {
    laravel::config().app.url.trim_end_matches('/').to_owned()
}

fn normalize_allowlist(raw: Vec<String>) -> Vec<String> {
    raw.into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

fn validate_http_url_with_allowlist(raw_url: &str, allowlist: &[String], field: &str) -> laravel::Result<()> {
    let policy = SsrfPolicy::new(allowlist.to_vec());
    if let Err(err) = policy.validate_http_url(raw_url) {
        let msg = err.to_string();
        match field {
            "base_url" => invalid!(base_url => msg),
            "api_base_url" => invalid!(api_base_url => msg),
            "webhook_url" => invalid!(webhook_url => msg),
            _ => invalid!(url => msg),
        }
    }
    Ok(())
}

fn opt_trimmed(val: Option<&str>) -> Option<String> {
    val.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn validate_safe_http_scheme_url(raw_url: &str, field: &str) -> laravel::Result<()> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        let msg = "URL must be a valid http:// or https:// URL without control characters.".to_owned();
        match field {
            "page_url" => invalid!(page_url => msg),
            "web_url" => invalid!(web_url => msg),
            _ => invalid!(url => msg),
        }
    }
    let Ok(parsed) = url::Url::parse(trimmed) else {
        let msg = "URL must be a valid http:// or https:// URL.".to_owned();
        match field {
            "page_url" => invalid!(page_url => msg),
            "web_url" => invalid!(web_url => msg),
            _ => invalid!(url => msg),
        }
    };
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        let msg = "URL must use the http:// or https:// scheme with a valid host.".to_owned();
        match field {
            "page_url" => invalid!(page_url => msg),
            "web_url" => invalid!(web_url => msg),
            _ => invalid!(url => msg),
        }
    }
    Ok(())
}

// ============================================================================
// Admin Hub — Confluence Instances
// ============================================================================

#[laravel::input]
#[validate(authenticated)]
pub struct StoreConfluenceInstanceInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub base_url: Option<String>,
    pub auth_mode: Option<String>,
    pub username: Option<String>,
    pub token: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: Option<bool>,
    #[serde(default)]
    pub ssrf_allowlist: Vec<String>,
    pub is_active: Option<bool>,
    pub use_env_defaults: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateConfluenceInstanceInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub base_url: Sometimes<String>,
    pub auth_mode: Sometimes<String>,
    pub username: Sometimes<Option<String>>,
    pub token: Sometimes<Option<String>>,
    pub custom_ca_pem: Sometimes<Option<String>>,
    pub allow_insecure_tls: Sometimes<bool>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
    pub is_active: Sometimes<bool>,
    pub use_env_defaults: Option<bool>,
}

pub async fn store_confluence_instance(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreConfluenceInstanceInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let env = confluence_env_defaults();
    let use_env = form.use_env_defaults == Some(true);

    let base_url = opt_trimmed(form.base_url.as_deref())
        .or_else(|| if use_env { env.url.clone() } else { None })
        .map(|s| s.trim_end_matches('/').to_owned())
        .unwrap_or_default();
    if base_url.is_empty() {
        invalid!(base_url => "Confluence base_url is required.");
    }

    let mut allowlist = normalize_allowlist(form.ssrf_allowlist);
    if allowlist.is_empty() && use_env {
        allowlist = env.ssrf_allowlist.clone();
    }
    validate_http_url_with_allowlist(&base_url, &allowlist, "base_url")?;

    let username = opt_trimmed(form.username.as_deref()).or_else(|| if use_env { env.username.clone() } else { None });
    let auth_mode = opt_trimmed(form.auth_mode.as_deref()).unwrap_or_else(|| {
        if username.is_some() {
            "basic".to_owned()
        } else {
            "pat".to_owned()
        }
    });
    let raw_token = opt_trimmed(form.token.as_deref())
        .or_else(|| if use_env { env.token.clone() } else { None })
        .unwrap_or_default();
    let token_ciphertext = encrypt_enterprise_secret(org.id, "confluence_token", &raw_token)?;
    let custom_ca_pem =
        opt_trimmed(form.custom_ca_pem.as_deref()).or_else(|| if use_env { env.custom_ca_pem.clone() } else { None });
    let allow_insecure_tls = form.allow_insecure_tls.unwrap_or(use_env && env.allow_insecure_tls);

    let inst = create!(ConfluenceInstance {
        organization_id: org.id,
        name: form.name.trim(),
        base_url: &base_url,
        auth_mode: &auth_mode,
        username: username.as_deref(),
        token_ciphertext: token_ciphertext.as_deref(),
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls,
        ssrf_allowlist: DbJson(allowlist),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    AuditLogger::record(
        org.id,
        Some(user.id),
        "integrations",
        "confluence_instance.created",
        Some("confluence_instance"),
        Some(inst.id),
        format!("Created Confluence instance '{}'", inst.name),
        json!({ "name": inst.name, "base_url": inst.base_url }),
        None,
    )
    .await?;

    let dto = confluence_instance_to_dto(&inst);
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("Confluence instance '{}' saved.", inst.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update_confluence_instance(
    Authenticated(mut user): Authenticated<User>,
    mut instance: ConfluenceInstance,
    input: ValidRequest<UpdateConfluenceInstanceInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    let env = confluence_env_defaults();
    let use_env = form.use_env_defaults == Some(true);

    let next_allowlist = match form.ssrf_allowlist {
        Sometimes::Present(list) => normalize_allowlist(list),
        _ => instance.ssrf_allowlist.0.clone(),
    };
    let next_base_url = match form.base_url {
        Sometimes::Present(u) => u.trim().trim_end_matches('/').to_owned(),
        _ => instance.base_url.clone(),
    };
    validate_http_url_with_allowlist(&next_base_url, &next_allowlist, "base_url")?;

    let name = match form.name {
        Sometimes::Present(n) => n.trim().to_owned(),
        _ => instance.name.clone(),
    };
    let auth_mode = match form.auth_mode {
        Sometimes::Present(m) => m.trim().to_owned(),
        _ => instance.auth_mode.clone(),
    };
    let username = match form.username {
        Sometimes::Present(u) => opt_trimmed(u.as_deref()),
        _ => {
            if instance.username.is_none() && use_env {
                env.username.clone()
            } else {
                instance.username.clone()
            }
        }
    };
    let token_ciphertext = match form.token {
        Sometimes::Present(Some(t)) if !t.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "confluence_token", &t)?
        }
        Sometimes::Present(None) => None,
        _ => {
            if use_env && let Some(ref et) = env.token {
                encrypt_enterprise_secret(org.id, "confluence_token", et)?
            } else {
                instance.token_ciphertext.clone()
            }
        }
    };
    let custom_ca_pem = match form.custom_ca_pem {
        Sometimes::Present(c) => opt_trimmed(c.as_deref()),
        _ => instance.custom_ca_pem.clone(),
    };
    let allow_insecure_tls = match form.allow_insecure_tls {
        Sometimes::Present(b) => b,
        _ => instance.allow_insecure_tls,
    };
    let is_active = match form.is_active {
        Sometimes::Present(b) => b,
        _ => instance.is_active,
    };

    update!(instance {
        name: &name,
        base_url: &next_base_url,
        auth_mode: &auth_mode,
        username: username.as_deref(),
        token_ciphertext: token_ciphertext.as_deref(),
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls,
        ssrf_allowlist: DbJson(next_allowlist),
        is_active,
    })
    .await?;

    let dto = confluence_instance_to_dto(&instance);
    if wants_pure_json(&request) {
        return Ok(Json(dto).into_response());
    }
    inertia::flash("toast", format!("Confluence instance '{}' updated.", instance.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_confluence_instance(
    Authenticated(mut user): Authenticated<User>,
    instance: ConfluenceInstance,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let name = instance.name.clone();
    instance.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", format!("Confluence instance '{}' removed.", name))?;
    Ok(Redirect::back().into_response())
}

pub async fn test_confluence_instance(
    Authenticated(mut user): Authenticated<User>,
    mut instance: ConfluenceInstance,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let report = ConfluenceService::test_connection(&mut instance).await?;
    let spaces = if report.reachable && report.authenticated {
        ConfluenceService::list_spaces(&instance).await.ok()
    } else {
        None
    };
    Ok(Json(json!({
        "reachable": report.reachable,
        "authenticated": report.authenticated,
        "server_title": report.server_title,
        "space_count": report.space_count,
        "latency_ms": report.latency_ms,
        "message": report.message,
        "spaces": spaces,
    }))
    .into_response())
}

pub async fn list_confluence_spaces(
    Authenticated(mut user): Authenticated<User>,
    instance: ConfluenceInstance,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let spaces = ConfluenceService::list_spaces(&instance).await?;
    Ok(Json(json!({ "spaces": spaces })).into_response())
}

// ============================================================================
// Admin Hub — GitLab Instances
// ============================================================================

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGitLabInstanceInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub base_url: Option<String>,
    pub auth_mode: Option<String>,
    pub token: Option<String>,
    pub webhook_secret: Option<String>,
    pub oauth_client_id: Option<String>,
    pub oauth_client_secret: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: Option<bool>,
    #[serde(default)]
    pub ssrf_allowlist: Vec<String>,
    pub is_active: Option<bool>,
    pub use_env_defaults: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGitLabInstanceInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub base_url: Sometimes<String>,
    pub auth_mode: Sometimes<String>,
    pub token: Sometimes<Option<String>>,
    pub webhook_secret: Sometimes<Option<String>>,
    pub oauth_client_id: Sometimes<Option<String>>,
    pub oauth_client_secret: Sometimes<Option<String>>,
    pub custom_ca_pem: Sometimes<Option<String>>,
    pub allow_insecure_tls: Sometimes<bool>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
    pub is_active: Sometimes<bool>,
    pub use_env_defaults: Option<bool>,
}

#[laravel::input]
pub struct GitLabUserLinkInput {
    pub member_email: String,
    pub gitlab_username: Option<String>,
    pub commit_email: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGitLabUserLinksInput {
    #[serde(default)]
    pub links: Vec<GitLabUserLinkInput>,
}

async fn gitlab_user_links_payload(instance: &GitLabInstance) -> laravel::Result<Value> {
    let instance_id = instance.id as i64;
    let rows = laravel::db::query!(
        "SELECT member_user.email AS member_email, member_user.name AS member_name,
                link.gitlab_username, link.commit_email
         FROM gitlab_user_links link JOIN users member_user ON member_user.id = link.user_id
         WHERE link.gitlab_instance_id = {instance_id}
         ORDER BY member_user.name, link.id"
    )
    .select()
    .await?;
    let links = rows
        .iter()
        .map(|row| {
            Ok(json!({
                "member_email": row.try_get::<String>("member_email")?,
                "member_name": row.try_get::<String>("member_name")?,
                "gitlab_username": row.try_get::<Option<String>>("gitlab_username")?,
                "commit_email": row.try_get::<Option<String>>("commit_email")?,
            }))
        })
        .collect::<laravel::Result<Vec<Value>>>()?;
    Ok(json!({ "links": links }))
}

pub async fn list_gitlab_user_links(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
) -> laravel::Result<Response> {
    let instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    Ok(Json(gitlab_user_links_payload(&instance).await?).into_response())
}

pub async fn update_gitlab_user_links(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
    input: ValidRequest<UpdateGitLabUserLinksInput>,
) -> laravel::Result<Response> {
    let instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, _request) = input.into_parts();
    let mut links = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for link in form.links {
        let username = opt_trimmed(link.gitlab_username.as_deref()).map(|name| name.trim_start_matches('@').to_owned());
        let commit_email = opt_trimmed(link.commit_email.as_deref());
        let member_email = link.member_email.trim().to_ascii_lowercase();
        if username.is_none() && commit_email.is_none() {
            invalid!(links => format!("Enter a GitLab username or commit email for {member_email}."));
        }
        for (kind, identity) in [("username", &username), ("email", &commit_email)] {
            if let Some(identity) = identity
                && !seen.insert((kind, identity.to_lowercase()))
            {
                invalid!(links => format!("{identity} is linked more than once."));
            }
        }
        let member = User::first_where(User::email.eq(&member_email)).await?;
        let is_member = match &member {
            Some(member) => {
                OrganizationMember::query()
                    .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(member.id))
                    .exists()
                    .await?
            }
            None => false,
        };
        let Some(member) = member.filter(|_| is_member) else {
            invalid!(links => format!("{member_email} is not a member of this organization."));
        };
        links.push((member.id as i64, username, commit_email));
    }

    let org_id = org.id as i64;
    let instance_id = instance.id as i64;
    laravel::db::transaction(async |tx| {
        laravel::db::query!(
            tx,
            "DELETE FROM gitlab_user_links WHERE gitlab_instance_id = {instance_id}"
        )
        .delete()
        .await?;
        for (member_id, username, commit_email) in &links {
            laravel::db::query!(
                tx,
                "INSERT INTO gitlab_user_links
                    (organization_id, gitlab_instance_id, user_id, gitlab_username, commit_email)
                 VALUES ({org_id}, {instance_id}, {member_id}, {username}, {commit_email})"
            )
            .insert()
            .await?;
        }
        Ok(())
    })
    .await?;
    AuditLogger::record(
        org.id,
        Some(user.id),
        "integrations",
        "gitlab_instance.user_links_updated",
        Some("gitlab_instance"),
        Some(instance.id),
        format!("Updated GitLab member links for '{}'", instance.name),
        json!({ "count": links.len() }),
        None,
    )
    .await?;
    Ok(Json(gitlab_user_links_payload(&instance).await?).into_response())
}

#[laravel::query]
pub struct GitLabListQuery {
    pub group_id: Option<String>,
    pub search: Option<String>,
}

#[laravel::query]
pub struct GitLabOAuthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub async fn store_gitlab_instance(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreGitLabInstanceInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let env = gitlab_env_defaults();
    let use_env = form.use_env_defaults == Some(true);

    let base_url = opt_trimmed(form.base_url.as_deref())
        .or_else(|| if use_env { env.base_url.clone() } else { None })
        .map(|s| s.trim_end_matches('/').to_owned())
        .unwrap_or_default();
    if base_url.is_empty() {
        invalid!(base_url => "GitLab base_url is required.");
    }

    let mut allowlist = normalize_allowlist(form.ssrf_allowlist);
    if allowlist.is_empty() && use_env {
        allowlist = env.ssrf_allowlist.clone();
    }
    validate_http_url_with_allowlist(&base_url, &allowlist, "base_url")?;

    let auth_mode = opt_trimmed(form.auth_mode.as_deref()).unwrap_or_else(|| "pat".to_owned());
    let raw_token = opt_trimmed(form.token.as_deref())
        .or_else(|| if use_env { env.token.clone() } else { None })
        .unwrap_or_default();
    let token_ciphertext = encrypt_enterprise_secret(org.id, "gitlab_token", &raw_token)?;
    let raw_wh_secret = opt_trimmed(form.webhook_secret.as_deref())
        .or_else(|| if use_env { env.webhook_secret.clone() } else { None })
        .unwrap_or_else(|| generate_random_urlsafe_token(24));
    let webhook_secret_ciphertext = encrypt_enterprise_secret(org.id, "gitlab_webhook_secret", &raw_wh_secret)?;
    let oauth_client_id = opt_trimmed(form.oauth_client_id.as_deref());
    let raw_oauth_secret = opt_trimmed(form.oauth_client_secret.as_deref()).unwrap_or_default();
    let oauth_client_secret_ciphertext =
        encrypt_enterprise_secret(org.id, "gitlab_oauth_client_secret", &raw_oauth_secret)?;
    let custom_ca_pem =
        opt_trimmed(form.custom_ca_pem.as_deref()).or_else(|| if use_env { env.custom_ca_pem.clone() } else { None });
    let allow_insecure_tls = form.allow_insecure_tls.unwrap_or(use_env && env.allow_insecure_tls);

    let inst = create!(GitLabInstance {
        organization_id: org.id,
        name: form.name.trim(),
        base_url: &base_url,
        auth_mode: &auth_mode,
        token_ciphertext: token_ciphertext.as_deref(),
        webhook_secret_ciphertext: webhook_secret_ciphertext.as_deref(),
        oauth_client_id: oauth_client_id.as_deref(),
        oauth_client_secret_ciphertext: oauth_client_secret_ciphertext.as_deref(),
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls,
        ssrf_allowlist: DbJson(allowlist),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    AuditLogger::record(
        org.id,
        Some(user.id),
        "integrations",
        "gitlab_instance.created",
        Some("gitlab_instance"),
        Some(inst.id),
        format!("Created GitLab instance '{}'", inst.name),
        json!({ "name": inst.name, "base_url": inst.base_url }),
        None,
    )
    .await?;

    let dto = gitlab_instance_to_dto(&inst);
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("GitLab instance '{}' saved.", inst.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update_gitlab_instance(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
    input: ValidRequest<UpdateGitLabInstanceInput>,
) -> laravel::Result<Response> {
    let mut instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();
    let env = gitlab_env_defaults();
    let use_env = form.use_env_defaults == Some(true);

    let next_allowlist = match form.ssrf_allowlist {
        Sometimes::Present(list) => normalize_allowlist(list),
        _ => instance.ssrf_allowlist.0.clone(),
    };
    let next_base_url = match form.base_url {
        Sometimes::Present(u) => u.trim().trim_end_matches('/').to_owned(),
        _ => instance.base_url.clone(),
    };
    validate_http_url_with_allowlist(&next_base_url, &next_allowlist, "base_url")?;

    let name = match form.name {
        Sometimes::Present(n) => n.trim().to_owned(),
        _ => instance.name.clone(),
    };
    let auth_mode = match form.auth_mode {
        Sometimes::Present(m) => m.trim().to_owned(),
        _ => instance.auth_mode.clone(),
    };
    let token_ciphertext = match form.token {
        Sometimes::Present(Some(t)) if !t.trim().is_empty() => encrypt_enterprise_secret(org.id, "gitlab_token", &t)?,
        Sometimes::Present(None) => None,
        _ => {
            if use_env && let Some(ref t) = env.token {
                encrypt_enterprise_secret(org.id, "gitlab_token", t)?
            } else {
                instance.token_ciphertext.clone()
            }
        }
    };
    let webhook_secret_ciphertext = match form.webhook_secret {
        Sometimes::Present(Some(s)) if !s.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "gitlab_webhook_secret", &s)?
        }
        Sometimes::Present(None) => None,
        _ => {
            if use_env && let Some(ref s) = env.webhook_secret {
                encrypt_enterprise_secret(org.id, "gitlab_webhook_secret", s)?
            } else {
                instance.webhook_secret_ciphertext.clone()
            }
        }
    };
    let oauth_client_id = match form.oauth_client_id {
        Sometimes::Present(cid) => opt_trimmed(cid.as_deref()),
        _ => instance.oauth_client_id.clone(),
    };
    let oauth_client_secret_ciphertext = match form.oauth_client_secret {
        Sometimes::Present(Some(s)) if !s.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "gitlab_oauth_client_secret", &s)?
        }
        Sometimes::Present(None) => None,
        _ => instance.oauth_client_secret_ciphertext.clone(),
    };
    let custom_ca_pem = match form.custom_ca_pem {
        Sometimes::Present(c) => opt_trimmed(c.as_deref()),
        _ => instance.custom_ca_pem.clone(),
    };
    let allow_insecure_tls = match form.allow_insecure_tls {
        Sometimes::Present(b) => b,
        _ => instance.allow_insecure_tls,
    };
    let is_active = match form.is_active {
        Sometimes::Present(b) => b,
        _ => instance.is_active,
    };

    update!(instance {
        name: &name,
        base_url: &next_base_url,
        auth_mode: &auth_mode,
        token_ciphertext: token_ciphertext.as_deref(),
        webhook_secret_ciphertext: webhook_secret_ciphertext.as_deref(),
        oauth_client_id: oauth_client_id.as_deref(),
        oauth_client_secret_ciphertext: oauth_client_secret_ciphertext.as_deref(),
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls,
        ssrf_allowlist: DbJson(next_allowlist),
        is_active,
    })
    .await?;

    let dto = gitlab_instance_to_dto(&instance);
    if wants_pure_json(&request) {
        return Ok(Json(dto).into_response());
    }
    inertia::flash("toast", format!("GitLab instance '{}' updated.", instance.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_gitlab_instance(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
    request: Request,
) -> laravel::Result<Response> {
    let instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let name = instance.name.clone();
    instance.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", format!("GitLab instance '{}' removed.", name))?;
    Ok(Redirect::back().into_response())
}

pub async fn test_gitlab_instance(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
) -> laravel::Result<Response> {
    let mut instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let report = GitLabService::test_connection(&mut instance).await?;
    Ok(Json(json!({
        "reachable": report.reachable,
        "authenticated": report.authenticated,
        "username": report.username,
        "version": report.version,
        "latency_ms": report.latency_ms,
        "message": report.message,
    }))
    .into_response())
}

pub async fn list_gitlab_groups(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
    Query(query): Query<GitLabListQuery>,
) -> laravel::Result<Response> {
    let mut instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let groups = GitLabService::list_groups(&mut instance, query.search.as_deref()).await?;
    Ok(Json(json!({ "groups": groups })).into_response())
}

pub async fn list_gitlab_projects(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
    Query(query): Query<GitLabListQuery>,
) -> laravel::Result<Response> {
    let mut instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let projects =
        GitLabService::list_projects(&mut instance, query.group_id.as_deref(), query.search.as_deref()).await?;
    Ok(Json(json!({ "projects": projects })).into_response())
}

pub async fn gitlab_oauth_authorize(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
    session: Session,
) -> laravel::Result<Response> {
    let instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let Some(client_id) = instance.oauth_client_id.as_deref().filter(|s| !s.trim().is_empty()) else {
        invalid!(oauth_client_id => "GitLab oauth_client_id is not configured on this instance.");
    };
    let state = generate_random_urlsafe_token(24);
    session.put(&format!("gitlab_oauth.{}", instance.id), state.clone());
    let redirect_uri = format!(
        "{}/admin/gitlab-instances/{}/oauth/callback",
        app_base_url(),
        instance.id
    );
    let mut url = url::Url::parse(&format!("{}/oauth/authorize", instance.base_url.trim_end_matches('/')))
        .map_err(|err| laravel::Error::msg(format!("invalid GitLab base_url: {err}")))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("state", &state)
        .append_pair("scope", "api");

    Ok(Redirect::to(url.to_string()).into_response())
}

pub async fn gitlab_oauth_callback(
    Authenticated(mut user): Authenticated<User>,
    Params(instance_id): Params<u64>,
    Query(query): Query<GitLabOAuthCallbackQuery>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let mut instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if instance.organization_id != org.id {
        return Err(laravel::abort(404));
    }

    if let Some(err_code) = query.error.as_deref() {
        let msg = query
            .error_description
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(err_code);
        return Err(laravel::Error::msg(format!("GitLab OAuth failed: {msg}")));
    }

    let expected_state: String = session.pull(&format!("gitlab_oauth.{}", instance.id)).or_abort(403)?;
    let incoming_state = query.state.as_deref().unwrap_or("");
    laravel::abort_unless(
        !incoming_state.is_empty() && constant_time_eq(expected_state.as_bytes(), incoming_state.as_bytes()),
        403,
    )?;

    let code = query
        .code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_abort(400)?;
    let client_id = instance.oauth_client_id.clone().unwrap_or_default();
    let client_secret = decrypt_enterprise_secret(
        org.id,
        "gitlab_oauth_client_secret",
        instance.oauth_client_secret_ciphertext.as_deref(),
    )?
    .unwrap_or_default();
    let redirect_uri = format!(
        "{}/admin/gitlab-instances/{}/oauth/callback",
        app_base_url(),
        instance.id
    );

    let ctx = PluginContext {
        organization_id: org.id,
        project_id: None,
        config: json!({ "base_url": instance.base_url, "auth_mode": "oauth" }),
        secrets: SecretMap::new(),
        ssrf_policy: SsrfPolicy::new(instance.ssrf_allowlist.0.clone()),
        tls: SelfHostedTlsConfig {
            custom_ca_pem: instance.custom_ca_pem.clone(),
            allow_insecure_tls: instance.allow_insecure_tls,
            timeout_secs: 15,
        },
    };

    let tok = GitLabClient::new()
        .exchange_oauth_code(
            &ctx,
            &instance.base_url,
            &client_id,
            &client_secret,
            code,
            &redirect_uri,
        )
        .await
        .map_err(|err| laravel::Error::msg(err.to_string()))?;

    let access_ct = encrypt_enterprise_secret(org.id, "gitlab_oauth_access_token", &tok.access_token)?;
    let refresh_ct = match tok.refresh_token {
        Some(ref rt) if !rt.trim().is_empty() => encrypt_enterprise_secret(org.id, "gitlab_oauth_refresh_token", rt)?,
        _ => instance.oauth_refresh_token_ciphertext.clone(),
    };
    let expires_at = tok
        .expires_in
        .and_then(|secs| Timestamp::from_second(Timestamp::now().as_second().saturating_add(secs)).ok());

    update!(instance {
        auth_mode: "oauth",
        oauth_access_token_ciphertext: access_ct.as_deref(),
        oauth_refresh_token_ciphertext: refresh_ct.as_deref(),
        oauth_expires_at: expires_at,
    })
    .await?;

    if wants_pure_json(&request) {
        return Ok(Json(json!({
            "connected": true,
            "instance": gitlab_instance_to_dto(&instance),
        }))
        .into_response());
    }
    inertia::flash("toast", format!("Connected GitLab OAuth for '{}'.", instance.name))?;
    Ok(Redirect::to("/admin/integrations?tab=gitlab").into_response())
}

// ============================================================================
// Admin Hub — Chat Connections
// ============================================================================

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChatConnectionInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(32))]
    pub platform: String,
    pub api_base_url: Option<String>,
    pub webhook_url: Option<String>,
    pub bot_token: Option<String>,
    pub signing_secret: Option<String>,
    pub public_key_hex: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: Option<bool>,
    #[serde(default)]
    pub ssrf_allowlist: Vec<String>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateChatConnectionInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(32))]
    pub platform: Sometimes<String>,
    pub api_base_url: Sometimes<Option<String>>,
    pub webhook_url: Sometimes<Option<String>>,
    pub bot_token: Sometimes<Option<String>>,
    pub signing_secret: Sometimes<Option<String>>,
    pub public_key_hex: Sometimes<Option<String>>,
    pub custom_ca_pem: Sometimes<Option<String>>,
    pub allow_insecure_tls: Sometimes<bool>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
    pub is_active: Sometimes<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct TestChatMessageInput {
    #[serde(alias = "channel_id")]
    pub channel: Option<String>,
    pub message: Option<String>,
}

pub async fn store_chat_connection(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreChatConnectionInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let allowlist = normalize_allowlist(form.ssrf_allowlist);
    let api_base_url = opt_trimmed(form.api_base_url.as_deref()).map(|s| s.trim_end_matches('/').to_owned());
    if let Some(ref api_url) = api_base_url {
        validate_http_url_with_allowlist(api_url, &allowlist, "api_base_url")?;
    }
    let webhook_url_raw = opt_trimmed(form.webhook_url.as_deref());
    if let Some(ref wurl) = webhook_url_raw {
        validate_http_url_with_allowlist(wurl, &allowlist, "webhook_url")?;
    }

    let webhook_url_ciphertext = webhook_url_raw
        .map(|u| encrypt_enterprise_secret(org.id, "chat_webhook_url", &u))
        .transpose()?
        .flatten();
    let bot_token_ciphertext = opt_trimmed(form.bot_token.as_deref())
        .map(|t| encrypt_enterprise_secret(org.id, "chat_bot_token", &t))
        .transpose()?
        .flatten();
    let signing_secret_ciphertext = opt_trimmed(form.signing_secret.as_deref())
        .map(|s| encrypt_enterprise_secret(org.id, "chat_signing_secret", &s))
        .transpose()?
        .flatten();
    let public_key_hex = opt_trimmed(form.public_key_hex.as_deref());
    let custom_ca_pem = opt_trimmed(form.custom_ca_pem.as_deref());

    let conn = create!(ChatConnection {
        organization_id: org.id,
        name: form.name.trim(),
        platform: &form.platform.trim().to_ascii_lowercase(),
        api_base_url: api_base_url.as_deref(),
        webhook_url_ciphertext: webhook_url_ciphertext.as_deref(),
        bot_token_ciphertext: bot_token_ciphertext.as_deref(),
        signing_secret_ciphertext: signing_secret_ciphertext.as_deref(),
        public_key_hex: public_key_hex.as_deref(),
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls: form.allow_insecure_tls.unwrap_or(false),
        ssrf_allowlist: DbJson(allowlist),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let dto = chat_connection_to_dto(&conn);
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("Chat connection '{}' saved.", conn.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update_chat_connection(
    Authenticated(mut user): Authenticated<User>,
    mut conn: ChatConnection,
    input: ValidRequest<UpdateChatConnectionInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if conn.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();

    let next_allowlist = match form.ssrf_allowlist {
        Sometimes::Present(list) => normalize_allowlist(list),
        _ => conn.ssrf_allowlist.0.clone(),
    };
    let api_base_url = match form.api_base_url {
        Sometimes::Present(Some(u)) if !u.trim().is_empty() => {
            let trimmed = u.trim().trim_end_matches('/').to_owned();
            validate_http_url_with_allowlist(&trimmed, &next_allowlist, "api_base_url")?;
            Some(trimmed)
        }
        Sometimes::Present(None) | Sometimes::Present(Some(_)) => None,
        _ => conn.api_base_url.clone(),
    };
    let webhook_url_ciphertext = match form.webhook_url {
        Sometimes::Present(Some(u)) if !u.trim().is_empty() => {
            validate_http_url_with_allowlist(u.trim(), &next_allowlist, "webhook_url")?;
            encrypt_enterprise_secret(org.id, "chat_webhook_url", u.trim())?
        }
        Sometimes::Present(None) => None,
        _ => conn.webhook_url_ciphertext.clone(),
    };
    let bot_token_ciphertext = match form.bot_token {
        Sometimes::Present(Some(t)) if !t.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "chat_bot_token", t.trim())?
        }
        Sometimes::Present(None) => None,
        _ => conn.bot_token_ciphertext.clone(),
    };
    let signing_secret_ciphertext = match form.signing_secret {
        Sometimes::Present(Some(s)) if !s.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "chat_signing_secret", s.trim())?
        }
        Sometimes::Present(None) => None,
        _ => conn.signing_secret_ciphertext.clone(),
    };
    let name = match form.name {
        Sometimes::Present(n) => n.trim().to_owned(),
        _ => conn.name.clone(),
    };
    let platform = match form.platform {
        Sometimes::Present(p) => p.trim().to_ascii_lowercase(),
        _ => conn.platform.clone(),
    };
    let public_key_hex = match form.public_key_hex {
        Sometimes::Present(k) => opt_trimmed(k.as_deref()),
        _ => conn.public_key_hex.clone(),
    };
    let custom_ca_pem = match form.custom_ca_pem {
        Sometimes::Present(c) => opt_trimmed(c.as_deref()),
        _ => conn.custom_ca_pem.clone(),
    };
    let allow_insecure_tls = match form.allow_insecure_tls {
        Sometimes::Present(b) => b,
        _ => conn.allow_insecure_tls,
    };
    let is_active = match form.is_active {
        Sometimes::Present(b) => b,
        _ => conn.is_active,
    };

    update!(conn {
        name: &name,
        platform: &platform,
        api_base_url: api_base_url.as_deref(),
        webhook_url_ciphertext: webhook_url_ciphertext.as_deref(),
        bot_token_ciphertext: bot_token_ciphertext.as_deref(),
        signing_secret_ciphertext: signing_secret_ciphertext.as_deref(),
        public_key_hex: public_key_hex.as_deref(),
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls,
        ssrf_allowlist: DbJson(next_allowlist),
        is_active,
    })
    .await?;

    let dto = chat_connection_to_dto(&conn);
    if wants_pure_json(&request) {
        return Ok(Json(dto).into_response());
    }
    inertia::flash("toast", format!("Chat connection '{}' updated.", conn.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_chat_connection(
    Authenticated(mut user): Authenticated<User>,
    conn: ChatConnection,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if conn.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let name = conn.name.clone();
    conn.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", format!("Chat connection '{}' removed.", name))?;
    Ok(Redirect::back().into_response())
}

pub async fn test_chat_connection(
    Authenticated(mut user): Authenticated<User>,
    conn: ChatConnection,
    input: ValidRequest<TestChatMessageInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if conn.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, _) = input.into_parts();
    let channel = opt_trimmed(form.channel.as_deref()).unwrap_or_else(|| "general".to_owned());
    let message =
        opt_trimmed(form.message.as_deref()).unwrap_or_else(|| format!("Test message from Compasify ({})", conn.name));
    match ChatOpsService::send_test_message(&conn, &channel, &message).await {
        Ok(receipt) => Ok(Json(json!({
            "ok": true,
            "status_code": 200,
            "message": format!("Delivered test message to {} ({})", receipt.channel, receipt.message_id),
        }))
        .into_response()),
        Err(err) => Ok(Json(json!({
            "ok": false,
            "status_code": 502,
            "message": err.to_string(),
        }))
        .into_response()),
    }
}

// ============================================================================
// Admin Hub — Mail Ingest Configs
// ============================================================================

#[laravel::input]
#[validate(authenticated)]
pub struct StoreMailIngestInput {
    #[validate(required, max_length(120))]
    pub name: String,
    pub project_id: u64,
    pub ingest_address: Option<String>,
    pub mode: Option<String>,
    pub imap_host: Option<String>,
    pub imap_port: Option<i32>,
    pub imap_tls_mode: Option<String>,
    pub imap_username: Option<String>,
    pub imap_password: Option<String>,
    pub imap_mailbox: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: Option<bool>,
    #[serde(default)]
    pub ssrf_allowlist: Vec<String>,
    pub webhook_token: Option<String>,
    pub webhook_secret: Option<String>,
    pub default_issue_type_id: Option<u64>,
    pub poll_cron: Option<String>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateMailIngestInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    pub project_id: Sometimes<u64>,
    pub ingest_address: Sometimes<String>,
    pub mode: Sometimes<String>,
    pub imap_host: Sometimes<Option<String>>,
    pub imap_port: Sometimes<Option<i32>>,
    pub imap_tls_mode: Sometimes<String>,
    pub imap_username: Sometimes<Option<String>>,
    pub imap_password: Sometimes<Option<String>>,
    pub imap_mailbox: Sometimes<String>,
    pub custom_ca_pem: Sometimes<Option<String>>,
    pub allow_insecure_tls: Sometimes<bool>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
    pub webhook_secret: Sometimes<Option<String>>,
    pub default_issue_type_id: Sometimes<Option<u64>>,
    pub poll_cron: Sometimes<Option<String>>,
    pub is_active: Sometimes<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PollMailIngestInput {
    pub max_messages: Option<usize>,
}

pub async fn store_mail_ingest(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreMailIngestInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let proj = Project::find(form.project_id).await?.or_abort(404)?;
    if proj.organization_id != org.id {
        invalid!(project_id => "Target project does not belong to this organization.");
    }

    let mode = opt_trimmed(form.mode.as_deref()).unwrap_or_else(|| "imap".to_owned());
    let ingest_address = opt_trimmed(form.ingest_address.as_deref())
        .unwrap_or_else(|| format!("support+{}@compasify.local", proj.key.to_ascii_lowercase()));
    let imap_host = opt_trimmed(form.imap_host.as_deref());
    let imap_username = opt_trimmed(form.imap_username.as_deref());
    let imap_password_ciphertext = opt_trimmed(form.imap_password.as_deref())
        .map(|p| encrypt_enterprise_secret(org.id, "mail_imap_password", &p))
        .transpose()?
        .flatten();
    let imap_tls_mode = opt_trimmed(form.imap_tls_mode.as_deref()).unwrap_or_else(|| "imaps".to_owned());
    let imap_mailbox = opt_trimmed(form.imap_mailbox.as_deref()).unwrap_or_else(|| "INBOX".to_owned());
    let custom_ca_pem = opt_trimmed(form.custom_ca_pem.as_deref());
    let allowlist = normalize_allowlist(form.ssrf_allowlist);
    let webhook_token = opt_trimmed(form.webhook_token.as_deref()).unwrap_or_else(|| generate_random_urlsafe_token(24));
    let webhook_secret_ciphertext = opt_trimmed(form.webhook_secret.as_deref())
        .map(|s| encrypt_enterprise_secret(org.id, "mail_webhook_secret", &s))
        .transpose()?
        .flatten();
    let poll_cron = opt_trimmed(form.poll_cron.as_deref()).unwrap_or_else(|| "*/5 * * * *".to_owned());

    let cfg = create!(MailIngestConfig {
        organization_id: org.id,
        project_id: proj.id,
        name: form.name.trim(),
        ingest_address: &ingest_address,
        mode: &mode,
        imap_host: imap_host.as_deref(),
        imap_port: form.imap_port.unwrap_or(993),
        imap_tls_mode: &imap_tls_mode,
        imap_username: imap_username.as_deref(),
        imap_password_ciphertext: imap_password_ciphertext.as_deref(),
        imap_mailbox: &imap_mailbox,
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls: form.allow_insecure_tls.unwrap_or(false),
        ssrf_allowlist: DbJson(allowlist),
        webhook_token: &webhook_token,
        webhook_secret_ciphertext: webhook_secret_ciphertext.as_deref(),
        default_issue_type_id: form.default_issue_type_id,
        poll_cron: &poll_cron,
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let dto = mail_ingest_config_to_dto(&cfg, Some(&proj));
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("Mail ingest config '{}' saved.", cfg.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update_mail_ingest(
    Authenticated(mut user): Authenticated<User>,
    mut cfg: MailIngestConfig,
    input: ValidRequest<UpdateMailIngestInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if cfg.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();

    let project_id = match form.project_id {
        Sometimes::Present(pid) => {
            let proj = Project::find(pid).await?.or_abort(404)?;
            if proj.organization_id != org.id {
                invalid!(project_id => "Target project does not belong to this organization.");
            }
            pid
        }
        _ => cfg.project_id,
    };
    let name = match form.name {
        Sometimes::Present(n) => n.trim().to_owned(),
        _ => cfg.name.clone(),
    };
    let ingest_address = match form.ingest_address {
        Sometimes::Present(a) => a.trim().to_owned(),
        _ => cfg.ingest_address.clone(),
    };
    let mode = match form.mode {
        Sometimes::Present(m) => m.trim().to_owned(),
        _ => cfg.mode.clone(),
    };
    let imap_host = match form.imap_host {
        Sometimes::Present(h) => opt_trimmed(h.as_deref()),
        _ => cfg.imap_host.clone(),
    };
    let imap_port = match form.imap_port {
        Sometimes::Present(Some(p)) => p,
        _ => cfg.imap_port,
    };
    let imap_tls_mode = match form.imap_tls_mode {
        Sometimes::Present(t) => t.trim().to_owned(),
        _ => cfg.imap_tls_mode.clone(),
    };
    let imap_username = match form.imap_username {
        Sometimes::Present(u) => opt_trimmed(u.as_deref()),
        _ => cfg.imap_username.clone(),
    };
    let imap_password_ciphertext = match form.imap_password {
        Sometimes::Present(Some(p)) if !p.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "mail_imap_password", p.trim())?
        }
        Sometimes::Present(None) => None,
        _ => cfg.imap_password_ciphertext.clone(),
    };
    let imap_mailbox = match form.imap_mailbox {
        Sometimes::Present(f) => f.trim().to_owned(),
        _ => cfg.imap_mailbox.clone(),
    };
    let custom_ca_pem = match form.custom_ca_pem {
        Sometimes::Present(c) => opt_trimmed(c.as_deref()),
        _ => cfg.custom_ca_pem.clone(),
    };
    let allow_insecure_tls = match form.allow_insecure_tls {
        Sometimes::Present(b) => b,
        _ => cfg.allow_insecure_tls,
    };
    let ssrf_allowlist = match form.ssrf_allowlist {
        Sometimes::Present(list) => normalize_allowlist(list),
        _ => cfg.ssrf_allowlist.0.clone(),
    };
    let webhook_secret_ciphertext = match form.webhook_secret {
        Sometimes::Present(Some(s)) if !s.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "mail_webhook_secret", s.trim())?
        }
        Sometimes::Present(None) => None,
        _ => cfg.webhook_secret_ciphertext.clone(),
    };
    let default_issue_type_id = match form.default_issue_type_id {
        Sometimes::Present(id) => id,
        _ => cfg.default_issue_type_id,
    };
    let poll_cron = match form.poll_cron {
        Sometimes::Present(Some(pc)) if !pc.trim().is_empty() => pc.trim().to_owned(),
        _ => cfg.poll_cron.clone(),
    };
    let is_active = match form.is_active {
        Sometimes::Present(b) => b,
        _ => cfg.is_active,
    };

    update!(cfg {
        project_id,
        name: &name,
        ingest_address: &ingest_address,
        mode: &mode,
        imap_host: imap_host.as_deref(),
        imap_port,
        imap_tls_mode: &imap_tls_mode,
        imap_username: imap_username.as_deref(),
        imap_password_ciphertext: imap_password_ciphertext.as_deref(),
        imap_mailbox: &imap_mailbox,
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls,
        ssrf_allowlist: DbJson(ssrf_allowlist),
        webhook_secret_ciphertext: webhook_secret_ciphertext.as_deref(),
        default_issue_type_id,
        poll_cron: &poll_cron,
        is_active,
    })
    .await?;

    let proj = Project::find(cfg.project_id).await?;
    let dto = mail_ingest_config_to_dto(&cfg, proj.as_ref());
    if wants_pure_json(&request) {
        return Ok(Json(dto).into_response());
    }
    inertia::flash("toast", format!("Mail ingest config '{}' updated.", cfg.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_mail_ingest(
    Authenticated(mut user): Authenticated<User>,
    cfg: MailIngestConfig,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if cfg.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let name = cfg.name.clone();
    cfg.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", format!("Mail ingest config '{}' removed.", name))?;
    Ok(Redirect::back().into_response())
}

pub async fn test_mail_ingest(
    Authenticated(mut user): Authenticated<User>,
    cfg: MailIngestConfig,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if cfg.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let report = MailIngestService::test_connection(&cfg).await?;
    Ok(Json(json!({
        "reachable": report.reachable,
        "authenticated": report.authenticated,
        "tls_active": report.tls_active,
        "mailbox": report.mailbox,
        "exists_count": report.exists_count,
        "unseen_count": report.unseen_count,
        "latency_ms": report.latency_ms,
        "message": report.message,
    }))
    .into_response())
}

pub async fn poll_mail_ingest(
    Authenticated(mut user): Authenticated<User>,
    mut cfg: MailIngestConfig,
    input: ValidRequest<PollMailIngestInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if cfg.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, _) = input.into_parts();
    let max_messages = form.max_messages.unwrap_or(20).clamp(1, 100);
    let summary = MailIngestService::poll_config(&mut cfg, max_messages).await?;
    Ok(Json(summary).into_response())
}

// ============================================================================
// Admin Hub — CI & Alert Receivers
// ============================================================================

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCiAlertReceiverInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(32))]
    pub kind: String,
    #[validate(required, max_length(32))]
    pub provider: String,
    pub project_id: u64,
    pub endpoint_token: Option<String>,
    pub secret: Option<String>,
    pub default_issue_type_id: Option<u64>,
    pub default_priority_id: Option<u64>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateCiAlertReceiverInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(32))]
    pub kind: Sometimes<String>,
    #[validate(max_length(32))]
    pub provider: Sometimes<String>,
    pub project_id: Sometimes<u64>,
    pub secret: Sometimes<Option<String>>,
    pub default_issue_type_id: Sometimes<Option<u64>>,
    pub default_priority_id: Sometimes<Option<u64>>,
    pub is_active: Sometimes<bool>,
}

pub async fn store_ci_alert_receiver(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreCiAlertReceiverInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let proj = Project::find(form.project_id).await?.or_abort(404)?;
    if proj.organization_id != org.id {
        invalid!(project_id => "Project does not belong to this organization.");
    }

    let endpoint_token =
        opt_trimmed(form.endpoint_token.as_deref()).unwrap_or_else(|| generate_random_urlsafe_token(24));
    let secret_ciphertext = opt_trimmed(form.secret.as_deref())
        .map(|s| encrypt_enterprise_secret(org.id, "ci_alert_secret", &s))
        .transpose()?
        .flatten();

    let rec = create!(CiAlertReceiver {
        organization_id: org.id,
        project_id: proj.id,
        name: form.name.trim(),
        kind: &form.kind.trim().to_ascii_lowercase(),
        provider: &form.provider.trim().to_ascii_lowercase(),
        endpoint_token: &endpoint_token,
        secret_ciphertext: secret_ciphertext.as_deref(),
        default_issue_type_id: form.default_issue_type_id,
        default_priority_id: form.default_priority_id,
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let dto = ci_alert_receiver_to_dto(&rec, Some(&proj));
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("CI/Alert receiver '{}' saved.", rec.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update_ci_alert_receiver(
    Authenticated(mut user): Authenticated<User>,
    mut rec: CiAlertReceiver,
    input: ValidRequest<UpdateCiAlertReceiverInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if rec.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();

    let project_id = match form.project_id {
        Sometimes::Present(pid) => {
            let proj = Project::find(pid).await?.or_abort(404)?;
            if proj.organization_id != org.id {
                invalid!(project_id => "Project does not belong to this organization.");
            }
            pid
        }
        _ => rec.project_id,
    };
    let name = match form.name {
        Sometimes::Present(n) => n.trim().to_owned(),
        _ => rec.name.clone(),
    };
    let kind = match form.kind {
        Sometimes::Present(k) => k.trim().to_ascii_lowercase(),
        _ => rec.kind.clone(),
    };
    let provider = match form.provider {
        Sometimes::Present(p) => p.trim().to_ascii_lowercase(),
        _ => rec.provider.clone(),
    };
    let secret_ciphertext = match form.secret {
        Sometimes::Present(Some(s)) if !s.trim().is_empty() => {
            encrypt_enterprise_secret(org.id, "ci_alert_secret", s.trim())?
        }
        Sometimes::Present(None) => None,
        _ => rec.secret_ciphertext.clone(),
    };
    let default_issue_type_id = match form.default_issue_type_id {
        Sometimes::Present(id) => id,
        _ => rec.default_issue_type_id,
    };
    let default_priority_id = match form.default_priority_id {
        Sometimes::Present(id) => id,
        _ => rec.default_priority_id,
    };
    let is_active = match form.is_active {
        Sometimes::Present(b) => b,
        _ => rec.is_active,
    };

    update!(rec {
        name: &name,
        kind: &kind,
        provider: &provider,
        project_id,
        secret_ciphertext: secret_ciphertext.as_deref(),
        default_issue_type_id,
        default_priority_id,
        is_active,
    })
    .await?;

    let proj = Project::find(rec.project_id).await?;
    let dto = ci_alert_receiver_to_dto(&rec, proj.as_ref());
    if wants_pure_json(&request) {
        return Ok(Json(dto).into_response());
    }
    inertia::flash("toast", format!("CI/Alert receiver '{}' updated.", rec.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_ci_alert_receiver(
    Authenticated(mut user): Authenticated<User>,
    rec: CiAlertReceiver,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    if rec.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    let name = rec.name.clone();
    rec.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", format!("CI/Alert receiver '{}' removed.", name))?;
    Ok(Redirect::back().into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectCiAlertReceiverInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(32))]
    pub kind: String,
    #[validate(required, max_length(32))]
    pub provider: String,
    pub project_id: Option<u64>,
    pub endpoint_token: Option<String>,
    pub secret: Option<String>,
    pub default_issue_type_id: Option<u64>,
    pub default_priority_id: Option<u64>,
    pub is_active: Option<bool>,
}

pub async fn store_project_ci_alert_receiver(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreProjectCiAlertReceiverInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    if let Some(pid) = form.project_id
        && pid != project.id
    {
        invalid!(project_id => "Project ID does not match route project.");
    }

    let endpoint_token =
        opt_trimmed(form.endpoint_token.as_deref()).unwrap_or_else(|| generate_random_urlsafe_token(24));
    let secret_ciphertext = opt_trimmed(form.secret.as_deref())
        .map(|s| encrypt_enterprise_secret(project.organization_id, "ci_alert_secret", &s))
        .transpose()?
        .flatten();

    let rec = create!(CiAlertReceiver {
        organization_id: project.organization_id,
        project_id: project.id,
        name: form.name.trim(),
        kind: &form.kind.trim().to_ascii_lowercase(),
        provider: &form.provider.trim().to_ascii_lowercase(),
        endpoint_token: &endpoint_token,
        secret_ciphertext: secret_ciphertext.as_deref(),
        default_issue_type_id: form.default_issue_type_id,
        default_priority_id: form.default_priority_id,
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let dto = ci_alert_receiver_to_dto(&rec, Some(&project));
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("CI/Alert receiver '{}' saved.", rec.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_project_ci_alert_receiver(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, receiver_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let rec = CiAlertReceiver::first_where(
        CiAlertReceiver::id.eq(receiver_id)
            & CiAlertReceiver::project_id.eq(project.id)
            & CiAlertReceiver::organization_id.eq(project.organization_id),
    )
    .await?
    .or_abort(404)?;
    let name = rec.name.clone();
    rec.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", format!("CI/Alert receiver '{}' removed.", name))?;
    Ok(Redirect::back().into_response())
}

// ============================================================================
// Project Confluence, Importer, Deployments, GitLab & ChatOps Channels
// ============================================================================

#[laravel::query]
pub struct ConfluenceSearchQuery {
    pub instance_id: Option<u64>,
    pub q: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreConfluenceSpaceMappingInput {
    pub confluence_instance_id: u64,
    #[validate(required, max_length(64))]
    pub space_key: String,
    pub space_name: Option<String>,
    pub auto_link_enabled: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportConfluencePagesInput {
    pub confluence_instance_id: u64,
    #[validate(required, max_length(64))]
    pub space_key: String,
    /// How many pages to read; left out means the whole space.
    pub limit: Option<usize>,
    pub auto_promote: Option<bool>,
    pub update_mode: Option<String>,
    pub target_space_id: Option<u64>,
    pub target_parent_page_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportConfluenceArchiveInput {
    #[validate(required, file)]
    pub file: UploadedFile,
    #[validate(max_length(64))]
    pub space_key: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct ConfluenceDraftRow {
    id: i64,
    batch_id: i64,
    external_page_id: String,
    parent_external_id: Option<String>,
    title: String,
    source_url: String,
    is_restricted: bool,
    promoted_page_id: Option<i64>,
    created_at: Timestamp,
}

/// Lists drafts without their content, newest import first. Restricted drafts show only to the
/// person who imported them.
async fn visible_confluence_drafts(user: &User, project: &Project) -> laravel::Result<Vec<Value>> {
    let project_id = project.id as i64;
    let user_id = user.id as i64;
    let rows = laravel::db::query!(
        "SELECT d.id, d.batch_id, d.external_page_id, d.parent_external_id, d.title, d.source_url, d.is_restricted,
                COALESCE(
                    (SELECT p.id FROM pages p WHERE p.id = d.page_id AND p.deleted_at IS NULL),
                    (SELECT p.id FROM pages p
                     JOIN project_pages pp ON pp.page_id = p.id AND pp.project_id = d.project_id
                     WHERE p.external_source = 'confluence' AND p.external_id = d.external_page_id
                       AND p.deleted_at IS NULL
                     ORDER BY p.id LIMIT 1)
                ) AS promoted_page_id,
                d.created_at
         FROM imported_doc_drafts d
         WHERE d.project_id = {project_id} AND (NOT d.is_restricted OR d.created_by = {user_id})
         ORDER BY d.batch_id DESC, d.id ASC
         LIMIT 5000"
    )
    .select_as::<ConfluenceDraftRow>()
    .await?;

    let page_ids: Vec<u64> = rows
        .iter()
        .filter_map(|row| row.promoted_page_id.map(|id| id as u64))
        .collect();
    let mut urls: HashMap<u64, String> = HashMap::new();
    if !page_ids.is_empty() {
        let in_project: std::collections::HashSet<u64> = crate::models::ProjectPage::query()
            .filter(
                crate::models::ProjectPage::project_id.eq(project.id)
                    & crate::models::ProjectPage::page_id.is_in(&page_ids),
            )
            .pluck(crate::models::ProjectPage::page_id)
            .await?
            .into_iter()
            .collect();
        for page in crate::models::Page::query()
            .filter(crate::models::Page::id.is_in(&page_ids))
            .get()
            .await?
        {
            let scope = in_project.contains(&page.id).then_some(project.id);
            urls.insert(page.id, page.url_for(scope));
        }
    }

    Ok(rows
        .into_iter()
        .map(|row| {
            let url = row.promoted_page_id.and_then(|id| urls.get(&(id as u64)));
            json!({
                "id": row.id,
                "project_id": project.id,
                "batch_id": row.batch_id,
                "external_page_id": row.external_page_id,
                "parent_external_id": row.parent_external_id,
                "title": row.title,
                "source_url": row.source_url,
                "is_restricted": row.is_restricted,
                "created_at": row.created_at,
                "promoted_page_id": row.promoted_page_id,
                "promoted_page_url": url,
            })
        })
        .collect())
}

/// A batch with its progress and report, trimmed to what `viewer` may know.
fn confluence_batch_to_dto(batch: &ConfluenceImportBatch, viewer: &User) -> Value {
    let is_importer = batch.started_by == viewer.id;
    let mut value = serde_json::to_value(batch).unwrap_or_else(|_| json!({}));
    if let Some(fields) = value.as_object_mut() {
        fields.insert(
            "report".to_owned(),
            ImportReport::from_value(&batch.report_json).for_viewer(is_importer),
        );
    }
    value
}

pub async fn project_confluence(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let instances_raw = ConfluenceInstance::query()
        .filter(
            ConfluenceInstance::organization_id.eq(project.organization_id) & ConfluenceInstance::is_active.eq(true),
        )
        .order_by(ConfluenceInstance::name.asc())
        .get()
        .await?;
    let space_mappings_raw = ConfluenceSpaceMapping::query()
        .filter(ConfluenceSpaceMapping::project_id.eq(project.id))
        .order_by(ConfluenceSpaceMapping::space_key.asc())
        .get()
        .await?;
    let import_batches = ConfluenceImportBatch::query()
        .filter(ConfluenceImportBatch::project_id.eq(project.id))
        .order_by(ConfluenceImportBatch::created_at.desc())
        .limit(20)
        .get()
        .await?;
    let import_batches: Vec<Value> = import_batches
        .iter()
        .map(|batch| confluence_batch_to_dto(batch, &user))
        .collect();
    let drafts = visible_confluence_drafts(&user, &project).await?;

    let raw_project_issues = Issue::query().filter(Issue::project_id.eq(project.id)).get().await?;
    let project_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_project_issues).await?;
    let issue_ids: Vec<u64> = project_issues.iter().map(|i| i.id).collect();
    let linked_pages: Vec<Value> = if issue_ids.is_empty() {
        Vec::new()
    } else {
        IssueConfluenceLink::query()
            .filter(IssueConfluenceLink::issue_id.is_in(issue_ids))
            .order_by(IssueConfluenceLink::created_at.desc())
            .limit(50)
            .get()
            .await?
            .into_iter()
            .map(|l| {
                let iss = project_issues.iter().find(|i| i.id == l.issue_id);
                let mut v = serde_json::to_value(&l).unwrap_or_else(|_| json!({}));
                if let Some(obj) = v.as_object_mut() {
                    obj.insert("issue_key".to_owned(), json!(iss.map(|i| i.key.as_str())));
                    obj.insert("issue_summary".to_owned(), json!(iss.map(|i| i.summary.as_str())));
                }
                v
            })
            .collect()
    };

    let instances: Vec<Value> = instances_raw.iter().map(confluence_instance_to_dto).collect();
    let space_mappings: Vec<Value> = space_mappings_raw
        .iter()
        .map(|m| {
            let inst_name = instances_raw
                .iter()
                .find(|i| i.id == m.confluence_instance_id)
                .map(|i| i.name.as_str());
            confluence_space_mapping_to_dto(m, inst_name)
        })
        .collect();

    Ok(inertia::render(
        "Projects/Confluence",
        props! {
            "project" => project,
            "confluenceInstances" => instances,
            "spaceMappings" => space_mappings,
            "linkedPages" => linked_pages,
            "importBatches" => import_batches,
            "drafts" => drafts,
            "canAdminister" => can_administer,
        },
    ))
}

pub async fn store_confluence_space_mapping(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreConfluenceSpaceMappingInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let inst = ConfluenceInstance::first_where(
        ConfluenceInstance::id.eq(form.confluence_instance_id)
            & ConfluenceInstance::organization_id.eq(project.organization_id),
    )
    .await?
    .or_abort(404)?;

    let space_key = form.space_key.trim().to_owned();
    let space_name = opt_trimmed(form.space_name.as_deref());
    let mapping = create!(ConfluenceSpaceMapping {
        organization_id: project.organization_id,
        project_id: project.id,
        confluence_instance_id: inst.id,
        space_key: &space_key,
        space_name: space_name.as_deref(),
        auto_link_enabled: form.auto_link_enabled.unwrap_or(true),
    })
    .await?;

    let dto = confluence_space_mapping_to_dto(&mapping, Some(&inst.name));
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("Mapped Confluence space '{}'.", mapping.space_key))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_confluence_space_mapping(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, mapping_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let mapping = ConfluenceSpaceMapping::first_where(
        ConfluenceSpaceMapping::id.eq(mapping_id) & ConfluenceSpaceMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    mapping.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", "Confluence space mapping removed.")?;
    Ok(Redirect::back().into_response())
}

pub async fn project_confluence_spaces(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ConfluenceSearchQuery>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let instance = if let Some(cid) = query.instance_id {
        ConfluenceInstance::first_where(
            ConfluenceInstance::id.eq(cid)
                & ConfluenceInstance::organization_id.eq(project.organization_id)
                & ConfluenceInstance::is_active.eq(true),
        )
        .await?
        .or_abort(404)?
    } else {
        ConfluenceInstance::query()
            .filter(
                ConfluenceInstance::organization_id.eq(project.organization_id)
                    & ConfluenceInstance::is_active.eq(true),
            )
            .order_by(ConfluenceInstance::id.asc())
            .first()
            .await?
            .or_abort(404)?
    };
    let spaces = match ConfluenceService::list_spaces(&instance).await {
        Ok(spaces) => spaces,
        Err(err) => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": err.to_string() })),
            )
                .into_response());
        }
    };
    Ok(Json(json!({ "spaces": spaces })).into_response())
}

pub async fn search_confluence_pages(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ConfluenceSearchQuery>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let q = query.q.as_deref().map(str::trim).unwrap_or("");
    let instance = if let Some(cid) = query.instance_id {
        ConfluenceInstance::first_where(
            ConfluenceInstance::id.eq(cid)
                & ConfluenceInstance::organization_id.eq(project.organization_id)
                & ConfluenceInstance::is_active.eq(true),
        )
        .await?
        .or_abort(404)?
    } else {
        ConfluenceInstance::query()
            .filter(
                ConfluenceInstance::organization_id.eq(project.organization_id)
                    & ConfluenceInstance::is_active.eq(true),
            )
            .order_by(ConfluenceInstance::id.asc())
            .first()
            .await?
            .or_abort(404)?
    };
    let pages = match ConfluenceService::search_pages(&instance, q, 25).await {
        Ok(pages) => pages,
        Err(err) => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": err.to_string() })),
            )
                .into_response());
        }
    };
    Ok(Json(json!({ "pages": pages })).into_response())
}

pub async fn import_confluence_pages(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<ImportConfluencePagesInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();
    let inst = ConfluenceInstance::first_where(
        ConfluenceInstance::id.eq(form.confluence_instance_id)
            & ConfluenceInstance::organization_id.eq(project.organization_id)
            & ConfluenceInstance::is_active.eq(true),
    )
    .await?
    .or_abort(404)?;

    let space_key = form.space_key.trim();
    let Some(update_mode) = UpdateMode::parse(form.update_mode.as_deref()) else {
        invalid!(update_mode => "Choose how to handle pages that are already imported.");
    };
    if form.auto_promote == Some(true) {
        resolve_import_target(&user, &project, form.target_space_id, form.target_parent_page_id).await?;
    }
    if let Err(err) = confluence_import::check_space(&inst, space_key).await {
        let msg = friendly_confluence_space_error(space_key, &inst.name, &err);
        invalid!(space_key => msg);
    }
    let options = ImportOptions {
        limit: form.limit.filter(|limit| *limit > 0),
        auto_promote: form.auto_promote.unwrap_or(false),
        update_mode,
        target_space_id: form.target_space_id,
        target_parent_page_id: form.target_parent_page_id,
        promoted_by: None,
        vietnamese: user.locale.starts_with("vi"),
        is_fetched: false,
    };
    let batch = confluence_import::start_space_import(&user, &project, &inst, space_key, options).await?;

    if wants_pure_json(&request) {
        let drafts = ImportedDocDraft::query()
            .filter(ImportedDocDraft::batch_id.eq(batch.id))
            .order_by(ImportedDocDraft::id.asc())
            .limit(100)
            .get()
            .await?;
        return Ok(Created(json!({
            "batch": confluence_batch_to_dto(&batch, &user),
            "drafts": drafts,
            "promoted_count": batch.pages_promoted,
        }))
        .into_response());
    }
    inertia::flash("toast", format!("Importing Confluence space '{space_key}'."))?;
    Ok(Redirect::back().into_response())
}

/// Reports how far an import has come. The page asks for this while the import runs.
pub async fn show_confluence_import(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, batch_id)): Params<(String, u64)>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let batch = find_confluence_batch(&project, batch_id).await?;
    Ok(Json(json!({ "batch": confluence_batch_to_dto(&batch, &user) })).into_response())
}

/// Continues an import that failed or stopped, from the last saved page.
pub async fn resume_confluence_import(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, batch_id)): Params<(String, u64)>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let batch = find_confluence_batch(&project, batch_id).await?;
    if batch.confluence_instance_id.is_none() && !confluence_import::is_fetched(&batch) {
        return Err(laravel::abort_with(
            422,
            "An archive import cannot be continued. Upload the archive again.",
        ));
    }
    if !confluence_import::resume(batch.id).await? {
        return Err(laravel::abort_with(
            409,
            "This import is still running or already finished.",
        ));
    }
    let batch = find_confluence_batch(&project, batch_id).await?;
    Ok(Json(json!({ "batch": confluence_batch_to_dto(&batch, &user) })).into_response())
}

/// The content of one draft; the list leaves it out to stay small.
pub async fn show_confluence_draft(
    Authenticated(user): Authenticated<User>,
    project: Project,
    imported_doc_draft: ImportedDocDraft,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    if imported_doc_draft.project_id != project.id || !imported_doc_draft.is_visible_to(user.id) {
        return Err(laravel::abort(404));
    }
    Ok(Json(json!({ "draft": imported_doc_draft })).into_response())
}

async fn find_confluence_batch(project: &Project, batch_id: u64) -> laravel::Result<ConfluenceImportBatch> {
    ConfluenceImportBatch::first_where(
        ConfluenceImportBatch::id.eq(batch_id) & ConfluenceImportBatch::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)
}

/// Staged files follow the access of the draft they belong to. A file no draft lists yet is visible
/// only to the person running the import.
async fn may_view_staged_file(user: &User, batch: &ConfluenceImportBatch, filename: &str) -> laravel::Result<bool> {
    let batch_id = batch.id as i64;
    let user_id = user.id as i64;
    let needle = json!([{ "staged": filename }]);
    let is_visible = laravel::db::query!(
        "SELECT NOT d.is_restricted OR d.created_by = {user_id}
         FROM imported_doc_drafts d
         WHERE d.batch_id = {batch_id} AND d.attachments_json @> {needle}::jsonb
         LIMIT 1"
    )
    .scalar::<bool>()
    .await?;
    Ok(is_visible.unwrap_or(batch.started_by == user.id))
}

pub async fn import_confluence_archive(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<ImportConfluenceArchiveInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();
    const MAX_ARCHIVE_UPLOAD_BYTES: usize = 105 * 1024 * 1024;
    if form.file.size() as usize > MAX_ARCHIVE_UPLOAD_BYTES {
        invalid!(file => "Confluence export archive exceeds the maximum allowed upload size.");
    }
    let bytes = form.file.bytes().await?;
    if bytes.len() > MAX_ARCHIVE_UPLOAD_BYTES {
        invalid!(file => "Confluence export archive exceeds the maximum allowed upload size.");
    }

    let (batch, drafts) =
        ConfluenceService::import_space_archive(&user, &project, &bytes, form.space_key.as_deref()).await?;

    if wants_pure_json(&request) {
        return Ok(Created(json!({
            "batch": confluence_batch_to_dto(&batch, &user),
            "drafts": drafts,
        }))
        .into_response());
    }
    inertia::flash(
        "toast",
        format!(
            "Imported {} Confluence page(s) from archive (batch #{}).",
            drafts.len(),
            batch.id
        ),
    )?;
    Ok(Redirect::back().into_response())
}

pub async fn confluence_import_asset(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, batch_id, filename)): Params<(String, u64, String)>,
) -> laravel::Result<FileResponse> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    if filename.is_empty()
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
        || !filename
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return Err(laravel::abort(404));
    }

    let batch = find_confluence_batch(&project, batch_id).await?;
    if !may_view_staged_file(&user, &batch, &filename).await? {
        return Err(laravel::abort(404));
    }

    let disk_name = if batch.storage_disk.trim().is_empty() {
        "local"
    } else {
        batch.storage_disk.as_str()
    };
    let rel_path = format!("confluence-imports/{}/{}/{}", project.id, batch_id, filename);
    let disk = crate::services::file_storage::disk_for_stored(disk_name).await?;
    if !disk.exists(&rel_path).await? {
        return Err(laravel::abort(404));
    }
    crate::services::file_storage::response_for_stored(disk_name, &rel_path, None).await
}

#[laravel::query]
pub struct ProjectDeploymentsQuery {
    pub issue: Option<String>,
}

pub async fn project_deployments(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ProjectDeploymentsQuery>,
) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let (issue_key, issues) =
        IssueSecurityService::visible_project_issues_by_key(&user, &project, query.issue.as_deref()).await?;
    let mut issue_keys: HashMap<u64, String> = issues.into_iter().map(|issue| (issue.id, issue.key)).collect();
    let visible_ids: Vec<u64> = issue_keys.keys().copied().collect();
    let pipelines = DevPipeline::query()
        .filter(
            DevPipeline::organization_id.eq(project.organization_id)
                & DevPipeline::project_id.eq(project.id)
                & DevPipeline::issue_id.is_in(&visible_ids)
                & verified_ci_association("dev_pipelines"),
        )
        .order_by(DevPipeline::occurred_at.desc())
        .order_by(DevPipeline::id.desc())
        .limit(50)
        .get()
        .await?;
    let deployments = DevDeployment::query()
        .filter(
            DevDeployment::organization_id.eq(project.organization_id)
                & DevDeployment::project_id.eq(project.id)
                & DevDeployment::issue_id.is_in(&visible_ids)
                & verified_ci_association("dev_deployments"),
        )
        .order_by(DevDeployment::occurred_at.desc())
        .order_by(DevDeployment::id.desc())
        .limit(50)
        .get()
        .await?;

    let mut env_map: BTreeMap<String, Value> = BTreeMap::new();
    for dep in &deployments {
        let entry = env_map.entry(dep.environment_name.clone()).or_insert_with(|| {
            json!({
                "name": dep.environment_name,
                "environment_name": dep.environment_name,
                "status": dep.status,
                "latest_status": dep.status,
                "web_url": dep.web_url,
                "external_url": dep.web_url,
                "occurred_at": dep.occurred_at,
                "last_deployed_at": dep.occurred_at,
                "deployment_count": 0_usize,
            })
        });
        if let Some(count) = entry.get("deployment_count").and_then(Value::as_u64) {
            entry["deployment_count"] = json!(count + 1);
        }
    }
    let environments: Vec<Value> = env_map.into_values().collect();

    let alert_incidents = AlertIncident::query()
        .filter(
            AlertIncident::organization_id.eq(project.organization_id)
                & AlertIncident::project_id.eq(project.id)
                & AlertIncident::issue_id.is_in(&visible_ids),
        )
        .order_by(AlertIncident::last_seen_at.desc())
        .order_by(AlertIncident::id.desc())
        .limit(50)
        .get()
        .await?;
    let linked_issue_ids: std::collections::HashSet<_> = pipelines
        .iter()
        .filter_map(|row| row.issue_id)
        .chain(deployments.iter().filter_map(|row| row.issue_id))
        .collect();
    let alert_incidents: Vec<Value> = alert_incidents
        .iter()
        .map(|inc| alert_incident_to_dto(inc, inc.issue_id.and_then(|id| issue_keys.get(&id)).map(String::as_str)))
        .collect();
    issue_keys.retain(|id, _| linked_issue_ids.contains(id));

    Ok(inertia::render(
        "Projects/Deployments",
        props! {
            "project" => project,
            "environments" => environments,
            "pipelines" => pipelines,
            "deployments" => deployments,
            "issueKey" => issue_key,
            "issueKeys" => issue_keys,
            "alertIncidents" => alert_incidents,
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGitLabRepoMappingInput {
    pub gitlab_instance_id: u64,
    #[validate(required, max_length(64))]
    pub gitlab_project_id: String,
    #[validate(required, max_length(255))]
    pub path_with_namespace: String,
    pub web_url: Option<String>,
    pub default_branch: Option<String>,
    pub smart_commits_enabled: Option<bool>,
    pub bidirectional_issue_sync: Option<bool>,
    pub register_webhook: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGitLabRepoMappingInput {
    pub default_branch: Sometimes<String>,
    pub smart_commits_enabled: Sometimes<bool>,
    pub bidirectional_issue_sync: Sometimes<bool>,
}

fn normalize_gitlab_repo_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let mut path = trimmed;
    if let Some(rest) = trimmed.strip_prefix("git@") {
        if let Some((_, repo)) = rest.split_once(':') {
            path = repo;
        }
    } else if let Some(scheme_idx) = trimmed.find("://") {
        let scheme = &trimmed[..scheme_idx];
        if scheme.eq_ignore_ascii_case("http")
            || scheme.eq_ignore_ascii_case("https")
            || scheme.eq_ignore_ascii_case("ssh")
        {
            let after_scheme = &trimmed[scheme_idx + 3..];
            if let Some((_, repo)) = after_scheme.split_once('/') {
                path = repo;
            }
        }
    }

    if let Some((before_query, _)) = path.split_once('?') {
        path = before_query;
    }
    if let Some((before_frag, _)) = path.split_once('#') {
        path = before_frag;
    }
    if let Some((before_dash, _)) = path.split_once("/-/") {
        path = before_dash;
    }

    let cleaned = path.trim_matches('/');
    cleaned
        .strip_suffix(".git")
        .or_else(|| cleaned.strip_suffix(".GIT"))
        .unwrap_or(cleaned)
        .to_owned()
}

pub async fn store_gitlab_repo_mapping(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreGitLabRepoMappingInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let mut inst = GitLabInstance::first_where(
        GitLabInstance::id.eq(form.gitlab_instance_id) & GitLabInstance::organization_id.eq(project.organization_id),
    )
    .await?
    .or_abort(404)?;

    let path_ns = normalize_gitlab_repo_path(&form.path_with_namespace);
    if path_ns.is_empty() {
        invalid!(path_with_namespace => "Repository path is required.");
    }
    let raw_gl_pid = form.gitlab_project_id.trim();
    let gitlab_project_id = if raw_gl_pid.is_empty() {
        path_ns.clone()
    } else if raw_gl_pid.starts_with("http://")
        || raw_gl_pid.starts_with("https://")
        || raw_gl_pid.starts_with("ssh://")
        || raw_gl_pid.starts_with("git@")
    {
        normalize_gitlab_repo_path(raw_gl_pid)
    } else {
        raw_gl_pid.to_owned()
    };
    let web_url = opt_trimmed(form.web_url.as_deref())
        .unwrap_or_else(|| format!("{}/{}", inst.base_url.trim_end_matches('/'), path_ns));
    validate_safe_http_scheme_url(&web_url, "web_url")?;
    let default_branch = opt_trimmed(form.default_branch.as_deref()).unwrap_or_else(|| "main".to_owned());

    let mut mapping = create!(GitLabRepoMapping {
        organization_id: project.organization_id,
        project_id: project.id,
        gitlab_instance_id: inst.id,
        gitlab_project_id: &gitlab_project_id,
        path_with_namespace: &path_ns,
        web_url: &web_url,
        default_branch: &default_branch,
        smart_commits_enabled: form.smart_commits_enabled.unwrap_or(true),
        bidirectional_issue_sync: form.bidirectional_issue_sync.unwrap_or(false),
    })
    .await?;

    let _ = GitLabService::ensure_dev_integration_for_mapping(&inst, &mut mapping).await?;
    // The mapping is already saved, so a GitLab failure is reported for a retry instead of failing the request.
    let mut problem = None;
    if form.register_webhook == Some(true)
        && let Err(err) = GitLabService::register_mapping_webhook(&mut inst, &mut mapping).await
    {
        problem = Some(format!("webhook not registered: {err}"));
    }
    if problem.is_none()
        && let Err(err) = GitLabService::import_mapping_history(&mut inst, &mut mapping).await
    {
        problem = Some(format!("existing branches and merge requests not linked: {err}"));
    }

    let dto = gitlab_repo_mapping_to_dto(&mapping, Some(&inst.name));
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    let mapped = format!("Mapped GitLab repo '{}'", mapping.path_with_namespace);
    inertia::flash(
        "toast",
        problem.map_or_else(|| format!("{mapped}."), |reason| format!("{mapped}, but {reason}")),
    )?;
    Ok(Redirect::back().into_response())
}

pub async fn update_gitlab_repo_mapping(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, mapping_id)): Params<(String, u64)>,
    input: ValidRequest<UpdateGitLabRepoMappingInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let mut mapping = GitLabRepoMapping::first_where(
        GitLabRepoMapping::id.eq(mapping_id) & GitLabRepoMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    let (form, request) = input.into_parts();

    let default_branch = match form.default_branch {
        Sometimes::Present(b) => b.trim().to_owned(),
        _ => mapping.default_branch.clone(),
    };
    let smart_commits_enabled = match form.smart_commits_enabled {
        Sometimes::Present(b) => b,
        _ => mapping.smart_commits_enabled,
    };
    let bidirectional_issue_sync = match form.bidirectional_issue_sync {
        Sometimes::Present(b) => b,
        _ => mapping.bidirectional_issue_sync,
    };

    update!(mapping {
        default_branch: &default_branch,
        smart_commits_enabled,
        bidirectional_issue_sync,
    })
    .await?;

    let inst_name = GitLabInstance::find(mapping.gitlab_instance_id).await?.map(|i| i.name);
    let dto = gitlab_repo_mapping_to_dto(&mapping, inst_name.as_deref());
    if wants_pure_json(&request) {
        return Ok(Json(dto).into_response());
    }
    inertia::flash("toast", "GitLab repo mapping updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_gitlab_repo_mapping(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, mapping_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let mapping = GitLabRepoMapping::first_where(
        GitLabRepoMapping::id.eq(mapping_id) & GitLabRepoMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    let mut mapping = mapping;
    if mapping.remote_webhook_id.is_some()
        && let Some(mut inst) = GitLabInstance::find(mapping.gitlab_instance_id).await?
        && let Err(error) = GitLabService::remove_mapping_webhook(&mut inst, &mut mapping).await
    {
        tracing::warn!(mapping_id = mapping.id, %error, "Could not remove the GitLab webhook of a deleted mapping");
    }
    mapping.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", "GitLab repo mapping removed.")?;
    Ok(Redirect::back().into_response())
}

pub async fn sync_gitlab_repo_history(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, mapping_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let mut mapping = GitLabRepoMapping::first_where(
        GitLabRepoMapping::id.eq(mapping_id) & GitLabRepoMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    let mut inst = GitLabInstance::find(mapping.gitlab_instance_id).await?.or_abort(404)?;
    let linked = match GitLabService::import_mapping_history(&mut inst, &mut mapping).await {
        Ok(linked) => linked,
        Err(err) => invalid!(webhook => err.to_string()),
    };
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "linked": linked })).into_response());
    }
    inertia::flash(
        "toast",
        format!("Linked {linked} branches and merge requests to issues."),
    )?;
    Ok(Redirect::back().into_response())
}

pub async fn register_gitlab_repo_webhook(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, mapping_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let mut mapping = GitLabRepoMapping::first_where(
        GitLabRepoMapping::id.eq(mapping_id) & GitLabRepoMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    let mut inst = GitLabInstance::find(mapping.gitlab_instance_id).await?.or_abort(404)?;
    let hook_id = match GitLabService::register_mapping_webhook(&mut inst, &mut mapping).await {
        Ok(id) => id,
        Err(err) => invalid!(webhook => err.to_string()),
    };
    if wants_pure_json(&request) {
        return Ok(Json(json!({
            "registered": true,
            "remote_webhook_id": hook_id,
            "mapping": gitlab_repo_mapping_to_dto(&mapping, Some(&inst.name)),
        }))
        .into_response());
    }
    inertia::flash("toast", format!("Registered GitLab webhook #{hook_id}."))?;
    Ok(Redirect::back().into_response())
}

pub async fn remove_gitlab_repo_webhook(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, mapping_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let mut mapping = GitLabRepoMapping::first_where(
        GitLabRepoMapping::id.eq(mapping_id) & GitLabRepoMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    let mut inst = GitLabInstance::find(mapping.gitlab_instance_id).await?.or_abort(404)?;
    if let Err(err) = GitLabService::remove_mapping_webhook(&mut inst, &mut mapping).await {
        invalid!(webhook => err.to_string());
    }
    if wants_pure_json(&request) {
        return Ok(Json(json!({
            "removed": true,
            "mapping": gitlab_repo_mapping_to_dto(&mapping, Some(&inst.name)),
        }))
        .into_response());
    }
    inertia::flash("toast", "Removed GitLab webhook.")?;
    Ok(Redirect::back().into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChatProjectChannelInput {
    pub chat_connection_id: u64,
    #[validate(required, max_length(255))]
    pub channel_id: String,
    pub channel_name: Option<String>,
    #[serde(default)]
    pub notify_events: Vec<String>,
    pub is_active: Option<bool>,
}

pub async fn store_chat_project_channel(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreChatProjectChannelInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let conn = ChatConnection::first_where(
        ChatConnection::id.eq(form.chat_connection_id) & ChatConnection::organization_id.eq(project.organization_id),
    )
    .await?
    .or_abort(404)?;

    let notify_events = if form.notify_events.is_empty() {
        vec![
            "issue_created".to_owned(),
            "issue_updated".to_owned(),
            "issue_commented".to_owned(),
        ]
    } else {
        form.notify_events
            .into_iter()
            .map(|e| e.trim().to_owned())
            .filter(|e| !e.is_empty())
            .collect()
    };

    let channel_name = opt_trimmed(form.channel_name.as_deref()).unwrap_or_else(|| form.channel_id.trim().to_owned());
    let channel = create!(ChatProjectChannel {
        organization_id: project.organization_id,
        project_id: project.id,
        chat_connection_id: conn.id,
        channel_id: form.channel_id.trim(),
        channel_name: &channel_name,
        notify_events: DbJson(notify_events),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let dto = chat_project_channel_to_dto(&channel, Some(&conn));
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", "Chat project channel linked.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_chat_project_channel(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, channel_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let channel = ChatProjectChannel::first_where(
        ChatProjectChannel::id.eq(channel_id) & ChatProjectChannel::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    channel.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", "Chat project channel unlinked.")?;
    Ok(Redirect::back().into_response())
}

// ============================================================================
// Issue Confluence Links/Pages & Issue GitLab Branch/MR
// ============================================================================

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueConfluenceLinkInput {
    pub confluence_instance_id: u64,
    #[validate(required, max_length(64))]
    pub page_id: String,
    pub space_key: Option<String>,
    pub title: Option<String>,
    pub page_url: Option<String>,
    pub excerpt: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateIssueConfluencePageInput {
    pub confluence_instance_id: u64,
    #[validate(required, max_length(64))]
    pub space_key: String,
    #[validate(required, max_length(255))]
    pub title: String,
    pub content_markdown: Option<String>,
    pub parent_id: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateIssueGitLabBranchInput {
    #[serde(alias = "gitlab_repo_mapping_id")]
    pub mapping_id: u64,
    #[validate(required, max_length(255))]
    pub branch_name: String,
    pub source_ref: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateIssueGitLabMrInput {
    #[serde(alias = "gitlab_repo_mapping_id")]
    pub mapping_id: u64,
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required, max_length(255))]
    pub source_branch: String,
    pub target_branch: Option<String>,
    pub description: Option<String>,
}

pub async fn store_issue_confluence_link(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreIssueConfluenceLinkInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let project = Project::find(issue.project_id).await?.or_abort(404)?;
    let (form, request) = input.into_parts();

    if let Some(ref raw_url) = opt_trimmed(form.page_url.as_deref()) {
        validate_safe_http_scheme_url(raw_url, "page_url")?;
    }

    let inst = ConfluenceInstance::first_where(
        ConfluenceInstance::id.eq(form.confluence_instance_id)
            & ConfluenceInstance::organization_id.eq(project.organization_id),
    )
    .await?
    .or_abort(404)?;

    let link = ConfluenceService::link_page_to_issue(
        &user,
        &issue,
        &inst,
        form.page_id.trim(),
        form.space_key.as_deref(),
        form.title.as_deref(),
        form.page_url.as_deref(),
        form.excerpt.as_deref(),
    )
    .await?;

    if wants_pure_json(&request) {
        return Ok(Created(link).into_response());
    }
    inertia::flash("toast", format!("Linked Confluence page '{}'.", link.title))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_issue_confluence_link(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Params((_issue_param, link_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;

    let link = IssueConfluenceLink::first_where(
        IssueConfluenceLink::id.eq(link_id) & IssueConfluenceLink::issue_id.eq(issue.id),
    )
    .await?
    .or_abort(404)?;
    let inst = ConfluenceInstance::find(link.confluence_instance_id).await?;
    ConfluenceService::unlink_page_from_issue(&issue, inst.as_ref(), link).await?;

    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", "Unlinked Confluence page.")?;
    Ok(Redirect::back().into_response())
}

pub async fn preview_issue_confluence_link(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Params((_issue_param, link_id)): Params<(String, u64)>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let link = IssueConfluenceLink::first_where(
        IssueConfluenceLink::id.eq(link_id) & IssueConfluenceLink::issue_id.eq(issue.id),
    )
    .await?
    .or_abort(404)?;
    let inst = ConfluenceInstance::find(link.confluence_instance_id)
        .await?
        .or_abort(404)?;
    let preview = ConfluenceService::get_page_preview_cached(&inst, &link.page_id).await?;
    Ok(Json(preview).into_response())
}

pub async fn create_issue_confluence_page(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<CreateIssueConfluencePageInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let project = Project::find(issue.project_id).await?.or_abort(404)?;
    let (form, request) = input.into_parts();

    let inst = ConfluenceInstance::first_where(
        ConfluenceInstance::id.eq(form.confluence_instance_id)
            & ConfluenceInstance::organization_id.eq(project.organization_id)
            & ConfluenceInstance::is_active.eq(true),
    )
    .await?
    .or_abort(404)?;

    let md = form
        .content_markdown
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Created from Compasify issue.");
    let space_key = form.space_key.trim();
    let (page, link) = match ConfluenceService::create_page_and_link(
        &user,
        &issue,
        &inst,
        space_key,
        form.title.trim(),
        form.parent_id.as_deref(),
        md,
    )
    .await
    {
        Ok(res) => res,
        Err(err) => {
            let msg = friendly_confluence_space_error(space_key, &inst.name, &err);
            invalid!(space_key => msg);
        }
    };

    if wants_pure_json(&request) {
        return Ok(Created(json!({ "page": page, "link": link })).into_response());
    }
    inertia::flash("toast", format!("Created Confluence page '{}'.", link.title))?;
    Ok(Redirect::back().into_response())
}

pub async fn create_issue_gitlab_branch(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<CreateIssueGitLabBranchInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let project = Project::find(issue.project_id).await?.or_abort(404)?;
    let (form, request) = input.into_parts();

    let mut mapping = GitLabRepoMapping::first_where(
        GitLabRepoMapping::id.eq(form.mapping_id) & GitLabRepoMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    let mut inst = GitLabInstance::find(mapping.gitlab_instance_id).await?.or_abort(404)?;

    let branch = match GitLabService::create_branch_for_issue(
        &mut inst,
        &mut mapping,
        &issue,
        form.branch_name.trim(),
        form.source_ref.as_deref(),
    )
    .await
    {
        Ok(branch) => branch,
        Err(err) => invalid!(branch_name => err.to_string()),
    };

    if wants_pure_json(&request) {
        return Ok(Created(branch).into_response());
    }
    inertia::flash("toast", format!("Created GitLab branch '{}'.", branch.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn create_issue_gitlab_mr(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<CreateIssueGitLabMrInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let project = Project::find(issue.project_id).await?.or_abort(404)?;
    let (form, request) = input.into_parts();

    let mut mapping = GitLabRepoMapping::first_where(
        GitLabRepoMapping::id.eq(form.mapping_id) & GitLabRepoMapping::project_id.eq(project.id),
    )
    .await?
    .or_abort(404)?;
    let mut inst = GitLabInstance::find(mapping.gitlab_instance_id).await?.or_abort(404)?;

    let mr = match GitLabService::create_mr_for_issue(
        &mut inst,
        &mut mapping,
        &issue,
        form.title.trim(),
        form.source_branch.trim(),
        form.target_branch.as_deref(),
        form.description.as_deref(),
    )
    .await
    {
        Ok(mr) => mr,
        Err(err) => invalid!(title => err.to_string()),
    };

    if wants_pure_json(&request) {
        return Ok(Created(mr).into_response());
    }
    inertia::flash("toast", format!("Created GitLab MR !{}.", mr.number))?;
    Ok(Redirect::back().into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueDevLinkInput {
    #[validate(required, url, max_length(1000))]
    pub url: String,
}

/// Open merge requests that wait for the signed-in person's review.
pub async fn review_requests(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let project_ids: Vec<u64> = projects.iter().map(|project| project.id).collect();
    let has_repositories = !project_ids.is_empty()
        && GitLabRepoMapping::query()
            .filter(GitLabRepoMapping::project_id.is_in(&project_ids))
            .exists()
            .await?;
    let merge_requests = if has_repositories {
        gitlab_merge_requests::awaiting_review_by(&user, org.id, &projects).await?
    } else {
        Vec::new()
    };
    Ok(Json(json!({
        "has_repositories": has_repositories,
        "account_linked": gitlab_merge_requests::has_linked_account(&user, org.id).await?,
        "merge_requests": merge_requests,
    }))
    .into_response())
}

pub async fn store_issue_dev_link(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreIssueDevLinkInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let (form, request) = input.into_parts();

    let mut matches: Vec<(GitLabRepoMapping, GitLabResource)> = GitLabRepoMapping::query()
        .filter(GitLabRepoMapping::organization_id.eq(issue.organization_id))
        .order_by(GitLabRepoMapping::id.asc())
        .get()
        .await?
        .into_iter()
        .filter_map(|mapping| parse_gitlab_resource_url(&mapping.web_url, &form.url).map(|found| (mapping, found)))
        .collect();
    matches.sort_by_key(|(mapping, _)| mapping.project_id != issue.project_id);

    // The organization's GitLab token must not reveal repositories of projects this person cannot open.
    let mut chosen = None;
    for (mapping, resource) in matches {
        let project = Project::find(mapping.project_id).await?;
        if let Some(project) = project
            && user.can(ProjectPolicy::view, &project).await?
        {
            chosen = Some((mapping, resource));
            break;
        }
    }
    let Some((mut mapping, resource)) = chosen else {
        invalid!(url => "Paste the address of a merge request, commit or branch in a GitLab repository connected to this project.");
    };
    let mut inst = GitLabInstance::find(mapping.gitlab_instance_id).await?.or_abort(404)?;
    if let Err(err) = GitLabService::link_resource_to_issue(&mut inst, &mut mapping, &issue, resource).await {
        invalid!(url => err.to_string());
    }

    if wants_pure_json(&request) {
        return Ok(Created(json!({ "linked": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn destroy_issue_dev_link(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Params((_issue_param, link_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;
    let mut link = IssueDevLink::first_where(
        IssueDevLink::id.eq(link_id)
            & IssueDevLink::issue_id.eq(issue.id)
            & IssueDevLink::kind.ne(DevLinkKind::CiRun)
            & IssueDevLink::dismissed_at.is_null(),
    )
    .await?
    .or_abort(404)?;
    update!(link {
        dismissed_at: Some(laravel::now())
    })
    .await?;

    if wants_pure_json(&request) {
        return Ok(Json(json!({ "removed": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}

// ============================================================================
// Smart Links & User Profile ChatOps Link
// ============================================================================

#[laravel::query]
pub struct SmartLinkResolveQuery {
    pub url: String,
}

pub async fn resolve_smart_link(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<SmartLinkResolveQuery>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let meta = match SmartLinkService::resolve_for_org(org.id, &query.url).await {
        Ok(m) => m,
        Err(err) => invalid!(url => err.to_string()),
    };
    Ok(Json(meta).into_response())
}

#[laravel::query]
pub struct ProfileChatLinkQuery {
    pub token: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProfileChatLinkInput {
    pub chat_connection_id: Option<u64>,
    pub external_workspace_id: Option<String>,
    pub external_user_id: Option<String>,
    pub token: Option<String>,
    pub unlink_id: Option<u64>,
}

pub async fn profile_chat_link_show(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ProfileChatLinkQuery>,
) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    let connections_raw = ChatConnection::query()
        .filter(ChatConnection::organization_id.eq(org.id) & ChatConnection::is_active.eq(true))
        .order_by(ChatConnection::name.asc())
        .get()
        .await?;
    let links_raw = ChatUserLink::query()
        .filter(ChatUserLink::organization_id.eq(org.id) & ChatUserLink::user_id.eq(user.id))
        .order_by(ChatUserLink::id.desc())
        .get()
        .await?;

    let pending_link = if let Some(ref raw_tok) = query.token
        && let Some(claims) = ChatOpsService::verify_chat_link_token(raw_tok)
        && claims.org_id == org.id
    {
        let conn = connections_raw.iter().find(|c| c.id == claims.connection_id);
        Some(json!({
            "token": raw_tok,
            "connection_id": claims.connection_id,
            "connection_name": conn.map(|c| c.name.as_str()).unwrap_or("Chat Connection"),
            "platform": claims.platform,
            "external_workspace_id": claims.external_workspace_id,
            "external_user_id": claims.external_user_id,
        }))
    } else {
        None
    };

    let connections: Vec<Value> = connections_raw.iter().map(chat_connection_to_dto).collect();
    let links: Vec<Value> = links_raw
        .iter()
        .map(|l| {
            let conn = connections_raw.iter().find(|c| c.id == l.chat_connection_id);
            chat_user_link_to_dto(l, conn.map(|c| c.name.as_str()))
        })
        .collect();

    let can_manual_link = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    Ok(inertia::render(
        "Profile/ChatLink",
        props! {
            "chatConnections" => connections,
            "chatUserLinks" => links,
            "pendingLink" => pending_link,
            "canManualLink" => can_manual_link,
        },
    ))
}

pub async fn profile_chat_link_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(link_id): Params<u64>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let link = ChatUserLink::first_where(
        ChatUserLink::id.eq(link_id) & ChatUserLink::organization_id.eq(org.id) & ChatUserLink::user_id.eq(user.id),
    )
    .await?
    .or_abort(404)?;
    link.delete().await?;
    if wants_pure_json(&request) {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }
    inertia::flash("toast", "Chat identity unlinked.")?;
    Ok(Redirect::back().into_response())
}

pub async fn profile_chat_link_store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreProfileChatLinkInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();

    if let Some(unlink_id) = form.unlink_id {
        let link = ChatUserLink::first_where(
            ChatUserLink::id.eq(unlink_id)
                & ChatUserLink::organization_id.eq(org.id)
                & ChatUserLink::user_id.eq(user.id),
        )
        .await?
        .or_abort(404)?;
        link.delete().await?;
        if wants_pure_json(&request) {
            return Ok(Json(json!({ "deleted": true })).into_response());
        }
        inertia::flash("toast", "Chat identity unlinked.")?;
        return Ok(Redirect::back().into_response());
    }

    if let Some(token) = opt_trimmed(form.token.as_deref()) {
        let Some(claims) = ChatOpsService::verify_chat_link_token(&token) else {
            invalid!(token => "Invalid or expired chat verification token.");
        };
        if claims.org_id != org.id {
            return Err(laravel::abort(403));
        }
        let conn = ChatConnection::first_where(
            ChatConnection::id.eq(claims.connection_id) & ChatConnection::organization_id.eq(org.id),
        )
        .await?
        .or_abort(404)?;

        let existing = ChatUserLink::first_where(
            ChatUserLink::organization_id.eq(org.id)
                & ChatUserLink::provider.eq(&conn.platform)
                & ChatUserLink::external_workspace_id.eq(&claims.external_workspace_id)
                & ChatUserLink::external_user_id.eq(&claims.external_user_id),
        )
        .await?;

        let saved = if let Some(mut link) = existing {
            update!(link {
                user_id: user.id,
                chat_connection_id: conn.id,
                verified_at: laravel::now(),
            })
            .await?;
            link
        } else {
            create!(ChatUserLink {
                organization_id: org.id,
                chat_connection_id: conn.id,
                provider: &conn.platform,
                external_workspace_id: &claims.external_workspace_id,
                external_user_id: &claims.external_user_id,
                user_id: user.id,
                verified_at: laravel::now(),
            })
            .await?
        };
        let dto = chat_user_link_to_dto(&saved, Some(&conn.name));
        if wants_pure_json(&request) {
            return Ok(Json(dto).into_response());
        }
        inertia::flash("toast", format!("Verified {} chat link.", conn.name))?;
        return Ok(Redirect::to("/profile/chat-link").into_response());
    }

    // Manual unverified chat-link binding is restricted strictly to Org Owner/Admin.
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let Some(conn_id) = form.chat_connection_id else {
        invalid!(chat_connection_id => "Provide chat_connection_id or token.");
    };
    let conn = ChatConnection::first_where(ChatConnection::id.eq(conn_id) & ChatConnection::organization_id.eq(org.id))
        .await?
        .or_abort(404)?;
    let Some(ext_user_id) = opt_trimmed(form.external_user_id.as_deref()) else {
        invalid!(external_user_id => "external_user_id is required.");
    };
    let ext_workspace_id = opt_trimmed(form.external_workspace_id.as_deref()).unwrap_or_default();

    let existing = ChatUserLink::first_where(
        ChatUserLink::organization_id.eq(org.id)
            & ChatUserLink::provider.eq(&conn.platform)
            & ChatUserLink::external_workspace_id.eq(&ext_workspace_id)
            & ChatUserLink::external_user_id.eq(&ext_user_id),
    )
    .await?;

    let saved = if let Some(mut link) = existing {
        update!(link {
            user_id: user.id,
            chat_connection_id: conn.id,
            verified_at: laravel::now(),
        })
        .await?;
        link
    } else {
        create!(ChatUserLink {
            organization_id: org.id,
            chat_connection_id: conn.id,
            provider: &conn.platform,
            external_workspace_id: &ext_workspace_id,
            external_user_id: &ext_user_id,
            user_id: user.id,
            verified_at: laravel::now(),
        })
        .await?
    };

    let dto = chat_user_link_to_dto(&saved, Some(&conn.name));
    if wants_pure_json(&request) {
        return Ok(Created(dto).into_response());
    }
    inertia::flash("toast", format!("Linked {} chat identity.", conn.name))?;
    Ok(Redirect::back().into_response())
}

#[cfg(test)]
mod tests {
    use super::{friendly_confluence_space_error, normalize_gitlab_repo_path};

    #[test]
    fn normalizes_gitlab_urls_and_paths() {
        assert_eq!(
            normalize_gitlab_repo_path("https://gitlab.example.com/acme-platform/mobile-app"),
            "acme-platform/mobile-app"
        );
        assert_eq!(
            normalize_gitlab_repo_path("https://gitlab.example.com/acme-platform/mobile-app.git"),
            "acme-platform/mobile-app"
        );
        assert_eq!(
            normalize_gitlab_repo_path("https://gitlab.example.com/acme-platform/mobile-app/-/tree/main?tab=1"),
            "acme-platform/mobile-app"
        );
        assert_eq!(
            normalize_gitlab_repo_path("git@gitlab.example.com:acme-platform/mobile-app.git"),
            "acme-platform/mobile-app"
        );
        assert_eq!(
            normalize_gitlab_repo_path("/acme-platform/mobile-app/"),
            "acme-platform/mobile-app"
        );
    }

    #[test]
    fn formats_friendly_confluence_space_errors() {
        let not_found = laravel::Error::msg("not found: Confluence list_space_pages returned HTTP 404");
        assert_eq!(
            friendly_confluence_space_error("A", "ACME Wiki", &not_found),
            "Confluence space 'A' was not found or is not accessible on 'ACME Wiki'."
        );

        let auth = laravel::Error::msg("authentication failed: HTTP 401");
        assert_eq!(
            friendly_confluence_space_error("ENG", "ACME Wiki", &auth),
            "Confluence authentication failed or access was denied for space 'ENG' on 'ACME Wiki'."
        );

        let other = laravel::Error::msg("SSRF policy blocked target");
        assert_eq!(
            friendly_confluence_space_error("ENG", "ACME Wiki", &other),
            "SSRF policy blocked target"
        );
    }
}
