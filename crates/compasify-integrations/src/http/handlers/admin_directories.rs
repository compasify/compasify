use integration_ldap::LdapDirectoryPlugin;
use integration_sdk::{DirectoryProvider, SsrfPolicy};
use laravel::db::Json as DbJson;
use laravel::hash::Password;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::directory::sync::{
    build_provider_config, dry_run_directory_sync, encrypt_bind_password, normalize_tls_mode, run_directory_sync,
};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::config::services::ldap_env_defaults;
use crate::http::handlers::dev_integrations::directory_config_to_dto;
use crate::models::{DirectoryConfig, DirectoryConfigPolicy, IntegrationDeliveryLog, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDirectoryConfigInput {
    #[validate(required, max_length(120))]
    pub name: String,
    pub provider_type: Option<String>,
    #[validate(required, max_length(500))]
    pub ldap_url: String,
    pub tls_mode: Option<String>,
    pub custom_ca_pem: Option<String>,
    pub allow_insecure_tls: Option<bool>,
    #[serde(default)]
    pub ssrf_allowlist: Vec<String>,
    pub bind_dn: Option<String>,
    pub bind_password: Option<String>,
    #[serde(default)]
    pub use_env_defaults: bool,
    #[validate(required, max_length(500))]
    pub base_dn: String,
    pub user_search_base: Option<String>,
    pub user_filter: Option<String>,
    pub group_search_base: Option<String>,
    pub group_filter: Option<String>,
    pub directory_flavor: Option<String>,
    pub page_size: Option<i32>,
    #[serde(default)]
    pub attribute_map: Value,
    #[serde(default)]
    pub group_mapping: Value,
    pub sync_cron: Option<String>,
    pub auto_provision: Option<bool>,
    pub auto_suspend: Option<bool>,
    pub remove_missing: Option<bool>,
    pub is_active: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDirectoryConfigInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub ldap_url: Sometimes<String>,
    pub tls_mode: Sometimes<String>,
    pub custom_ca_pem: Sometimes<Option<String>>,
    pub allow_insecure_tls: Sometimes<bool>,
    pub ssrf_allowlist: Sometimes<Vec<String>>,
    pub bind_dn: Sometimes<String>,
    pub bind_password: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub base_dn: Sometimes<String>,
    pub user_search_base: Sometimes<Option<String>>,
    pub user_filter: Sometimes<String>,
    pub group_search_base: Sometimes<Option<String>>,
    pub group_filter: Sometimes<String>,
    pub directory_flavor: Sometimes<String>,
    pub page_size: Sometimes<i32>,
    pub attribute_map: Sometimes<Value>,
    pub group_mapping: Sometimes<Value>,
    pub sync_cron: Sometimes<String>,
    pub auto_provision: Sometimes<bool>,
    pub auto_suspend: Sometimes<bool>,
    pub remove_missing: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct TestDirectoryAuthInput {
    #[validate(required, max_length(255))]
    pub username: String,
    #[validate(required)]
    pub password: Password,
}

fn validate_ldap_url_and_allowlist(ldap_url: &str, allowlist: &[String]) -> laravel::Result<()> {
    let policy = SsrfPolicy::new(allowlist.to_vec());
    if let Err(err) = policy.validate_ldap_url(ldap_url) {
        invalid!(ldap_url => err.to_string());
    }
    Ok(())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreDirectoryConfigInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let allowlist: Vec<String> = form
        .ssrf_allowlist
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    validate_ldap_url_and_allowlist(form.ldap_url.trim(), &allowlist)?;

    let env_defaults = ldap_env_defaults();
    let raw_bind_pw = form
        .bind_password
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            if form.use_env_defaults {
                env_defaults.bind_password.clone()
            } else {
                None
            }
        })
        .unwrap_or_default();

    let bind_password_ciphertext =
        encrypt_bind_password(org.id, &raw_bind_pw).map_err(|err| laravel::Error::msg(err.to_string()))?;
    let custom_ca_pem = form
        .custom_ca_pem
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            if form.use_env_defaults {
                env_defaults.custom_ca_pem.clone()
            } else {
                None
            }
        });

    let tls_mode = normalize_tls_mode(form.tls_mode.as_deref().unwrap_or("start_tls"));

    let cfg = create!(DirectoryConfig {
        organization_id: org.id,
        name: form.name.trim(),
        provider_type: form.provider_type.as_deref().unwrap_or("ldap"),
        ldap_url: form.ldap_url.trim(),
        tls_mode,
        custom_ca_pem: custom_ca_pem.as_deref(),
        allow_insecure_tls: form.allow_insecure_tls.unwrap_or(false),
        ssrf_allowlist: DbJson(allowlist),
        bind_dn: form.bind_dn.as_deref().map(str::trim).unwrap_or(""),
        bind_password_ciphertext: bind_password_ciphertext.as_deref(),
        base_dn: form.base_dn.trim(),
        user_search_base: form.user_search_base.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        user_filter: form
            .user_filter
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("(objectClass=inetOrgPerson)"),
        group_search_base: form.group_search_base.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        group_filter: form
            .group_filter
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup)(objectClass=group))"),
        directory_flavor: form.directory_flavor.as_deref().unwrap_or("generic"),
        page_size: form.page_size.unwrap_or(500).clamp(0, 10000),
        attribute_map: if form.attribute_map.is_object() { form.attribute_map } else { json!({}) },
        group_mapping: if form.group_mapping.is_object() { form.group_mapping } else { json!({}) },
        sync_cron: form
            .sync_cron
            .as_deref()
            .map(str::trim)
            .unwrap_or("0 * * * *"),
        auto_provision: form.auto_provision.unwrap_or(true),
        auto_suspend: form.auto_suspend.unwrap_or(true),
        remove_missing: form.remove_missing.unwrap_or(false),
        is_active: form.is_active.unwrap_or(true),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "directory",
        "directory_config.created",
        Some("DirectoryConfig"),
        Some(cfg.id),
        format!("Created directory config '{}'", cfg.name),
        json!({ "ldap_url": cfg.ldap_url, "flavor": cfg.directory_flavor }),
    )
    .await;

    let dto = directory_config_to_dto(&cfg);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", format!("Directory '{}' saved.", cfg.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut cfg: DirectoryConfig,
    input: ValidRequest<UpdateDirectoryConfigInput>,
) -> laravel::Result<Response> {
    user.authorize(DirectoryConfigPolicy::manage, &cfg).await?;
    let (form, request) = input.into_parts();

    let next_allowlist = match form.ssrf_allowlist {
        Sometimes::Present(list) => list
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        Sometimes::Missing => cfg.ssrf_allowlist.0.clone(),
    };
    let next_url = match &form.ldap_url {
        Sometimes::Present(u) => u.trim().to_owned(),
        Sometimes::Missing => cfg.ldap_url.clone(),
    };
    validate_ldap_url_and_allowlist(&next_url, &next_allowlist)?;

    update!(cfg {
        ldap_url: &next_url,
        ssrf_allowlist: DbJson(next_allowlist),
    })
    .await?;

    if let Sometimes::Present(name) = form.name
        && !name.trim().is_empty()
    {
        update!(cfg { name: name.trim() }).await?;
    }
    if let Sometimes::Present(tls_mode) = form.tls_mode {
        update!(cfg {
            tls_mode: normalize_tls_mode(&tls_mode),
        })
        .await?;
    }
    if let Sometimes::Present(pem) = form.custom_ca_pem {
        update!(cfg {
            custom_ca_pem: pem.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(insecure) = form.allow_insecure_tls {
        update!(cfg {
            allow_insecure_tls: insecure,
        })
        .await?;
    }
    if let Sometimes::Present(bind_dn) = form.bind_dn {
        update!(cfg {
            bind_dn: bind_dn.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(pw_opt) = form.bind_password {
        let encrypted = match pw_opt.as_deref().filter(|s| !s.is_empty()) {
            Some(pw) => {
                encrypt_bind_password(cfg.organization_id, pw).map_err(|err| laravel::Error::msg(err.to_string()))?
            }
            None => None,
        };
        update!(cfg {
            bind_password_ciphertext: encrypted.as_deref(),
        })
        .await?;
    }
    if let Sometimes::Present(base_dn) = form.base_dn {
        update!(cfg {
            base_dn: base_dn.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(usb) = form.user_search_base {
        update!(cfg {
            user_search_base: usb.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(uf) = form.user_filter {
        update!(cfg { user_filter: uf.trim() }).await?;
    }
    if let Sometimes::Present(gsb) = form.group_search_base {
        update!(cfg {
            group_search_base: gsb.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(gf) = form.group_filter {
        update!(cfg {
            group_filter: gf.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(flavor) = form.directory_flavor {
        update!(cfg {
            directory_flavor: flavor.trim(),
        })
        .await?;
    }
    if let Sometimes::Present(ps) = form.page_size {
        update!(cfg {
            page_size: ps.clamp(0, 10000),
        })
        .await?;
    }
    if let Sometimes::Present(am) = form.attribute_map
        && am.is_object()
    {
        update!(cfg { attribute_map: am }).await?;
    }
    if let Sometimes::Present(gm) = form.group_mapping
        && gm.is_object()
    {
        update!(cfg { group_mapping: gm }).await?;
    }
    if let Sometimes::Present(cron) = form.sync_cron {
        update!(cfg { sync_cron: cron.trim() }).await?;
    }
    if let Sometimes::Present(ap) = form.auto_provision {
        update!(cfg { auto_provision: ap }).await?;
    }
    if let Sometimes::Present(asusp) = form.auto_suspend {
        update!(cfg { auto_suspend: asusp }).await?;
    }
    if let Sometimes::Present(remove_missing) = form.remove_missing {
        update!(cfg { remove_missing }).await?;
    }
    if let Sometimes::Present(active) = form.is_active {
        update!(cfg { is_active: active }).await?;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        cfg.organization_id,
        user.id,
        "directory",
        "directory_config.updated",
        Some("DirectoryConfig"),
        Some(cfg.id),
        format!("Updated directory config '{}'", cfg.name),
        json!({ "is_active": cfg.is_active }),
    )
    .await;

    let dto = directory_config_to_dto(&cfg);
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", format!("Directory '{}' updated.", cfg.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    cfg: DirectoryConfig,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DirectoryConfigPolicy::manage, &cfg).await?;
    let org_id = cfg.organization_id;
    let id = cfg.id;
    let name = cfg.name.clone();
    cfg.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "directory",
        "directory_config.deleted",
        Some("DirectoryConfig"),
        Some(id),
        format!("Deleted directory config '{name}'"),
        json!({}),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Directory '{name}' deleted."))?;
    Ok(Redirect::back().into_response())
}

pub async fn test_connection(
    Authenticated(user): Authenticated<User>,
    cfg: DirectoryConfig,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DirectoryConfigPolicy::manage, &cfg).await?;
    let (provider_cfg, secrets) = build_provider_config(&cfg).map_err(|err| laravel::Error::msg(err.to_string()))?;
    let plugin = LdapDirectoryPlugin::new();

    let report = match plugin.test_connection(&provider_cfg, &secrets).await {
        Ok(r) => {
            let _ = create!(IntegrationDeliveryLog {
                organization_id: cfg.organization_id,
                plugin_installation_id: None,
                plugin_id: "ldap-directory",
                direction: "outbound",
                event_name: "ldap.test_connection",
                target_url: Some(cfg.ldap_url.clone()),
                status_code: Some(if r.bind_ok { 200 } else { 502 }),
                duration_ms: Some(r.latency_ms as i32),
                payload_excerpt: json!({
                    "reachable": r.reachable,
                    "bind_ok": r.bind_ok,
                    "sample_user_count": r.sample_user_count,
                    "sample_group_count": r.sample_group_count,
                }),
                error_message: r.diagnostics.first().cloned(),
                created_at: laravel::now(),
            })
            .await;
            r
        }
        Err(err) => {
            let msg = err.to_string();
            let _ = create!(IntegrationDeliveryLog {
                organization_id: cfg.organization_id,
                plugin_installation_id: None,
                plugin_id: "ldap-directory",
                direction: "outbound",
                event_name: "ldap.test_connection",
                target_url: Some(cfg.ldap_url.clone()),
                status_code: Some(502),
                duration_ms: None,
                payload_excerpt: json!({}),
                error_message: Some(msg.clone()),
                created_at: laravel::now(),
            })
            .await;
            return Ok(Json(json!({
                "reachable": false,
                "bind_ok": false,
                "tls_active": false,
                "server_banner": null,
                "sample_user_count": 0,
                "sample_group_count": 0,
                "latency_ms": 0,
                "diagnostics": [msg],
            }))
            .into_response());
        }
    };

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(report).into_response());
    }

    inertia::flash(
        "toast",
        if report.bind_ok {
            format!(
                "LDAP connection OK ({} sample users, {} sample groups).",
                report.sample_user_count, report.sample_group_count
            )
        } else {
            format!(
                "LDAP test failed: {}",
                report.diagnostics.first().map(String::as_str).unwrap_or("unreachable")
            )
        },
    )?;
    Ok(Redirect::back().into_response())
}

pub async fn test_auth(
    Authenticated(user): Authenticated<User>,
    cfg: DirectoryConfig,
    input: ValidRequest<TestDirectoryAuthInput>,
) -> laravel::Result<Response> {
    user.authorize(DirectoryConfigPolicy::manage, &cfg).await?;
    let (form, request) = input.into_parts();
    let (provider_cfg, secrets) = build_provider_config(&cfg).map_err(|err| laravel::Error::msg(err.to_string()))?;

    let plugin = LdapDirectoryPlugin::new();
    let payload = match plugin
        .authenticate_user(&provider_cfg, &secrets, form.username.trim(), form.password.as_str())
        .await
    {
        Ok(Some(dir_user)) => json!({
            "authenticated": true,
            "user": {
                "external_subject": dir_user.external_subject,
                "username": dir_user.username,
                "email": dir_user.email,
                "display_name": dir_user.display_name,
                "is_disabled": dir_user.is_disabled,
                "groups": dir_user.groups,
            },
            "error": null,
        }),
        Ok(None) => json!({
            "authenticated": false,
            "user": null,
            "error": "Invalid directory credentials or user not found.",
        }),
        Err(err) => json!({
            "authenticated": false,
            "user": null,
            "error": err.to_string(),
        }),
    };

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    inertia::flash(
        "toast",
        if payload["authenticated"] == true {
            "LDAP user authentication succeeded."
        } else {
            "LDAP user authentication failed."
        },
    )?;
    Ok(Redirect::back().into_response())
}

pub async fn dry_run(
    Authenticated(user): Authenticated<User>,
    cfg: DirectoryConfig,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DirectoryConfigPolicy::manage, &cfg).await?;
    let summary = dry_run_directory_sync(&cfg).await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(summary).into_response());
    }

    inertia::flash(
        "toast",
        format!(
            "Dry-run: {} scanned, {} create, {} update, {} suspend.",
            summary.users_scanned, summary.users_created, summary.users_updated, summary.users_suspended
        ),
    )?;
    Ok(Redirect::back().into_response())
}

pub async fn sync(
    Authenticated(user): Authenticated<User>,
    mut cfg: DirectoryConfig,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DirectoryConfigPolicy::manage, &cfg).await?;
    let summary = run_directory_sync(&mut cfg, "manual").await?;

    let _ = AuditLogger::record_from_request(
        &request,
        cfg.organization_id,
        user.id,
        "directory",
        "directory_config.synced",
        Some("DirectoryConfig"),
        Some(cfg.id),
        format!("Synced directory '{}'", cfg.name),
        json!({
            "users_scanned": summary.users_scanned,
            "users_created": summary.users_created,
            "users_updated": summary.users_updated,
            "users_suspended": summary.users_suspended,
            "users_removed": summary.users_removed,
        }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(summary).into_response());
    }

    inertia::flash(
        "toast",
        format!(
            "Synced '{}': {} scanned, {} created, {} updated, {} suspended.",
            cfg.name, summary.users_scanned, summary.users_created, summary.users_updated, summary.users_suspended
        ),
    )?;
    Ok(Redirect::back().into_response())
}
