use std::collections::HashMap;

use integration_sdk::PluginHealthState;
use laravel::db::{self, Json as DbJson};
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationPolicy, PluginInstallation, PluginInstallationPolicy, Project, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::plugin_registry::{PluginService, global_registry};

#[laravel::input]
#[validate(authenticated)]
pub struct InstallPluginInput {
    #[validate(required, max_length(64))]
    pub plugin_id: String,
    pub project_id: Option<u64>,
    #[validate(max_length(120))]
    pub display_name: Option<String>,
    pub enabled: Option<bool>,
    #[serde(default)]
    pub config_json: Value,
    #[serde(default)]
    pub secrets: HashMap<String, String>,
    #[serde(default)]
    pub ssrf_allowlist: Vec<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePluginInstallationInput {
    #[validate(max_length(120))]
    pub display_name: Sometimes<String>,
    pub enabled: Sometimes<bool>,
    pub config_json: Sometimes<Value>,
    pub secrets: Sometimes<HashMap<String, String>>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
    pub custom_ca_pem: Sometimes<Option<String>>,
    pub allow_insecure_tls: Sometimes<bool>,
    pub expected_updated_at: Sometimes<String>,
}

fn category_slug(cat: integration_sdk::PluginCategory) -> &'static str {
    match cat {
        integration_sdk::PluginCategory::Identity => "identity",
        integration_sdk::PluginCategory::Wiki => "wiki",
        integration_sdk::PluginCategory::ScmCicd => "scm_cicd",
        integration_sdk::PluginCategory::ChatOps => "chat_ops",
        integration_sdk::PluginCategory::Email => "email",
        integration_sdk::PluginCategory::Monitoring => "monitoring",
    }
}

fn health_state_slug(state: PluginHealthState) -> &'static str {
    match state {
        PluginHealthState::Healthy => "healthy",
        PluginHealthState::Degraded => "degraded",
        PluginHealthState::Unhealthy => "unhealthy",
        PluginHealthState::Unknown => "unknown",
    }
}

fn merge_installation_config(config: &mut Value, patch: &serde_json::Map<String, Value>) {
    if !config.is_object() {
        *config = json!({});
    }
    let config = config.as_object_mut().expect("installation config is an object");
    for (key, value) in patch {
        match value {
            Value::Null => {
                config.remove(key);
            }
            Value::Object(nested) => {
                merge_installation_config(config.entry(key.clone()).or_insert(Value::Null), nested)
            }
            _ => {
                config.insert(key.clone(), value.clone());
            }
        }
    }
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<InstallPluginInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let plugin_id = form.plugin_id.trim().to_owned();
    crate::actions::apps::catalog::legacy_only(&plugin_id).await?;
    let Some(plugin) = global_registry().get(&plugin_id) else {
        invalid!(plugin_id => "Unknown integration plugin ID.");
    };
    let descriptor = plugin.descriptor();

    if let Some(pid) = form.project_id {
        if !descriptor.supports_project_scope {
            invalid!(project_id => "This plugin only supports organization-wide installation.");
        }
        let project = Project::first_where(Project::id.eq(pid) & Project::organization_id.eq(org.id)).await?;
        if project.is_none() {
            invalid!(project_id => "Selected project does not belong to this organization.");
        }
    } else if !descriptor.supports_org_scope {
        invalid!(project_id => "This plugin requires a project scope.");
    }

    let dup_exists = match form.project_id {
        Some(pid) => {
            PluginInstallation::query()
                .filter(
                    PluginInstallation::organization_id.eq(org.id)
                        & PluginInstallation::project_id.eq(pid)
                        & PluginInstallation::plugin_id.eq(&plugin_id),
                )
                .exists()
                .await?
        }
        None => {
            PluginInstallation::query()
                .filter(
                    PluginInstallation::organization_id.eq(org.id)
                        & PluginInstallation::project_id.is_null()
                        & PluginInstallation::plugin_id.eq(&plugin_id),
                )
                .exists()
                .await?
        }
    };
    if dup_exists {
        invalid!(plugin_id => "This plugin is already installed for the selected scope.");
    }

    let secrets_ciphertext = PluginService::encrypt_secrets(org.id, &plugin_id, &form.secrets)
        .map_err(|err| laravel::Error::msg(err.to_string()))?;

    let display_name = form
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&descriptor.name)
        .to_owned();
    let config_json = if form.config_json.is_object() {
        form.config_json
    } else {
        json!({})
    };
    let allowlist: Vec<String> = form
        .ssrf_allowlist
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();

    let installation = create!(PluginInstallation {
        organization_id: org.id,
        project_id: form.project_id,
        plugin_id: &plugin_id,
        display_name: &display_name,
        category: category_slug(descriptor.category),
        enabled: form.enabled.unwrap_or(true),
        config_json,
        secrets_ciphertext: secrets_ciphertext.as_deref(),
        ssrf_allowlist: DbJson(allowlist),
        custom_ca_pem: form.custom_ca_pem.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        allow_insecure_tls: form.allow_insecure_tls.unwrap_or(false),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "integrations",
        "plugin.installed",
        Some("PluginInstallation"),
        Some(installation.id),
        format!(
            "Installed plugin '{}' ({})",
            installation.display_name, installation.plugin_id
        ),
        json!({ "plugin_id": installation.plugin_id, "project_id": installation.project_id }),
    )
    .await;

    let dto = PluginService::installation_to_dto(&installation, Some(&descriptor));
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", format!("Installed '{}'.", installation.display_name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    installation: PluginInstallation,
    input: ValidRequest<UpdatePluginInstallationInput>,
) -> laravel::Result<Response> {
    laravel::abort_unless(installation.category != "managed", 403)?;
    crate::actions::apps::catalog::legacy_only(&installation.plugin_id).await?;
    user.authorize(PluginInstallationPolicy::manage, &installation).await?;
    let (form, request) = input.into_parts();
    let installation = db::transaction(async |_| {
        let mut installation = PluginInstallation::query()
            .filter(PluginInstallation::id.eq(installation.id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        laravel::abort_unless(installation.category!="managed",403)?;
    crate::actions::apps::catalog::legacy_only(&installation.plugin_id).await?;
    user.authorize(PluginInstallationPolicy::manage, &installation).await?;
        if let Sometimes::Present(expected) = &form.expected_updated_at
            && *expected != installation.updated_at.to_string()
        {
            invalid!(expected_updated_at => "This installation changed. Reopen the editor and apply your changes again.");
        }
        apply_installation_patch(&mut installation, form).await?;
        Ok(installation)
    }).await?;

    let _ = AuditLogger::record_from_request(
        &request,
        installation.organization_id,
        user.id,
        "integrations",
        "plugin.updated",
        Some("PluginInstallation"),
        Some(installation.id),
        format!("Updated plugin '{}'", installation.display_name),
        json!({ "enabled": installation.enabled }),
    )
    .await;

    let desc = global_registry().get(&installation.plugin_id).map(|p| p.descriptor());
    let dto = PluginService::installation_to_dto(&installation, desc.as_ref());
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", format!("Updated '{}'.", installation.display_name))?;
    Ok(Redirect::back().into_response())
}

async fn apply_installation_patch(
    installation: &mut PluginInstallation,
    form: UpdatePluginInstallationInput,
) -> laravel::Result<()> {
    if let Sometimes::Present(name) = form.display_name {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            update!(installation { display_name: trimmed }).await?;
        }
    }
    if let Sometimes::Present(enabled) = form.enabled {
        update!(installation { enabled }).await?;
    }
    if let Sometimes::Present(cfg) = form.config_json {
        let Some(patch) = cfg.as_object() else {
            invalid!(config_json => "Configuration must be a JSON object.");
        };
        if !patch.is_empty() {
            let mut config = installation.config_json.clone();
            merge_installation_config(&mut config, patch);
            update!(installation { config_json: config }).await?;
        }
    }
    if let Sometimes::Present(new_secrets) = form.secrets
        && !new_secrets.is_empty()
    {
        let mut merged = PluginService::decrypt_secrets(
            installation.organization_id,
            &installation.plugin_id,
            installation.secrets_ciphertext.as_deref(),
        )
        .map_err(|_| laravel::Error::msg("Unable to read saved integration secrets"))?
        .into_inner();
        for (k, v) in new_secrets {
            let key = k.trim().to_owned();
            if key.is_empty() {
                continue;
            }
            if v.is_empty() {
                merged.remove(&key);
            } else {
                merged.insert(key, v);
            }
        }
        let ciphertext = PluginService::encrypt_secrets(installation.organization_id, &installation.plugin_id, &merged)
            .map_err(|_| laravel::Error::msg("Unable to save integration secrets"))?;
        update!(installation {
            secrets_ciphertext: ciphertext.as_deref(),
        })
        .await?;
    }
    if let Sometimes::Present(allowlist) = form.ssrf_allowlist {
        let cleaned: Vec<String> = allowlist
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        update!(installation {
            ssrf_allowlist: DbJson(cleaned),
        })
        .await?;
    }
    if let Sometimes::Present(pem) = form.custom_ca_pem {
        let pem = pem.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(certificate) = pem {
            let tls = integration_sdk::SelfHostedTlsConfig {
                custom_ca_pem: Some(certificate.to_owned()),
                ..Default::default()
            };
            if integration_sdk::SelfHostedHttpClient::build_client(&tls, None).is_err() {
                invalid!(custom_ca_pem => "Enter a valid CA certificate in PEM format.");
            }
        }
        update!(installation { custom_ca_pem: pem }).await?;
    }
    if let Sometimes::Present(insecure) = form.allow_insecure_tls {
        update!(installation {
            allow_insecure_tls: insecure,
        })
        .await?;
    }

    Ok(())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    installation: PluginInstallation,
    request: Request,
) -> laravel::Result<Response> {
    laravel::abort_unless(installation.category != "managed", 403)?;
    crate::actions::apps::catalog::legacy_only(&installation.plugin_id).await?;
    user.authorize(PluginInstallationPolicy::manage, &installation).await?;
    let org_id = installation.organization_id;
    let id = installation.id;
    let name = installation.display_name.clone();
    installation.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "integrations",
        "plugin.uninstalled",
        Some("PluginInstallation"),
        Some(id),
        format!("Uninstalled plugin '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Uninstalled '{name}'."))?;
    Ok(Redirect::back().into_response())
}

pub async fn health_check(
    Authenticated(user): Authenticated<User>,
    mut installation: PluginInstallation,
    request: Request,
) -> laravel::Result<Response> {
    laravel::abort_unless(installation.category != "managed", 403)?;
    crate::actions::apps::catalog::legacy_only(&installation.plugin_id).await?;
    user.authorize(PluginInstallationPolicy::manage, &installation).await?;
    let plugin = global_registry().get(&installation.plugin_id).or_abort(404)?;

    let ctx = PluginService::build_context(&installation)
        .map_err(|_| laravel::Error::msg("Unable to load integration configuration"))?;
    let now = laravel::now();
    let (status_str, latency_ms, checked_at_iso) = match plugin.health_check(&ctx).await {
        Ok(hs) => (health_state_slug(hs.state), hs.latency_ms, hs.checked_at_iso),
        Err(_) => ("unhealthy", None, now.to_string()),
    };

    let message = match status_str {
        "healthy" => "Integration health check passed.",
        "degraded" => "Integration reported degraded health.",
        "unhealthy" => "Integration health check failed.",
        _ => "Integration health is unknown.",
    };
    update!(installation {
        health_status: status_str,
        health_message: None,
        last_health_at: Some(now),
    })
    .await?;

    let payload = json!({
        "id": installation.id,
        "state": installation.health_status,
        "message": message,
        "latency_ms": latency_ms,
        "checked_at_iso": checked_at_iso,
        "health_status": installation.health_status,
        "health_message": message,
        "last_health_at": installation.last_health_at,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    inertia::flash(
        "toast",
        format!(
            "Health check for '{}': {}",
            installation.display_name, installation.health_status
        ),
    )?;
    Ok(Redirect::back().into_response())
}
