use integration_sdk::oauth3lo::OAUTH_SCOPES;
use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::directory::sync::normalize_tls_mode;
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::config::services::{confluence_env_defaults, gitlab_env_defaults, ldap_env_defaults};
use crate::models::{
    AlertIncident, ChatConnection, CiAlertReceiver, ConfluenceInstance, DevIntegration, DevIntegrationPolicy,
    DevProvider, DirectoryConfig, GitLabInstance, Group, IntegrationDeliveryLog, MailIngestConfig, OauthApp,
    OidcProvider, OrganizationDomain, OrganizationMember, OrganizationPolicy, PluginInstallation, PluginSyncLog,
    Project, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::enterprise_integrations::{
    alert_incident_to_dto, chat_connection_to_dto, ci_alert_receiver_to_dto, confluence_instance_to_dto,
    gitlab_instance_to_dto, mail_ingest_config_to_dto,
};
use crate::services::plugin_registry::{PluginService, global_registry};

#[derive(Serialize)]
pub struct DevIntegrationDto {
    pub id: u64,
    pub organization_id: u64,
    pub provider: DevProvider,
    pub name: String,
    pub repo_filter: Option<String>,
    pub smart_transitions_enabled: bool,
    pub is_active: bool,
    pub webhook_url: String,
    pub has_api_token: bool,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDevIntegrationInput {
    pub provider: DevProvider,
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(255))]
    pub webhook_secret: String,
    pub api_token: Option<String>,
    pub repo_filter: Option<String>,
    pub smart_transitions_enabled: Option<bool>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDevIntegrationInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    pub webhook_secret: Sometimes<String>,
    pub api_token: Sometimes<Option<String>>,
    pub repo_filter: Sometimes<Option<String>>,
    pub smart_transitions_enabled: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
}

fn to_dto(i: DevIntegration) -> DevIntegrationDto {
    let cfg = laravel::config();
    let base = cfg.app.url.trim_end_matches('/');
    let path_provider = match i.provider {
        DevProvider::Github => "github",
        DevProvider::Gitlab => "gitlab",
    };
    DevIntegrationDto {
        id: i.id,
        organization_id: i.organization_id,
        provider: i.provider,
        name: i.name,
        repo_filter: i.repo_filter,
        smart_transitions_enabled: i.smart_transitions_enabled,
        is_active: i.is_active,
        webhook_url: format!("{base}/webhooks/{path_provider}/{}", i.id),
        has_api_token: i.api_token.is_some(),
        created_at: i.created_at,
        updated_at: i.updated_at,
    }
}

pub fn directory_config_to_dto(cfg: &DirectoryConfig) -> Value {
    json!({
        "id": cfg.id,
        "organization_id": cfg.organization_id,
        "name": cfg.name,
        "provider_type": cfg.provider_type,
        "ldap_url": cfg.ldap_url,
        "tls_mode": normalize_tls_mode(&cfg.tls_mode),
        "custom_ca_pem": cfg.custom_ca_pem,
        "has_custom_ca_pem": cfg.custom_ca_pem.as_deref().is_some_and(|s| !s.trim().is_empty()),
        "allow_insecure_tls": cfg.allow_insecure_tls,
        "ssrf_allowlist": cfg.ssrf_allowlist.0,
        "bind_dn": cfg.bind_dn,
        "has_bind_password": cfg.bind_password_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "base_dn": cfg.base_dn,
        "user_search_base": cfg.user_search_base,
        "user_filter": cfg.user_filter,
        "group_search_base": cfg.group_search_base,
        "group_filter": cfg.group_filter,
        "directory_flavor": cfg.directory_flavor,
        "page_size": cfg.page_size,
        "attribute_map": cfg.attribute_map,
        "group_mapping": cfg.group_mapping,
        "sync_cron": cfg.sync_cron,
        "auto_provision": cfg.auto_provision,
        "auto_suspend": cfg.auto_suspend,
        "remove_missing": cfg.remove_missing,
        "is_active": cfg.is_active,
        "last_synced_at": cfg.last_synced_at,
        "last_sync_status": cfg.last_sync_status,
        "created_at": cfg.created_at,
        "updated_at": cfg.updated_at,
    })
}

pub fn oidc_provider_to_dto(provider: &OidcProvider) -> Value {
    json!({
        "id": provider.id,
        "organization_id": provider.organization_id,
        "name": provider.name,
        "slug": provider.slug,
        "provider_preset": provider.provider_preset,
        "issuer_url": provider.issuer_url,
        "discovery_url": provider.discovery_url,
        "client_id": provider.client_id,
        "has_client_secret": provider.client_secret_ciphertext.as_deref().is_some_and(|s| !s.is_empty()),
        "custom_ca_pem": provider.custom_ca_pem,
        "has_custom_ca_pem": provider.custom_ca_pem.as_deref().is_some_and(|s| !s.trim().is_empty()),
        "allow_insecure_tls": provider.allow_insecure_tls,
        "ssrf_allowlist": provider.ssrf_allowlist.0,
        "scopes": provider.scopes.0,
        "group_claim": provider.group_claim,
        "group_mapping": provider.group_mapping,
        "auto_provision": provider.auto_provision,
        "is_active": provider.is_active,
        "created_at": provider.created_at,
        "updated_at": provider.updated_at,
    })
}

pub fn oauth_app_to_dto(app: &OauthApp) -> Value {
    json!({
        "id": app.id,
        "organization_id": app.organization_id,
        "created_by": app.created_by,
        "name": app.name,
        "description": app.description,
        "client_id": app.client_id,
        "redirect_uris": app.redirect_uris.0,
        "allowed_scopes": app.allowed_scopes.0,
        "is_confidential": app.is_confidential,
        "is_active": app.is_active,
        "created_at": app.created_at,
        "updated_at": app.updated_at,
    })
}

pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let items = DevIntegration::query()
        .filter(DevIntegration::organization_id.eq(org.id))
        .order_by(DevIntegration::id.desc())
        .get()
        .await?;
    let dtos: Vec<DevIntegrationDto> = items.into_iter().map(to_dto).collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dtos).into_response());
    }

    let (
        installations_raw,
        dir_configs_raw,
        oidc_providers_raw,
        oauth_apps_raw,
        sync_logs,
        mut delivery_logs,
        projects,
        groups,
        members_raw,
    ) = tokio::try_join!(
        PluginInstallation::query()
            .filter(PluginInstallation::organization_id.eq(org.id))
            .order_by(PluginInstallation::id.desc())
            .get(),
        DirectoryConfig::query()
            .filter(DirectoryConfig::organization_id.eq(org.id))
            .order_by(DirectoryConfig::id.desc())
            .get(),
        OidcProvider::query()
            .filter(OidcProvider::organization_id.eq(org.id))
            .order_by(OidcProvider::id.desc())
            .get(),
        OauthApp::query()
            .filter(OauthApp::organization_id.eq(org.id))
            .order_by(OauthApp::id.desc())
            .get(),
        PluginSyncLog::query()
            .filter(PluginSyncLog::organization_id.eq(org.id))
            .order_by(PluginSyncLog::id.desc())
            .limit(50)
            .get(),
        IntegrationDeliveryLog::query()
            .filter(IntegrationDeliveryLog::organization_id.eq(org.id))
            .order_by(IntegrationDeliveryLog::id.desc())
            .limit(50)
            .get(),
        Project::query()
            .filter(Project::organization_id.eq(org.id) & Project::archived_at.is_null())
            .order_by(Project::name.asc())
            .get(),
        Group::query()
            .filter(Group::organization_id.eq(org.id))
            .order_by(Group::name.asc())
            .get(),
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org.id))
            .with(OrganizationMember::user)
            .get(),
    )?;

    let registry = global_registry();
    let catalog = registry.list_descriptors(None);
    let installations: Vec<Value> = installations_raw
        .iter()
        .filter(|i| i.category != "managed")
        .map(|inst| {
            let desc = catalog.iter().find(|d| d.id == inst.plugin_id);
            PluginService::installation_to_dto(inst, desc)
        })
        .collect();
    let directory_configs: Vec<Value> = dir_configs_raw.iter().map(directory_config_to_dto).collect();
    let oidc_providers: Vec<Value> = oidc_providers_raw.iter().map(oidc_provider_to_dto).collect();
    let oauth_apps: Vec<Value> = oauth_apps_raw.iter().map(oauth_app_to_dto).collect();
    let ldap_env_defaults = ldap_env_defaults().to_sanitized_json();
    let confluence_env = confluence_env_defaults().to_sanitized_json();
    let gitlab_env = gitlab_env_defaults().to_sanitized_json();

    let confluence_instances_raw = ConfluenceInstance::query()
        .filter(ConfluenceInstance::organization_id.eq(org.id))
        .order_by(ConfluenceInstance::name.asc())
        .get()
        .await?;
    let gitlab_instances_raw = GitLabInstance::query()
        .filter(GitLabInstance::organization_id.eq(org.id))
        .order_by(GitLabInstance::name.asc())
        .get()
        .await?;
    let chat_connections_raw = ChatConnection::query()
        .filter(ChatConnection::organization_id.eq(org.id))
        .order_by(ChatConnection::name.asc())
        .get()
        .await?;
    let mail_ingest_configs_raw = MailIngestConfig::query()
        .filter(MailIngestConfig::organization_id.eq(org.id))
        .order_by(MailIngestConfig::name.asc())
        .get()
        .await?;
    let ci_alert_receivers_raw = CiAlertReceiver::query()
        .filter(CiAlertReceiver::organization_id.eq(org.id))
        .order_by(CiAlertReceiver::name.asc())
        .get()
        .await?;
    let alert_incidents_raw = AlertIncident::query()
        .filter(AlertIncident::organization_id.eq(org.id))
        .order_by(AlertIncident::last_seen_at.desc())
        .limit(50)
        .get()
        .await?;

    let confluence_instances: Vec<Value> = confluence_instances_raw
        .iter()
        .map(confluence_instance_to_dto)
        .collect();
    let gitlab_instances: Vec<Value> = gitlab_instances_raw.iter().map(gitlab_instance_to_dto).collect();
    let chat_connections: Vec<Value> = chat_connections_raw.iter().map(chat_connection_to_dto).collect();
    let mail_ingest_configs: Vec<Value> = mail_ingest_configs_raw
        .iter()
        .map(|cfg| {
            let proj = projects.iter().find(|p| p.id == cfg.project_id);
            mail_ingest_config_to_dto(cfg, proj)
        })
        .collect();
    let ci_alert_receivers: Vec<Value> = ci_alert_receivers_raw
        .iter()
        .map(|rec| {
            let proj = projects.iter().find(|p| p.id == rec.project_id);
            ci_alert_receiver_to_dto(rec, proj)
        })
        .collect();
    let alert_incidents: Vec<Value> = alert_incidents_raw
        .iter()
        .map(|inc| alert_incident_to_dto(inc, None))
        .collect();

    let project_dtos: Vec<Value> = projects
        .into_iter()
        .map(|p| json!({ "id": p.id, "key": p.key, "name": p.name }))
        .collect();
    let group_dtos: Vec<Value> = groups
        .into_iter()
        .map(|g| json!({ "id": g.id, "name": g.name, "slug": g.slug, "is_system": g.is_system }))
        .collect();
    let member_dtos: Vec<Value> = members_raw
        .into_iter()
        .map(|m| {
            json!({
                "id": m.user.id,
                "name": m.user.name,
                "email": m.user.email,
                "role": m.role,
                "auth_source": m.user.auth_source,
                "is_super_admin": m.user.is_super_admin,
                "suspended_at": m.user.suspended_at,
            })
        })
        .collect();

    for log in &mut delivery_logs {
        if log.event_name.starts_with("automation.") {
            if !matches!(
                log.event_name.as_str(),
                "automation.send_chat_message" | "automation.create_confluence_page"
            ) {
                log.event_name = "automation.action".to_owned();
            }
            log.target_url = None;
            log.payload_excerpt = json!({});
            log.error_message = (log.error_message.is_some() || log.status_code.is_none_or(|status| status >= 400))
                .then(|| "Integration automation delivery failed".to_owned());
        }
    }

    let org_domains_raw = OrganizationDomain::query()
        .filter(OrganizationDomain::organization_id.eq(org.id))
        .order_by(OrganizationDomain::domain.asc())
        .get()
        .await?;
    let org_domains: Vec<Value> = org_domains_raw
        .into_iter()
        .map(|d| {
            json!({
                "id": d.id,
                "domain": d.domain,
                "verification_token": d.verification_token,
                "txt_host": format!("_compasify-verify.{}", d.domain),
                "txt_value": format!("compasify-verify={}", d.verification_token),
                "verified_at": d.verified_at,
                "sso_enforced": d.sso_enforced,
            })
        })
        .collect();
    let org_login_url = laravel::url::to(&format!("/login/org/{}", org.slug));
    let jira_archive_enabled = crate::actions::sync::apps::jira_archive_enabled(org.id).await?;
    let import_jobs = crate::models::ImportJob::query()
        .filter(crate::models::ImportJob::organization_id.eq(org.id))
        .with(crate::models::ImportJob::starter)
        .order_by(crate::models::ImportJob::id.desc())
        .limit(50)
        .get()
        .await?;

    Ok(inertia::render(
        "Admin/Integrations",
        props! {
            "organization" => org,
            "orgLoginUrl" => org_login_url,
            "organizationDomains" => org_domains,
            "integrations" => dtos,
            "catalog" => catalog,
            "installations" => installations,
            "directoryConfigs" => directory_configs,
            "oidcProviders" => oidc_providers,
            "oauthApps" => oauth_apps,
            "syncLogs" => sync_logs,
            "deliveryLogs" => delivery_logs,
            "ldapEnvDefaults" => ldap_env_defaults,
            "confluenceEnvDefaults" => confluence_env,
            "gitlabEnvDefaults" => gitlab_env,
            "confluenceInstances" => confluence_instances,
            "gitlabInstances" => gitlab_instances,
            "chatConnections" => chat_connections,
            "mailIngestConfigs" => mail_ingest_configs,
            "ciAlertReceivers" => ci_alert_receivers,
            "alertIncidents" => alert_incidents,
            "oauthScopes" => OAUTH_SCOPES,
            "projects" => project_dtos,
            "groups" => group_dtos,
            "members" => member_dtos,
            "jiraArchiveEnabled" => jira_archive_enabled,
            "importJobs" => import_jobs,
        },
    )
    .into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreDevIntegrationInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();
    let webhook_secret = form.webhook_secret.trim();
    if webhook_secret.is_empty() {
        invalid!(webhook_secret => "Enter a webhook secret.");
    }

    let integration = create!(DevIntegration {
        organization_id: org.id,
        provider: form.provider,
        name: form.name.trim(),
        webhook_secret,
        api_token: form.api_token.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        repo_filter: form.repo_filter.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        smart_transitions_enabled: form.smart_transitions_enabled.unwrap_or(true),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "integrations",
        "dev_integration.created",
        Some("DevIntegration"),
        Some(integration.id),
        format!("Created {:?} integration '{}'", integration.provider, integration.name),
        json!({ "repo_filter": integration.repo_filter }),
    )
    .await;

    let dto = to_dto(integration);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", format!("Integration '{}' created.", dto.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut integration: DevIntegration,
    input: ValidRequest<UpdateDevIntegrationInput>,
) -> laravel::Result<Response> {
    user.authorize(DevIntegrationPolicy::manage, &integration).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(name) = form.name {
        update!(integration { name: name.trim() }).await?;
    }
    if let Sometimes::Present(secret) = form.webhook_secret
        && !secret.trim().is_empty()
    {
        update!(integration {
            webhook_secret: secret.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(token) = form.api_token {
        update!(integration {
            api_token: token.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(rf) = form.repo_filter {
        update!(integration {
            repo_filter: rf.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(smart) = form.smart_transitions_enabled {
        update!(integration {
            smart_transitions_enabled: smart,
        })
        .await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(integration { is_active: active }).await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        integration.organization_id,
        user.id,
        "integrations",
        "dev_integration.updated",
        Some("DevIntegration"),
        Some(integration.id),
        format!("Updated integration '{}'", integration.name),
        json!({ "is_active": integration.is_active, "smart_transitions_enabled": integration.smart_transitions_enabled }),
    )
    .await;

    let dto = to_dto(integration);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", format!("Integration '{}' updated.", dto.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    integration: DevIntegration,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DevIntegrationPolicy::manage, &integration).await?;
    let org_id = integration.organization_id;
    let id = integration.id;
    let name = integration.name.clone();
    integration.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "integrations",
        "dev_integration.deleted",
        Some("DevIntegration"),
        Some(id),
        format!("Deleted integration '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Integration '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}
